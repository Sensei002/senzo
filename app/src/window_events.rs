use crate::{AppModel, AppModelField, MainWindow, NavigationController};
use core_env::DesktopEnv;
use slint::{
    ComponentHandle,
    winit_030::{EventResult, winit},
};
use std::{cell::Cell, sync::Arc};
use stremio_core::runtime::Runtime;

fn is_torrent(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent"))
}

pub fn install(
    ui: &MainWindow,
    runtime: Arc<Runtime<DesktopEnv, AppModel>>,
    navigation: NavigationController,
) {
    let focused = Cell::new(true);
    let occluded = Cell::new(false);
    let ui_weak = ui.as_weak();
    crate::window_hooks::register(ui, move |_window, event| {
        match event {
            winit::event::WindowEvent::Focused(is_focused) => {
                focused.set(*is_focused);
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_window_active(focused.get() && !occluded.get());
                }
            }
            winit::event::WindowEvent::Occluded(is_occluded) => {
                occluded.set(*is_occluded);
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_window_active(focused.get() && !occluded.get());
                }
            }
            winit::event::WindowEvent::DroppedFile(path) if is_torrent(path) => {
                if let Some(ui) = ui_weak.upgrade() {
                    crate::deep_link::open_torrent_file(&ui, &runtime, &navigation, path.clone());
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

#[cfg(test)]
mod tests {
    use super::is_torrent;
    use std::path::Path;

    #[test]
    fn recognizes_torrent_extension_case_insensitively() {
        assert!(is_torrent(Path::new("movie.torrent")));
        assert!(is_torrent(Path::new("show.TORRENT")));
        assert!(!is_torrent(Path::new("video.mp4")));
    }
}
