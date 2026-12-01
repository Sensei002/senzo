use crate::MainWindow;
use crate::config::AppConfig;
use slint::ComponentHandle;

const TORRENTIO_MANIFEST: &str = "https://torrentio.strem.fun/manifest.json";

pub fn fetch_github_changelog(ui: &MainWindow) {
    let ui_weak = ui.as_weak();
    tokio::spawn(async move {
        let client = match reqwest::Client::builder().user_agent("senzo").build() {
            Ok(c) => c,
            Err(_) => return,
        };

        let mut raw_changelog = String::new();

        // 1. Try fetching releases from GitHub API
        let releases_url = "https://api.github.com/repos/Sensei002/senzo/releases";
        if let Ok(res) = client
            .get(releases_url)
            .header("Accept", "application/vnd.github.v3+json")
            .send()
            .await
            && res.status().is_success()
            && let Ok(releases) = res.json::<Vec<serde_json::Value>>().await
        {
            for rel in releases.iter().take(5) {
                let tag = rel["tag_name"].as_str().unwrap_or("");
                let name = rel["name"].as_str().unwrap_or(tag);
                let body = rel["body"].as_str().unwrap_or("");
                if !name.is_empty() {
                    raw_changelog.push_str(&format!("# {}\n\n", name));
                }
                raw_changelog.push_str(body);
                raw_changelog.push_str("\n\n");
            }
        }

        // 2. Fallback: If no releases published yet, fetch recent git commits from GitHub API
        if raw_changelog.trim().is_empty() {
            let commits_url = "https://api.github.com/repos/Sensei002/senzo/commits?per_page=12";
            if let Ok(res) = client
                .get(commits_url)
                .header("Accept", "application/vnd.github.v3+json")
                .send()
                .await
                && res.status().is_success()
                && let Ok(commits) = res.json::<Vec<serde_json::Value>>().await
            {
                raw_changelog.push_str(&format!(
                    "### v{} - Recent GitHub Change History\n\n",
                    env!("CARGO_PKG_VERSION")
                ));
                for item in commits {
                    let sha = item["sha"].as_str().unwrap_or("").get(..7).unwrap_or("");
                    let msg = item["commit"]["message"].as_str().unwrap_or("");
                    let first_line = msg.lines().next().unwrap_or("").trim();
                    if !first_line.is_empty() {
                        raw_changelog.push_str(&format!("* [`{}`] {}\n", sha, first_line));
                    }
                }
            }
        }

        let trimmed = raw_changelog.trim();
        if !trimmed.is_empty() {
            let styled = slint::StyledText::from_markdown(trimmed)
                .unwrap_or_else(|_| slint::StyledText::from_plain_text(trimmed));
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_onboarding_changelog_text(styled);
                }
            });
        }
    });
}

pub fn setup(ui: &MainWindow, config: &AppConfig) {
    fetch_github_changelog(ui);

    let force_onboarding = std::env::args().any(|arg| {
        arg == "--force-onboarding" || arg == "--onboarding" || arg == "--test-onboarding"
    });

    // Show onboarding modal on first launch or when forced via CLI argument
    if force_onboarding || !config.onboarding_completed {
        tracing::info!(
            force = force_onboarding,
            "Triggering onboarding wizard popup"
        );
        ui.set_onboarding_dialog_open(true);
    }

    // The welcome page offers Torrentio, but never installs it without a
    // deliberate Yes. The normal add-on installer handles validation,
    // persistence, and duplicate protection.
    let torrentio_ui = ui.as_weak();
    ui.on_onboarding_torrentio_choice({
        move |install| {
            if !install {
                return;
            }
            if let Some(ui) = torrentio_ui.upgrade() {
                tracing::info!("Installing Torrentio from onboarding");
                ui.invoke_install_addon(TORRENTIO_MANIFEST.into());
            }
        }
    });

    // Bind onboarding completed callback
    let ui_handle = ui.as_weak();
    ui.on_onboarding_completed({
        move || {
            let mut cfg = crate::config::load_config();
            cfg.onboarding_completed = true;
            crate::config::save_config(&cfg);
            // A fresh install always lands on the Board, whatever tab was
            // restored from an older configuration.
            if let Some(ui) = ui_handle.upgrade() {
                ui.set_active_tab(0);
            }
            tracing::info!("Onboarding completed and saved to configuration.");
        }
    });
}
