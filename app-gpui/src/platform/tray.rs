use std::sync::atomic::{AtomicBool, Ordering};

static SHOW_REQUESTED: AtomicBool = AtomicBool::new(false);
static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn request_show() {
    SHOW_REQUESTED.store(true, Ordering::Relaxed);
    // Also poke the app through the existing single-instance TCP channel.
    let _ = send_local_command("ACTIVATE");
}

pub fn request_quit() {
    QUIT_REQUESTED.store(true, Ordering::Relaxed);
    let _ = send_local_command("QUIT");
}

pub fn take_show_requested() -> bool {
    SHOW_REQUESTED.swap(false, Ordering::Relaxed)
}

pub fn take_quit_requested() -> bool {
    QUIT_REQUESTED.swap(false, Ordering::Relaxed)
}

fn send_local_command(command: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut stream = std::net::TcpStream::connect("127.0.0.1:35985")?;
    stream
        .set_write_timeout(Some(std::time::Duration::from_millis(500)))
        .ok();
    let payload = format!("SENZO-GPUI/1\n{command}\n");
    stream.write_all(payload.as_bytes())?;
    stream.flush()?;
    Ok(())
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, Ordering};

    type Handle = *mut std::ffi::c_void;
    type Hwnd = *mut std::ffi::c_void;
    type Hicon = *mut std::ffi::c_void;
    type Hmenu = *mut std::ffi::c_void;

    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_CLOSE: u32 = 0x0010;
    const WM_APP: u32 = 0x8000;
    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_LBUTTONUP: u32 = 0x0202;
    const NIM_ADD: u32 = 0x0000;
    const NIM_DELETE: u32 = 0x0002;
    const NIF_MESSAGE: u32 = 0x0001;
    const NIF_ICON: u32 = 0x0002;
    const NIF_TIP: u32 = 0x0004;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const MF_STRING: u32 = 0x0000;
    const MF_SEPARATOR: u32 = 0x0800;
    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTSIZE: u32 = 0x0000_0040;
    const LR_SHARED: u32 = 0x0000_8000;
    const IDI_APPLICATION: usize = 32512;
    const CMD_SHOW: u32 = 1001;
    const CMD_QUIT: u32 = 1002;

    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
        lprivate: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WndClassW {
        style: u32,
        wnd_proc: usize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Handle,
        icon: Hicon,
        cursor: Handle,
        background: Handle,
        menu_name: *const u16,
        class_name: *const u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: Hwnd,
        uid: u32,
        flags: u32,
        callback_message: u32,
        icon: Hicon,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid_item: [u8; 16],
        balloon_icon: Hicon,
    }

    impl Default for NotifyIconDataW {
        fn default() -> Self {
            Self {
                cb_size: std::mem::size_of::<Self>() as u32,
                hwnd: ptr::null_mut(),
                uid: 1,
                flags: 0,
                callback_message: 0,
                icon: ptr::null_mut(),
                tip: [0; 128],
                state: 0,
                state_mask: 0,
                info: [0; 256],
                version: 0,
                info_title: [0; 64],
                info_flags: 0,
                guid_item: [0; 16],
                balloon_icon: ptr::null_mut(),
            }
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Handle;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: Hmenu,
            instance: Handle,
            param: *mut std::ffi::c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostQuitMessage(code: i32);
        fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn CreatePopupMenu() -> Hmenu;
        fn AppendMenuW(menu: Hmenu, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: Hmenu,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: Hwnd,
            rect: *const std::ffi::c_void,
        ) -> i32;
        fn DestroyMenu(menu: Hmenu) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn LoadImageW(
            instance: Handle,
            name: *const u16,
            kind: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> Handle;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconDataW) -> i32;
    }

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value).encode_wide().chain(Some(0)).collect()
    }

    fn wide_buf(value: &str, buf: &mut [u16]) {
        let mut i = 0usize;
        for ch in OsStr::new(value).encode_wide() {
            if i + 1 >= buf.len() {
                break;
            }
            buf[i] = ch;
            i += 1;
        }
        if i < buf.len() {
            buf[i] = 0;
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_TRAYICON => {
                let event = (lparam as u32) & 0xffff;
                if event == WM_RBUTTONUP || event == WM_LBUTTONUP {
                    unsafe {
                        show_menu(hwnd);
                    }
                } else if event == WM_LBUTTONDBLCLK {
                    super::request_show();
                }
                0
            }
            WM_COMMAND => {
                let cmd = (wparam & 0xffff) as u32;
                match cmd {
                    CMD_SHOW => super::request_show(),
                    CMD_QUIT => super::request_quit(),
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                unsafe {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                unsafe {
                    PostQuitMessage(0);
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    unsafe fn show_menu(hwnd: Hwnd) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let show = wide("Show SENZO");
            let quit = wide("Quit");
            AppendMenuW(menu, MF_STRING, CMD_SHOW as usize, show.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, quit.as_ptr());
            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, ptr::null());
            let _ = DestroyMenu(menu);
        }
    }

    pub fn run_tray_thread() {
        unsafe {
            let class_name = wide("SenzoGpuiTray");
            let instance = GetModuleHandleW(ptr::null());
            let wc = WndClassW {
                style: 0,
                wnd_proc: wnd_proc as *const () as usize,
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: ptr::null_mut(),
                cursor: ptr::null_mut(),
                background: ptr::null_mut(),
                menu_name: ptr::null(),
                class_name: class_name.as_ptr(),
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                return;
            }
            TRAY_HWND.store(hwnd as isize, Ordering::Relaxed);
            let mut nid = NotifyIconDataW::default();
            nid.hwnd = hwnd;
            nid.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.callback_message = WM_TRAYICON;
            nid.icon = LoadImageW(
                ptr::null_mut(),
                IDI_APPLICATION as *const u16,
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            ) as Hicon;
            wide_buf("SENZO", &mut nid.tip);
            Shell_NotifyIconW(NIM_ADD, &mut nid);
            let mut msg = Msg {
                hwnd: ptr::null_mut(),
                message: 0,
                wparam: 0,
                lparam: 0,
                time: 0,
                pt: Point { x: 0, y: 0 },
                lprivate: 0,
            };
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let mut nid2 = nid;
            Shell_NotifyIconW(NIM_DELETE, &mut nid2);
            TRAY_HWND.store(0, Ordering::Relaxed);
        }
    }

    pub fn shutdown() {
        let hwnd = TRAY_HWND.load(Ordering::Relaxed) as Hwnd;
        if !hwnd.is_null() {
            unsafe {
                let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
pub fn start() {
    std::thread::Builder::new()
        .name("senzo-gpui-tray".to_owned())
        .spawn(imp::run_tray_thread)
        .ok();
}

#[cfg(not(windows))]
pub fn start() {}

#[cfg(windows)]
pub fn shutdown() {
    imp::shutdown();
}

#[cfg(not(windows))]
pub fn shutdown() {}
