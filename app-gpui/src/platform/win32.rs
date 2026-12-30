//! Minimal Win32 bindings for single-instance enforcement and the embedded
//! MPV child surface (M2/M3). Only the handful of calls SENZO needs are bound
//! here; the Slint client keeps using its own platform layer.
// Some bindings and helpers are exercised by unit tests or retained for the
// upcoming Windows integration milestones.
#![allow(dead_code)]

use std::ffi::c_void;

/// Result of acquiring SENZO's single-instance mutex.
pub enum SingleInstanceAcquire {
    Primary(SingleInstanceGuard),
    AlreadyRunning,
}

/// Keeps the process-wide named mutex alive for the lifetime of the app.
pub struct SingleInstanceGuard {
    handle: isize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            imp::close_handle(self.handle);
        }
    }
}

impl SingleInstanceGuard {
    pub fn raw_handle(&self) -> isize {
        self.handle
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};

    type Handle = *mut c_void;
    type Hwnd = *mut c_void;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const SW_SHOW: i32 = 5;
    const SW_HIDE: i32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16) -> Handle;
        fn GetLastError() -> u32;
        fn SetLastError(error: u32);
        fn CloseHandle(handle: Handle) -> i32;
        fn GetModuleHandleW(module_name: *const u16) -> Handle;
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
        fn ClientToScreen(hwnd: Hwnd, point: *mut Point) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn ScreenToClient(hwnd: Hwnd, point: *mut Point) -> i32;
    }

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn close_handle(handle: isize) {
        // SAFETY: handle was returned by CreateMutexW and is owned by us.
        unsafe {
            CloseHandle(handle as Handle);
        }
    }

    pub fn acquire_single_instance(name: &str) -> Result<SingleInstanceAcquire, String> {
        let wide_name = wide(name);
        // SAFETY: wide_name is NUL-terminated and CreateMutexW does not retain it.
        let handle = unsafe {
            SetLastError(0);
            CreateMutexW(ptr::null_mut(), 0, wide_name.as_ptr())
        };
        if handle.is_null() {
            // SAFETY: GetLastError reads the calling thread's last error.
            let error = unsafe { GetLastError() };
            return Err(format!("CreateMutexW failed for {name}: error {error}"));
        }
        // SAFETY: GetLastError reads the calling thread's last error.
        let error = unsafe { GetLastError() };
        if error == ERROR_ALREADY_EXISTS {
            // SAFETY: handle is a valid mutex handle we just opened.
            unsafe {
                CloseHandle(handle);
            }
            return Ok(SingleInstanceAcquire::AlreadyRunning);
        }
        Ok(SingleInstanceAcquire::Primary(SingleInstanceGuard {
            handle: handle as isize,
        }))
    }

    fn module_instance() -> Handle {
        // SAFETY: null asks for the current process module.
        unsafe { GetModuleHandleW(ptr::null()) }
    }

    unsafe fn create_window(
        parent: Hwnd,
        title: &str,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Hwnd {
        let class = wide("STATIC");
        let title = wide(title);
        // SAFETY: all strings are NUL-terminated and live for the call.
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                style,
                x,
                y,
                width.max(1),
                height.max(1),
                parent,
                ptr::null_mut(),
                module_instance(),
                ptr::null_mut(),
            )
        }
    }

    /// Owns an MPV host child HWND docked inside the GPUI window's client area.
    pub struct ChildWindow {
        hwnd: Hwnd,
    }

    impl ChildWindow {
        pub fn create(parent_hwnd: isize, x: i32, y: i32, width: i32, height: i32) -> Option<Self> {
            // SAFETY: parent_hwnd is a live top-level window owned by GPUI.
            let hwnd = unsafe {
                create_window(
                    parent_hwnd as Hwnd,
                    "SENZO MPV surface",
                    WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                    x,
                    y,
                    width,
                    height,
                )
            };
            if hwnd.is_null() {
                return None;
            }
            // SAFETY: hwnd is a valid child window created above.
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
            }
            Some(Self { hwnd })
        }

        pub fn raw(&self) -> isize {
            self.hwnd as isize
        }

        /// Repositions the child surface in parent-client physical pixels.
        pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) -> bool {
            const SWP_NOZORDER: u32 = 0x0004;
            const SWP_NOACTIVATE: u32 = 0x0010;
            // SAFETY: hwnd is a valid child HWND owned by this wrapper.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    ptr::null_mut(),
                    x,
                    y,
                    width.max(1),
                    height.max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                ) != 0
            }
        }

        /// Reports the current child rectangle in parent-client physical pixels.
        pub fn bounds(&self) -> (i32, i32, i32, i32) {
            let mut rect = Rect::default();
            // SAFETY: rect points to writable stack memory.
            let ok = unsafe { GetClientRect(self.hwnd, &mut rect) } != 0;
            if !ok {
                return (0, 0, 0, 0);
            }
            let mut origin = Point::default();
            // SAFETY: origin points to writable stack memory.
            let _ = unsafe { ClientToScreen(self.hwnd, &mut origin) };
            (
                origin.x,
                origin.y,
                rect.right - rect.left,
                rect.bottom - rect.top,
            )
        }
    }

    impl Drop for ChildWindow {
        fn drop(&mut self) {
            if !self.hwnd.is_null() {
                // SAFETY: hwnd is a valid child HWND created by this wrapper.
                unsafe {
                    DestroyWindow(self.hwnd);
                }
                self.hwnd = ptr::null_mut();
            }
        }
    }

    /// Hidden top-level owner window used by the headless MPV spike selftest.
    pub struct HiddenParentWindow {
        hwnd: Hwnd,
    }

    impl HiddenParentWindow {
        pub fn create(title: &str, width: i32, height: i32) -> Option<Self> {
            // SAFETY: creates a normal top-level STATIC window without showing it.
            let hwnd = unsafe {
                create_window(
                    ptr::null_mut(),
                    title,
                    WS_OVERLAPPEDWINDOW,
                    64,
                    64,
                    width,
                    height,
                )
            };
            if hwnd.is_null() {
                return None;
            }
            Some(Self { hwnd })
        }

        pub fn raw(&self) -> isize {
            self.hwnd as isize
        }

        pub fn show(&self, visible: bool) {
            // SAFETY: hwnd is a valid top-level window.
            unsafe {
                ShowWindow(self.hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    impl Drop for HiddenParentWindow {
        fn drop(&mut self) {
            if !self.hwnd.is_null() {
                // SAFETY: hwnd is a valid top-level window owned by this wrapper.
                unsafe {
                    DestroyWindow(self.hwnd);
                }
                self.hwnd = ptr::null_mut();
            }
        }
    }

    pub fn is_window(hwnd: isize) -> bool {
        // SAFETY: IsWindow only inspects the handle value.
        unsafe { IsWindow(hwnd as Hwnd) != 0 }
    }

    pub fn cursor_screen_pos() -> Option<(i32, i32)> {
        let mut point = Point::default();
        // SAFETY: point points to writable stack memory.
        let ok = unsafe { GetCursorPos(&mut point) } != 0;
        ok.then_some((point.x, point.y))
    }

    pub fn window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
        let mut rect = Rect::default();
        // SAFETY: rect points to writable stack memory.
        let ok = unsafe { GetWindowRect(hwnd as Hwnd, &mut rect) } != 0;
        ok.then_some((rect.left, rect.top, rect.right, rect.bottom))
    }

    pub fn cursor_in_window(hwnd: isize) -> bool {
        let Some((cx, cy)) = cursor_screen_pos() else {
            return false;
        };
        let Some((l, t, r, b)) = window_rect(hwnd) else {
            return false;
        };
        cx >= l && cx < r && cy >= t && cy < b
    }

    /// Extracts the native HWND from a GPUI window for child-surface docking.
    pub fn extract_window_handle(window: &gpui::Window) -> Option<isize> {
        use raw_window_handle::RawWindowHandle;
        // `gpui::Window` has an inherent `window_handle()` returning an
        // `AnyWindowHandle`, so call the `HasWindowHandle` trait method
        // explicitly to reach the platform handle underneath.
        let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as isize),
            _ => None,
        }
    }

    /// Splits a physical-pixel rectangle for a video viewport with a fixed
    /// controls strip below the embedded surface.
    pub fn docked_surface_bounds(
        viewport_width: f32,
        viewport_height: f32,
        scale_factor: f32,
        controls_height: f32,
    ) -> (i32, i32, i32, i32) {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let height = (viewport_height - controls_height).max(1.0);
        (
            0,
            0,
            (viewport_width * scale).round().max(1.0) as i32,
            (height * scale).round().max(1.0) as i32,
        )
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn close_handle(_handle: isize) {}

    pub fn acquire_single_instance(_name: &str) -> Result<SingleInstanceAcquire, String> {
        Ok(SingleInstanceAcquire::Primary(SingleInstanceGuard {
            handle: 0,
        }))
    }

    pub struct ChildWindow;

    impl ChildWindow {
        pub fn create(_: isize, _: i32, _: i32, _: i32, _: i32) -> Option<Self> {
            None
        }
        pub fn raw(&self) -> isize {
            0
        }
        pub fn set_bounds(&self, _: i32, _: i32, _: i32, _: i32) -> bool {
            false
        }
        pub fn bounds(&self) -> (i32, i32, i32, i32) {
            (0, 0, 0, 0)
        }
    }

    pub struct HiddenParentWindow;

    impl HiddenParentWindow {
        pub fn create(_: &str, _: i32, _: i32) -> Option<Self> {
            None
        }
        pub fn raw(&self) -> isize {
            0
        }
        pub fn show(&self, _: bool) {}
    }

    pub fn is_window(_: isize) -> bool {
        false
    }

    pub fn cursor_screen_pos() -> Option<(i32, i32)> {
        None
    }

    pub fn window_rect(_: isize) -> Option<(i32, i32, i32, i32)> {
        None
    }

    pub fn cursor_in_window(_: isize) -> bool {
        false
    }

    pub fn extract_window_handle(_: &gpui::Window) -> Option<isize> {
        None
    }

    pub fn docked_surface_bounds(
        viewport_width: f32,
        viewport_height: f32,
        scale_factor: f32,
        controls_height: f32,
    ) -> (i32, i32, i32, i32) {
        let height = (viewport_height - controls_height).max(1.0);
        (
            0,
            0,
            (viewport_width * scale_factor).max(1.0) as i32,
            (height * scale_factor).max(1.0) as i32,
        )
    }
}

pub use imp::{
    ChildWindow, acquire_single_instance, cursor_in_window, cursor_screen_pos,
    docked_surface_bounds, extract_window_handle, window_rect,
};
#[cfg(test)]
pub use imp::{HiddenParentWindow, is_window};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docked_bounds_reserve_controls_strip_and_apply_scale() {
        assert_eq!(
            docked_surface_bounds(800.0, 600.0, 1.0, 64.0),
            (0, 0, 800, 536)
        );
        assert_eq!(
            docked_surface_bounds(800.0, 600.0, 1.5, 64.0),
            (0, 0, 1200, 804)
        );
        assert_eq!(
            docked_surface_bounds(f32::NAN, 100.0, 0.0, 200.0),
            (0, 0, 1, 1)
        );
    }

    #[cfg(windows)]
    #[test]
    fn single_instance_mutex_reports_duplicate_and_recovers_after_drop() {
        let name = format!(
            "Local\\SENZO-GPUI-SingleInstance-Test-{}",
            std::process::id()
        );
        let first = acquire_single_instance(&name).expect("first mutex");
        assert!(matches!(first, SingleInstanceAcquire::Primary(_)));
        let second = acquire_single_instance(&name).expect("second mutex");
        assert!(matches!(second, SingleInstanceAcquire::AlreadyRunning));
        drop(first);
        drop(second);
        let third = acquire_single_instance(&name).expect("third mutex");
        assert!(matches!(third, SingleInstanceAcquire::Primary(_)));
    }

    #[cfg(windows)]
    #[test]
    fn child_surface_can_be_created_docked_resized_and_destroyed() {
        let parent = HiddenParentWindow::create("SENZO dock test", 400, 300).expect("parent");
        let child = ChildWindow::create(parent.raw(), 0, 0, 320, 200).expect("child");
        assert!(is_window(child.raw()));
        assert!(child.set_bounds(0, 0, 400, 220));
        let (_, _, width, height) = child.bounds();
        assert_eq!((width, height), (400, 220));
        let raw = child.raw();
        drop(child);
        assert!(!is_window(raw));
    }
}
