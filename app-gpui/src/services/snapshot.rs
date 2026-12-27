use std::collections::HashMap;

use stremio_core::{
    models::{
        calendar::Calendar,
        catalogs_with_extra::CatalogsWithExtra,
        common::{Loadable, ResourceError},
        library_with_filters::{LibraryFilter, LibraryWithFilters},
        local_search::Searchable,
    },
    types::{
        addon::Descriptor,
        library::LibraryItem,
        resource::{MetaItem, MetaItemPreview},
    },
};

use crate::services::model::AppModel;

/// Maximum number of cards projected for one shelf in the GPUI frontend.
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
    pub discover: DiscoverSnapshot,
    pub search: SearchSnapshot,
    pub library: LibrarySnapshot,
    pub calendar: CalendarSnapshot,
    pub details: Option<DetailsSnapshot>,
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

#[derive(Clone, Debug, Default)]
pub enum CatalogState {
    #[default]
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
    pub(crate) fn from_preview(item: &MetaItemPreview) -> Self {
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

    fn from_library_item(item: &LibraryItem) -> Self {
        Self {
            id: item.id.clone(),
            media_type: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.as_ref().map(ToString::to_string),
            background: None,
            description: None,
            release_info: None,
            imdb_rating: None,
            progress: Some((item.progress() / 100.0).clamp(0.0, 1.0) as f32),
        }
    }

    fn from_searchable(item: &Searchable) -> Self {
        Self {
            id: item.id.clone(),
            media_type: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.as_ref().map(ToString::to_string),
            background: None,
            description: None,
            release_info: item.release_info.clone(),
            imdb_rating: item
                .imdb_rating
                .map(|rating| format!("{:.1}", rating.to_f64())),
            progress: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SelectableOption {
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ExtraGroup {
    pub name: String,
    pub options: Vec<SelectableOption>,
}

#[derive(Clone, Debug, Default)]
pub struct DiscoverSnapshot {
    pub types: Vec<SelectableOption>,
    pub catalogs: Vec<SelectableOption>,
    pub extras: Vec<ExtraGroup>,
    pub state: CatalogState,
    pub loading: bool,
    pub has_next_page: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SearchSnapshot {
    pub query: String,
    pub suggestions: Vec<MediaCard>,
    pub catalogs: Vec<CatalogSnapshot>,
    pub loading: bool,
    pub has_results: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LibrarySnapshot {
    pub items: Vec<MediaCard>,
    pub types: Vec<SelectableOption>,
    pub sorts: Vec<SelectableOption>,
    pub loading: bool,
    pub has_next_page: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CalendarSnapshot {
    pub month_label: String,
    pub days: Vec<CalendarDay>,
    pub loading: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CalendarDay {
    pub day: u32,
    pub items: Vec<MediaCard>,
}

#[derive(Clone, Debug, Default)]
pub struct EpisodeView {
    pub id: String,
    pub season: u32,
    pub episode: u32,
    pub title: String,
    pub overview: Option<String>,
    pub thumbnail: Option<String>,
    pub released: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DetailsSnapshot {
    pub id: String,
    pub media_type: String,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub runtime: Option<String>,
    pub imdb_rating: Option<String>,
    pub genres: Vec<String>,
    pub is_in_library: bool,
    pub seasons: Vec<u32>,
    pub episodes: Vec<EpisodeView>,
    pub stream_count: usize,
    pub loading: bool,
    pub error: Option<String>,
}

/// Projects an immutable view snapshot from the live core model. The caller
/// must drop the model read guard before handing the snapshot to the UI.
pub fn build_snapshot(model: &AppModel, profile_name: &str, profile_count: usize) -> AppSnapshot {
    let catalog_names = catalog_name_index(&model.ctx.profile.addons);
    let (catalogs, board_loading, board_error_count) =
        project_catalogs(&model.board, &catalog_names);

    let continue_watching = model
        .continue_watching_preview
        .items
        .iter()
        .map(|item| {
            let mut card = MediaCard::from_library_item(&item.library_item);
            card.description =
                (item.notifications > 0).then(|| format!("{} new", item.notifications));
            card
        })
        .collect();

    let discover = project_discover(model);
    let search = project_search(model, &catalog_names);
    let library = project_library(&model.library);
    let calendar = project_calendar(&model.calendar);
    let details = project_details(model);

    AppSnapshot {
        profile_name: profile_name.to_owned(),
        profile_count,
        addon_count: model.ctx.profile.addons.len(),
        library_count: model.ctx.library.items.len(),
        catalogs,
        continue_watching,
        board_loading,
        board_error_count,
        discover,
        search,
        library,
        calendar,
        details,
    }
}

fn project_catalogs(
    board: &CatalogsWithExtra,
    catalog_names: &HashMap<(&str, &str, &str), &str>,
) -> (Vec<CatalogSnapshot>, bool, usize) {
    let mut catalogs = Vec::with_capacity(board.catalogs.len());
    let mut loading = false;
    let mut error_count = 0;

    for catalog in &board.catalogs {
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
                loading = true;
                CatalogState::Loading
            }
            // Add-ons without a usable catalog response are omitted, matching
            // the Slint board projection instead of showing an error shelf.
            Some(Loadable::Err(ResourceError::EmptyContent)) => continue,
            Some(Loadable::Err(error)) => {
                error_count += 1;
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
    (catalogs, loading, error_count)
}

fn project_discover(model: &AppModel) -> DiscoverSnapshot {
    let discover = &model.discover;
    let types = discover
        .selectable
        .types
        .iter()
        .map(|option| SelectableOption {
            label: option.r#type.clone(),
            selected: option.selected,
        })
        .collect();
    let catalogs = discover
        .selectable
        .catalogs
        .iter()
        .map(|option| SelectableOption {
            label: option.catalog.clone(),
            selected: option.selected,
        })
        .collect();
    let extras = discover
        .selectable
        .extra
        .iter()
        .map(|extra| ExtraGroup {
            name: extra.name.clone(),
            options: extra
                .options
                .iter()
                .map(|option| SelectableOption {
                    label: option.value.clone().unwrap_or_default(),
                    selected: option.selected,
                })
                .collect(),
        })
        .collect();

    let mut items = Vec::new();
    let mut loading = false;
    let mut error = None;
    for page in &discover.catalog {
        match &page.content {
            None | Some(Loadable::Loading) => loading = true,
            Some(Loadable::Err(ResourceError::EmptyContent)) => {}
            Some(Loadable::Err(err)) => {
                if error.is_none() {
                    error = Some(err.to_string());
                }
            }
            Some(Loadable::Ready(ready)) => items.extend(
                ready
                    .iter()
                    .take(SHELF_PROJECTION_LIMIT)
                    .map(MediaCard::from_preview),
            ),
        }
    }
    let state = if items.is_empty() {
        if loading {
            CatalogState::Loading
        } else if let Some(error) = error {
            CatalogState::Failed(error)
        } else {
            CatalogState::Empty
        }
    } else {
        CatalogState::Ready(items)
    };
    DiscoverSnapshot {
        types,
        catalogs,
        extras,
        state,
        loading,
        has_next_page: discover.selectable.next_page.is_some(),
    }
}

fn project_search(
    model: &AppModel,
    catalog_names: &HashMap<(&str, &str, &str), &str>,
) -> SearchSnapshot {
    let suggestions = model
        .local_search
        .search_results
        .iter()
        .take(5)
        .map(MediaCard::from_searchable)
        .collect();
    let (catalogs, loading, _) = project_catalogs(&model.search, catalog_names);
    let has_results = catalogs
        .iter()
        .any(|catalog| matches!(catalog.state, CatalogState::Ready(_)));
    SearchSnapshot {
        query: model
            .search
            .selected
            .as_ref()
            .and_then(|selected| {
                selected
                    .extra
                    .iter()
                    .find(|extra| extra.name == "search")
                    .map(|extra| extra.value.clone())
            })
            .unwrap_or_default(),
        suggestions,
        catalogs,
        loading,
        has_results,
    }
}

fn project_library<F: LibraryFilter>(library: &LibraryWithFilters<F>) -> LibrarySnapshot {
    let types = library
        .selectable
        .types
        .iter()
        .map(|option| SelectableOption {
            label: option.r#type.clone().unwrap_or_else(|| "All".to_owned()),
            selected: option.selected,
        })
        .collect();
    let sorts = library
        .selectable
        .sorts
        .iter()
        .map(|option| SelectableOption {
            label: format!("{:?}", option.sort),
            selected: option.selected,
        })
        .collect();
    let items = library
        .catalog
        .iter()
        .take(SHELF_PROJECTION_LIMIT * 3)
        .map(MediaCard::from_library_item)
        .collect();
    LibrarySnapshot {
        items,
        types,
        sorts,
        loading: false,
        has_next_page: library.selectable.next_page.is_some(),
    }
}

fn project_calendar(calendar: &Calendar) -> CalendarSnapshot {
    let month_label = match &calendar.selected {
        Some(selected) => format!("{:04}-{:02}", selected.year, selected.month),
        None => chrono::Utc::now().format("%Y-%m").to_string(),
    };
    let days = calendar
        .items
        .iter()
        .map(|item| CalendarDay {
            day: item.date.day,
            items: item
                .items
                .iter()
                .take(8)
                .map(|content| {
                    let mut card = MediaCard::from_preview(&content.meta_item.preview);
                    if !content.video.title.is_empty() {
                        card.name = format!("{} · {}", card.name, content.video.title);
                    }
                    card.description = content.video.overview.clone();
                    card.release_info = content
                        .video
                        .released
                        .map(|date| date.format("%Y-%m-%d").to_string());
                    card
                })
                .collect(),
        })
        .collect();
    CalendarSnapshot {
        month_label,
        days,
        loading: calendar
            .meta_items
            .iter()
            .any(|page| matches!(page.content, None | Some(Loadable::Loading))),
    }
}

fn project_details(model: &AppModel) -> Option<DetailsSnapshot> {
    let selected = model.meta_details.selected.as_ref()?;
    let meta: Option<&MetaItem> = model
        .meta_details
        .meta_items
        .iter()
        .find_map(|item| item.content.as_ref().and_then(Loadable::ready));
    let loading = model
        .meta_details
        .meta_items
        .iter()
        .any(|item| matches!(item.content, None | Some(Loadable::Loading)));
    let error = model
        .meta_details
        .meta_items
        .iter()
        .find_map(|item| match item.content.as_ref() {
            Some(Loadable::Err(error)) => Some(error.to_string()),
            _ => None,
        });

    let Some(meta) = meta else {
        return Some(DetailsSnapshot {
            id: selected.meta_path.id.clone(),
            media_type: selected.meta_path.r#type.clone(),
            name: selected.meta_path.id.clone(),
            loading,
            error,
            ..Default::default()
        });
    };

    let preview = &meta.preview;
    let mut card = MediaCard::from_preview(preview);
    let genres = preview
        .links
        .iter()
        .filter(|link| link.category == "genres")
        .map(|link| link.name.clone())
        .collect();

    let mut seasons: Vec<u32> = meta
        .videos
        .iter()
        .filter_map(|video| video.series_info.as_ref().map(|info| info.season))
        .collect();
    seasons.sort_unstable();
    seasons.dedup();

    let episodes = meta
        .videos
        .iter()
        .filter_map(|video| {
            let info = video.series_info.as_ref()?;
            Some(EpisodeView {
                id: video.id.clone(),
                season: info.season,
                episode: info.episode,
                title: video.title.clone(),
                overview: video.overview.clone(),
                thumbnail: video.thumbnail.clone(),
                released: video
                    .released
                    .map(|date| date.format("%Y-%m-%d").to_string()),
            })
        })
        .collect();

    let stream_count = model
        .meta_details
        .streams
        .iter()
        .filter_map(|item| item.content.as_ref().and_then(Loadable::ready))
        .map(Vec::len)
        .sum();

    let is_in_library = model
        .meta_details
        .library_item
        .as_ref()
        .is_some_and(|item| !item.removed)
        || model
            .ctx
            .library
            .items
            .get(&preview.id)
            .is_some_and(|item| !item.removed);

    card.description = preview.description.clone();
    card.release_info = preview.release_info.clone();
    card.imdb_rating = preview
        .links
        .iter()
        .find(|link| link.category == "imdb")
        .map(|link| link.name.clone());

    Some(DetailsSnapshot {
        id: card.id.clone(),
        media_type: card.media_type.clone(),
        name: card.name.clone(),
        poster: card.poster.clone(),
        background: card.background.clone(),
        logo: preview.logo.as_ref().map(ToString::to_string),
        description: preview.description.clone(),
        release_info: preview.release_info.clone(),
        runtime: preview.runtime.clone(),
        imdb_rating: card.imdb_rating.clone(),
        genres,
        is_in_library,
        seasons,
        episodes,
        stream_count,
        loading,
        error,
    })
}

pub(crate) fn catalog_name_index(addons: &[Descriptor]) -> HashMap<(&str, &str, &str), &str> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(json: serde_json::Value) -> MetaItemPreview {
        serde_json::from_value(json).expect("valid MetaItemPreview fixture")
    }

    #[test]
    fn media_card_from_preview_extracts_imdb_rating_and_artwork() {
        let item = preview(serde_json::json!({
            "id": "tt0133093",
            "type": "movie",
            "name": "The Matrix",
            "poster": "https://images.metahub.space/poster/small/tt0133093/img",
            "background": "https://images.metahub.space/background/medium/tt0133093/img",
            "description": "A hacker learns the truth.",
            "releaseInfo": "1999",
            "imdbRating": "8.7"
        }));
        let card = MediaCard::from_preview(&item);
        assert_eq!(card.id, "tt0133093");
        assert_eq!(card.name, "The Matrix");
        assert_eq!(card.imdb_rating.as_deref(), Some("8.7"));
        assert!(card.background.is_some());
        assert_eq!(card.progress, None);
    }

    #[test]
    fn hero_prefers_first_ready_item_with_background() {
        let no_art = preview(serde_json::json!({"id": "1", "type": "movie", "name": "No Art"}));
        let with_art = preview(serde_json::json!({
            "id": "2", "type": "movie", "name": "With Art",
            "background": "https://example.com/art.jpg"
        }));
        let snapshot = AppSnapshot {
            catalogs: vec![
                CatalogSnapshot {
                    id: "a".to_owned(),
                    title: "A".to_owned(),
                    state: CatalogState::Ready(vec![MediaCard::from_preview(&no_art)]),
                },
                CatalogSnapshot {
                    id: "b".to_owned(),
                    title: "B".to_owned(),
                    state: CatalogState::Ready(vec![MediaCard::from_preview(&with_art)]),
                },
            ],
            ..Default::default()
        };
        assert_eq!(snapshot.hero().expect("hero").name, "With Art");
    }

    #[test]
    fn catalog_name_index_is_empty_without_addons() {
        assert!(catalog_name_index(&[]).is_empty());
    }
}
