use std::collections::HashMap;

use stremio_core::{
    models::common::{Loadable, ResourceError},
    types::{addon::Descriptor, resource::MetaItemPreview},
};

use crate::services::model::AppModel;

/// Maximum number of cards projected for one shelf in the first Home slice.
/// The core still keeps its full catalog preview; rendering bounds are a UI
/// concern and will move to a virtualized shelf in the performance milestone.
const SHELF_PROJECTION_LIMIT: usize = 24;

#[derive(Clone, Debug, Default)]
pub struct AppSnapshot {
    pub profile_name: String,
    pub profile_count: usize,
    pub addon_count: usize,
    pub library_count: usize,
    pub catalogs: Vec<CatalogSnapshot>,
    pub continue_watching: Vec<MediaCard>,
    pub board_loading: bool,
    pub board_error_count: usize,
}

impl AppSnapshot {
    pub fn hero(&self) -> Option<&MediaCard> {
        let mut first_ready: Option<&MediaCard> = None;
        for catalog in &self.catalogs {
            let CatalogState::Ready(items) = &catalog.state else {
                continue;
            };
            if let Some(with_art) = items.iter().find(|item| item.background.is_some()) {
                return Some(with_art);
            }
            if first_ready.is_none() {
                first_ready = items.first();
            }
        }
        first_ready
    }
}

#[derive(Clone, Debug)]
pub struct CatalogSnapshot {
    pub id: String,
    pub title: String,
    pub state: CatalogState,
}

#[derive(Clone, Debug)]
pub enum CatalogState {
    Loading,
    Ready(Vec<MediaCard>),
    Empty,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct MediaCard {
    pub id: String,
    pub media_type: String,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub imdb_rating: Option<String>,
    /// Watch progress as a 0.0..=1.0 fraction for Continue Watching cards.
    pub progress: Option<f32>,
}

impl MediaCard {
    fn from_preview(item: &MetaItemPreview) -> Self {
        Self {
            id: item.id.clone(),
            media_type: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.as_ref().map(ToString::to_string),
            background: item.background.as_ref().map(ToString::to_string),
            description: item.description.clone(),
            release_info: item.release_info.clone(),
            imdb_rating: item
                .links
                .iter()
                .find(|link| link.category == "imdb")
                .map(|link| link.name.clone()),
            progress: None,
        }
    }
}

/// Projects an immutable view snapshot from the live core model. The caller
/// must drop the model read guard before handing the snapshot to the UI.
pub fn build_snapshot(model: &AppModel, profile_name: &str, profile_count: usize) -> AppSnapshot {
    let catalog_names = catalog_name_index(&model.ctx.profile.addons);
    let mut catalogs = Vec::with_capacity(model.board.catalogs.len());
    let mut board_loading = false;
    let mut board_error_count = 0;

    for catalog in &model.board.catalogs {
        let Some(page) = catalog.first() else {
            continue;
        };
        let title = catalog_names
            .get(&(
                page.request.base.as_str(),
                page.request.path.id.as_str(),
                page.request.path.r#type.as_str(),
            ))
            .map(|name| (*name).to_owned())
            .unwrap_or_else(|| page.request.path.id.clone());
        let state = match &page.content {
            None | Some(Loadable::Loading) => {
                board_loading = true;
                CatalogState::Loading
            }
            // Add-ons without a usable catalog response are omitted, matching
            // the Slint board projection instead of showing an error shelf.
            Some(Loadable::Err(ResourceError::EmptyContent)) => continue,
            Some(Loadable::Err(error)) => {
                board_error_count += 1;
                CatalogState::Failed(error.to_string())
            }
            Some(Loadable::Ready(items)) => {
                if items.is_empty() {
                    CatalogState::Empty
                } else {
                    CatalogState::Ready(
                        items
                            .iter()
                            .take(SHELF_PROJECTION_LIMIT)
                            .map(MediaCard::from_preview)
                            .collect(),
                    )
                }
            }
        };
        let mut media_type = page.request.path.r#type.clone();
        if let Some(first) = media_type.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        catalogs.push(CatalogSnapshot {
            id: page.request.path.id.clone(),
            title: format!("{title} – {media_type}"),
            state,
        });
    }

    let continue_watching = model
        .continue_watching_preview
        .items
        .iter()
        .map(|item| {
            let library_item = &item.library_item;
            MediaCard {
                id: library_item.id.clone(),
                media_type: library_item.r#type.clone(),
                name: library_item.name.clone(),
                poster: library_item.poster.as_ref().map(ToString::to_string),
                background: None,
                description: None,
                release_info: None,
                imdb_rating: None,
                progress: Some((library_item.progress() / 100.0).clamp(0.0, 1.0) as f32),
            }
        })
        .collect();

    AppSnapshot {
        profile_name: profile_name.to_owned(),
        profile_count,
        addon_count: model.ctx.profile.addons.len(),
        library_count: model.ctx.library.items.len(),
        catalogs,
        continue_watching,
        board_loading,
        board_error_count,
    }
}

fn catalog_name_index(addons: &[Descriptor]) -> HashMap<(&str, &str, &str), &str> {
    let entry_count = addons
        .iter()
        .map(|addon| addon.manifest.catalogs.len())
        .sum();
    let mut names = HashMap::with_capacity(entry_count);
    for addon in addons {
        for catalog in &addon.manifest.catalogs {
            names.insert(
                (
                    addon.transport_url.as_str(),
                    catalog.id.as_str(),
                    catalog.r#type.as_str(),
                ),
                catalog.name.as_deref().unwrap_or(catalog.id.as_str()),
            );
        }
    }
    names
}
