use crate::app::{App, Modal, TextInputKind};
use crate::i18n::Lang;
use crossterm::event::{KeyCode, KeyEvent};

pub(super) fn handle_site_selector_keys(app: &mut App, key: KeyEvent) {
    let total = app.filtered_sites().len();
    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Down
        | KeyCode::Char('j')
        | KeyCode::Up
        | KeyCode::Char('k')
        | KeyCode::PageDown
        | KeyCode::PageUp
        | KeyCode::Home
        | KeyCode::End => {
            if total > 0 {
                app.selected_site_idx = super::move_list_index(app.selected_site_idx, total, key.code);
            }
        }
        KeyCode::Enter => {
            if let Some(site) = app.selected_site() {
                app.enter_site_workspace(site);
            }
        }
        KeyCode::Char('/') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr("Filtrar Sitios Localmente", "Filter Sites Locally")
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Escribe parte del título, URL o rol (deja vacío para mostrar todos):",
                        "Type part of the title, URL or role (leave empty to show all):",
                    )
                    .to_string(),
                value: app.site_filter.clone(),
                kind: TextInputKind::FilterSitesLocal,
            };
        }
        KeyCode::Char('s') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr(
                        "Buscar Sitios en el Tenant M365",
                        "Search Sites in M365 Tenant",
                    )
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Palabra clave a buscar en SharePoint Search (verifica rol Admin/Owner):",
                        "Keyword to search in SharePoint Search (verifies Admin/Owner role):",
                    )
                    .to_string(),
                value: String::new(),
                kind: TextInputKind::SearchSitesTenant,
            };
        }
        KeyCode::Char('u') => {
            app.modal = Modal::TextInput {
                title: app
                    .lang
                    .tr("Abrir Sitio SharePoint por URL", "Open SharePoint Site by URL")
                    .to_string(),
                prompt: app
                    .lang
                    .tr(
                        "Introduce la URL completa del sitio SharePoint:",
                        "Enter the full SharePoint site URL:",
                    )
                    .to_string(),
                value: "https://".to_string(),
                kind: TextInputKind::ManualSiteUrl,
            };
        }
        KeyCode::Char('c') => {
            if let Some(site) = app.selected_site() {
                app.clone_source_url = site.url.clone();
                app.status_toast = Some((
                    match app.lang {
                        Lang::Es => format!(
                            "✓ Sitio '{}' fijado como Origen para Clonado",
                            site.title
                        ),
                        Lang::En => format!(
                            "✓ Site '{}' set as Clone Source",
                            site.title
                        ),
                    },
                    false,
                ));
            }
        }
        KeyCode::Char('r') => {
            app.trigger_discover_sites(None);
        }
        _ => {}
    }
}

