mod modals;
mod screens;
mod widgets;

pub use widgets::sync_scroll_offset;

use crate::app::{App, InfoSection, Modal, PaneFocus, Screen, WorkspaceTab};
use crate::i18n::Lang;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

pub(super) const SELECTION_BG: Color = Color::Rgb(30, 58, 95);

pub(super) fn selected_row_style() -> Style {
    Style::default()
        .bg(SELECTION_BG)
        .fg(Color::White)
        .add_modifier(Modifier::BOLD)
}

pub fn draw_ui(f: &mut Frame<'_>, app: &App) {
    let area = f.area();
    let inner_width = area.width.saturating_sub(2) as usize;
    let footer_lines = build_footer_lines(app, inner_width);
    let footer_height = (footer_lines.len() as u16 + 2)
        .clamp(3, 6)
        .min(area.height.saturating_sub(6).max(3));

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),             // Top header bar
            Constraint::Min(6),                // Main content area
            Constraint::Length(footer_height), // Bottom status & keybindings bar
        ])
        .split(area);

    draw_header(f, app, chunks[0]);

    match app.screen {
        Screen::Auth => screens::draw_auth_screen(f, app, chunks[1]),
        Screen::SiteSelector => screens::draw_site_selector(f, app, chunks[1]),
        Screen::SiteWorkspace => screens::draw_site_workspace(f, app, chunks[1]),
    }

    draw_footer(f, footer_lines, chunks[2]);

    if !matches!(app.modal, Modal::None) {
        dim_background(f);
        modals::draw_modal(f, app);
    }
}

fn dim_background(f: &mut Frame<'_>) {
    let area = f.area();
    f.buffer_mut().set_style(
        area,
        Style::default()
            .fg(Color::DarkGray)
            .bg(Color::Reset)
            .add_modifier(Modifier::DIM)
            .remove_modifier(Modifier::BOLD | Modifier::REVERSED),
    );
}

fn draw_header(f: &mut Frame<'_>, app: &App, area: Rect) {
    let lang = app.lang;
    let pending_cnt = app.staging.len();
    let staging_span = if pending_cnt > 0 {
        Span::styled(
            match lang {
                Lang::Es => format!(
                    " ● [Staging: {} cambio(s) pendiente(s) — Pulsa 'A' para Aplicar] ",
                    pending_cnt
                ),
                Lang::En => format!(
                    " ● [Staging: {} pending change(s) — Press 'A' to Apply] ",
                    pending_cnt
                ),
            },
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            lang.tr(" [Staging: 0 cambios] ", " [Staging: 0 changes] "),
            Style::default().fg(Color::DarkGray),
        )
    };

    let user_label = if app.user_upn.is_empty() {
        lang.tr("No autenticado", "Not signed in").to_string()
    } else {
        format!("{} ({})", app.user_display_name, app.user_upn)
    };

    let site_context = match &app.current_site {
        Some(s) => format!(" ▸ {} {} ({})", s.role.badge(), s.title, s.url),
        None => String::new(),
    };

    let site_sync_span = match app
        .current_site
        .as_ref()
        .and_then(|s| app.staging.site_sync_staging_state(&s.url))
    {
        Some(true) => Span::styled(
            lang.tr(" [Sync: BLOQUEAR*] ", " [Sync: BLOCK*] "),
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        ),
        Some(false) => Span::styled(
            lang.tr(" [Sync: ACTIVAR*] ", " [Sync: ALLOW*] "),
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        ),
        None => match app.site_exclude_from_offline_client {
            Some(true) => Span::styled(
                lang.tr(" [Sync: BLOQUEADA] ", " [Sync: BLOCKED] "),
                Style::default()
                    .fg(Color::LightRed)
                    .add_modifier(Modifier::BOLD),
            ),
            Some(false) => Span::styled(
                lang.tr(" [Sync: ACTIVA] ", " [Sync: ACTIVE] "),
                Style::default().fg(Color::LightGreen),
            ),
            None => Span::raw(""),
        },
    };

    let site_sharing_span = match app
        .current_site
        .as_ref()
        .and_then(|s| app.staging.site_sharing_staging_state(&s.url))
    {
        Some(false) => Span::styled(
            lang.tr(" [Compartir: BLOQUEAR*] ", " [Sharing: BLOCK*] "),
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        ),
        Some(true) => Span::styled(
            lang.tr(" [Compartir: PERMITIR*] ", " [Sharing: ALLOW*] "),
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        ),
        None => match app.site_members_can_share {
            Some(false) => Span::styled(
                lang.tr(" [Compartir: BLOQUEADO] ", " [Sharing: BLOCKED] "),
                Style::default()
                    .fg(Color::LightRed)
                    .add_modifier(Modifier::BOLD),
            ),
            Some(true) => Span::styled(
                lang.tr(" [Compartir: ACTIVO] ", " [Sharing: ACTIVE] "),
                Style::default().fg(Color::LightGreen),
            ),
            None => Span::raw(""),
        },
    };

    let line = Line::from(vec![
        Span::styled(
            " SPOIberia ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            match lang {
                Lang::Es => format!(" Usuario: {} ", user_label),
                Lang::En => format!(" User: {} ", user_label),
            },
            Style::default().fg(Color::White),
        ),
        Span::styled(site_context, Style::default().fg(Color::Yellow)),
        site_sync_span,
        site_sharing_span,
        Span::raw("  "),
        staging_span,
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Cyan));
    f.render_widget(Paragraph::new(line).block(block), area);
}

