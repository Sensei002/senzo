//! Add-ons page: installed add-ons with details/uninstall, install-by-URL, and
//! the remote add-on catalog backed by the real `RemoteAddons` model.

use gpui::{Context, Div, FontWeight, KeyDownEvent, ObjectFit, div, img, prelude::*, px, rgb};

use crate::{
    app::{AddonTab, Modal, SenzoApp},
    backend::ServiceCommand,
    components::{
        badge, chip, danger_button, ghost_button, panel, primary_button, secondary_button,
        skeleton_row, state_panel, text_input_shell,
    },
    services::snapshot::{AddonDetailsView, AddonView},
    theme,
};

impl SenzoApp {
    pub(super) fn render_addons(&mut self, cx: &mut Context<Self>) -> Div {
        let addons = self.snapshot.addons.clone();
        let mut content = div().w_full().flex().flex_col().gap(px(16.0));

        // Sub-tab row + add-by-URL toggle.
        let mut tabs = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .flex_wrap();
        let mut tab_chips = div().flex().items_center().gap(px(8.0));
        for tab in AddonTab::ALL {
            tab_chips = tab_chips.child(
                chip(
                    format!("addons-tab-{}", tab.label()),
                    tab.label(),
                    self.addon_tab == tab,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.addon_tab = tab;
                    if tab == AddonTab::Browse && this.snapshot.addons.remote.is_empty() {
                        this.send(ServiceCommand::LoadRemoteAddons);
                    }
                    if tab == AddonTab::Directory && !this.addon_directory_loaded {
                        this.addon_directory_loaded = true;
                        this.addon_directory_page = 1;
                        this.send(ServiceCommand::LoadCommunityDirectory {
                            sort: this.addon_directory_sort,
                            category: crate::community_addons::category_slug(
                                &this.addon_directory_category,
                            )
                            .map(str::to_owned)
                            .or_else(|| {
                                crate::community_addons::type_category_slug(
                                    &this.addon_directory_type,
                                )
                                .map(str::to_owned)
                            }),
                            query: {
                                let q = this.addon_search.trim();
                                if q.is_empty() {
                                    None
                                } else {
                                    Some(q.to_owned())
                                }
                            },
                            page: 1,
                            append: false,
                        });
                    }
                    cx.notify();
                })),
            );
        }
        tabs = tabs.child(tab_chips);
        tabs = tabs.child(
            div().flex().items_center().gap(px(8.0)).child(
                primary_button(
                    "addons-toggle-url",
                    if self.addon_show_url_form {
                        "Close URL form"
                    } else {
                        "+ Add add-on"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.addon_show_url_form = !this.addon_show_url_form;
                    this.addon_url_focused = this.addon_show_url_form;
                    cx.notify();
                })),
            ),
        );
        content = content.child(tabs);

        if self.addon_show_url_form {
            content = content.child(self.render_addon_url_form(cx));
        }

        // Shared search box for installed/remote filtering.
        let search = text_input_shell(
            "addon-search",
            &self.addon_search,
            "Search add-ons by name, type, or descriptionâ€¦",
            self.addon_search_focused,
            &self.addon_search_focus,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.addon_search_focused = true;
            window.focus(&this.addon_search_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            let key = event.keystroke.key.as_str();
            match key {
                "backspace" => {
                    cx.stop_propagation();
                    this.addon_search.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.addon_search.clear();
                    this.addon_search_focused = false;
                    cx.notify();
                }
                _ => {
                    if let Some(ch) = event.keystroke.key_char.as_deref()
                        && !ch.is_empty()
                        && !event.keystroke.modifiers.control
                        && !event.keystroke.modifiers.platform
                        && !event.keystroke.modifiers.alt
                    {
                        cx.stop_propagation();
                        this.addon_search.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));
        content = content.child(search);

        let query = self.addon_search.trim().to_lowercase();
        match self.addon_tab {
            AddonTab::Installed => {
                let filtered: Vec<&AddonView> = addons
                    .installed
                    .iter()
                    .filter(|addon| addon_matches(addon, &query))
                    .collect();
                content = content.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(theme::text_muted()))
                        .child(format!(
                            "{} installed add-on(s) Â· {} total",
                            filtered.len(),
                            addons.installed.len()
                        )),
                );
                if addons.installed.is_empty() {
                    content = content.child(state_panel(
                        "No add-ons installed",
                        "Install an add-on from the catalog or paste a manifest URL above.",
                        theme::text_muted(),
                    ));
                } else if filtered.is_empty() {
                    content = content.child(state_panel(
                        "No installed add-ons match",
                        "Clear the search filter to see every installed add-on.",
                        theme::text_muted(),
                    ));
                } else {
                    let mut list = div().w_full().flex().flex_col().gap(px(10.0));
                    for (index, addon) in filtered.into_iter().enumerate() {
                        list = list.child(self.render_installed_addon(index, addon, cx));
                    }
                    content = content.child(list);
                }
            }
            AddonTab::Browse => {
                if addons.remote_loading && addons.remote.is_empty() {
                    content = content.child(skeleton_row(
                        "addons-loading",
                        4,
                        theme::POSTER_WIDTH,
                        theme::POSTER_HEIGHT,
                    ));
                } else if let Some(error) = &addons.remote_error
                    && addons.remote.is_empty()
                {
                    content = content
                        .child(state_panel(
                            "Add-on catalog unavailable",
                            error,
                            theme::danger(),
                        ))
                        .child(
                            secondary_button("addons-remote-retry", "Retry catalog").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.send(ServiceCommand::LoadRemoteAddons);
                                    cx.notify();
                                }),
                            ),
                        );
                } else if addons.remote.is_empty() {
                    content = content
                        .child(state_panel(
                            "Add-on catalog is empty",
                            "No community catalog add-on is providing a remote add-on list yet. Install Cinemeta or another catalog add-on, then refresh.",
                            theme::text_muted(),
                        ))
                        .child(
                            secondary_button("addons-remote-refresh", "Refresh catalog").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.send(ServiceCommand::LoadRemoteAddons);
                                    cx.notify();
                                }),
                            ),
                        );
                } else {
                    let filtered: Vec<&AddonView> = addons
                        .remote
                        .iter()
                        .filter(|addon| addon_matches(addon, &query))
                        .collect();
                    content = content.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(format!(
                                "{} add-on(s) in the community catalog",
                                addons.remote.len()
                            )),
                    );
                    let mut list = div().w_full().flex().flex_col().gap(px(10.0));
                    for (index, addon) in filtered.into_iter().enumerate() {
                        list = list.child(self.render_remote_addon(index, addon, cx));
                    }
                    content = content.child(list);
                    if addons.remote_has_next {
                        content = content.child(
                            secondary_button("addons-remote-more", "Load more add-ons").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.send(ServiceCommand::RemoteAddonsNextPage);
                                    cx.notify();
                                }),
                            ),
                        );
                    }
                }
            }
            AddonTab::Directory => {
                content = content.child(self.render_addon_directory(&addons, cx));
            }
        }
        content
    }

    fn render_addon_url_form(&self, cx: &mut Context<Self>) -> Div {
        let input = text_input_shell(
            "addon-url-input",
            &self.addon_url_input,
            "https://example.com/manifest.json or stremio://addon.example/manifest.json",
            self.addon_url_focused,
            &self.addon_url_focus,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.addon_url_focused = true;
            window.focus(&this.addon_url_focus, cx);
            cx.notify();
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            let key = event.keystroke.key.as_str();
            match key {
                "enter" => {
                    cx.stop_propagation();
                    let url = this.addon_url_input.trim().to_owned();
                    if !url.is_empty() {
                        this.send(ServiceCommand::InstallAddonFromUrl(url));
                        this.addon_url_input.clear();
                    }
                    window.focus(&this.root_focus, cx);
                    cx.notify();
                }
                "backspace" => {
                    cx.stop_propagation();
                    this.addon_url_input.pop();
                    cx.notify();
                }
                "escape" => {
                    cx.stop_propagation();
                    this.addon_url_focused = false;
                    window.focus(&this.root_focus, cx);
                    cx.notify();
                }
                _ => {
                    if let Some(ch) = event.keystroke.key_char.as_deref()
                        && !ch.is_empty()
                        && !event.keystroke.modifiers.control
                        && !event.keystroke.modifiers.platform
                        && !event.keystroke.modifiers.alt
                    {
                        cx.stop_propagation();
                        this.addon_url_input.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }));

        panel()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(theme::text_primary()))
                    .child("Install add-on from manifest URL"),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_muted()))
                    .child("The manifest is fetched through the shared SENZO core and added to your active profile. If an add-on requires configuration, use Configure to open its setup page, then paste the configured manifest URL here."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w(px(0.0)).child(input))
                    .child(
                        primary_button("addon-url-install", "Install").on_click(cx.listener(
                            |this, _, _, cx| {
                                let url = this.addon_url_input.trim().to_owned();
                                if !url.is_empty() {
                                    this.send(ServiceCommand::InstallAddonFromUrl(url));
                                    this.addon_url_input.clear();
                                }
                                cx.notify();
                            },
                        )),
                    ),
            )
    }

    fn addon_logo(addon: &AddonView) -> Div {
        if let Some(logo) = &addon.logo {
            div()
                .w(px(48.0))
                .h(px(48.0))
                .flex_none()
                .rounded(px(theme::RADIUS_CONTROL))
                .overflow_hidden()
                .bg(rgb(theme::surface_raised()))
                .child(img(logo.clone()).size_full().object_fit(ObjectFit::Contain))
        } else {
            div()
                .w(px(48.0))
                .h(px(48.0))
                .flex_none()
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(rgb(theme::surface_raised()))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::accent()))
                .child(
                    addon
                        .name
                        .chars()
                        .next()
                        .map(|ch| ch.to_uppercase().collect::<String>())
                        .unwrap_or_else(|| "?".to_owned()),
                )
        }
    }

    fn render_installed_addon(
        &self,
        index: usize,
        addon: &AddonView,
        cx: &mut Context<Self>,
    ) -> Div {
        let transport_url = addon.transport_url.clone();
        let uninstall_url = addon.transport_url.clone();
        let move_up_url = addon.transport_url.clone();
        let move_down_url = addon.transport_url.clone();
        let protected = addon.protected;
        let mut actions = div().flex().flex_col().gap(px(6.0)).flex_none();
        actions = actions.child(
            ghost_button(format!("addon-details-{index}"), "Details").on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(ServiceCommand::OpenAddonDetails {
                        transport_url: transport_url.clone(),
                    });
                    this.open_modal(Modal::AddonDetails, cx);
                },
            )),
        );
        actions = actions.child(
            div()
                .flex()
                .gap(px(5.0))
                .child(
                    ghost_button(format!("addon-move-up-{index}"), "Move up").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::MoveAddon {
                                transport_url: move_up_url.clone(),
                                delta: -1,
                            });
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    ghost_button(format!("addon-move-down-{index}"), "Move down").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::MoveAddon {
                                transport_url: move_down_url.clone(),
                                delta: 1,
                            });
                            cx.notify();
                        }),
                    ),
                ),
        );
        if protected {
            actions = actions.child(badge("PROTECTED", theme::text_muted()));
        } else {
            actions = actions.child(
                danger_button(format!("addon-uninstall-{index}"), "Uninstall").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::UninstallAddon {
                            transport_url: uninstall_url.clone(),
                        });
                        cx.notify();
                    }),
                ),
            );
        }

        panel()
            .p(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(Self::addon_logo(addon))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text_primary()))
                                    .child(addon.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!("v{}", addon.version)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::accent()))
                            .child(addon_summary(addon)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .line_clamp(2)
                            .child(if addon.description.is_empty() {
                                "No description provided by the manifest.".to_owned()
                            } else {
                                addon.description.clone()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .truncate()
                            .child(addon.transport_url.clone()),
                    ),
            )
            .child(actions)
    }

    fn render_addon_directory(
        &self,
        addons: &crate::services::snapshot::AddonsSnapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut section = div().w_full().flex().flex_col().gap(px(12.0));

        // Filters
        let mut filters = div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .items_center();
        let type_options = ["All", "Movie", "Series", "Anime", "TV Channel"];
        for opt in type_options {
            let selected = self.addon_directory_type == opt;
            let value = opt.to_owned();
            filters = filters.child(
                chip(format!("addon-dir-type-{opt}"), opt, selected).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.addon_directory_type = value.clone();
                        this.addon_directory_page = 1;
                        this.addon_directory_loaded = true;
                        this.send(ServiceCommand::LoadCommunityDirectory {
                            sort: this.addon_directory_sort,
                            category: crate::community_addons::category_slug(
                                &this.addon_directory_category,
                            )
                            .map(str::to_owned)
                            .or_else(|| {
                                crate::community_addons::type_category_slug(
                                    &this.addon_directory_type,
                                )
                                .map(str::to_owned)
                            }),
                            query: {
                                let q = this.addon_search.trim();
                                if q.is_empty() {
                                    None
                                } else {
                                    Some(q.to_owned())
                                }
                            },
                            page: 1,
                            append: false,
                        });
                        cx.notify();
                    },
                )),
            );
        }

        let sort_options = [
            crate::community_addons::AddonSort::Rising,
            crate::community_addons::AddonSort::Stars,
            crate::community_addons::AddonSort::Newest,
        ];
        for opt in sort_options {
            let selected = self.addon_directory_sort == opt;
            filters = filters.child(
                chip(
                    format!("addon-dir-sort-{}", opt.label()),
                    opt.label(),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.addon_directory_sort = opt;
                    this.addon_directory_page = 1;
                    this.addon_directory_loaded = true;
                    this.send(ServiceCommand::LoadCommunityDirectory {
                        sort: this.addon_directory_sort,
                        category: crate::community_addons::category_slug(
                            &this.addon_directory_category,
                        )
                        .map(str::to_owned)
                        .or_else(|| {
                            crate::community_addons::type_category_slug(&this.addon_directory_type)
                                .map(str::to_owned)
                        }),
                        query: {
                            let q = this.addon_search.trim();
                            if q.is_empty() {
                                None
                            } else {
                                Some(q.to_owned())
                            }
                        },
                        page: 1,
                        append: false,
                    });
                    cx.notify();
                })),
            );
        }

        let category_options = [
            "All categories",
            "Movies",
            "TV shows",
            "Anime",
            "Live TV",
            "Debrid support",
            "HTTP streams",
            "Metadata",
            "Subtitles",
            "Torrents",
            "Usenet",
            "NSFW",
        ];
        for opt in category_options {
            let selected = self.addon_directory_category == opt;
            let value = opt.to_owned();
            filters = filters.child(
                chip(
                    format!("addon-dir-cat-{}", opt.replace(' ', "-").to_lowercase()),
                    opt,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.addon_directory_category = value.clone();
                    this.addon_directory_page = 1;
                    this.addon_directory_loaded = true;
                    this.send(ServiceCommand::LoadCommunityDirectory {
                        sort: this.addon_directory_sort,
                        category: crate::community_addons::category_slug(
                            &this.addon_directory_category,
                        )
                        .map(str::to_owned)
                        .or_else(|| {
                            crate::community_addons::type_category_slug(&this.addon_directory_type)
                                .map(str::to_owned)
                        }),
                        query: {
                            let q = this.addon_search.trim();
                            if q.is_empty() {
                                None
                            } else {
                                Some(q.to_owned())
                            }
                        },
                        page: 1,
                        append: false,
                    });
                    cx.notify();
                })),
            );
        }

        let adult_unlocked = addons.directory_adult_unlocked;
        let mut actions = div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(
                secondary_button("addon-dir-search", "Search directory").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.addon_directory_page = 1;
                        this.addon_directory_loaded = true;
                        this.send(ServiceCommand::LoadCommunityDirectory {
                            sort: this.addon_directory_sort,
                            category: crate::community_addons::category_slug(
                                &this.addon_directory_category,
                            )
                            .map(str::to_owned)
                            .or_else(|| {
                                crate::community_addons::type_category_slug(
                                    &this.addon_directory_type,
                                )
                                .map(str::to_owned)
                            }),
                            query: {
                                let q = this.addon_search.trim();
                                if q.is_empty() {
                                    None
                                } else {
                                    Some(q.to_owned())
                                }
                            },
                            page: 1,
                            append: false,
                        });
                        cx.notify();
                    },
                )),
            )
            .child(
                ghost_button("addon-dir-open-web", "Open directory site").on_click(cx.listener(
                    |_, _, _, _| {
                        let _ = open::that("https://stremio-addons.net");
                    },
                )),
            );
        if adult_unlocked {
            actions = actions.child(
                div()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(rgb(theme::surface_raised()))
                    .text_size(px(11.0))
                    .text_color(rgb(theme::success()))
                    .child("Adult add-ons unlocked"),
            );
        } else {
            actions = actions.child(
                secondary_button("addon-dir-unlock-adult", "Unlock adult add-ons").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.begin_profile_pin_prompt(
                            this.snapshot.settings.active_profile_id.clone(),
                            crate::app::ProfilePinAction::UnlockAdultDirectory,
                        );
                        cx.notify();
                    }),
                ),
            );
        }

        section = section.child(
            panel()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(theme::text_primary())).child("Add-on Directory"))
                .child(div().text_size(px(11.0)).text_color(rgb(theme::text_muted())).child("Real community directory from stremio-addons.net. Search, filter, configure, and install without leaving SENZO."))
                .child(filters)
                .child(actions),
        );

        if addons.directory_loading && addons.directory.is_empty() {
            section = section.child(skeleton_row(
                "addons-directory-loading",
                4,
                theme::POSTER_WIDTH,
                theme::POSTER_HEIGHT,
            ));
        } else if let Some(error) = &addons.directory_error {
            if addons.directory.is_empty() {
                section = section.child(state_panel(
                    "Add-on directory unavailable",
                    error,
                    theme::danger(),
                ));
            } else {
                section = section.child(state_panel(
                    "Directory refresh issue",
                    error,
                    theme::danger(),
                ));
            }
            section = section.child(
                secondary_button("addons-directory-retry", "Retry").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.addon_directory_loaded = true;
                        this.send(ServiceCommand::LoadCommunityDirectory {
                            sort: this.addon_directory_sort,
                            category: crate::community_addons::category_slug(
                                &this.addon_directory_category,
                            )
                            .map(str::to_owned)
                            .or_else(|| {
                                crate::community_addons::type_category_slug(
                                    &this.addon_directory_type,
                                )
                                .map(str::to_owned)
                            }),
                            query: {
                                let q = this.addon_search.trim();
                                if q.is_empty() {
                                    None
                                } else {
                                    Some(q.to_owned())
                                }
                            },
                            page: this.addon_directory_page.max(1),
                            append: false,
                        });
                        cx.notify();
                    },
                )),
            );
        }

        if !addons.directory.is_empty() {
            section = section.child(
                div()
                    .text_size(px(11.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(format!(
                        "{} add-on(s) from the directory",
                        addons.directory.len()
                    )),
            );
            let mut list = div().w_full().flex().flex_col().gap(px(10.0));
            for (index, addon) in addons.directory.iter().enumerate() {
                list = list.child(self.render_directory_addon(index, addon, cx));
            }
            section = section.child(list);
        } else if !addons.directory_loading && addons.directory_error.is_none() {
            section = section.child(state_panel(
                "No directory add-ons found",
                "Try a different search, category, or sort. Torrentio and other community add-ons appear here when the directory returns them.",
                theme::text_muted(),
            ));
        }

        if addons.directory_has_next {
            section = section.child(
                secondary_button(
                    "addons-directory-more",
                    if addons.directory_loading {
                        "Loading..."
                    } else {
                        "Load more"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.snapshot.addons.directory_loading {
                        return;
                    }
                    let next_page = this.addon_directory_page.max(1) + 1;
                    this.addon_directory_page = next_page;
                    this.send(ServiceCommand::LoadCommunityDirectory {
                        sort: this.addon_directory_sort,
                        category: crate::community_addons::category_slug(
                            &this.addon_directory_category,
                        )
                        .map(str::to_owned)
                        .or_else(|| {
                            crate::community_addons::type_category_slug(&this.addon_directory_type)
                                .map(str::to_owned)
                        }),
                        query: {
                            let q = this.addon_search.trim();
                            if q.is_empty() {
                                None
                            } else {
                                Some(q.to_owned())
                            }
                        },
                        page: next_page,
                        append: true,
                    });
                    cx.notify();
                })),
            );
        }

        section
    }

    fn render_directory_addon(
        &self,
        index: usize,
        addon: &crate::services::snapshot::CommunityAddonView,
        cx: &mut Context<Self>,
    ) -> Div {
        let manifest_url = addon.manifest_url.clone();
        let install_url = addon.manifest_url.clone();
        let configure_manifest = addon.manifest_url.clone();
        let configure_url = addon.configuration_url.clone();
        let details_url = addon.manifest_url.clone();
        let mut actions = div().flex().flex_col().gap(px(6.0)).flex_none();
        if addon.installed {
            actions = actions.child(badge("INSTALLED", theme::success()));
        } else if addon.configuration_required || addon.configurable {
            actions = actions.child(
                secondary_button(format!("dir-configure-{index}"), "Configure").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::OpenAddonConfiguration {
                            manifest_url: configure_manifest.clone(),
                            configuration_url: configure_url.clone(),
                        });
                        this.addon_show_url_form = true;
                        this.addon_url_focused = true;
                        cx.notify();
                    }),
                ),
            );
            actions = actions.child(
                primary_button(format!("dir-install-{index}"), "Install manifest").on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(ServiceCommand::InstallDirectoryAddon {
                            manifest_url: install_url.clone(),
                        });
                        cx.notify();
                    }),
                ),
            );
        } else {
            actions = actions.child(
                primary_button(format!("dir-install-{index}"), "Install").on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.send(ServiceCommand::InstallDirectoryAddon {
                            manifest_url: install_url.clone(),
                        });
                        cx.notify();
                    },
                )),
            );
        }
        actions = actions.child(
            ghost_button(format!("dir-details-{index}"), "Details").on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(ServiceCommand::OpenAddonDetails {
                        transport_url: details_url.clone(),
                    });
                    this.open_modal(Modal::AddonDetails, cx);
                },
            )),
        );

        let logo = if let Some(logo) = &addon.logo {
            div()
                .w(px(48.0))
                .h(px(48.0))
                .flex_none()
                .rounded(px(theme::RADIUS_CONTROL))
                .overflow_hidden()
                .bg(rgb(theme::surface_raised()))
                .child(img(logo.clone()).size_full().object_fit(ObjectFit::Contain))
        } else {
            div()
                .w(px(48.0))
                .h(px(48.0))
                .flex_none()
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(rgb(theme::surface_raised()))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::accent()))
                .child(
                    addon
                        .name
                        .chars()
                        .next()
                        .map(|ch| ch.to_uppercase().collect::<String>())
                        .unwrap_or_else(|| "?".to_owned()),
                )
        };

        let meta = {
            let mut parts = Vec::new();
            if !addon.resource_types.is_empty() {
                parts.push(addon.resource_types.join(", "));
            }
            if !addon.categories.is_empty() {
                parts.push(addon.categories.join(", "));
            }
            if addon.stars > 0 {
                parts.push(format!("{}★", addon.stars));
            }
            if addon.adult {
                parts.push("NSFW".to_owned());
            }
            parts.join(" · ")
        };

        panel()
            .p(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(logo)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text_primary()))
                                    .child(addon.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(if addon.version.is_empty() {
                                        "community".to_owned()
                                    } else {
                                        format!("v{}", addon.version)
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::accent()))
                            .child(meta),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::text_secondary()))
                            .child(addon.description.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(theme::text_muted()))
                            .child(manifest_url),
                    ),
            )
            .child(actions)
    }

    fn render_remote_addon(&self, index: usize, addon: &AddonView, cx: &mut Context<Self>) -> Div {
        let transport_url = addon.transport_url.clone();
        let details_url = addon.transport_url.clone();
        let action = if addon.installed {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_none()
                .child(badge("INSTALLED", theme::success()))
                .child(
                    ghost_button(format!("remote-details-{index}"), "Details").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::OpenAddonDetails {
                                transport_url: details_url.clone(),
                            });
                            this.open_modal(Modal::AddonDetails, cx);
                        }),
                    ),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_none()
                .child(
                    primary_button(format!("remote-install-{index}"), "Install").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::InstallRemoteAddon {
                                transport_url: transport_url.clone(),
                            });
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    ghost_button(format!("remote-details-{index}"), "Details").on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::OpenAddonDetails {
                                transport_url: details_url.clone(),
                            });
                            this.open_modal(Modal::AddonDetails, cx);
                        }),
                    ),
                )
        };

        panel()
            .p(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(Self::addon_logo(addon))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::text_primary()))
                                    .child(addon.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(theme::text_muted()))
                                    .child(format!("v{}", addon.version)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(theme::accent()))
                            .child(addon_summary(addon)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(theme::text_secondary()))
                            .line_clamp(2)
                            .child(addon.description.clone()),
                    ),
            )
            .child(action)
    }

    pub(crate) fn render_addon_details_modal(&self, cx: &mut Context<Self>) -> Div {
        let Some(details) = self.snapshot.addons.details.clone() else {
            return div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .child("Add-on details"),
                )
                .child("Loading add-on manifestâ€¦");
        };
        self.render_addon_details_body(&details, cx)
    }

    fn render_addon_details_body(&self, details: &AddonDetailsView, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(12.0));
        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme::text_primary()))
                        .child(if details.name.is_empty() {
                            details.transport_url.clone()
                        } else {
                            details.name.clone()
                        }),
                )
                .child(
                    ghost_button("addon-modal-close", "Close")
                        .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
                ),
        );
        if !details.name.is_empty() {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::text_muted()))
                    .child(if details.update_available {
                        format!(
                            "v{} â†’ v{} Â· {}",
                            details.version,
                            details.latest_version.as_deref().unwrap_or("new"),
                            details.transport_url
                        )
                    } else {
                        format!("v{} Â· {}", details.version, details.transport_url)
                    }),
            );
        }
        if details.loading {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::accent()))
                    .child("Fetching manifestâ€¦"),
            );
        }
        if let Some(error) = &details.error {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::danger()))
                    .child(format!("Manifest error: {error}")),
            );
        }
        if !details.description.is_empty() {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(theme::text_secondary()))
                    .child(details.description.clone()),
            );
        }
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(detail_line("Types", details.types.join(", ")))
                .child(detail_line("Resources", details.resources.join(", ")))
                .child(detail_line(
                    "Catalogs",
                    if details.catalogs.is_empty() {
                        "None".to_owned()
                    } else {
                        details.catalogs.join(" Â· ")
                    },
                ))
                .child(detail_line(
                    "Status",
                    if details.installed {
                        "Installed in the active profile".to_owned()
                    } else {
                        "Not installed".to_owned()
                    },
                )),
        );
        if details.configuration_required || details.configurable {
            let note = if details.configuration_required {
                "This add-on requires configuration. Open Configure, complete setup on the provider page, then paste the configured manifest URL into Add add-on."
            } else {
                "This add-on supports configuration. Open Configure to customize it, then install the configured manifest URL if the provider generates one."
            };
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(theme::warning()))
                    .child(note),
            );
        }
        let mut actions = div().flex().items_center().gap(px(8.0)).flex_wrap();
        if details.configurable
            || details.configuration_required
            || details.configuration_url.is_some()
        {
            let manifest_url = details.transport_url.clone();
            let configuration_url = details.configuration_url.clone();
            actions = actions.child(
                secondary_button("addon-modal-configure", "Configure").on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.send(ServiceCommand::OpenAddonConfiguration {
                            manifest_url: manifest_url.clone(),
                            configuration_url: configuration_url.clone(),
                        });
                        this.addon_show_url_form = true;
                        this.addon_url_focused = true;
                        cx.notify();
                    },
                )),
            );
        }
        if details.installed {
            if details.update_available {
                let url = details.transport_url.clone();
                let version = details.latest_version.clone().unwrap_or_default();
                actions = actions.child(
                    primary_button("addon-modal-update", format!("Update to v{version}")).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(ServiceCommand::UpgradeInstalledAddon {
                                transport_url: url.clone(),
                            });
                            cx.notify();
                        }),
                    ),
                );
            }
            if details.local && !details.configuration_required {
                let url = details.transport_url.clone();
                actions = actions.child(
                    danger_button("addon-modal-uninstall", "Uninstall").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.send(ServiceCommand::UninstallAddon {
                                transport_url: url.clone(),
                            });
                            this.close_modal(cx);
                        },
                    )),
                );
            }
        } else if !details.transport_url.is_empty() {
            let url = details.transport_url.clone();
            actions = actions.child(primary_button("addon-modal-install", "Install").on_click(
                cx.listener(move |this, _, _, cx| {
                    this.send(ServiceCommand::InstallRemoteAddon {
                        transport_url: url.clone(),
                    });
                    cx.notify();
                }),
            ));
        }
        body.child(actions)
    }
}

fn addon_matches(addon: &AddonView, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    addon.name.to_lowercase().contains(query)
        || addon.description.to_lowercase().contains(query)
        || addon
            .types
            .iter()
            .any(|kind| kind.to_lowercase().contains(query))
}

fn addon_summary(addon: &AddonView) -> String {
    let mut parts = Vec::new();
    if !addon.types.is_empty() {
        parts.push(addon.types.join(" & "));
    }
    if addon.catalog_count > 0 {
        parts.push(format!("{} catalog(s)", addon.catalog_count));
    }
    if addon.official {
        parts.push("Official".to_owned());
    }
    if parts.is_empty() {
        "Add-on".to_owned()
    } else {
        parts.join(" Â· ")
    }
}

fn detail_line(label: &str, value: String) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .child(
            div()
                .w(px(84.0))
                .flex_none()
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(theme::text_muted()))
                .child(label.to_uppercase()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(12.0))
                .text_color(rgb(theme::text_secondary()))
                .child(value),
        )
}
