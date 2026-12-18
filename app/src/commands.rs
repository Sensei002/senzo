use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{CommandItem, MainWindow};

/// One launcher entry. `keywords` widens matching beyond the visible label so
/// "offline" finds Downloads and "hotkeys" finds Keyboard shortcuts.
struct CommandDef {
    id: &'static str,
    label: &'static str,
    hint: &'static str,
    category: &'static str,
    icon: &'static str,
    keywords: &'static str,
}

const COMMANDS: &[CommandDef] = &[
    CommandDef {
        id: "board",
        label: "Board",
        hint: "1",
        category: "Go to",
        icon: "board",
        keywords: "home start continue watching",
    },
    CommandDef {
        id: "discover",
        label: "Discover",
        hint: "2",
        category: "Go to",
        icon: "discover",
        keywords: "browse catalogs movies shows anime kids",
    },
    CommandDef {
        id: "library",
        label: "Library",
        hint: "3",
        category: "Go to",
        icon: "library",
        keywords: "saved local media collection",
    },
    CommandDef {
        id: "calendar",
        label: "Calendar",
        hint: "4",
        category: "Go to",
        icon: "calendar",
        keywords: "schedule upcoming episodes releases",
    },
    CommandDef {
        id: "addons",
        label: "Add-ons",
        hint: "5",
        category: "Go to",
        icon: "addons",
        keywords: "extensions community manifests catalogs",
    },
    CommandDef {
        id: "plugins",
        label: "Plugins",
        hint: "",
        category: "Go to",
        icon: "plugins",
        keywords: "providers repositories sources scrapers",
    },
    CommandDef {
        id: "downloads",
        label: "Downloads",
        hint: "7",
        category: "Go to",
        icon: "downloads",
        keywords: "offline queue files",
    },
    CommandDef {
        id: "settings",
        label: "Settings",
        hint: "6",
        category: "Go to",
        icon: "settings",
        keywords: "preferences options configuration",
    },
    CommandDef {
        id: "theme-studio",
        label: "Theme Studio",
        hint: "",
        category: "Open",
        icon: "theme",
        keywords: "colors palette appearance accent theme",
    },
    CommandDef {
        id: "shortcuts",
        label: "Keyboard shortcuts",
        hint: "?",
        category: "Open",
        icon: "shortcuts",
        keywords: "hotkeys help keys guide cheat sheet",
    },
];

fn matches(def: &CommandDef, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    def.label.to_lowercase().contains(needle)
        || def.category.to_lowercase().contains(needle)
        || def.keywords.contains(needle)
        || def.id.contains(needle)
}

fn project(ui: &MainWindow, query: &str) {
    let needle = query.trim().to_lowercase();
    let items: Vec<CommandItem> = COMMANDS
        .iter()
        .filter(|def| matches(def, &needle))
        .map(|def| CommandItem {
            id: def.id.into(),
            label: def.label.into(),
            hint: def.hint.into(),
            category: def.category.into(),
            icon: def.icon.into(),
        })
        .collect();
    ui.set_command_items(ModelRc::new(VecModel::from(items)));
}

/// Seeds the full command list and keeps it filtered as the palette's query
/// changes. Navigation itself stays in Slint: selecting an id only flips
/// existing tab/modal state there.
pub fn setup(ui: &MainWindow) {
    project(ui, "");
    let ui_weak = ui.as_weak();
    ui.on_command_query_changed(move |query| {
        if let Some(ui) = ui_weak.upgrade() {
            project(&ui, query.as_str());
        }
    });
}