fn draw_footer(f: &mut Frame<'_>, lines: Vec<Line<'static>>, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn build_footer_lines(app: &App, inner_width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let max_text_width = inner_width.saturating_sub(2).max(12);

    if let Some(ref busy) = app.busy_message {
        let prefix = app.lang.tr(" ⏳ PROCESANDO: ", " ⏳ PROCESSING: ");
        let prefix_chars = prefix.chars().count();
        let avail = inner_width.saturating_sub(prefix_chars + 1).max(8);
        let wrapped = wrap_status_text(busy, avail, 1);
        let text = wrapped.into_iter().next().unwrap_or_default();
        lines.push(Line::from(vec![
            Span::styled(
                prefix,
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {}", text), Style::default().fg(Color::Yellow)),
        ]));
    } else if let Some((ref msg, is_err)) = app.status_toast {
        let color = if is_err {
            Color::LightRed
        } else {
            Color::LightGreen
        };
        for chunk in wrap_status_text(msg, max_text_width, 2) {
            lines.push(Line::from(Span::styled(
                format!(" {}", chunk),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )));
        }
    }

    let items = context_help_items(app);
    lines.extend(wrap_shortcut_lines(&items, inner_width));
    lines
}

fn wrap_status_text(text: &str, max_width: usize, max_lines: usize) -> Vec<String> {
    if max_width == 0 || max_lines == 0 {
        return Vec::new();
    }
    let clean = text.trim();
    if clean.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;
    let mut truncated = false;

    for word in clean.split_whitespace() {
        let word_len = word.chars().count();
        if current.is_empty() {
            if word_len <= max_width {
                current.push_str(word);
                current_len = word_len;
            } else {
                let take = max_width.saturating_sub(1);
                let mut part: String = word.chars().take(take).collect();
                part.push('…');
                out.push(part);
                if out.len() >= max_lines {
                    return out;
                }
            }
        } else if current_len + 1 + word_len <= max_width {
            current.push(' ');
            current.push_str(word);
            current_len += 1 + word_len;
        } else {
            out.push(current);
            if out.len() >= max_lines {
                truncated = true;
                current = String::new();
                break;
            }
            if word_len <= max_width {
                current = word.to_string();
                current_len = word_len;
            } else {
                let take = max_width.saturating_sub(1);
                let mut part: String = word.chars().take(take).collect();
                part.push('…');
                out.push(part);
                if out.len() >= max_lines {
                    return out;
                }
                current = String::new();
                current_len = 0;
            }
        }
    }

    if !current.is_empty() {
        out.push(current);
    }

    if truncated {
        if let Some(last) = out.last_mut() {
            let len = last.chars().count();
            if len >= max_width {
                let mut trimmed: String = last.chars().take(max_width.saturating_sub(1)).collect();
                trimmed.push('…');
                *last = trimmed;
            } else if !last.ends_with('…') {
                last.push('…');
            }
        }
    }

    out
}

fn wrap_shortcut_lines(
    items: &[(&'static str, &'static str)],
    inner_width: usize,
) -> Vec<Line<'static>> {
    let max_w = inner_width.max(16);
    let mut lines = Vec::new();
    let mut spans: Vec<Span<'static>> = vec![Span::raw(" ")];
    let mut cur_len = 1usize;

    for &(key, label) in items {
        let seg_len = key.chars().count() + 2 + label.chars().count();
        let sep_len = if cur_len > 1 { 3 } else { 0 }; // " │ "

        if cur_len > 1 && cur_len + sep_len + seg_len > max_w {
            lines.push(Line::from(spans));
            spans = vec![Span::raw(" ")];
            cur_len = 1;
        }

        if cur_len > 1 {
            spans.push(Span::styled(" │ ", Style::default().fg(Color::DarkGray)));
            cur_len += 3;
        }

        spans.push(Span::styled(
            key,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(": {}", label),
            Style::default().fg(Color::Gray),
        ));
        cur_len += seg_len;
    }

    if cur_len > 1 {
        lines.push(Line::from(spans));
    }

    lines
}

fn context_help_items(app: &App) -> Vec<(&'static str, &'static str)> {
    match (app.screen, app.lang) {
        (Screen::Auth, Lang::Es) => vec![
            ("Correo", "Escribir M365"),
            ("Enter", "Login Navegador"),
            ("F2/Ctrl+D", "Device Code"),
            ("Esc", "Salir"),
        ],
        (Screen::Auth, Lang::En) => vec![
            ("Email", "Type M365"),
            ("Enter", "Browser Login"),
            ("F2/Ctrl+D", "Device Code"),
            ("Esc", "Quit"),
        ],
        (Screen::SiteSelector, Lang::Es) => vec![
            ("↑/↓", "Mover"),
            ("Enter", "Abrir"),
            ("/", "Filtrar"),
            ("s", "Buscar Tenant"),
            ("u", "URL"),
            ("c", "Origen Clon"),
            ("r", "Recargar"),
            ("?", "Ayuda"),
            ("q", "Salir"),
        ],
        (Screen::SiteSelector, Lang::En) => vec![
            ("↑/↓", "Move"),
            ("Enter", "Open"),
            ("/", "Filter"),
            ("s", "Search Tenant"),
            ("u", "URL"),
            ("c", "Clone Src"),
            ("r", "Reload"),
            ("?", "Help"),
            ("q", "Quit"),
        ],
        (Screen::SiteWorkspace, Lang::Es) => match (app.tab, app.focus) {
            (WorkspaceTab::GroupsAndUsers, PaneFocus::Left) => vec![
                ("Tab", "Panel"),
                ("Space", "Marcar"),
                ("e/E", "Exportar"),
                ("g", "Grupo"),
                ("p", "Perms"),
                ("a", "Alta"),
                ("d", "Borrar"),
                ("O", "Sync Sitio"),
                ("A", "APLICAR"),
                ("?", "Ayuda"),
                ("Esc", "Sitios"),
            ],
            (WorkspaceTab::GroupsAndUsers, PaneFocus::Right) => vec![
                ("Tab", "Panel"),
                ("a", "Alta"),
                ("d", "Baja"),
                ("e/E", "Exportar"),
                ("p", "Perms"),
                ("g", "Grupo"),
                ("r", "Recargar"),
                ("A", "APLICAR"),
                ("?", "Ayuda"),
                ("Esc", "Sitios"),
            ],
            (WorkspaceTab::LibrariesAndFolders, PaneFocus::Left) => vec![
                ("Tab", "Carpetas"),
                ("p/P", "Permisos"),
                ("x", "Herencia"),
                ("o/O", "Sync"),
                ("b", "Nueva Bib"),
                ("D", "Borrar Bib"),
                ("i/e", "CSV/JSON"),
                ("A", "APLICAR"),
                ("?", "Ayuda"),
            ],
            (WorkspaceTab::LibrariesAndFolders, PaneFocus::Right) => vec![
                ("Tab", "Bibs"),
                ("Enter", "Abrir"),
                ("u", "Subir"),
                ("n", "Carpeta"),
                ("p/d", "Permisos"),
                ("x", "Herencia"),
                ("A", "APLICAR"),
                ("?", "Ayuda"),
            ],
            (WorkspaceTab::CloneSite, _) => vec![
                ("↑/↓", "Opción"),
                ("Espacio", "Alternar"),
                ("s", "URL Origen"),
                ("Enter", "Planificar"),
                ("e/i", "Exp/Imp Plan"),
                ("A", "APLICAR"),
                ("L", "Log Clon"),
                ("?", "Ayuda"),
                ("Esc", "Sitios"),
            ],
            (WorkspaceTab::StagingAndHistory, PaneFocus::Left) => vec![
                ("Tab", "Historial"),
                ("A", "APLICAR"),
                ("d", "Quitar"),
                ("X", "Vaciar"),
                ("L", "Log Clon"),
                ("?", "Ayuda"),
                ("Esc", "Sitios"),
            ],
            (WorkspaceTab::StagingAndHistory, PaneFocus::Right) => vec![
                ("Tab", "Staging"),
                ("R", "Revertir Tx"),
                ("r", "Revertir Op"),
                ("L", "Log Clon"),
                ("?", "Ayuda"),
                ("Esc", "Sitios"),
            ],
            (WorkspaceTab::SiteInfo, PaneFocus::Left) => vec![
                ("↑/↓", "Sección"),
                ("Enter/Tab", "Detalle"),
                ("?", "Ayuda"),
                ("Esc", "Sitios"),
            ],
            (WorkspaceTab::SiteInfo, PaneFocus::Right) => match app.info_section {
                InfoSection::StorageMetrics => vec![
                    ("Tab", "Secciones"),
                    ("Enter", "Abrir"),
                    ("u/Bksp", "Subir"),
                    ("r", "Actualizar"),
                    ("?", "Ayuda"),
                    ("Esc", "Sitios"),
                ],
                InfoSection::CheckPermissions => vec![
                    ("Tab", "Secciones"),
                    ("↑/↓", "Scroll"),
                    ("u", "Usuario"),
                    ("s", "Ámbito"),
                    ("p", "Carpeta"),
                    ("f", "Carpetas"),
                    ("i", "Hered."),
                    ("e", "Exportar"),
                    ("m", "Correo"),
                    ("r", "Recomprobar"),
                    ("?", "Ayuda"),
                    ("Esc", "Sitios"),
                ],
                InfoSection::RecycleBin => vec![
                    ("Tab", "Secciones"),
                    ("Espacio", "Marcar"),
                    ("Enter/R", "Restaurar"),
                    ("/", "Filtrar"),
                    ("s", "Etapa"),
                    ("t", "Tipo"),
                    ("o/d", "Orden"),
                    ("r", "Actualizar"),
                    ("?", "Ayuda"),
                    ("Esc", "Sitios"),
                ],
                InfoSection::RoleDefinitions => vec![
                    ("Tab", "Secciones"),
                    ("n", "Nuevo"),
                    ("e", "Editar"),
                    ("d", "Eliminar"),
                    ("x", "Exportar"),
                    ("i", "Importar"),
                    ("r", "Recargar"),
                    ("?", "Ayuda"),
                    ("Esc", "Sitios"),
                ],
            },
        },
        (Screen::SiteWorkspace, Lang::En) => match (app.tab, app.focus) {
            (WorkspaceTab::GroupsAndUsers, PaneFocus::Left) => vec![
                ("Tab", "Pane"),
                ("Space", "Mark"),
                ("e/E", "Export"),
                ("g", "Group"),
                ("p", "Perms"),
                ("a", "Add"),
                ("d", "Delete"),
                ("O", "Site Sync"),
                ("A", "APPLY"),
                ("?", "Help"),
                ("Esc", "Sites"),
            ],
            (WorkspaceTab::GroupsAndUsers, PaneFocus::Right) => vec![
                ("Tab", "Pane"),
                ("a", "Add"),
                ("d", "Remove"),
                ("e/E", "Export"),
                ("p", "Perms"),
                ("g", "Group"),
                ("r", "Reload"),
                ("A", "APPLY"),
                ("?", "Help"),
                ("Esc", "Sites"),
            ],
            (WorkspaceTab::LibrariesAndFolders, PaneFocus::Left) => vec![
                ("Tab", "Folders"),
                ("p/P", "Perms"),
                ("x", "Inherit"),
                ("o/O", "Sync"),
                ("b", "New Lib"),
                ("D", "Del Lib"),
                ("i/e", "CSV/JSON"),
                ("A", "APPLY"),
                ("?", "Help"),
            ],
            (WorkspaceTab::LibrariesAndFolders, PaneFocus::Right) => vec![
                ("Tab", "Libs"),
                ("Enter", "Open"),
                ("u", "Up"),
                ("n", "Folder"),
                ("p/d", "Perms"),
                ("x", "Inherit"),
                ("A", "APPLY"),
                ("?", "Help"),
            ],
            (WorkspaceTab::CloneSite, _) => vec![
                ("↑/↓", "Option"),
                ("Space", "Toggle"),
                ("s", "Source URL"),
                ("Enter", "Plan"),
                ("e/i", "Exp/Imp Plan"),
                ("A", "APPLY"),
                ("L", "Clone Log"),
                ("?", "Help"),
                ("Esc", "Sites"),
            ],
            (WorkspaceTab::StagingAndHistory, PaneFocus::Left) => vec![
                ("Tab", "History"),
                ("A", "APPLY"),
                ("d", "Remove"),
                ("X", "Clear"),
                ("L", "Clone Log"),
                ("?", "Help"),
                ("Esc", "Sites"),
            ],
            (WorkspaceTab::StagingAndHistory, PaneFocus::Right) => vec![
                ("Tab", "Staging"),
                ("R", "Revert Tx"),
                ("r", "Revert Op"),
                ("L", "Clone Log"),
                ("?", "Help"),
                ("Esc", "Sites"),
            ],
            (WorkspaceTab::SiteInfo, PaneFocus::Left) => vec![
                ("↑/↓", "Section"),
                ("Enter/Tab", "Detail"),
                ("?", "Help"),
                ("Esc", "Sites"),
            ],
            (WorkspaceTab::SiteInfo, PaneFocus::Right) => match app.info_section {
                InfoSection::StorageMetrics => vec![
                    ("Tab", "Sections"),
                    ("Enter", "Open"),
                    ("u/Bksp", "Up"),
                    ("r", "Refresh"),
                    ("?", "Help"),
                    ("Esc", "Sites"),
                ],
                InfoSection::CheckPermissions => vec![
                    ("Tab", "Sections"),
                    ("↑/↓", "Scroll"),
                    ("u", "User"),
                    ("s", "Scope"),
                    ("p", "Folder"),
                    ("f", "Folders"),
                    ("i", "Inh."),
                    ("e", "Export"),
                    ("m", "Email"),
                    ("r", "Recheck"),
                    ("?", "Help"),
                    ("Esc", "Sites"),
                ],
                InfoSection::RecycleBin => vec![
                    ("Tab", "Sections"),
                    ("Space", "Mark"),
                    ("Enter/R", "Restore"),
                    ("/", "Filter"),
                    ("s", "Stage"),
                    ("t", "Type"),
                    ("o/d", "Sort"),
                    ("r", "Refresh"),
                    ("?", "Help"),
                    ("Esc", "Sites"),
                ],
                InfoSection::RoleDefinitions => vec![
                    ("Tab", "Sections"),
                    ("n", "New"),
                    ("e", "Edit"),
                    ("d", "Delete"),
                    ("x", "Export"),
                    ("i", "Import"),
                    ("r", "Reload"),
                    ("?", "Help"),
                    ("Esc", "Sites"),
                ],
            },
        },
    }
}

pub(super) fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::graph::GraphClient;
    use crate::api::spo::SpoClient;
    use crate::app::{App, PaneFocus, Screen, SyncMenuScope};
    use crate::auth::AuthManager;
    use crate::db::Database;
    use crate::models::{FolderPermissionEntry, SiteRole, SpoSite};
    use ratatui::{backend::TestBackend, Terminal};

    fn make_test_app() -> App {
        let tmp_cfg = std::env::temp_dir().join(format!(
            "spoiberia-ui-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_cfg);
        std::env::set_var("SPOIBERIA_CONFIG_DIR", &tmp_cfg);

        let auth = AuthManager::new().unwrap();
        let db = Database::open_in_memory().unwrap();
        let graph = GraphClient::new(auth.clone()).unwrap();
        let spo = SpoClient::new(auth.clone()).unwrap();
        let app = App::new(auth, db, graph, spo, Lang::Es);
        let _ = std::fs::remove_dir_all(&tmp_cfg);
        app
    }

    fn buffer_text(buf: &ratatui::buffer::Buffer) -> String {
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn right_column_symbols(buf: &ratatui::buffer::Buffer) -> String {
        let x = buf.area.width.saturating_sub(1);
        (0..buf.area.height)
            .map(|y| buf[(x, y)].symbol())
            .collect::<Vec<_>>()
            .join("")
    }

    #[test]
    fn test_dynamic_scrollbar_on_overflow_and_resize() {
        let mut app = make_test_app();
        app.screen = Screen::SiteSelector;
        app.sites = (0..20)
            .map(|i| SpoSite {
                title: format!("Site {:02}", i),
                url: format!("https://contoso.sharepoint.com/sites/site{:02}", i),
                description: None,
                role: SiteRole::SiteAdmin,
                is_site_admin: true,
            })
            .collect();

        let backend = TestBackend::new(80, 16);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let right_col = right_column_symbols(terminal.backend().buffer());
        assert!(right_col.contains('▲'), "expected top scrollbar arrow in {right_col:?}");
        assert!(right_col.contains('▼'), "expected bottom scrollbar arrow in {right_col:?}");
        assert!(right_col.contains('█'), "expected scrollbar thumb in {right_col:?}");

        app.selected_site_idx = 18;
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        assert_eq!(app.scroll.sites.get(), 14);
        let rendered = buffer_text(terminal.backend().buffer());
        assert!(rendered.contains("Site 14"));
        assert!(rendered.contains("Site 18"));
        assert!(!rendered.contains("Site 00"));
        assert!(!rendered.contains("Site 19"));

        terminal.backend_mut().resize(80, 35);
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        assert_eq!(app.scroll.sites.get(), 0);
        let right_col_tall = right_column_symbols(terminal.backend().buffer());
        assert!(!right_col_tall.contains('▲'));
        assert!(!right_col_tall.contains('▼'));
        let rendered_tall = buffer_text(terminal.backend().buffer());
        assert!(rendered_tall.contains("Site 00"));
        assert!(rendered_tall.contains("Site 19"));

        terminal.backend_mut().resize(80, 16);
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let right_col_small_again = right_column_symbols(terminal.backend().buffer());
        assert!(right_col_small_again.contains('▲'));
        assert!(right_col_small_again.contains('▼'));
        assert_eq!(app.scroll.sites.get(), 14);
    }

    #[test]
    fn test_workspace_renders_offline_sync_badges() {
        use crate::models::{SpoLibrary, StagingOp};

        let mut app = make_test_app();
        let site_url = "https://contoso.sharepoint.com/sites/Obra1".to_string();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::LibrariesAndFolders;
        app.current_site = Some(SpoSite {
            title: "Obra 1".to_string(),
            url: site_url.clone(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.site_exclude_from_offline_client = Some(true);
        app.libraries = vec![
            SpoLibrary {
                id: "lib-1".to_string(),
                title: "Docs".to_string(),
                server_relative_url: "/sites/Obra1/Shared Documents".to_string(),
                item_count: 42,
                is_default_documents: true,
                exclude_from_offline_client: true,
                views_total: 1,
                views_hiding_shortcut: 1,
                views_hiding_sync: 0,
                shortcut_button_hidden: true,
            },
            SpoLibrary {
                id: "lib-2".to_string(),
                title: "Archivos".to_string(),
                server_relative_url: "/sites/Obra1/Archivos".to_string(),
                item_count: 5,
                is_default_documents: false,
                exclude_from_offline_client: false,
                views_total: 1,
                views_hiding_shortcut: 0,
                views_hiding_sync: 0,
                shortcut_button_hidden: false,
            },
        ];

        let backend = TestBackend::new(140, 20);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered = buffer_text(terminal.backend().buffer());
        assert!(rendered.contains("[Sync: BLOQUEADA]"));
        assert!(rendered.contains("[NoSync]"));
        assert!(rendered.contains("[NoOD]"));
        assert!(rendered.contains("[Sync]"));
        assert!(rendered.contains("[OD]"));

        app.site_exclude_from_offline_client = Some(false);
        app.staging.push(StagingOp::SetLibraryOfflineSync {
            site_url: site_url.clone(),
            library_id: "lib-2".to_string(),
            library_title: "Archivos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        app.staging.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site_url.clone(),
            library_id: "lib-2".to_string(),
            library_title: "Archivos".to_string(),
            hide_shortcut_button: true,
        });

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered_staged = buffer_text(terminal.backend().buffer());
        assert!(rendered_staged.contains("[Sync: ACTIVA]"));
        assert!(rendered_staged.contains("[-Sync*]"));
        assert!(rendered_staged.contains("[-OD*]"));

        app.open_sync_menu(SyncMenuScope::SelectedLibrary);
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered_modal = buffer_text(terminal.backend().buffer());
        assert!(rendered_modal.contains("[1] Sincronización SharePoint"));
        assert!(rendered_modal.contains("[2] Accesos directos a OneDrive"));
        assert!(rendered_modal.contains("[3] Ambos"));
        assert!(rendered_modal.contains("MembersCanShare"));
        assert!(rendered_modal.contains("[O]"));

        app.site_members_can_share = Some(true);
        app.staging.push(StagingOp::SetSiteMembersCanShare {
            site_url: site_url.clone(),
            site_title: "RRHH".to_string(),
            members_can_share: false,
        });
        app.open_sync_menu(SyncMenuScope::SiteAndLibraries);
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered_site_modal = buffer_text(terminal.backend().buffer());
        assert!(rendered_site_modal.contains("[Compartir: BLOQUEAR*]"));
        assert!(rendered_site_modal.contains("[3] Compartir por miembros"));
        assert!(rendered_site_modal.contains("[5] Todos"));
    }

    #[test]
    fn test_destructive_clone_ui_warnings_and_modal() {
        use crate::models::StagingOp;

        let mut app = make_test_app();
        let site_url = "https://contoso.sharepoint.com/sites/Destino".to_string();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::CloneSite;
        app.current_site = Some(SpoSite {
            title: "Destino".to_string(),
            url: site_url.clone(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.clone_source_url = "https://contoso.sharepoint.com/sites/Origen".to_string();
        app.clone_destructive = true;

        let backend = TestBackend::new(140, 28);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered_tab = buffer_text(terminal.backend().buffer());
        assert!(rendered_tab.contains("MODO DESTRUCTIVO ACTIVADO"));

        app.modal = Modal::ConfirmDestructiveClone {
            source_url: app.clone_source_url.clone(),
            target_url: site_url.clone(),
            typed_confirm: "BOR".to_string(),
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered_confirm = buffer_text(terminal.backend().buffer());
        assert!(rendered_confirm.contains("CONFIRMAR CLONADO DESTRUCTIVO"));
        assert!(rendered_confirm.contains("Escribe BORRAR"));

        app.staging.push(StagingOp::DeleteLibrary {
            site_url,
            library_id: "lib-99".to_string(),
            library_title: "Antigua".to_string(),
        });
        app.modal = Modal::ConfirmApplyStaging {
            note: String::new(),
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let rendered_apply = buffer_text(terminal.backend().buffer());
        assert!(rendered_apply.contains("CONFIRMAR APLICACIÓN DESTRUCTIVA"));
    }

    #[test]
    fn test_english_tui_rendering() {
        let mut app = make_test_app();
        app.lang = Lang::En;
        app.screen = Screen::Auth;

        let backend = TestBackend::new(140, 28);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let auth_txt = buffer_text(terminal.backend().buffer());
        assert!(auth_txt.contains("Microsoft 365 Authentication"));

        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::CloneSite;
        app.current_site = Some(SpoSite {
            title: "Target".to_string(),
            url: "https://contoso.sharepoint.com/sites/Target".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.clone_destructive = true;
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let clone_txt = buffer_text(terminal.backend().buffer());
        assert!(clone_txt.contains("DESTRUCTIVE MODE ENABLED"));

        app.modal = Modal::ConfirmDestructiveClone {
            source_url: "https://contoso.sharepoint.com/sites/Source".to_string(),
            target_url: "https://contoso.sharepoint.com/sites/Target".to_string(),
            typed_confirm: String::new(),
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_txt = buffer_text(terminal.backend().buffer());
        assert!(modal_txt.contains("Type DELETE to generate the Staging plan"));
    }

    #[test]
    fn test_clone_plan_export_import_tui_rendering() {
        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::CloneSite;
        let site_url = "https://contoso.sharepoint.com/sites/Target".to_string();
        app.current_site = Some(SpoSite {
            title: "Target".to_string(),
            url: site_url.clone(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        let backend = TestBackend::new(140, 30);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let tab_es = buffer_text(terminal.backend().buffer());
        assert!(tab_es.contains("Exportar Plan JSON"));
        assert!(tab_es.contains("Importar Plan JSON"));

        app.modal = Modal::ConfirmDestructiveCloneImport {
            plan_path: "/tmp/plan.json".to_string(),
            source_url: "https://contoso.sharepoint.com/sites/Source".to_string(),
            target_url: site_url.clone(),
            ops: vec![crate::models::StagingOp::DeleteLibrary {
                site_url: site_url.clone(),
                library_id: "11111111-2222-3333-4444-555555555555".to_string(),
                library_title: "Old".to_string(),
            }],
            destructive_count: 1,
            typed_confirm: String::new(),
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_es = buffer_text(terminal.backend().buffer());
        assert!(modal_es.contains("CONFIRMAR IMPORTACIÓN DESTRUCTIVA"));
        assert!(modal_es.contains("Escribe BORRAR"));

        app.lang = Lang::En;
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_en = buffer_text(terminal.backend().buffer());
        assert!(modal_en.contains("CONFIRM DESTRUCTIVE IMPORT"));
        assert!(modal_en.contains("Type DELETE"));
    }

    #[test]
    fn test_nested_folder_navigation_and_inheritance_modals() {
        use crate::models::{
            FolderAncestorInfo, FolderInheritanceSummary, SpoFolder, SpoLibrary,
        };

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::LibrariesAndFolders;
        app.focus = PaneFocus::Right;
        let site_url = "https://contoso.sharepoint.com/sites/Obra1".to_string();
        app.current_site = Some(SpoSite {
            title: "Obra 1".to_string(),
            url: site_url,
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.libraries = vec![SpoLibrary {
            id: "lib-1".to_string(),
            title: "Documentos".to_string(),
            server_relative_url: "/sites/Obra1/Shared Documents".to_string(),
            item_count: 10,
            is_default_documents: true,
            exclude_from_offline_client: false,
            views_total: 1,
            views_hiding_shortcut: 0,
            views_hiding_sync: 0,
            shortcut_button_hidden: false,
        }];

        let owners = FolderPermissionEntry {
            principal_id: 3,
            principal_title: "Owners".to_string(),
            principal_login_name: "Owners".to_string(),
            principal_type: "SharePointGroup".to_string(),
            roles: vec!["Full Control".to_string()],
        };
        let members = FolderPermissionEntry {
            principal_id: 5,
            principal_title: "Members".to_string(),
            principal_login_name: "Members".to_string(),
            principal_type: "SharePointGroup".to_string(),
            roles: vec!["Edit".to_string()],
        };

        app.current_folder_path = "01_Dir/Sub".to_string();
        app.folder_ancestors = vec![
            FolderAncestorInfo {
                relative_path: String::new(),
                name: "Documentos".to_string(),
                server_relative_url: "/sites/Obra1/Shared Documents".to_string(),
                has_unique_role_assignments: false,
                role_assignments: vec![owners.clone(), members.clone()],
            },
            FolderAncestorInfo {
                relative_path: "01_Dir".to_string(),
                name: "01_Dir".to_string(),
                server_relative_url: "/sites/Obra1/Shared Documents/01_Dir".to_string(),
                has_unique_role_assignments: true,
                role_assignments: vec![owners.clone(), members.clone()],
            },
            FolderAncestorInfo {
                relative_path: "01_Dir/Sub".to_string(),
                name: "Sub".to_string(),
                server_relative_url: "/sites/Obra1/Shared Documents/01_Dir/Sub".to_string(),
                has_unique_role_assignments: false,
                role_assignments: vec![owners, members],
            },
        ];
        app.folders = vec![SpoFolder {
            name: "Deep".to_string(),
            server_relative_url: "/sites/Obra1/Shared Documents/01_Dir/Sub/Deep".to_string(),
            relative_path: "01_Dir/Sub/Deep".to_string(),
            item_id: Some(99),
            item_count: 3,
            has_unique_role_assignments: false,
            role_assignments: Vec::new(),
        }];
        app.selected_folder_idx = 1;
        assert_eq!(app.folder_list_row_count(), 2);
        assert_eq!(app.selected_folder().unwrap().name, "Deep");

        let backend = TestBackend::new(140, 32);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let tree_txt = buffer_text(terminal.backend().buffer());
        assert!(tree_txt.contains("[Nivel 2]"));
        assert!(tree_txt.contains("Documentos / 01_Dir / Sub"));
        assert!(tree_txt.contains("Hereda de: 01_Dir"));
        assert!(tree_txt.contains(".."));
        assert!(tree_txt.contains("Deep (3)"));

        let inh = FolderInheritanceSummary::from_ancestors(&app.folder_ancestors, Lang::Es);
        app.modal = Modal::GrantFolderPermission {
            library_title: "Documentos".to_string(),
            relative_folder_path: "01_Dir/Sub/Deep".to_string(),
            target_has_unique_roles: false,
            target_current_roles: Vec::new(),
            inheritance: inh.clone(),
            group_name: "Members".to_string(),
            available_groups: vec!["Members".to_string()],
            group_picker_idx: Some(0),
            available_roles: vec!["Read".to_string(), "Edit".to_string()],
            role_idx: 0,
            copy_parent_roles: true,
            replace_inherited_roles: true,
            clear_subscopes: true,
            create_group_if_missing: true,
            active_field: 0,
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let grant_txt = buffer_text(terminal.backend().buffer());
        assert!(grant_txt.contains("Impacto en herencias"));
        assert!(grant_txt.contains("se revocará antes de asignar [Read]"));
        assert!(grant_txt.contains("ClearSubscopes=Sí borrará"));

        app.lang = Lang::En;
        app.modal = Modal::ManageFolderPermissions {
            library_title: "Documentos".to_string(),
            relative_folder_path: "01_Dir/Sub/Deep".to_string(),
            target_has_unique_roles: false,
            target_current_roles: Vec::new(),
            inheritance: inh.clone(),
            entries: vec![(
                "Members".to_string(),
                "SharePointGroup".to_string(),
                "Edit".to_string(),
            )],
            available_roles: vec!["Read".to_string(), "Edit".to_string()],
            selected_idx: 0,
            add_picker: None,
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let revoke_txt = buffer_text(terminal.backend().buffer());
        assert!(revoke_txt.contains("Manage Folder Permissions"));
        assert!(revoke_txt.contains("Members"));
        assert!(revoke_txt.contains("SharePointGroup"));
        assert!(revoke_txt.contains("< Edit >"));

        app.modal = Modal::ConfirmResetFolderInheritance {
            library_title: "Documentos".to_string(),
            relative_folder_path: "01_Dir/Sub".to_string(),
            inheritance: inh,
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let reset_txt = buffer_text(terminal.backend().buffer());
        assert!(reset_txt.contains("Reset Folder Inheritance"));
        assert!(reset_txt.contains("Will resume inheriting permissions from: 01_Dir"));
    }

    #[test]
    fn test_manage_group_site_roles_modal_and_staging() {
        use crate::models::{GroupKind, SpoGroup, SpoRoleDefinition};
        use crate::tui_input::handle_key_event;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::GroupsAndUsers;
        app.current_site = Some(SpoSite {
            title: "Sitio".to_string(),
            url: "https://contoso.sharepoint.com/sites/Sitio".to_string(),
            description: None,
            role: SiteRole::Owner,
            is_site_admin: true,
        });
        app.groups = vec![SpoGroup {
            id: 7,
            title: "Equipo".to_string(),
            description: String::new(),
            owner_title: "Owner".to_string(),
            kind: GroupKind::Custom,
            permission_levels: vec!["Leer".to_string()],
        }];
        app.site_role_definitions = vec![
            SpoRoleDefinition {
                id: 1,
                name: "Leer".to_string(),
                description: "Ver páginas y descargar documentos".to_string(),
                role_type_kind: 2,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
            SpoRoleDefinition {
                id: 2,
                name: "Editar".to_string(),
                description: "Agregar, editar y eliminar listas".to_string(),
                role_type_kind: 4,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
        ];

        // Press 'p' to open the group permissions modal
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
        );
        assert!(matches!(app.modal, Modal::ManageGroupSiteRoles { .. }));

        // Toggle 'Leer' (currently assigned) -> queues RemoveSiteRole
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
        );
        assert_eq!(
            app.staging.site_role_staging_state(
                "https://contoso.sharepoint.com/sites/Sitio",
                "Equipo",
                "Leer"
            ),
            Some(false)
        );

        // Move down to 'Editar' and toggle -> queues AssignSiteRole
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
        );
        assert_eq!(
            app.staging.site_role_staging_state(
                "https://contoso.sharepoint.com/sites/Sitio",
                "Equipo",
                "Editar"
            ),
            Some(true)
        );

        let backend = TestBackend::new(110, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let text = buffer_text(terminal.backend().buffer());
        assert!(text.contains("Niveles de Permiso del Grupo 'Equipo'"));
        assert!(text.contains("[- STAGED]"));
        assert!(text.contains("[+ STAGED]"));
        assert!(text.contains("Leer"));
        assert!(text.contains("Editar"));
    }

    #[test]
    fn test_footer_wraps_shortcuts_and_separates_toast_on_narrow_terminal() {
        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::GroupsAndUsers;
        app.focus = PaneFocus::Left;
        app.status_toast = Some((
            "Encolado asignar 'Editar' al grupo 'Equipo'. Pulsa 'A' para Aplicar.".to_string(),
            false,
        ));

        // Narrow terminal (80x24): toast and all shortcuts should wrap cleanly without clipping
        let backend_narrow = TestBackend::new(80, 24);
        let mut term_narrow = Terminal::new(backend_narrow).unwrap();
        term_narrow.draw(|f| draw_ui(f, &app)).unwrap();
        let narrow_text = buffer_text(term_narrow.backend().buffer());
        assert!(narrow_text.contains("Encolado asignar 'Editar' al grupo 'Equipo'."));
        assert!(narrow_text.contains("p: Perms"));
        assert!(narrow_text.contains("A: APLICAR"));
        assert!(narrow_text.contains("?: Ayuda"));
        assert!(narrow_text.contains("Esc: Sitios"));

        // Standard terminal (120x30) with Right pane focus in Tab 2
        app.tab = WorkspaceTab::LibrariesAndFolders;
        app.focus = PaneFocus::Right;
        let backend_std = TestBackend::new(120, 30);
        let mut term_std = Terminal::new(backend_std).unwrap();
        term_std.draw(|f| draw_ui(f, &app)).unwrap();
        let std_text = buffer_text(term_std.backend().buffer());
        assert!(std_text.contains("Enter: Abrir"));
        assert!(std_text.contains("x: Herencia"));
        assert!(std_text.contains("A: APLICAR"));
        assert!(std_text.contains("?: Ayuda"));
    }

    #[test]
    fn test_manage_folder_permissions_revoke_and_add_group_flow() {
        use crate::models::{GroupKind, SpoFolder, SpoGroup, SpoLibrary, SpoRoleDefinition};
        use crate::tui_input::handle_key_event;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::LibrariesAndFolders;
        app.focus = PaneFocus::Right;
        app.current_site = Some(SpoSite {
            title: "Sitio".to_string(),
            url: "https://contoso.sharepoint.com/sites/Sitio".to_string(),
            description: None,
            role: SiteRole::Owner,
            is_site_admin: true,
        });
        app.libraries = vec![SpoLibrary {
            id: "lib1".to_string(),
            title: "Documents".to_string(),
            item_count: 1,
            server_relative_url: "/sites/Sitio/Shared Documents".to_string(),
            is_default_documents: true,
            exclude_from_offline_client: false,
            views_total: 1,
            views_hiding_shortcut: 0,
            views_hiding_sync: 0,
            shortcut_button_hidden: false,
        }];
        app.groups = vec![
            SpoGroup {
                id: 1,
                title: "Site Members".to_string(),
                description: String::new(),
                owner_title: "Owner".to_string(),
                kind: GroupKind::AssociatedMember,
                permission_levels: vec!["Edit".to_string()],
            },
            SpoGroup {
                id: 2,
                title: "Finance Readers".to_string(),
                description: String::new(),
                owner_title: "Owner".to_string(),
                kind: GroupKind::Custom,
                permission_levels: vec!["Read".to_string()],
            },
        ];
        app.site_role_definitions = vec![
            SpoRoleDefinition {
                id: 1,
                name: "Leer".to_string(),
                description: String::new(),
                role_type_kind: 2,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
            SpoRoleDefinition {
                id: 2,
                name: "Editar".to_string(),
                description: String::new(),
                role_type_kind: 4,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
        ];
        app.folders = vec![SpoFolder {
            name: "Finance".to_string(),
            relative_path: "Finance".to_string(),
            server_relative_url: "/sites/Sitio/Shared Documents/Finance".to_string(),
            item_count: 0,
            item_id: Some(10),
            has_unique_role_assignments: true,
            role_assignments: vec![FolderPermissionEntry {
                principal_id: 1,
                principal_title: "Site Members".to_string(),
                principal_login_name: "Site Members".to_string(),
                principal_type: "SharePointGroup".to_string(),
                roles: vec!["Edit".to_string()],
            }],
        }];

        // Open ManageFolderPermissions with 'p'
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
        );
        assert!(matches!(app.modal, Modal::ManageFolderPermissions { .. }));

        // Change access level on "Site Members" from Edit -> Leer using Left arrow
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(
            app.staging.folder_role_staging_state(
                "https://contoso.sharepoint.com/sites/Sitio",
                "Documents",
                "Finance",
                "Site Members",
                "Leer"
            ),
            Some(true)
        );
        assert_eq!(
            app.staging.folder_role_staging_state(
                "https://contoso.sharepoint.com/sites/Sitio",
                "Documents",
                "Finance",
                "Site Members",
                "Edit"
            ),
            Some(false)
        );

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let changed_txt = buffer_text(terminal.backend().buffer());
        assert!(changed_txt.contains("[~ CAMBIO]"));
        assert!(changed_txt.contains("Site Members"));
        assert!(changed_txt.contains("Edit → Leer"));

        // Revoke "Site Members" with 'd' -> becomes [- BAJA]
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE),
        );
        assert!(matches!(app.modal, Modal::ManageFolderPermissions { .. }));
        assert_eq!(
            app.staging.folder_role_staging_state(
                "https://contoso.sharepoint.com/sites/Sitio",
                "Documents",
                "Finance",
                "Site Members",
                "Edit"
            ),
            Some(false)
        );

        // Press 'a' inside ManageFolderPermissions -> opens inline add group picker
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
        );
        assert!(matches!(
            app.modal,
            Modal::ManageFolderPermissions {
                add_picker: Some(_),
                ..
            }
        ));

        // Select "Finance Readers" (only remaining group, idx 0), cycle Left to "Leer", press Enter
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(
            app.modal,
            Modal::ManageFolderPermissions {
                add_picker: None,
                ..
            }
        ));
        assert_eq!(
            app.staging.folder_role_staging_state(
                "https://contoso.sharepoint.com/sites/Sitio",
                "Documents",
                "Finance",
                "Finance Readers",
                "Leer"
            ),
            Some(true)
        );

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let final_txt = buffer_text(terminal.backend().buffer());
        assert!(final_txt.contains("[+ ALTA]"));
        assert!(final_txt.contains("Finance Readers"));
        assert!(final_txt.contains("[- BAJA]"));
    }

    #[test]
    fn test_manage_folder_permissions_preserves_order_and_selection_and_isolates_multi_role() {
        use crate::app::FolderAccessStatus;
        use crate::models::{GroupKind, SpoFolder, SpoGroup, SpoLibrary, SpoRoleDefinition};
        use crate::tui_input::handle_key_event;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::LibrariesAndFolders;
        app.focus = PaneFocus::Right;
        app.current_site = Some(SpoSite {
            title: "Sitio".to_string(),
            url: "https://contoso.sharepoint.com/sites/Sitio".to_string(),
            description: None,
            role: SiteRole::Owner,
            is_site_admin: true,
        });
        app.groups = vec![
            SpoGroup {
                id: -1,
                title: "Administradores de la colección de sitios (SCA)".to_string(),
                description: "SCA".to_string(),
                owner_title: "SharePoint".to_string(),
                kind: GroupKind::SiteCollectionAdmin,
                permission_levels: vec!["Site Admin".to_string()],
            },
            SpoGroup {
                id: 1,
                title: "Site Members".to_string(),
                description: String::new(),
                owner_title: "Owners".to_string(),
                kind: GroupKind::AssociatedMember,
                permission_levels: vec!["Edit".to_string()],
            },
            SpoGroup {
                id: 2,
                title: "Group A".to_string(),
                description: String::new(),
                owner_title: "Owners".to_string(),
                kind: GroupKind::Custom,
                permission_levels: Vec::new(),
            },
            SpoGroup {
                id: 3,
                title: "Group B".to_string(),
                description: String::new(),
                owner_title: "Owners".to_string(),
                kind: GroupKind::Custom,
                permission_levels: Vec::new(),
            },
        ];
        app.libraries = vec![SpoLibrary {
            id: "lib-1".to_string(),
            title: "Documents".to_string(),
            server_relative_url: "/sites/Sitio/Shared Documents".to_string(),
            item_count: 1,
            is_default_documents: true,
            exclude_from_offline_client: false,
            views_total: 1,
            views_hiding_shortcut: 0,
            views_hiding_sync: 0,
            shortcut_button_hidden: false,
        }];
        app.site_role_definitions = vec![
            SpoRoleDefinition {
                id: 1073741826,
                name: "Leer".to_string(),
                description: String::new(),
                role_type_kind: 2,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
            SpoRoleDefinition {
                id: 1073741827,
                name: "Editar".to_string(),
                description: String::new(),
                role_type_kind: 6,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
            SpoRoleDefinition {
                id: 1073741829,
                name: "Control total".to_string(),
                description: String::new(),
                role_type_kind: 5,
                hidden: false,
                order: 0,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
        ];
        app.folders = vec![SpoFolder {
            name: "Finance".to_string(),
            relative_path: "Finance".to_string(),
            server_relative_url: "/sites/Sitio/Shared Documents/Finance".to_string(),
            item_count: 0,
            item_id: Some(10),
            has_unique_role_assignments: true,
            role_assignments: vec![FolderPermissionEntry {
                principal_id: 1,
                principal_title: "Site Members".to_string(),
                principal_login_name: "Site Members".to_string(),
                principal_type: "SharePointGroup".to_string(),
                roles: vec!["Control total".to_string(), "Leer".to_string()],
            }],
        }];

        // Open modal -> 2 rows for Site Members (Control total, Leer)
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
        );

        // 1) Virtual SCA group is excluded from add_picker
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
        );
        if let Modal::ManageFolderPermissions {
            add_picker: Some(ref picker),
            ..
        } = app.modal
        {
            assert!(!picker
                .available_groups
                .iter()
                .any(|g| g.contains("(SCA)")));
            assert_eq!(picker.available_groups, vec!["Group A", "Group B"]);
        } else {
            panic!("expected add_picker");
        }

        // Add Group A (idx 0 in picker) -> selected_idx moves to Group A (row 2)
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let entries_snapshot = match &app.modal {
            Modal::ManageFolderPermissions {
                selected_idx,
                entries,
                ..
            } => {
                assert_eq!(*selected_idx, 2);
                entries.clone()
            }
            _ => panic!("expected ManageFolderPermissions"),
        };

        // Add Group B -> selected_idx moves to Group B (row 3)
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
        );
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        if let Modal::ManageFolderPermissions { selected_idx, .. } = app.modal {
            assert_eq!(selected_idx, 3);
        }

        // 2) Navigate up to Group A (idx 2) and change its role twice with Right arrow.
        // Group A must stay at idx 2 (in-place) and not jump below Group B.
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        let rows = app.folder_access_rows(
            "https://contoso.sharepoint.com/sites/Sitio",
            "Documents",
            "Finance",
            &entries_snapshot,
        );
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[2].principal_name, "Group A");
        assert_eq!(rows[2].effective_role, "Leer");
        assert_eq!(rows[3].principal_name, "Group B");
        assert_eq!(rows[3].effective_role, "Editar");
        if let Modal::ManageFolderPermissions { selected_idx, .. } = app.modal {
            assert_eq!(selected_idx, 2);
        }

        // 3) Multi-role isolation: move to row 0 ("Site Members", "Control total") and remove it ('d').
        // Row 1 ("Site Members", "Leer") must remain Active.
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE),
        );
        let rows_after_remove = app.folder_access_rows(
            "https://contoso.sharepoint.com/sites/Sitio",
            "Documents",
            "Finance",
            &entries_snapshot,
        );
        assert_eq!(rows_after_remove[0].status, FolderAccessStatus::Removed);
        assert_eq!(
            rows_after_remove[0].original_role.as_deref(),
            Some("Control total")
        );
        assert_eq!(rows_after_remove[1].status, FolderAccessStatus::Active);
        assert_eq!(
            rows_after_remove[1].original_role.as_deref(),
            Some("Leer")
        );
    }

    #[test]
    fn test_site_info_storage_navigation_style() {
        use crate::app::AsyncEvent;
        use crate::models::{SiteStorageMetrics, StorageMetricEntry};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::SiteInfo;
        app.focus = PaneFocus::Right;
        app.info_section = InfoSection::StorageMetrics;
        app.current_site = Some(SpoSite {
            title: "Obra Norte".to_string(),
            url: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        // Site root storage metrics
        app.handle_async_event(AsyncEvent::StorageMetricsLoaded {
            metrics: SiteStorageMetrics {
                site_url: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
                scope_label: "Sitio completo / Full Site".to_string(),
                library_title: None,
                relative_path: String::new(),
                storage_used_bytes: Some(1024 * 1024 * 100),
                storage_quota_bytes: Some(1024 * 1024 * 1024),
                storage_percentage_used: Some(10.0),
                recycle_bin_bytes: Some(1024 * 512),
                recycle_bin_item_count: Some(2),
                current_scope_total_bytes: 1024 * 1024 * 100,
                entries: vec![StorageMetricEntry {
                    name: "Documentos".to_string(),
                    server_relative_url: "/sites/ObraNorte/Shared Documents".to_string(),
                    relative_path: String::new(),
                    is_library: true,
                    total_size_bytes: 1024 * 1024 * 100,
                    file_stream_size_bytes: 1024 * 1024 * 80,
                    version_overhead_bytes: 1024 * 1024 * 20,
                    total_file_count: 15,
                    percent_of_parent: 100.0,
                    last_modified: None,
                }],
                warnings: Vec::new(),
            },
            select_entry_name: None,
        });
        assert!(!app.is_in_storage_sublevel());
        assert_eq!(app.info_storage_row_count(), 1);

        let backend = TestBackend::new(110, 32);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let root_txt = buffer_text(terminal.backend().buffer());
        assert!(root_txt.contains("[Raíz]"));
        assert!(root_txt.contains("Obra Norte"));
        assert!(root_txt.contains("Documentos"));
        assert!(!root_txt.contains("↑ Subir"));

        // Subfolder storage metrics
        app.handle_async_event(AsyncEvent::StorageMetricsLoaded {
            metrics: SiteStorageMetrics {
                site_url: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
                scope_label: "Documentos/01_Planos".to_string(),
                library_title: Some("Documentos".to_string()),
                relative_path: "01_Planos".to_string(),
                storage_used_bytes: Some(1024 * 1024 * 100),
                storage_quota_bytes: Some(1024 * 1024 * 1024),
                storage_percentage_used: Some(10.0),
                recycle_bin_bytes: None,
                recycle_bin_item_count: None,
                current_scope_total_bytes: 1024 * 1024 * 50,
                entries: vec![StorageMetricEntry {
                    name: "2026".to_string(),
                    server_relative_url: "/sites/ObraNorte/Shared Documents/01_Planos/2026"
                        .to_string(),
                    relative_path: "01_Planos/2026".to_string(),
                    is_library: false,
                    total_size_bytes: 1024 * 1024 * 50,
                    file_stream_size_bytes: 1024 * 1024 * 40,
                    version_overhead_bytes: 1024 * 1024 * 10,
                    total_file_count: 8,
                    percent_of_parent: 100.0,
                    last_modified: None,
                }],
                warnings: Vec::new(),
            },
            select_entry_name: None,
        });
        assert!(app.is_in_storage_sublevel());
        assert_eq!(app.info_storage_row_count(), 2);

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let sub_txt = buffer_text(terminal.backend().buffer());
        assert!(sub_txt.contains("[Nivel 2]"));
        assert!(sub_txt.contains("Obra Norte / Documentos / 01_Planos"));
        assert!(sub_txt.contains(".."));
        assert!(sub_txt.contains("↑ Subir"));
        assert!(sub_txt.contains("2026"));

        // Returning up restores selection on "01_Planos" (+1 for parent row)
        app.handle_async_event(AsyncEvent::StorageMetricsLoaded {
            metrics: SiteStorageMetrics {
                site_url: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
                scope_label: "Documentos".to_string(),
                library_title: Some("Documentos".to_string()),
                relative_path: String::new(),
                storage_used_bytes: None,
                storage_quota_bytes: None,
                storage_percentage_used: None,
                recycle_bin_bytes: None,
                recycle_bin_item_count: None,
                current_scope_total_bytes: 1024 * 1024 * 100,
                entries: vec![
                    StorageMetricEntry {
                        name: "00_General".to_string(),
                        server_relative_url: "/sites/ObraNorte/Shared Documents/00_General"
                            .to_string(),
                        relative_path: "00_General".to_string(),
                        is_library: false,
                        total_size_bytes: 1024 * 1024 * 50,
                        file_stream_size_bytes: 1024 * 1024 * 50,
                        version_overhead_bytes: 0,
                        total_file_count: 4,
                        percent_of_parent: 50.0,
                        last_modified: None,
                    },
                    StorageMetricEntry {
                        name: "01_Planos".to_string(),
                        server_relative_url: "/sites/ObraNorte/Shared Documents/01_Planos"
                            .to_string(),
                        relative_path: "01_Planos".to_string(),
                        is_library: false,
                        total_size_bytes: 1024 * 1024 * 50,
                        file_stream_size_bytes: 1024 * 1024 * 40,
                        version_overhead_bytes: 1024 * 1024 * 10,
                        total_file_count: 8,
                        percent_of_parent: 50.0,
                        last_modified: None,
                    },
                ],
                warnings: Vec::new(),
            },
            select_entry_name: Some("01_Planos".to_string()),
        });
        assert_eq!(app.info_storage_selected_idx, 2);
    }

    #[test]
    fn test_site_info_check_permissions_scrollbar_and_scroll() {
        use crate::app::AsyncEvent;
        use crate::models::{PermissionSource, UserEffectivePermissionsReport};
        use crate::tui_input::handle_key_event;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::SiteInfo;
        app.focus = PaneFocus::Right;
        app.info_section = InfoSection::CheckPermissions;
        app.current_site = Some(SpoSite {
            title: "Obra Norte".to_string(),
            url: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        let perms: Vec<String> = (1..=20).map(|i| format!("PermissionKind_{}", i)).collect();
        app.handle_async_event(AsyncEvent::UserPermissionsChecked(
            UserEffectivePermissionsReport {
                site_url: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
                scope_kind: "Site".to_string(),
                scope_target: "https://contoso.sharepoint.com/sites/ObraNorte".to_string(),
                has_unique_role_assignments: None,
                user_title: "Ana García".to_string(),
                user_email: "ana@contoso.com".to_string(),
                user_login_name: "i:0#.f|membership|ana@contoso.com".to_string(),
                is_site_admin: false,
                has_any_access: true,
                effective_level_summary: "Full Control".to_string(),
                effective_permissions: perms,
                permission_mask_high: 1,
                permission_mask_low: 2,
                sources: vec![PermissionSource {
                    source_type: "SharePointGroup".to_string(),
                    source_name: "Obra Norte Owners".to_string(),
                    roles: vec!["Full Control".to_string()],
                }],
                other_user_groups: vec!["PRECONSTRUCCION-RW".to_string()],
                notes: Vec::new(),
                folder_scan_mode: None,
                accessible_folders: Vec::new(),
            },
        ));
        assert_eq!(app.scroll.info_perms.get(), 0);

        let backend = TestBackend::new(100, 22);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let top_txt = buffer_text(terminal.backend().buffer());
        assert!(top_txt.contains("▲"));
        assert!(top_txt.contains("▼"));
        assert!(top_txt.contains("Ana García"));
        assert!(!top_txt.contains("PermissionKind_20"));

        // Scroll down a bit to see other_user_groups
        for _ in 0..6 {
            handle_key_event(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        }
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let mid_txt = buffer_text(terminal.backend().buffer());
        assert!(mid_txt.contains("PRECONSTRUCCION-RW"));

        // Scroll to bottom with End
        handle_key_event(&mut app, KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let bottom_txt = buffer_text(terminal.backend().buffer());
        assert!(app.scroll.info_perms.get() > 0);
        assert!(bottom_txt.contains("PermissionKind_20"));

        // Scroll back to top with Home
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        assert_eq!(app.scroll.info_perms.get(), 0);
    }

    #[test]
    fn test_tab_otros_recycle_bin_navigation_filtering_and_restore_modal() {
        use crate::app::{AsyncEvent, RecycleBinSortBy, RecycleBinStageFilter, RecycleBinTypeFilter};
        use crate::models::{RecycleBinItem, RecycleBinReport};
        use crate::tui_input::handle_key_event;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::SiteInfo;
        app.focus = PaneFocus::Right;
        app.info_section = InfoSection::RecycleBin;
        app.current_site = Some(SpoSite {
            title: "C4003E Amazon".to_string(),
            url: "https://contoso.sharepoint.com/sites/DemoSite".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        app.handle_async_event(AsyncEvent::RecycleBinLoaded(RecycleBinReport {
            site_url: "https://contoso.sharepoint.com/sites/DemoSite".to_string(),
            scope: "Site".to_string(),
            total_items: 2,
            total_size_bytes: 2048,
            first_stage_count: 1,
            second_stage_count: 1,
            items: vec![
                RecycleBinItem {
                    id: "11111111-1111-1111-1111-111111111111".to_string(),
                    title: "CarpetaBorrada".to_string(),
                    leaf_name: "CarpetaBorrada".to_string(),
                    dir_name: "sites/C4003E/Documentos compartidos/PRECONSTRUCCION".to_string(),
                    item_type: 5,
                    item_type_label: "Folder".to_string(),
                    is_folder: true,
                    item_state: 1,
                    size_bytes: 0,
                    deleted_date: "2026-12-01T10:00:00Z".to_string(),
                    deleted_by_name: "Aranda Cordoba, Hector".to_string(),
                    deleted_by_email: "alice@contoso.com".to_string(),
                    author_name: "Aranda Cordoba, Hector".to_string(),
                },
                RecycleBinItem {
                    id: "22222222-2222-2222-2222-222222222222".to_string(),
                    title: "Presupuesto.xlsx".to_string(),
                    leaf_name: "Presupuesto.xlsx".to_string(),
                    dir_name: "sites/C4003E/Documentos compartidos/COMPRAS".to_string(),
                    item_type: 1,
                    item_type_label: "File".to_string(),
                    is_folder: false,
                    item_state: 2,
                    size_bytes: 2048,
                    deleted_date: "2026-12-01T11:00:00Z".to_string(),
                    deleted_by_name: "Novella".to_string(),
                    deleted_by_email: "bob@contoso.com".to_string(),
                    author_name: "Novella".to_string(),
                },
            ],
        }));

        let backend = TestBackend::new(160, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let txt = buffer_text(terminal.backend().buffer());
        assert!(txt.contains("[4] Otros"));
        assert!(txt.contains("[5] Cola Staging"));
        assert!(txt.contains("Otras opciones"));
        assert!(txt.contains("3. Papelera de reciclaje"));
        assert!(txt.contains("CarpetaBorrada"));
        assert!(txt.contains("Presupuesto.xlsx"));

        // Verify sorting: default DeletedDate desc -> Presupuesto.xlsx (11:00) then CarpetaBorrada (10:00)
        assert_eq!(app.info_recycle_bin_sort_by, RecycleBinSortBy::DeletedDate);
        assert_eq!(app.filtered_recycle_bin_items()[0].leaf_name, "Presupuesto.xlsx");

        // 'o' -> Name asc -> CarpetaBorrada then Presupuesto.xlsx
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_sort_by, RecycleBinSortBy::Name);
        assert!(!app.info_recycle_bin_sort_desc);
        assert_eq!(app.filtered_recycle_bin_items()[0].leaf_name, "CarpetaBorrada");

        // 'd' -> reverse to Name desc -> Presupuesto.xlsx first
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert!(app.info_recycle_bin_sort_desc);
        assert_eq!(app.filtered_recycle_bin_items()[0].leaf_name, "Presupuesto.xlsx");

        // 'o' -> Size desc -> Presupuesto.xlsx (2048) first
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_sort_by, RecycleBinSortBy::Size);
        assert!(app.info_recycle_bin_sort_desc);
        assert_eq!(app.filtered_recycle_bin_items()[0].leaf_name, "Presupuesto.xlsx");

        // 'o' -> Location asc -> COMPRAS before PRECONSTRUCCION -> Presupuesto.xlsx first
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_sort_by, RecycleBinSortBy::Location);
        assert!(!app.info_recycle_bin_sort_desc);
        assert_eq!(app.filtered_recycle_bin_items()[0].leaf_name, "Presupuesto.xlsx");

        // 'o' -> back to DeletedDate desc
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_sort_by, RecycleBinSortBy::DeletedDate);

        // Cycle stage filter ('s') -> FirstStage
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_stage_filter, RecycleBinStageFilter::FirstStage);
        assert_eq!(app.filtered_recycle_bin_items().len(), 1);

        // Cycle back to All ('s', 's') and test type filter ('t') -> Folders
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_stage_filter, RecycleBinStageFilter::All);

        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('t'), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_type_filter, RecycleBinTypeFilter::Folders);
        assert_eq!(app.filtered_recycle_bin_items().len(), 1);
        assert_eq!(app.filtered_recycle_bin_items()[0].leaf_name, "CarpetaBorrada");

        // Mark item with Space and press R to open ConfirmRestoreRecycleBin modal
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
        assert_eq!(app.info_recycle_bin_marked.len(), 1);
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('R'), KeyModifiers::NONE));
        assert!(matches!(app.modal, Modal::ConfirmRestoreRecycleBin { .. }));

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_txt = buffer_text(terminal.backend().buffer());
        assert!(modal_txt.contains("Restaurar de la Papelera de Reciclaje"));
        assert!(modal_txt.contains("CarpetaBorrada"));

        // Cancel with Esc
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(app.modal, Modal::None));

        // Verify Tab 5 = StagingAndHistory and Tab 4 = SiteInfo ("Otros")
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE));
        assert_eq!(app.tab, WorkspaceTab::StagingAndHistory);
        handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
        assert_eq!(app.tab, WorkspaceTab::SiteInfo);
    }

    #[test]
    fn test_clone_execution_log_modal_rendering() {
        use crate::clone_log::{CloneExecutionState, ExecutionProgressEvent};
        use crate::models::StagingOp;
        use crate::staging::{ExecutedOpSummary, ExecutionReport};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::CloneSite;
        app.current_site = Some(SpoSite {
            title: "Destino".to_string(),
            url: "https://contoso.sharepoint.com/sites/Destino".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        let ops = vec![
            StagingOp::CreateLibrary {
                site_url: "https://contoso.sharepoint.com/sites/Destino".to_string(),
                library_title: "Planos".to_string(),
                description: "Clonada".to_string(),
            },
            StagingOp::CreateFolder {
                site_url: "https://contoso.sharepoint.com/sites/Destino".to_string(),
                library_title: "Planos".to_string(),
                relative_folder_path: "01_Obra".to_string(),
            },
            StagingOp::CreateGroup {
                site_url: "https://contoso.sharepoint.com/sites/Destino".to_string(),
                group_title: "Lectores".to_string(),
                description: String::new(),
            },
        ];

        let mut exec = CloneExecutionState::new(
            "https://contoso.sharepoint.com/sites/Origen".to_string(),
            "https://contoso.sharepoint.com/sites/Destino".to_string(),
            "Destino".to_string(),
            "admin@contoso.com".to_string(),
            None,
            &ops,
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::TransactionStarted {
                transaction_id: 99,
                total_ops: 3,
            },
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::StepStarted {
                seq_order: 1,
                total_ops: 3,
                op_type: "CREATE_LIBRARY".to_string(),
                label: ops[0].label_for(Lang::Es),
            },
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::StepExecuted {
                seq_order: 1,
                total_ops: 3,
                succeeded: true,
                duration_ms: 95,
                detail: None,
                error: None,
            },
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::StepVerified {
                seq_order: 1,
                total_ops: 3,
                verified: true,
                detail: "Biblioteca 'Planos' confirmada en destino".to_string(),
                duration_ms: 40,
            },
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::StepStarted {
                seq_order: 2,
                total_ops: 3,
                op_type: "CREATE_FOLDER".to_string(),
                label: ops[1].label_for(Lang::Es),
            },
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::StepExecuted {
                seq_order: 2,
                total_ops: 3,
                succeeded: true,
                duration_ms: 60,
                detail: None,
                error: None,
            },
            Lang::Es,
        );
        exec.apply_progress_event(
            ExecutionProgressEvent::StepVerifying {
                seq_order: 2,
                total_ops: 3,
            },
            Lang::Es,
        );

        app.clone_exec = Some(exec);
        app.modal = Modal::CloneExecutionLog;
        app.busy_message = None;

        // 1. Live running state (Es)
        let backend = TestBackend::new(130, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let live_txt = buffer_text(terminal.backend().buffer());
        assert!(
            !live_txt.contains("PROCESANDO"),
            "should not show PROCESANDO footer while clone log modal is active:\n{live_txt}"
        );
        assert!(
            live_txt.contains("EN VIVO"),
            "expected live clone window title:\n{live_txt}"
        );
        assert!(
            live_txt.contains("1/3 pasos completados"),
            "expected progress gauge text:\n{live_txt}"
        );
        assert!(
            live_txt.contains("[VERIFICANDO]"),
            "expected active verifying step:\n{live_txt}"
        );

        // 2. Finish step 2 (verify failed) & step 3 (failed), plus exported path banner
        if let Some(ref mut e) = app.clone_exec {
            e.apply_progress_event(
                ExecutionProgressEvent::StepVerified {
                    seq_order: 2,
                    total_ops: 3,
                    verified: false,
                    detail: "No existe carpeta destino".to_string(),
                    duration_ms: 1500,
                },
                Lang::Es,
            );
            e.apply_progress_event(
                ExecutionProgressEvent::StepStarted {
                    seq_order: 3,
                    total_ops: 3,
                    op_type: "CREATE_GROUP".to_string(),
                    label: ops[2].label_for(Lang::Es),
                },
                Lang::Es,
            );
            e.apply_progress_event(
                ExecutionProgressEvent::StepExecuted {
                    seq_order: 3,
                    total_ops: 3,
                    succeeded: false,
                    duration_ms: 25,
                    detail: None,
                    error: Some("403 Forbidden".to_string()),
                },
                Lang::Es,
            );
            let report = ExecutionReport {
                status: "PARTIAL".to_string(),
                dry_run: false,
                transaction_id: Some(99),
                site_url: "https://contoso.sharepoint.com/sites/Destino".to_string(),
                summary: "partial".to_string(),
                total_duration_ms: Some(1250),
                operations: vec![ExecutedOpSummary {
                    op_id: Some(1),
                    seq_order: 1,
                    op_type: "CREATE_LIBRARY".to_string(),
                    target: ops[0].label_for(Lang::Es),
                    status: "APPLIED".to_string(),
                    error: None,
                    verified: Some(true),
                    verification_detail: Some("OK".to_string()),
                }],
            };
            e.mark_finished(&report, Lang::Es);
            e.exported_path = Some("./spoiberia-clone-test.log".to_string());
        }

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let done_txt = buffer_text(terminal.backend().buffer());
        assert!(
            done_txt.contains("[e] Exportar log (.log)"),
            "expected export shortcut when finished:\n{done_txt}"
        );
        assert!(
            done_txt.contains("Log exportado en: ./spoiberia-clone-test.log"),
            "expected exported path banner:\n{done_txt}"
        );
        assert!(
            done_txt.contains("VERIFICADO OK"),
            "expected verified OK badge:\n{done_txt}"
        );
        assert!(
            done_txt.contains("VERIF. FALLIDA"),
            "expected verify failed badge:\n{done_txt}"
        );

        // 3. Compact 80x24 + English rendering
        app.lang = Lang::En;
        terminal.backend_mut().resize(80, 24);
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let en_txt = buffer_text(terminal.backend().buffer());
        assert!(
            en_txt.contains("Export log (.log)"),
            "expected English export prompt:\n{en_txt}"
        );
    }

    #[test]
    fn test_foreground_emphasis_and_modal_backdrop_dimming() {
        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::GroupsAndUsers;
        app.focus = PaneFocus::Left;
        app.current_site = Some(SpoSite {
            title: "Obra 1".to_string(),
            url: "https://contoso.sharepoint.com/sites/Obra1".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        let backend = TestBackend::new(120, 26);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        // Header (y=0..3) and Site Modules bar (y=3..6); split panes start at y=6.
        // Left pane (x=0, y=6) is focused -> thick corner in Cyan.
        assert_eq!(buf[(0, 6)].symbol(), "┏");
        assert_eq!(buf[(0, 6)].fg, Color::Cyan);
        assert!(buf[(0, 6)].modifier.contains(Modifier::BOLD));

        // Right pane (38% of 120 = 45, so right pane starts around x=45..46) is inactive -> rounded corner in DarkGray.
        let right_x = (0..120)
            .find(|&x| x > 0 && buf[(x, 6)].symbol() == "╭")
            .expect("expected rounded top-left corner for inactive right pane");
        assert_eq!(buf[(right_x, 6)].fg, Color::DarkGray);

        // Now open a modal and verify background dimming + thick modal border without DIM.
        app.modal = Modal::Help;
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_buf = terminal.backend().buffer();

        // Background cell (0, 0) is dimmed.
        assert_eq!(modal_buf[(0, 0)].fg, Color::DarkGray);
        assert!(modal_buf[(0, 0)].modifier.contains(Modifier::DIM));

        // Modal centered_rect(78, 88, 120x26): top-left corner of modal should be thick '┏' without DIM.
        let modal_area = centered_rect(78, 88, modal_buf.area);
        let corner = &modal_buf[(modal_area.x, modal_area.y)];
        assert_eq!(corner.symbol(), "┏");
        assert_eq!(corner.fg, Color::Yellow);
        assert!(corner.modifier.contains(Modifier::BOLD));
        assert!(!corner.modifier.contains(Modifier::DIM));
    }

    #[test]
    fn test_tab_otros_role_definitions_and_edit_modal() {
        use crate::models::SpoRoleDefinition;

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::SiteInfo;
        app.focus = PaneFocus::Right;
        app.info_section = InfoSection::RoleDefinitions;
        app.current_site = Some(SpoSite {
            title: "Sitio Roles".to_string(),
            url: "https://contoso.sharepoint.com/sites/Roles".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.site_role_definitions = vec![SpoRoleDefinition {
            id: 2001,
            name: "Colaborar sin borrar".to_string(),
            description: "Sin borrado".to_string(),
            role_type_kind: 0,
            hidden: false,
            order: 128,
            base_permissions_high: 0,
            base_permissions_low: 7,
        }];

        let backend = TestBackend::new(120, 32);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let text = buffer_text(terminal.backend().buffer());
        assert!(text.contains("Colaborar sin borrar"));
        assert!(text.contains("[Custom]"));
        assert!(text.contains("ViewListItems"));

        app.modal = Modal::EditRoleDefinition {
            is_new: true,
            role_def_id: None,
            original_name: String::new(),
            name: "Mi Rol".to_string(),
            description: "Desc".to_string(),
            order: 128,
            high: 0,
            low: 1,
            cursor: 0,
            editing_field: None,
        };
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_text = buffer_text(terminal.backend().buffer());
        assert!(modal_text.contains("Mi Rol"));
        assert!(modal_text.contains("[x] ViewListItems"));
    }

    #[test]
    fn test_library_root_permissions_modal_and_staging() {
        use crate::models::{FolderAncestorInfo, FolderPermissionEntry, SpoLibrary, StagingOp};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::LibrariesAndFolders;
        app.focus = PaneFocus::Left;
        app.current_site = Some(SpoSite {
            title: "Sitio Libs".to_string(),
            url: "https://contoso.sharepoint.com/sites/Libs".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.libraries = vec![SpoLibrary {
            id: "11111111-1111-1111-1111-111111111111".to_string(),
            title: "Documentos".to_string(),
            server_relative_url: "/sites/Libs/Shared Documents".to_string(),
            item_count: 10,
            is_default_documents: true,
            exclude_from_offline_client: false,
            views_total: 1,
            views_hiding_shortcut: 0,
            views_hiding_sync: 0,
            shortcut_button_hidden: false,
        }];
        app.folder_ancestors = vec![FolderAncestorInfo {
            name: "Documentos".to_string(),
            relative_path: String::new(),
            server_relative_url: "/sites/Libs/Shared Documents".to_string(),
            has_unique_role_assignments: false,
            role_assignments: vec![FolderPermissionEntry {
                principal_id: 5,
                principal_title: "Sitio Libs Members".to_string(),
                principal_login_name: "Sitio Libs Members".to_string(),
                principal_type: "SharePointGroup".to_string(),
                roles: vec!["Edit".to_string()],
            }],
        }];

        app.open_manage_folder_permissions_modal();
        assert!(matches!(
            app.modal,
            Modal::ManageFolderPermissions {
                ref library_title,
                ref relative_folder_path,
                target_has_unique_roles: false,
                ..
            } if library_title == "Documentos" && relative_folder_path.is_empty()
        ));

        let rows = app.folder_access_rows(
            "https://contoso.sharepoint.com/sites/Libs",
            "Documentos",
            "",
            &[(
                "Sitio Libs Members".to_string(),
                "SharePointGroup".to_string(),
                "Edit".to_string(),
            )],
        );
        assert_eq!(rows.len(), 1);
        app.stage_folder_group_role_change(
            "Documentos",
            "",
            false,
            "Sitio Libs Members",
            "SharePointGroup",
            Some("Edit"),
            None,
            "Read",
        );
        assert!(app
            .staging
            .ops
            .iter()
            .any(|op| matches!(op, StagingOp::BreakLibraryInheritance { library_title, .. } if library_title == "Documentos")));
        assert!(app
            .staging
            .ops
            .iter()
            .any(|op| matches!(op, StagingOp::RemoveLibraryRole { library_title, role_name, .. } if library_title == "Documentos" && role_name == "Edit")));
        assert!(app
            .staging
            .ops
            .iter()
            .any(|op| matches!(op, StagingOp::AssignLibraryRole { library_title, role_name, .. } if library_title == "Documentos" && role_name == "Read")));
    }

    #[test]
    fn test_clone_planning_progress_modal_rendering() {
        use crate::clone_log::{ClonePlanProgressEvent, ClonePlanningState};
        use crate::models::{CloneConfig, CloneMode};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::CloneSite;
        app.current_site = Some(SpoSite {
            title: "Target".to_string(),
            url: "https://contoso.sharepoint.com/sites/Target".to_string(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });

        let cfg = CloneConfig {
            source_site_url: "https://contoso.sharepoint.com/sites/Source".to_string(),
            target_site_url: "https://contoso.sharepoint.com/sites/Target".to_string(),
            libraries_filter: None,
            target_base_folder: String::new(),
            include_groups: true,
            include_files: true,
            include_unique_permissions: true,
            include_homepage: false,
            overwrite: false,
            note: None,
            mode: CloneMode::Additive,
            current_actor_upn: None,
        };
        let mut plan_state = ClonePlanningState::new(&cfg, None);
        plan_state.apply_event(
            ClonePlanProgressEvent::PhaseCompleted {
                key: "metadata",
                detail_es: "Origen: 3 grupo(s), 2 biblioteca(s)".to_string(),
                detail_en: "Source: 3 group(s), 2 library(ies)".to_string(),
                ops_total: 0,
                destructive_total: 0,
                duration_ms: 210,
            },
            Lang::Es,
        );
        plan_state.apply_event(
            ClonePlanProgressEvent::PhaseStarted {
                key: "libraries",
                detail_es: "[1/2] Biblioteca 'Documentos' — escaneando permisos únicos...".to_string(),
                detail_en: "[1/2] Library 'Documents' — scanning unique permissions...".to_string(),
                ops_total: 7,
                destructive_total: 0,
            },
            Lang::Es,
        );

        app.clone_plan_state = Some(plan_state);
        app.modal = Modal::ClonePlanningProgress;
        app.busy_message = None;

        let backend = TestBackend::new(130, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let es_txt = buffer_text(terminal.backend().buffer());
        assert!(!es_txt.contains("PROCESANDO"));
        assert!(es_txt.contains("Planificando Clonado SharePoint (EN VIVO)"));
        assert!(es_txt.contains("1/4 fases completadas"));
        assert!(
            es_txt.contains("7 operación(es) encolada(s)"),
            "missing queued ops count in:\n{es_txt}"
        );
        assert!(es_txt.contains("Documentos"));

        app.lang = Lang::En;
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let en_txt = buffer_text(terminal.backend().buffer());
        assert!(!en_txt.contains("PROCESSING"));
        assert!(en_txt.contains("Planning SharePoint Clone (LIVE)"));
        assert!(en_txt.contains("1/4 phases completed"));
        assert!(en_txt.contains("7 operation(s) queued"));
    }

    #[test]
    fn test_site_control_menu_members_manage_lists_toggle_and_rendering() {
        use crate::models::{GroupKind, SpoGroup};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::GroupsAndUsers;
        let site_url = "https://contoso.sharepoint.com/sites/Target".to_string();
        app.current_site = Some(SpoSite {
            title: "Target".to_string(),
            url: site_url.clone(),
            description: None,
            role: SiteRole::SiteAdmin,
            is_site_admin: true,
        });
        app.groups = vec![
            SpoGroup {
                id: 5,
                title: "Integrantes de Target".to_string(),
                description: String::new(),
                owner_title: "Propietarios".to_string(),
                kind: GroupKind::AssociatedMember,
                permission_levels: vec!["Editar".to_string()],
            },
            SpoGroup {
                id: 390,
                title: "01-RW".to_string(),
                description: String::new(),
                owner_title: "Propietarios".to_string(),
                kind: GroupKind::Custom,
                permission_levels: vec!["Edit".to_string()],
            },
            SpoGroup {
                id: 392,
                title: "02-RW".to_string(),
                description: String::new(),
                owner_title: "Propietarios".to_string(),
                kind: GroupKind::Custom,
                permission_levels: vec!["Design".to_string()],
            },
            SpoGroup {
                id: 999,
                title: "CustomAdmins".to_string(),
                description: String::new(),
                owner_title: "Propietarios".to_string(),
                kind: GroupKind::Custom,
                permission_levels: vec!["Full Control".to_string()],
            },
        ];

        assert_eq!(app.effective_site_members_can_manage_lists(), Some(true));
        assert_eq!(app.unrestricted_non_owner_groups_summary(), (true, 2));
        app.modal = Modal::SyncControlMenu {
            scope: crate::app::SyncMenuScope::SiteAndLibraries,
            selected_idx: 3,
        };

        let backend = TestBackend::new(130, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let es_txt = buffer_text(terminal.backend().buffer());
        assert!(es_txt.contains("[4] Crear/gestionar bibliotecas por Integrantes"));
        assert!(es_txt.contains("Activo (+2 grp)"));
        assert!(es_txt.contains("[5] Todos"));

        app.lang = Lang::En;
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let en_txt = buffer_text(terminal.backend().buffer());
        assert!(en_txt.contains("[4] Members create/manage libraries"));
        assert!(en_txt.contains("Active (+2 grp)"));
        assert!(en_txt.contains("[5] All"));

        app.toggle_site_members_manage_lists();
        assert_eq!(app.effective_site_members_can_manage_lists(), Some(false));
        assert!(app.site_members_manage_lists_staged());
        // 2 ops for Integrantes + 2 ops for 01-RW + 2 ops for 02-RW (CustomAdmins untouched)
        assert_eq!(app.staging.ops.len(), 6);
        assert!(!app.staging.ops.iter().any(|op| {
            matches!(
                op,
                crate::models::StagingOp::RemoveSiteRole { group_title, .. }
                    if group_title == "CustomAdmins"
            )
        }));

        // Toggling again neutralizes all staged ops cleanly
        app.toggle_site_members_manage_lists();
        assert_eq!(app.effective_site_members_can_manage_lists(), Some(true));
        assert!(!app.site_members_manage_lists_staged());
        assert!(app.staging.is_empty());
    }

    #[test]
    fn test_delete_custom_group_modal_and_default_group_protection() {
        use crate::models::{GroupKind, SpoGroup};
        use crossterm::event::{KeyCode, KeyEvent};

        let mut app = make_test_app();
        app.screen = Screen::SiteWorkspace;
        app.tab = WorkspaceTab::GroupsAndUsers;
        app.focus = PaneFocus::Left;
        app.current_site = Some(SpoSite {
            title: "Obra 1".to_string(),
            url: "https://contoso.sharepoint.com/sites/Obra1".to_string(),
            description: None,
            role: SiteRole::Owner,
            is_site_admin: true,
        });
        app.groups = vec![
            SpoGroup {
                id: 3,
                title: "Propietarios de Obra 1".to_string(),
                description: String::new(),
                owner_title: String::new(),
                kind: GroupKind::AssociatedOwner,
                permission_levels: vec!["Full Control".to_string()],
            },
            SpoGroup {
                id: 12,
                title: "Custom_Subcontratas".to_string(),
                description: String::new(),
                owner_title: String::new(),
                kind: GroupKind::Custom,
                permission_levels: vec!["Contribute".to_string()],
            },
        ];

        // 1. Non-custom group is protected
        app.selected_group_idx = 0;
        crate::tui_input::handle_key_event(&mut app, KeyEvent::from(KeyCode::Char('d')));
        assert!(matches!(app.modal, Modal::None));
        assert!(app.status_toast.as_ref().is_some_and(|(_, is_err)| *is_err));
        assert!(app.staging.is_empty());

        // 2. Custom group opens confirmation modal, renders cleanly, and queues DeleteGroup on Enter
        app.selected_group_idx = 1;
        crate::tui_input::handle_key_event(&mut app, KeyEvent::from(KeyCode::Char('d')));
        assert!(matches!(
            app.modal,
            Modal::ConfirmDeleteGroup { group_id: 12, .. }
        ));

        let backend = TestBackend::new(110, 34);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let modal_txt = buffer_text(terminal.backend().buffer());
        assert!(modal_txt.contains("Custom_Subcontratas"));

        crate::tui_input::handle_key_event(&mut app, KeyEvent::from(KeyCode::Enter));
        assert!(matches!(app.modal, Modal::None));
        assert_eq!(app.staging.ops.len(), 1);
        assert!(app
            .staging
            .has_pending_group_delete("https://contoso.sharepoint.com/sites/Obra1", 12));

        // 3. Re-confirming does not duplicate DeleteGroup in staging
        crate::tui_input::handle_key_event(&mut app, KeyEvent::from(KeyCode::Char('d')));
        crate::tui_input::handle_key_event(&mut app, KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.staging.ops.len(), 1);

        // 4. Group row displays [BORRAR] badge
        terminal.draw(|f| draw_ui(f, &app)).unwrap();
        let ws_txt = buffer_text(terminal.backend().buffer());
        assert!(ws_txt.contains("[BORRAR]"));
    }
}
