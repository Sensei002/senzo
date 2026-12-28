//! Native Windows platform services used by the GPUI migration.
//!
//! The module is intentionally tiny and dependency-free (raw Win32 FFI) so the
//! standalone GPUI workspace does not need the Slint desktop workspace's
//! `windows`/`winit` dependency stack.

pub mod media_session;
pub mod taskbar_media;
pub mod tray;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod win32;
