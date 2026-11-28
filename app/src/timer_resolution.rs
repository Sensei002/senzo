//! Raise the Windows timer resolution while the UI is alive.
//!
//! Slint's winit backend paces redraws with a timer whose interval is derived
//! from the monitor refresh rate. At 99 Hz that is 10 ms, but Windows' default
//! scheduler granularity rounds a 10 ms wait to ~15.6 ms, which caps animations
//! at roughly 64 Hz even though the display can show 99 frames per second.
//! Requesting 1 ms granularity lets the existing frame throttle hit the panel
//! interval instead of silently dropping every third frame.

/// Keeps the process timer resolution raised for as long as it is alive.
pub(crate) struct HighResolutionTimer;

impl HighResolutionTimer {
    pub(crate) fn acquire() -> Self {
        #[cfg(windows)]
        {
            use std::sync::Once;
            static ENABLE: Once = Once::new();
            ENABLE.call_once(|| unsafe {
                // Balanced by Drop below. The process owns one period for its
                // whole lifetime; nested calls would only add bookkeeping.
                windows_sys::Win32::Media::timeBeginPeriod(1);
            });
        }
        Self
    }
}

impl Drop for HighResolutionTimer {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::timeEndPeriod(1);
        }
    }
}
