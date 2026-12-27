//! Manual validation for the embedded child-HWND MPV mode used by GPUI (M3).
//!
//! Requires Windows, a desktop session, and a sample video. Marked `#[ignore]`
//! because CI is headless; run locally with:
//!
//! ```text
//! Set-Location $env:TEMP # Run outside the repository root.
//! $env:SENZO_MPV_SAMPLE_VIDEO = "C:\path\to\sample.mp4"
//! cargo +1.100.0 test --manifest-path "C:\path\to\senzo\app-gpui\Cargo.toml" `
//!     --test embedded_surface -- --ignored --nocapture
//!     --test embedded_surface -- --ignored --nocapture
//! ```

#![cfg(windows)]

use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use playback_mpv::{PlaybackCommand, PlaybackEvent, PlaybackRuntime, PlaybackState, PlayerConfig};

type Handle = *mut c_void;
type Hwnd = *mut c_void;

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        param: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, command: i32) -> i32;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn SetWindowPos(
        hwnd: Hwnd,
        insert_after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(module_name: *const u16) -> Handle;
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Window(Hwnd);

impl Window {
    fn create(parent: Hwnd, style: u32, width: i32, height: i32) -> Option<Self> {
        let class = wide("STATIC");
        let title = wide("SENZO embedded MPV test");
        let instance = unsafe { GetModuleHandleW(ptr::null()) };
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                style,
                0,
                0,
                width,
                height,
                parent,
                ptr::null_mut(),
                instance,
                ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            None
        } else {
            unsafe {
                ShowWindow(hwnd, 5);
            }
            Some(Self(hwnd))
        }
    }

    fn raw(&self) -> Hwnd {
        self.0
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyWindow(self.0);
            }
            self.0 = ptr::null_mut();
        }
    }
}

#[derive(Default)]
struct Shared {
    latest: Mutex<PlaybackState>,
    ended: Mutex<Option<String>>,
    errors: Mutex<Vec<String>>,
    state_events: AtomicUsize,
}

fn wait_for(
    shared: &Arc<Shared>,
    timeout: Duration,
    predicate: impl Fn(&PlaybackState) -> bool,
) -> Option<PlaybackState> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        {
            let state = shared.latest.lock().unwrap().clone();
            if predicate(&state) {
                return Some(state);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

#[test]
#[ignore = "requires a Windows desktop session and SENZO_MPV_SAMPLE_VIDEO"]
fn embedded_mpv_renders_plays_seeks_and_restarts_cleanly() {
    let sample = std::env::var("SENZO_MPV_SAMPLE_VIDEO")
        .expect("set SENZO_MPV_SAMPLE_VIDEO to a local MP4 file path");
    assert!(
        std::path::Path::new(&sample).is_file(),
        "sample video missing"
    );

    let parent = Window::create(ptr::null_mut(), 0x00CF_0000, 640, 420).expect("parent window");

    // Repeat create/destroy cycles to catch leaked HWNDs, threads or MPV
    // instances when the player is opened and closed repeatedly.
    for cycle in 0..3 {
        let child = Window::create(
            parent.raw(),
            0x4000_0000 | 0x1000_0000 | 0x0200_0000 | 0x0400_0000,
            640,
            300,
        )
        .expect("child window");
        assert!(unsafe { IsWindow(child.raw()) } != 0);
        assert!(
            unsafe {
                SetWindowPos(
                    child.raw(),
                    ptr::null_mut(),
                    0,
                    0,
                    800,
                    420,
                    0x0004 | 0x0010,
                )
            } != 0
        );
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        assert!(unsafe { GetClientRect(child.raw(), &mut rect) } != 0);
        assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (800, 420));

        let shared = Arc::new(Shared::default());
        let sink_shared = Arc::clone(&shared);
        let runtime = PlaybackRuntime::start(
            PlayerConfig {
                config_dir: None,
                hardware_decoding: true,
                spatial_audio_sofa_path: None,
                omniphony_config_path: None,
                ytdl_path: None,
                embedded_hwnd: Some(child.raw() as isize),
            },
            move |event| match event {
                PlaybackEvent::State(state) => {
                    sink_shared.state_events.fetch_add(1, Ordering::SeqCst);
                    *sink_shared.latest.lock().unwrap() = (*state).clone();
                }
                PlaybackEvent::Ended { error, .. } => {
                    *sink_shared.ended.lock().unwrap() = Some(format!("{error:?}"));
                }
                PlaybackEvent::Error(message) => {
                    sink_shared.errors.lock().unwrap().push(message);
                }
                _ => {}
            },
        )
        .expect("embedded MPV runtime should start");
        let controller = runtime.controller();
        controller
            .send(PlaybackCommand::Load {
                url: sample.clone(),
                start_at: None,
            })
            .expect("load command");

        let loaded = wait_for(&shared, Duration::from_secs(20), |state| {
            state.loaded && state.duration > 1.0
        })
        .unwrap_or_else(|| {
            panic!(
                "cycle {cycle}: video never loaded; errors={:?} state={:?}",
                shared.errors.lock().unwrap(),
                shared.latest.lock().unwrap()
            )
        });
        assert!(!loaded.paused || loaded.duration > 0.0);

        // Playback must advance on its own.
        controller
            .send(PlaybackCommand::SetPaused(false))
            .expect("play");
        let advanced = wait_for(&shared, Duration::from_secs(8), |state| state.time > 0.6)
            .expect("playback position should advance");
        assert!(
            advanced.time > 0.6,
            "cycle {cycle}: position did not advance"
        );

        // Pause must hold the position.
        controller
            .send(PlaybackCommand::SetPaused(true))
            .expect("pause");
        let paused =
            wait_for(&shared, Duration::from_secs(5), |state| state.paused).expect("paused state");
        std::thread::sleep(Duration::from_millis(400));
        let after_pause = shared.latest.lock().unwrap().clone();
        assert!(after_pause.paused, "cycle {cycle}: should stay paused");
        assert!(
            (after_pause.time - paused.time).abs() < 0.35,
            "cycle {cycle}: paused position drifted"
        );

        // Seeking moves the position.
        controller
            .send(PlaybackCommand::SetPaused(false))
            .expect("resume");
        controller
            .send(PlaybackCommand::SeekAbsolute(3.0))
            .expect("seek");
        let seeked = wait_for(&shared, Duration::from_secs(6), |state| state.time > 2.7)
            .expect("seek should move playback forward");
        assert!(seeked.time > 2.7, "cycle {cycle}: seek failed");

        controller.send(PlaybackCommand::Stop).expect("stop");
        runtime
            .shutdown()
            .expect("runtime should shut down cleanly");
        let events_after_shutdown = shared.state_events.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            shared.state_events.load(Ordering::SeqCst),
            events_after_shutdown,
            "cycle {cycle}: no events should arrive after shutdown"
        );
        drop(child);
        assert!(
            shared.errors.lock().unwrap().is_empty(),
            "cycle {cycle}: MPV reported errors: {:?}",
            shared.errors.lock().unwrap()
        );
    }
    drop(parent);
}
