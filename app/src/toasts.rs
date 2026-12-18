use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{MainWindow, ToastItem};

/// Work that can be reversed from a toast's inline action button. The closure
/// runs on the UI thread when the user presses the action, before the pill
/// finishes leaving.
type UndoAction = Box<dyn FnOnce() + Send>;

struct ToastState {
    next_id: u64,
    entries: Vec<ToastItem>,
    undos: HashMap<String, UndoAction>,
}

/// Owns the toast queue and the undo closures behind it. Cloned handles share
/// the same queue, so any callback can raise a toast while the dismiss and
/// action handlers installed once on the window retire it.
#[derive(Clone)]
pub struct ToastCenter {
    state: Arc<Mutex<ToastState>>,
}

impl Default for ToastCenter {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(ToastState {
                next_id: 0,
                entries: Vec::new(),
                undos: HashMap::new(),
            })),
        }
    }
}

/// Description of one toast. An action label without an undo closure renders
/// a plain informational action; an undo closure without a label stays hidden.
pub struct ToastDraft {
    pub title: SharedString,
    pub message: SharedString,
    pub kind: &'static str,
    pub action_label: &'static str,
    pub duration: Duration,
    pub undo: Option<UndoAction>,
}

impl ToastDraft {
    pub fn info(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            message: SharedString::default(),
            kind: "info",
            action_label: "",
            duration: Duration::from_millis(3200),
            undo: None,
        }
    }

    pub fn success(title: impl Into<SharedString>) -> Self {
        Self {
            kind: "success",
            ..Self::info(title)
        }
    }

    pub fn with_message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = message.into();
        self
    }

    pub fn with_undo(mut self, label: &'static str, undo: UndoAction) -> Self {
        self.action_label = label;
        self.undo = Some(undo);
        self
    }

    pub fn with_duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }
}

impl ToastCenter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the Slint callbacks that retire a toast once its pill has
    /// finished leaving and that run the undo action behind its button.
    pub fn install(&self, ui: &MainWindow) {
        let dismissed = self.clone();
        let ui_weak = ui.as_weak();
        ui.on_toast_dismissed(move |id| {
            if let Some(ui) = ui_weak.upgrade() {
                dismissed.remove(&ui, id.as_str());
            }
        });

        let action = self.clone();
        ui.on_toast_action(move |id| {
            let undo = action
                .state
                .lock()
                .ok()
                .and_then(|mut state| state.undos.remove(id.as_str()));
            if let Some(undo) = undo {
                undo();
            }
        });
    }

    /// Adds a toast to the queue and appends it to the window's model. The
    /// existing `VecModel` is updated in place when possible, so pills already
    /// on screen keep their timers and entrance instead of being rebuilt by a
    /// full model reset. Must be called on the UI thread.
    pub fn push(&self, ui: &MainWindow, draft: ToastDraft) {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        state.next_id += 1;
        let id = format!("senzo-toast-{}", state.next_id);
        let item = ToastItem {
            id: id.as_str().into(),
            title: draft.title,
            message: draft.message,
            kind: draft.kind.into(),
            // Slint exposes a struct field of type `duration` as i64
            // milliseconds to Rust, even though Slint itself reads it as a
            // duration (toast.slint binds it straight to Timer.interval).
            duration: draft.duration.as_millis() as i64,
            action_label: draft.action_label.into(),
        };
        state.entries.push(item.clone());
        if let Some(undo) = draft.undo {
            state.undos.insert(id, undo);
        }
        let snapshot = state.entries.clone();
        drop(state);

        let model = ui.get_toasts();
        if let Some(vec) = model.as_any().downcast_ref::<VecModel<ToastItem>>() {
            vec.push(item);
        } else {
            ui.set_toasts(ModelRc::new(VecModel::from(snapshot)));
        }
    }

    fn remove(&self, ui: &MainWindow, id: &str) {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        let Some(index) = state.entries.iter().position(|item| item.id.as_str() == id) else {
            return;
        };
        state.entries.remove(index);
        state.undos.remove(id);
        let snapshot = state.entries.clone();
        drop(state);

        let model = ui.get_toasts();
        if let Some(vec) = model.as_any().downcast_ref::<VecModel<ToastItem>>() {
            if index < vec.row_count() {
                let _ = vec.remove(index);
            }
        } else {
            ui.set_toasts(ModelRc::new(VecModel::from(snapshot)));
        }
    }
}
