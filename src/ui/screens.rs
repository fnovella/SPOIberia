use super::widgets::{render_scrollable_list, render_scrollable_paragraph, render_scrollable_table};
use crate::app::{
    App, InfoSection, PaneFocus, RecycleBinSortBy, RecycleBinStageFilter, RecycleBinTypeFilter,
    WorkspaceTab,
};
use crate::i18n::Lang;
use crate::models::{format_bytes, FolderPermissionEntry, GroupKind, SiteRole};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Row, Table, Tabs, Wrap},
    Frame,
};

fn pane_block<'a>(title: impl Into<Line<'a>>, focused: bool) -> Block<'a> {
    let (border_type, border_style) = if focused {
        (
            BorderType::Thick,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        (BorderType::Rounded, Style::default().fg(Color::DarkGray))
    };
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(border_type)
        .border_style(border_style)
}

pub(super) fn draw_auth_screen(f: &mut Frame<'_>, app: &App, area: Rect) {
    let lang = app.lang;
    let block = pane_block(
        lang.tr(
            " Autenticación Microsoft 365 (Entra ID OAuth2) ",
            " Microsoft 365 Authentication (Entra ID OAuth2) ",
        ),
        true,
    );

    let email_display = if app.login_email_input.is_empty() {
        Span::styled(
            lang.tr("usuario@dominio.com█", "user@domain.com█"),
            Style::default().fg(Color::DarkGray),
        )
    } else {
        Span::styled(
            format!("{}█", app.login_email_input),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
    };

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "Bienvenido a SPOIberia — Gestión de Autorizaciones, Carpetas y Clonado en SharePoint Online",
                "Welcome to SPOIberia — SharePoint Online Permissions, Provisioning & Site Cloning",
            ),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(lang.tr(
            "Introduce tu correo corporativo M365 (para detectar automáticamente el tenant):",
            "Enter your M365 corporate email (to auto-detect your tenant):",
        )),
        Line::from(vec![
            Span::styled(
                lang.tr("  Correo / Dominio / Tenant: [ ", "  Email / Domain / Tenant: [ "),
                Style::default().fg(Color::Cyan),
            ),
            email_display,
            Span::styled(" ]", Style::default().fg(Color::Cyan)),
        ]),
        Line::from(""),
        Line::from(lang.tr(
            "Selecciona un método de inicio de sesión nativo contra Microsoft Entra ID:",
            "Choose a native Microsoft Entra ID sign-in method:",
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  [    Enter    ] ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw(lang.tr(
                "Iniciar sesión interactivo en el navegador (OAuth2 + PKCE)",
                "Interactive browser sign-in (OAuth2 + PKCE)",
            )),
        ]),
        Line::from(vec![
            Span::styled("  [ F2 / Ctrl+D ] ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::raw(lang.tr(
                "Iniciar sesión mediante Código de Dispositivo (Device Code Flow)",
                "Sign in using Device Code Flow",
            )),
        ]),
        Line::from(vec![
            Span::styled("  [     Esc     ] ", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
            Span::raw(lang.tr("Salir", "Quit")),
        ]),
    ];

    if let Some(ref prompt) = app.device_code_prompt {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            lang.tr(
                "─── CÓDIGO DE DISPOSITIVO ACTIVO ───",
                "─── ACTIVE DEVICE CODE ───",
            ),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(match lang {
            Lang::Es => format!("1. Abre en tu navegador: {}", prompt.verification_uri),
            Lang::En => format!("1. Open in your browser: {}", prompt.verification_uri),
        }));
        lines.push(Line::from(vec![
            Span::raw(lang.tr("2. Introduce el código:  ", "2. Enter the code:     ")),
            Span::styled(
                &prompt.user_code,
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
    }

    let p = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .block(block)
        .wrap(Wrap { trim: true });
    f.render_widget(p, area);
}

pub(super) fn draw_site_selector(f: &mut Frame<'_>, app: &App, area: Rect) {
    let lang = app.lang;
    let filtered = app.filtered_sites();
    let filter_info = if app.site_filter.is_empty() {
        String::new()
    } else {
        match lang {
            Lang::Es => format!(" [Filtro: '{}']", app.site_filter),
            Lang::En => format!(" [Filter: '{}']", app.site_filter),
        }
    };
    let clone_src_info = if app.clone_source_url.is_empty() {
        String::new()
    } else {
        match lang {
            Lang::Es => format!(" [Origen Clonado: {}]", app.clone_source_url),
            Lang::En => format!(" [Clone Source: {}]", app.clone_source_url),
        }
    };

    let title = match lang {
        Lang::Es => format!(
            " Sitios SharePoint donde eres Administrador o Propietario ({} sitios){}{} ",
            filtered.len(),
            filter_info,
            clone_src_info
        ),
        Lang::En => format!(
            " SharePoint Sites where you are Admin or Owner ({} sites){}{} ",
            filtered.len(),
            filter_info,
            clone_src_info
        ),
    };

    let header = Row::new(vec![
        lang.tr("Rol", "Role"),
        lang.tr("Título del Sitio", "Site Title"),
        lang.tr("URL de SharePoint Online", "SharePoint Online URL"),
    ])
    .style(
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )
    .bottom_margin(1);

    let total_rows = filtered.len();
    let rows: Vec<Row<'_>> = filtered
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            let role_color = match s.role {
                SiteRole::AdminAndOwner | SiteRole::SiteAdmin => Color::LightMagenta,
                SiteRole::Owner => Color::LightGreen,
                SiteRole::M365GroupOwner => Color::LightBlue,
            };
            let is_selected = idx == app.selected_site_idx;
            let row_style = if is_selected {
                Style::default()
                    .bg(super::SELECTION_BG)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            Row::new(vec![
                s.role.badge().to_string(),
                s.title.clone(),
                s.url.clone(),
            ])
            .style(row_style.fg(if is_selected { Color::White } else { role_color }))
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(15),
            Constraint::Percentage(35),
            Constraint::Percentage(50),
        ],
    )
    .header(header)
    .block(pane_block(title, true));

    render_scrollable_table(
        f,
        table,
        area,
        &app.scroll.sites,
        total_rows,
        app.selected_site_idx,
        true,
    );
}

pub(super) fn draw_site_workspace(f: &mut Frame<'_>, app: &App, area: Rect) {
    let lang = app.lang;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(8)])
        .split(area);

    let tab_titles = match lang {
        Lang::Es => vec![
            format!(" [1] Grupos y Usuarios ({}) ", app.groups.len()),
            format!(" [2] Bibliotecas y Carpetas ({}) ", app.libraries.len()),
            " [3] Clonar Sitio SharePoint ".to_string(),
            " [4] Otros ".to_string(),
            format!(
                " [5] Cola Staging ({}) e Historial SQLite ({}) ",
                app.staging.len(),
                app.transactions.len()
            ),
        ],
        Lang::En => vec![
            format!(" [1] Groups & Users ({}) ", app.groups.len()),
            format!(" [2] Libraries & Folders ({}) ", app.libraries.len()),
            " [3] Clone SharePoint Site ".to_string(),
            " [4] Other ".to_string(),
            format!(
                " [5] Staging Queue ({}) & SQLite History ({}) ",
                app.staging.len(),
                app.transactions.len()
            ),
        ],
    };

    let selected_tab_idx = match app.tab {
        WorkspaceTab::GroupsAndUsers => 0,
        WorkspaceTab::LibrariesAndFolders => 1,
        WorkspaceTab::CloneSite => 2,
        WorkspaceTab::SiteInfo => 3,
        WorkspaceTab::StagingAndHistory => 4,
    };

    let tabs = Tabs::new(tab_titles)
        .select(selected_tab_idx)
        .style(Style::default().fg(Color::Gray))
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(lang.tr(
                    " Módulos del Sitio (Teclas 1-5 | Esc: Volver a Sitios) ",
                    " Site Modules (Keys 1-5 | Esc: Back to Sites) ",
                )),
        );
    f.render_widget(tabs, chunks[0]);

    match app.tab {
        WorkspaceTab::GroupsAndUsers => draw_tab_groups_and_users(f, app, chunks[1]),
        WorkspaceTab::LibrariesAndFolders => draw_tab_libraries_and_folders(f, app, chunks[1]),
        WorkspaceTab::CloneSite => draw_tab_clone_site(f, app, chunks[1]),
        WorkspaceTab::StagingAndHistory => draw_tab_staging_and_history(f, app, chunks[1]),
        WorkspaceTab::SiteInfo => draw_tab_site_info(f, app, chunks[1]),
    }
}

fn draw_tab_groups_and_users(f: &mut Frame<'_>, app: &App, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(area);

    let site_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("");

    // Left Pane: SharePoint Groups
    let left_focused = app.focus == PaneFocus::Left;
    let has_any_marked = app.groups.iter().any(|g| app.marked_group_ids.contains(&g.id));
    let marked_count = app
        .groups
        .iter()
        .filter(|g| app.marked_group_ids.contains(&g.id))
        .count();
    let group_items: Vec<ListItem<'_>> = app
        .groups
        .iter()
        .enumerate()
        .map(|(idx, g)| {
            let is_marked = app.marked_group_ids.contains(&g.id);
            let pending_cnt = app.staging.count_for_group(site_url, g.id)
                + app.staging.count_site_role_ops_for_group(site_url, &g.title);
            let pending_delete = app.staging.has_pending_group_delete(site_url, g.id);
            let pending_tag = if pending_delete {
                match app.lang {
                    Lang::Es => " [BORRAR]".to_string(),
                    Lang::En => " [DELETE]".to_string(),
                }
            } else if pending_cnt > 0 {
                format!(" (*{})", pending_cnt)
            } else {
                String::new()
            };
            let perms = if g.permission_levels.is_empty() {
                String::new()
            } else {
                format!(" [{}]", g.permission_levels.join(", "))
            };
            let badge_color = match g.kind {
                GroupKind::SiteCollectionAdmin => Color::LightRed,
                GroupKind::AssociatedOwner => Color::LightMagenta,
                GroupKind::AssociatedMember => Color::LightGreen,
                GroupKind::AssociatedVisitor => Color::LightBlue,
                GroupKind::Custom => Color::Yellow,
            };

            let is_sel = idx == app.selected_group_idx;
            let bg = if is_sel {
                super::SELECTION_BG
            } else {
                Color::Reset
            };

            let mut spans = Vec::new();
            if has_any_marked {
                spans.push(Span::styled(
                    if is_marked { "[x] " } else { "[ ] " },
                    Style::default()
                        .fg(if is_marked { Color::LightGreen } else { Color::DarkGray })
                        .bg(bg)
                        .add_modifier(if is_marked { Modifier::BOLD } else { Modifier::empty() }),
                ));
            }
            spans.extend([
                Span::styled(
                    format!("{:<9} ", g.kind.badge()),
                    Style::default()
                        .fg(badge_color)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    g.title.clone(),
                    Style::default()
                        .fg(Color::White)
                        .bg(bg)
                        .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
                ),
                Span::styled(
                    pending_tag,
                    Style::default()
                        .fg(if pending_delete { Color::LightRed } else { Color::White })
                        .bg(bg)
                        .add_modifier(if pending_delete || is_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(perms, Style::default().fg(Color::Cyan).bg(bg)),
            ]);
            let line = Line::from(spans);
            ListItem::new(line)
        })
        .collect();

    let groups_block = pane_block(
        match app.lang {
            Lang::Es => {
                if marked_count > 0 {
                    format!(
                        " Grupos ({}, {} marcados) [Esp: Marcar | e/E: Exportar] ",
                        app.groups.len(),
                        marked_count
                    )
                } else {
                    format!(
                        " Grupos ({}) [g: Nuevo | d: Borrar | p: Perms | e/E: Export] ",
                        app.groups.len()
                    )
                }
            }
            Lang::En => {
                if marked_count > 0 {
                    format!(
                        " Groups ({}, {} marked) [Space: Mark | e/E: Export] ",
                        app.groups.len(),
                        marked_count
                    )
                } else {
                    format!(
                        " Groups ({}) [g: New | d: Del | p: Perms | e/E: Export] ",
                        app.groups.len()
                    )
                }
            }
        },
        left_focused,
    );
    render_scrollable_list(
        f,
        List::new(group_items).block(groups_block),
        panes[0],
        &app.scroll.groups,
        app.groups.len(),
        app.selected_group_idx,
        left_focused,
    );

    // Right Pane: Group Members + Pending Staged Additions/Removals
    let right_focused = app.focus == PaneFocus::Right;
    let current_grp_id = app.selected_group().map(|g| g.id).unwrap_or(i64::MIN);
    let current_grp_title = app
        .selected_group()
        .map(|g| g.title.as_str())
        .unwrap_or("-");

    let mut rows: Vec<Row<'_>> = Vec::new();

    // First show pending staged additions in bright green
    let staged_adds = app.staging.pending_additions_for_group(site_url, current_grp_id);
    for (disp, ident) in &staged_adds {
        rows.push(
            Row::new(vec![
                "[+ STAGED]".to_string(),
                disp.clone(),
                ident.clone(),
                app.lang
                    .tr("Pendiente Aplicar ('A')", "Pending Apply ('A')")
                    .to_string(),
            ])
            .style(
                Style::default()
                    .fg(Color::LightGreen)
                    .add_modifier(Modifier::BOLD),
            ),
        );
    }

    for (idx, u) in app.group_members.iter().enumerate() {
        let ident = u.clean_identifier();
        let staged_state = app
            .staging
            .user_group_staging_state(site_url, current_grp_id, &ident)
            .or_else(|| {
                app.staging
                    .user_group_staging_state(site_url, current_grp_id, &u.login_name)
            });

        let is_sel = idx == app.selected_member_idx;
        let (status_col, mut style) = match staged_state {
            Some(false) => (
                app.lang.tr("[- BAJA]", "[- REMOVE]").to_string(),
                Style::default()
                    .fg(Color::LightRed)
                    .add_modifier(Modifier::CROSSED_OUT),
            ),
            Some(true) => (
                app.lang.tr("[+ ALTA]", "[+ ADD]").to_string(),
                Style::default().fg(Color::LightGreen),
            ),
            None => (
                if u.is_site_admin {
                    "[Admin]".to_string()
                } else {
                    app.lang.tr("Activo", "Active").to_string()
                },
                Style::default().fg(Color::White),
            ),
        };

        if is_sel && right_focused {
            style = style
                .bg(super::SELECTION_BG)
                .add_modifier(Modifier::BOLD);
        }

        rows.push(
            Row::new(vec![
                status_col,
                u.title.clone(),
                ident,
                u.id.to_string(),
            ])
            .style(style),
        );
    }

    let total_rows = rows.len();
    let sel_row = if app.group_members.is_empty() {
        0
    } else {
        staged_adds.len() + app.selected_member_idx
    };

    let members_table = Table::new(
        rows,
        [
            Constraint::Length(12),
            Constraint::Percentage(38),
            Constraint::Percentage(38),
            Constraint::Length(12),
        ],
    )
    .header(
        Row::new(vec![
            app.lang.tr("Estado", "Status"),
            app.lang.tr("Nombre", "Name"),
            "Email / UPN",
            "SP ID",
        ])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .bottom_margin(1),
    )
    .block(pane_block(
        match app.lang {
            Lang::Es => format!(
                " Miembros de '{}' ({}) [a: Asignar | d: Remover | A: Aplicar] ",
                current_grp_title,
                app.group_members.len()
            ),
            Lang::En => format!(
                " Members of '{}' ({}) [a: Add | d: Remove | A: Apply] ",
                current_grp_title,
                app.group_members.len()
            ),
        },
        right_focused,
    ));

    render_scrollable_table(
        f,
        members_table,
        panes[1],
        &app.scroll.members,
        total_rows,
        sel_row,
        right_focused,
    );
}

fn draw_tab_libraries_and_folders(f: &mut Frame<'_>, app: &App, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(34), Constraint::Percentage(66)])
        .split(area);

    let left_focused = app.focus == PaneFocus::Left;
    let right_focused = app.focus == PaneFocus::Right;
    let site_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("");

    let lib_items: Vec<ListItem<'_>> = app
        .libraries
        .iter()
        .enumerate()
        .map(|(idx, l)| {
            let is_sel = idx == app.selected_library_idx;
            let bg = if is_sel {
                super::SELECTION_BG
            } else {
                Color::Reset
            };
            let (sync_tag, sync_style) =
                match app.staging.library_sync_staging_state(site_url, &l.id) {
                    Some(true) => (
                        "[-Sync*] ",
                        Style::default()
                            .fg(Color::LightRed)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Some(false) => (
                        "[+Sync*] ",
                        Style::default()
                            .fg(Color::LightGreen)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    None if l.exclude_from_offline_client => {
                        ("[NoSync] ", Style::default().fg(Color::LightRed).bg(bg))
                    }
                    None => ("[Sync] ", Style::default().fg(Color::Cyan).bg(bg)),
                };
            let (od_tag, od_style) =
                match app.staging.library_shortcut_staging_state(site_url, &l.id) {
                    Some(true) => (
                        "[-OD*] ",
                        Style::default()
                            .fg(Color::LightRed)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Some(false) => (
                        "[+OD*] ",
                        Style::default()
                            .fg(Color::LightGreen)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    None if l.shortcut_button_hidden => {
                        ("[NoOD] ", Style::default().fg(Color::LightRed).bg(bg))
                    }
                    None => ("[OD] ", Style::default().fg(Color::Cyan).bg(bg)),
                };
            let def_tag = if l.is_default_documents {
                "[Default] "
            } else {
                ""
            };
            ListItem::new(Line::from(vec![
                Span::styled(sync_tag, sync_style),
                Span::styled(od_tag, od_style),
                Span::styled(def_tag, Style::default().fg(Color::LightGreen).bg(bg)),
                Span::styled(
                    match app.lang {
                        Lang::Es => format!("{} ({} ítems)", l.title, l.item_count),
                        Lang::En => format!("{} ({} items)", l.title, l.item_count),
                    },
                    Style::default()
                        .fg(Color::White)
                        .bg(bg)
                        .add_modifier(if is_sel { Modifier::BOLD } else { Modifier::empty() }),
                ),
            ]))
        })
        .collect();

    let lib_block = pane_block(
        app.lang.tr(
            " Bibliotecas [b: Nueva | D: Borrar | p: Permisos | o: Sync/OneDrive] ",
            " Libraries [b: New | D: Delete | p: Perms | o: Sync/OneDrive] ",
        ),
        left_focused,
    );
    render_scrollable_list(
        f,
        List::new(lib_items).block(lib_block),
        panes[0],
        &app.scroll.libraries,
        app.libraries.len(),
        app.selected_library_idx,
        left_focused,
    );

    let current_lib = app
        .selected_library()
        .map(|l| l.title.as_str())
        .unwrap_or("Documentos");
    let cur_inheritance = app.current_level_inheritance();

    let format_roles = |entries: &[FolderPermissionEntry]| -> String {
        entries
            .iter()
            .map(|r| format!("{}: [{}]", r.principal_title, r.roles.join(",")))
            .collect::<Vec<_>>()
            .join(" | ")
    };

    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Min(6)])
        .split(panes[1]);

    let depth = if app.current_folder_path.is_empty() {
        0
    } else {
        app.current_folder_path
            .split('/')
            .filter(|s| !s.is_empty())
            .count()
    };
    let breadcrumb = if app.current_folder_path.is_empty() {
        format!("📁 {}", current_lib)
    } else {
        format!(
            "📁 {} / {}",
            current_lib,
            app.current_folder_path.replace('/', " / ")
        )
    };
    let depth_badge = match (depth, app.lang) {
        (0, Lang::Es) => "[Raíz]".to_string(),
        (0, Lang::En) => "[Root]".to_string(),
        (n, Lang::Es) => format!("[Nivel {}]", n),
        (n, Lang::En) => format!("[Level {}]", n),
    };

    let current_unique_ancestor = app
        .folder_ancestors
        .last()
        .filter(|a| !a.relative_path.is_empty() && a.has_unique_role_assignments);
    let inheritance_line = if let Some(anc) = current_unique_ancestor {
        let roles_txt = format_roles(&anc.role_assignments);
        Line::from(vec![
            Span::styled(
                app.lang.tr(
                    "🔒 Permisos ÚNICOS (herencia rota) ",
                    "🔒 UNIQUE permissions (broken inheritance) ",
                ),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if roles_txt.is_empty() {
                    app.lang
                        .tr("(sin asignaciones)", "(no assignments)")
                        .to_string()
                } else {
                    roles_txt
                },
                Style::default().fg(Color::Gray),
            ),
        ])
    } else {
        let roles_txt = format_roles(&cur_inheritance.inherited_roles);
        Line::from(vec![
            Span::styled(
                match app.lang {
                    Lang::Es => format!("↳ Hereda de: {} ", cur_inheritance.inherited_from_label),
                    Lang::En => {
                        format!("↳ Inherits from: {} ", cur_inheritance.inherited_from_label)
                    }
                },
                Style::default().fg(Color::Cyan),
            ),
            Span::styled(
                if roles_txt.is_empty() {
                    String::new()
                } else {
                    format!("— {}", roles_txt)
                },
                Style::default().fg(Color::Gray),
            ),
        ])
    };

    let path_header = Paragraph::new(vec![
        Line::from(vec![
            Span::styled(
                format!("{} ", depth_badge),
                Style::default()
                    .fg(Color::LightGreen)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                breadcrumb,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        inheritance_line,
    ])
    .block(pane_block(
        app.lang
            .tr(" Ruta y Herencia Actual ", " Current Path & Inheritance "),
        right_focused,
    ));
    f.render_widget(path_header, right_chunks[0]);

    let mut rows: Vec<Row<'_>> = Vec::new();
    let parent_offset = usize::from(app.is_in_subfolder());
    if app.is_in_subfolder() {
        let is_sel = app.selected_folder_idx == 0;
        let style = if is_sel && right_focused {
            Style::default()
                .bg(super::SELECTION_BG)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        };
        rows.push(
            Row::new(vec![
                "📁 ..".to_string(),
                app.lang.tr("↑ Subir", "↑ Up").to_string(),
                app.lang
                    .tr(
                        "Volver al nivel superior (Enter / Backspace / u)",
                        "Go up one level (Enter / Backspace / u)",
                    )
                    .to_string(),
            ])
            .style(style),
        );
    }

    for (idx, folder) in app.folders.iter().enumerate() {
        let row_idx = idx + parent_offset;
        let is_sel = row_idx == app.selected_folder_idx;
        let perms_desc = if folder.has_unique_role_assignments {
            if folder.role_assignments.is_empty() {
                app.lang
                    .tr("Permisos únicos", "Unique permissions")
                    .to_string()
            } else {
                format_roles(&folder.role_assignments)
            }
        } else if !cur_inheritance.inherited_roles.is_empty() {
            format!("(↳) {}", format_roles(&cur_inheritance.inherited_roles))
        } else {
            match app.lang {
                Lang::Es => format!("Hereda de {}", cur_inheritance.inherited_from_label),
                Lang::En => format!("Inherits from {}", cur_inheritance.inherited_from_label),
            }
        };

        let style = if is_sel && right_focused {
            Style::default()
                .bg(super::SELECTION_BG)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else if folder.has_unique_role_assignments {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::White)
        };

        let inherit_col = if folder.has_unique_role_assignments {
            app.lang.tr("Únicos (Rota)", "Unique (Broken)").to_string()
        } else {
            format!("↳ {}", cur_inheritance.inherited_from_label)
        };

        let label = if folder.item_count > 0 {
            format!("📁 {} ({})", folder.name, folder.item_count)
        } else {
            format!("📁 {}", folder.name)
        };

        rows.push(Row::new(vec![label, inherit_col, perms_desc]).style(style));
    }

    let folders_table = Table::new(
        rows,
        [
            Constraint::Percentage(28),
            Constraint::Length(22),
            Constraint::Percentage(50),
        ],
    )
    .header(
        Row::new(vec![
            app.lang.tr("Carpeta", "Folder"),
            app.lang.tr("Herencia", "Inheritance"),
            app.lang
                .tr("Grupos y Permisos Efectivos", "Effective Groups & Permissions"),
        ])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .bottom_margin(1),
    )
    .block(pane_block(
        app.lang.tr(
            " Carpetas [Enter: Abrir | Backspace/u: Subir | n: Nueva | p: Permiso | d: Revocar | x: Herencia | i/e: CSV/JSON] ",
            " Folders [Enter: Open | Backspace/u: Up | n: New | p: Grant | d: Revoke | x: Inherit | i/e: CSV/JSON] ",
        ),
        right_focused,
    ));

    render_scrollable_table(
        f,
        folders_table,
        right_chunks[1],
        &app.scroll.folders,
        app.folder_list_row_count(),
        app.selected_folder_idx,
        right_focused,
    );
}

fn draw_tab_clone_site(f: &mut Frame<'_>, app: &App, area: Rect) {
    let lang = app.lang;
    let target_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("-");

    let src_display = if app.clone_source_url.is_empty() {
        lang.tr(
            "(No seleccionado — pulsa 's' para escribir URL o 'c' en el Selector de Sitios)",
            "(Not selected — press 's' to enter URL or 'c' in the Site Selector)",
        )
        .to_string()
    } else {
        app.clone_source_url.clone()
    };

    let options = match lang {
        Lang::Es => [
            format!(
                "[{}] 1. Clonar Grupos Asociados (Owners/Members/Visitors), Grupos Custom y sus Miembros",
                if app.clone_include_groups { "x" } else { " " }
            ),
            format!(
                "[{}] 2. Clonar Bibliotecas y Copiar Carpetas/Archivos Server-Side (conservando historial)",
                if app.clone_include_files { "x" } else { " " }
            ),
            format!(
                "[{}] 3. Replicar Permisos Únicos a nivel de Carpeta (Herencia Rota top-down)",
                if app.clone_include_unique_perms { "x" } else { " " }
            ),
            format!(
                "[{}] 4. Copiar Página de Inicio (WelcomePage, webparts e imágenes en SiteAssets)",
                if app.clone_include_homepage { "x" } else { " " }
            ),
            format!(
                "[{}] 5. Sobreescribir archivos si ya existen en el destino",
                if app.clone_overwrite { "x" } else { " " }
            ),
            if app.clone_destructive {
                "[x] 6. MODO DESTRUCTIVO: BORRAR bibliotecas, carpetas, archivos, grupos y usuarios del destino antes de clonar".to_string()
            } else {
                "[ ] 6. Modo de clonado: ADITIVO (conserva contenido y grupos previos del destino; pulsa Espacio para DESTRUCTIVO)".to_string()
            },
        ],
        Lang::En => [
            format!(
                "[{}] 1. Clone Associated Groups (Owners/Members/Visitors), Custom Groups & Members",
                if app.clone_include_groups { "x" } else { " " }
            ),
            format!(
                "[{}] 2. Clone Libraries & Server-Side Copy Folders/Files (preserving version history)",
                if app.clone_include_files { "x" } else { " " }
            ),
            format!(
                "[{}] 3. Replicate Unique Folder Permissions (Broken Inheritance top-down)",
                if app.clone_include_unique_perms { "x" } else { " " }
            ),
            format!(
                "[{}] 4. Copy Home Page (WelcomePage, webparts & SiteAssets images)",
                if app.clone_include_homepage { "x" } else { " " }
            ),
            format!(
                "[{}] 5. Overwrite existing files at target",
                if app.clone_overwrite { "x" } else { " " }
            ),
            if app.clone_destructive {
                "[x] 6. DESTRUCTIVE MODE: DELETE existing libraries, folders, files, groups & users at target before cloning".to_string()
            } else {
                "[ ] 6. Clone mode: ADDITIVE (keeps existing target content & groups; press Space for DESTRUCTIVE)".to_string()
            },
        ],
    };

    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                lang.tr("  Sitio ORIGEN  (Source): ", "  SOURCE Site: "),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(src_display, Style::default().fg(Color::Yellow)),
        ]),
        Line::from(vec![
            Span::styled(
                lang.tr("  Sitio DESTINO (Target): ", "  TARGET Site: "),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ),
            Span::styled(target_url, Style::default().fg(Color::White)),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  Opciones de Clonado (Usa ↑/↓ y Espacio para marcar/desmarcar):",
                "  Clone Options (Use ↑/↓ and Space to toggle):",
            ),
            Style::default().fg(Color::Cyan),
        )),
        Line::from(""),
    ];

    for (idx, opt_text) in options.iter().enumerate() {
        let is_sel = idx == app.clone_selected_option;
        let is_destructive_opt = idx == 5 && app.clone_destructive;
        let style = if is_sel && is_destructive_opt {
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD)
        } else if is_sel {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else if is_destructive_opt {
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        lines.push(Line::from(vec![
            Span::raw("    "),
            Span::styled(opt_text.clone(), style),
        ]));
    }

    if app.clone_destructive {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  ⚠⚠⚠ ATENCIÓN: MODO DESTRUCTIVO ACTIVADO ⚠⚠⚠",
                "  ⚠⚠⚠ WARNING: DESTRUCTIVE MODE ENABLED ⚠⚠⚠",
            ),
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  Se ELIMINARÁN bibliotecas, carpetas, archivos, grupos y usuarios existentes en el sitio DESTINO antes de clonar.",
                "  Existing libraries, folders, files, groups and users on the TARGET site will be DELETED before cloning.",
            ),
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  Las eliminaciones destructivas NO son reversibles mediante Rollback en SQLite.",
                "  Destructive deletions are NOT reversible via SQLite Rollback.",
            ),
            Style::default().fg(Color::Yellow),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            "  [s] ",
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
        Span::raw(lang.tr("Indicar URL del Sitio Origen   ", "Set Source Site URL   ")),
        Span::styled(
            "  [Enter] ",
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
        ),
        Span::raw(lang.tr(
            "Generar Plan de Clonado en Cola Staging (para revisar y Aplicar con 'A')",
            "Generate Clone Plan in Staging Queue (review and Apply with 'A')",
        )),
    ]));
    lines.push(Line::from(vec![
        Span::styled(
            "  [e] ",
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::raw(lang.tr("Exportar Plan JSON   ", "Export Plan JSON   ")),
        Span::styled(
            "  [i] ",
            Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD),
        ),
        Span::raw(lang.tr(
            "Importar Plan JSON a Staging (validado contra el sitio destino)",
            "Import Plan JSON to Staging (validated against target site)",
        )),
    ]));

    let block = pane_block(
        lang.tr(
            " Clonado Completo de un Sitio SharePoint en otro ",
            " Full SharePoint Site Cloning ",
        ),
        true,
    );

    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_tab_staging_and_history(f: &mut Frame<'_>, app: &App, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(area);

    let left_focused = app.focus == PaneFocus::Left;
    let right_focused = app.focus == PaneFocus::Right;

    // Left: Staging Queue (Pending operations before clicking Apply)
    let staging_items: Vec<ListItem<'_>> = if app.staging.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            app.lang.tr(
                "  (Cola de Staging vacía — añade/quita usuarios o importa un CSV/JSON)",
                "  (Staging queue empty — add/remove users or import a CSV/JSON)",
            ),
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        app.staging
            .ops
            .iter()
            .enumerate()
            .map(|(idx, op)| {
                let is_sel = idx == app.selected_staging_idx && left_focused;
                let label = op.label_for(app.lang);
                let fg = if label.starts_with("[+]")
                    || label.starts_with("[+Rol]")
                    || label.starts_with("[+NivelPerm]")
                    || label.starts_with("[+PermLvl]")
                    || label.starts_with("[+Sync]")
                    || label.starts_with("[+AtajoOD]")
                {
                    Color::LightGreen
                } else if label.starts_with("[-]")
                    || label.starts_with("[-Sync]")
                    || label.starts_with("[-AtajoOD]")
                    || label.starts_with("[-DEL")
                {
                    Color::LightRed
                } else {
                    Color::Yellow
                };
                let style = if is_sel {
                    Style::default()
                        .fg(Color::White)
                        .bg(super::SELECTION_BG)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(fg)
                };
                ListItem::new(Line::from(Span::styled(
                    format!("{:>2}. {}", idx + 1, label),
                    style,
                )))
            })
            .collect()
    };

    let staging_block = pane_block(
        match app.lang {
            Lang::Es => format!(
                " Cola Staging ({}) [A: Aplicar Cambios | d: Quitar ítem | X: Vaciar] ",
                app.staging.len()
            ),
            Lang::En => format!(
                " Staging Queue ({}) [A: Apply Changes | d: Remove item | X: Clear] ",
                app.staging.len()
            ),
        },
        left_focused,
    );
    render_scrollable_list(
        f,
        List::new(staging_items).block(staging_block),
        panes[0],
        &app.scroll.staging,
        app.staging.len(),
        app.selected_staging_idx,
        left_focused,
    );

    // Right: SQLite Transactions History + Selected Transaction Operations
    let right_split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(panes[1]);

    let tx_rows: Vec<Row<'_>> = app
        .transactions
        .iter()
        .enumerate()
        .map(|(idx, tx)| {
            let is_sel = idx == app.selected_tx_idx;
            let status_color = match tx.status.as_str() {
                "APPLIED" => Color::LightGreen,
                "REVERTED" => Color::Yellow,
                "PARTIAL" => Color::LightCyan,
                _ => Color::LightRed,
            };
            let style = if is_sel && right_focused {
                Style::default()
                    .bg(super::SELECTION_BG)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(status_color)
            };
            let short_date = tx.created_at.chars().take(19).collect::<String>();
            Row::new(vec![
                format!("#{}", tx.id),
                short_date,
                tx.status.clone(),
                tx.summary.clone(),
            ])
            .style(style)
        })
        .collect();

    let tx_table = Table::new(
        tx_rows,
        [
            Constraint::Length(6),
            Constraint::Length(20),
            Constraint::Length(10),
            Constraint::Percentage(64),
        ],
    )
    .header(
        Row::new(vec![
            "ID",
            app.lang.tr("Fecha (UTC)", "Date (UTC)"),
            app.lang.tr("Estado", "Status"),
            app.lang.tr("Resumen de Acciones", "Actions Summary"),
        ])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .bottom_margin(1),
    )
    .block(pane_block(
        match app.lang {
            Lang::Es => format!(
                " Historial de Transacciones SQLite ({}) [R: Revertir Transacción] ",
                app.transactions.len()
            ),
            Lang::En => format!(
                " SQLite Transaction History ({}) [R: Revert Transaction] ",
                app.transactions.len()
            ),
        },
        right_focused,
    ));
    render_scrollable_table(
        f,
        tx_table,
        right_split[0],
        &app.scroll.transactions,
        app.transactions.len(),
        app.selected_tx_idx,
        right_focused,
    );

    let op_items: Vec<ListItem<'_>> = app
        .selected_tx_ops
        .iter()
        .enumerate()
        .map(|(idx, op)| {
            let is_sel = idx == app.selected_tx_op_idx;
            let color = match op.status.as_str() {
                "APPLIED" => Color::Green,
                "REVERTED" => Color::Yellow,
                _ => Color::Red,
            };
            let prefix = if is_sel { "▸ " } else { "  " };
            ListItem::new(Line::from(Span::styled(
                format!(
                    "{}#{} (seq {}) [{}] {}",
                    prefix, op.id, op.seq_order, op.status, op.target_label
                ),
                Style::default().fg(color),
            )))
        })
        .collect();

    let ops_block = Block::default()
        .title(app.lang.tr(
            " Operaciones Atómicas de la Transacción Seleccionada [r: Revertir Operación] ",
            " Atomic Operations of Selected Transaction [r: Revert Operation] ",
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    render_scrollable_list(
        f,
        List::new(op_items).block(ops_block),
        right_split[1],
        &app.scroll.tx_ops,
        app.selected_tx_ops.len(),
        app.selected_tx_op_idx,
        right_focused,
    );
}

fn draw_tab_site_info(f: &mut Frame<'_>, app: &App, area: Rect) {
    let lang = app.lang;
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    let left_focused = app.focus == PaneFocus::Left;
    let right_focused = app.focus == PaneFocus::Right;

    // Left pane: Section selector + Site overview
    let left_split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(7), Constraint::Min(5)])
        .split(panes[0]);

    let options = [
        (
            InfoSection::StorageMetrics,
            lang.tr("1. Métrica de almacenamiento", "1. Storage Metrics"),
        ),
        (
            InfoSection::CheckPermissions,
            lang.tr(
                "2. Comprobar permisos de usuario",
                "2. Check User Permissions",
            ),
        ),
        (
            InfoSection::RecycleBin,
            lang.tr("3. Papelera de reciclaje", "3. Recycle Bin"),
        ),
        (
            InfoSection::RoleDefinitions,
            lang.tr("4. Niveles de permiso (Roles)", "4. Permission Levels (Roles)"),
        ),
    ];
    let items: Vec<ListItem<'_>> = options
        .iter()
        .map(|(sec, label)| {
            let is_sel = *sec == app.info_section;
            let prefix = if is_sel { "▸ " } else { "  " };
            let style = if is_sel {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(Span::styled(
                format!("{}{}", prefix, label),
                style,
            )))
        })
        .collect();

    let menu_block = pane_block(lang.tr(" Otras opciones ", " Other Options "), left_focused);
    f.render_widget(List::new(items).block(menu_block), left_split[0]);

    let site_summary_lines = if let Some(ref site) = app.current_site {
        vec![
            Line::from(vec![
                Span::styled(
                    lang.tr("Título: ", "Title: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(&site.title, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("URL: ", Style::default().fg(Color::DarkGray)),
                Span::styled(&site.url, Style::default().fg(Color::Cyan)),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("Tu rol: ", "Your role: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(site.role.badge(), Style::default().fg(Color::LightGreen)),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("Grupos: ", "Groups: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(format!("{}", app.groups.len())),
                Span::styled(
                    lang.tr(" | Bibliotecas: ", " | Libraries: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(format!("{}", app.libraries.len())),
            ]),
        ]
    } else {
        vec![Line::from(lang.tr("Sin sitio seleccionado", "No site selected"))]
    };

    let summary_block = Block::default()
        .title(lang.tr(" Resumen ", " Summary "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(site_summary_lines)
            .block(summary_block)
            .wrap(Wrap { trim: true }),
        left_split[1],
    );

    // Right pane: Active section content
    match app.info_section {
        InfoSection::StorageMetrics => {
            draw_info_storage_pane(f, app, panes[1], right_focused);
        }
        InfoSection::CheckPermissions => {
            draw_info_check_permissions_pane(f, app, panes[1], right_focused);
        }
        InfoSection::RecycleBin => {
            draw_info_recycle_bin_pane(f, app, panes[1], right_focused);
        }
        InfoSection::RoleDefinitions => {
            draw_info_role_definitions_pane(f, app, panes[1], right_focused);
        }
    }
}

fn draw_info_storage_pane(f: &mut Frame<'_>, app: &App, area: Rect, focused: bool) {
    let lang = app.lang;
    let has_warnings = app
        .info_storage_metrics
        .as_ref()
        .is_some_and(|m| !m.warnings.is_empty());
    let header_height = if has_warnings { 5 } else { 4 };
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(header_height), Constraint::Min(6)])
        .split(area);

    let site_title = app
        .current_site
        .as_ref()
        .map(|s| s.title.as_str())
        .unwrap_or("Site");
    let depth = match (&app.info_storage_library, app.info_storage_path.trim()) {
        (None, _) => 0,
        (Some(_), "") => 1,
        (Some(_), path) => 1 + path.split('/').filter(|s| !s.is_empty()).count(),
    };
    let depth_badge = match (depth, lang) {
        (0, Lang::Es) => "[Raíz]".to_string(),
        (0, Lang::En) => "[Root]".to_string(),
        (n, Lang::Es) => format!("[Nivel {}]", n),
        (n, Lang::En) => format!("[Level {}]", n),
    };
    let breadcrumb = match (&app.info_storage_library, app.info_storage_path.trim()) {
        (None, _) => format!("📁 {}", site_title),
        (Some(lib), "") => format!("📁 {} / {}", site_title, lib),
        (Some(lib), path) => format!("📁 {} / {} / {}", site_title, lib, path.replace('/', " / ")),
    };

    let summary_lines = if let Some(ref m) = app.info_storage_metrics {
        let used = m
            .storage_used_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "N/D".to_string());
        let quota = m
            .storage_quota_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "N/D".to_string());
        let pct = m
            .storage_percentage_used
            .map(|p| format!("{:.2}%", p))
            .unwrap_or_else(|| "N/D".to_string());
        let rb = match (m.recycle_bin_bytes, m.recycle_bin_item_count) {
            (Some(b), Some(c)) => format!("{} ({} elem.)", format_bytes(b), c),
            _ => "N/D".to_string(),
        };
        let mut lines = vec![
            Line::from(vec![
                Span::styled(
                    format!("{} ", depth_badge),
                    Style::default()
                        .fg(Color::LightGreen)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    breadcrumb,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("Uso sitio: ", "Site used: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format!("{} / {} ({})", used, quota, pct),
                    Style::default().fg(Color::LightGreen),
                ),
                Span::styled(
                    lang.tr(" | Papelera: ", " | Recycle bin: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(rb),
                Span::styled(
                    lang.tr(" | Total ámbito: ", " | Scope total: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format_bytes(m.current_scope_total_bytes),
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
            ]),
        ];
        if let Some(first_w) = m.warnings.first() {
            lines.push(Line::from(Span::styled(
                format!("⚠ {}", first_w),
                Style::default().fg(Color::Yellow),
            )));
        }
        lines
    } else {
        vec![
            Line::from(vec![
                Span::styled(
                    format!("{} ", depth_badge),
                    Style::default()
                        .fg(Color::LightGreen)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    breadcrumb,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(Span::styled(
                lang.tr(
                    "Pulsa 'r' o Enter para cargar las métricas de almacenamiento.",
                    "Press 'r' or Enter to load storage metrics.",
                ),
                Style::default().fg(Color::DarkGray),
            )),
        ]
    };

    let summary_block = pane_block(
        lang.tr(
            " Ruta y Uso de Almacenamiento ",
            " Current Path & Storage Usage ",
        ),
        focused,
    );
    f.render_widget(
        Paragraph::new(summary_lines)
            .block(summary_block)
            .wrap(Wrap { trim: true }),
        split[0],
    );

    let entries = app
        .info_storage_metrics
        .as_ref()
        .map(|m| m.entries.as_slice())
        .unwrap_or(&[]);

    let mut rows: Vec<Row<'_>> = Vec::new();
    let parent_offset = usize::from(app.is_in_storage_sublevel());
    if app.is_in_storage_sublevel() {
        let is_sel = app.info_storage_selected_idx == 0;
        let style = if is_sel && focused {
            Style::default()
                .bg(super::SELECTION_BG)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        };
        rows.push(
            Row::new(vec![
                "📁 ..".to_string(),
                lang.tr("↑ Subir", "↑ Up").to_string(),
                lang.tr("Nivel superior", "Parent level").to_string(),
                String::new(),
                String::new(),
            ])
            .style(style),
        );
    }

    for (idx, e) in entries.iter().enumerate() {
        let row_idx = idx + parent_offset;
        let is_sel = row_idx == app.info_storage_selected_idx;
        let icon = if e.is_library { "📚" } else { "📁" };
        let style = if is_sel && focused {
            Style::default()
                .bg(super::SELECTION_BG)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else if is_sel {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        rows.push(
            Row::new(vec![
                format!("{} {}", icon, e.name),
                format_bytes(e.total_size_bytes),
                format_bytes(e.version_overhead_bytes),
                format!("{}", e.total_file_count),
                format!("{:.1}%", e.percent_of_parent),
            ])
            .style(style),
        );
    }

    let table_title = if app.is_in_storage_sublevel() && entries.is_empty() {
        lang.tr(
            " Carpetas (sin subcarpetas; solo archivos en este nivel) [Backspace/u: Subir | r: Actualizar] ",
            " Folders (no subfolders; files only at this level) [Backspace/u: Up | r: Refresh] ",
        )
    } else {
        lang.tr(
            " Bibliotecas y Carpetas [Enter: Abrir | Backspace/u: Subir | r: Actualizar] ",
            " Libraries & Folders [Enter: Open | Backspace/u: Up | r: Refresh] ",
        )
    };

    let table = Table::new(
        rows,
        [
            Constraint::Percentage(42),
            Constraint::Percentage(17),
            Constraint::Percentage(17),
            Constraint::Percentage(12),
            Constraint::Percentage(12),
        ],
    )
    .header(
        Row::new(vec![
            lang.tr("Nombre", "Name"),
            lang.tr("Tamaño total", "Total size"),
            lang.tr("Versiones", "Versions"),
            lang.tr("Archivos", "Files"),
            lang.tr("% Ámbito", "% Scope"),
        ])
        .style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(pane_block(table_title, focused));

    render_scrollable_table(
        f,
        table,
        split[1],
        &app.scroll.info_storage,
        app.info_storage_row_count(),
        app.info_storage_selected_idx,
        focused,
    );
}

fn draw_info_check_permissions_pane(f: &mut Frame<'_>, app: &App, area: Rect, focused: bool) {
    let lang = app.lang;
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(6), Constraint::Min(6)])
        .split(area);

    let scope_label = match app.info_perm_scope_library_idx {
        None => lang.tr("Sitio completo", "Full Site").to_string(),
        Some(idx) => {
            let lib_name = app
                .libraries
                .get(idx)
                .map(|l| l.title.as_str())
                .unwrap_or("?");
            if app.info_perm_scope_path.trim().is_empty() {
                format!("{}: {}", lang.tr("Biblioteca", "Library"), lib_name)
            } else {
                format!(
                    "{}: {}/{}",
                    lang.tr("Carpeta", "Folder"),
                    lib_name,
                    app.info_perm_scope_path.trim()
                )
            }
        }
    };

    let user_label = if app.info_perm_user_query.is_empty() {
        lang.tr("(ninguno — pulsa 'u' para elegir usuario)", "(none — press 'u' to pick user)")
            .to_string()
    } else {
        app.info_perm_user_query.clone()
    };

    let folder_mode_label = match (app.info_perm_include_folders, app.info_perm_include_inherited) {
        (false, false) => lang.tr("No", "Off"),
        (_, true) => lang.tr("Todas (+heredadas)", "All (+inherited)"),
        (true, false) => lang.tr("Únicas", "Unique only"),
    };

    let header_lines = vec![
        Line::from(vec![
            Span::styled(
                lang.tr("Ámbito: ", "Scope: "),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                scope_label,
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                lang.tr("  |  Carpetas: ", "  |  Folders: "),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                folder_mode_label,
                Style::default().fg(if app.info_perm_include_folders || app.info_perm_include_inherited {
                    Color::LightGreen
                } else {
                    Color::Gray
                }),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                lang.tr("Usuario: ", "User: "),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(user_label, Style::default().fg(Color::White)),
        ]),
        Line::from(Span::styled(
            lang.tr(
                "u: usuario | s: ámbito | p: carpeta | f: carpetas | i: heredadas | e: exportar | m: correo | r: recomprobar",
                "u: user | s: scope | p: folder | f: folders | i: inherited | e: export | m: email | r: recheck",
            ),
            Style::default().fg(Color::DarkGray),
        )),
    ];

    let header_block = pane_block(
        lang.tr(" Comprobar Permisos de Usuario ", " Check User Permissions "),
        focused,
    );
    f.render_widget(
        Paragraph::new(header_lines)
            .block(header_block)
            .wrap(Wrap { trim: true }),
        split[0],
    );

    let mut report_lines: Vec<Line<'_>> = Vec::new();
    if let Some(ref rep) = app.info_perm_report {
        let level_color = if rep.is_site_admin || rep.effective_level_summary.starts_with("Full") {
            Color::LightMagenta
        } else if rep.has_any_access {
            Color::LightGreen
        } else {
            Color::LightRed
        };

        report_lines.push(Line::from(vec![
            Span::styled(
                lang.tr("Usuario resuelto: ", "Resolved user: "),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                format!("{} ({})", rep.user_title, rep.user_email),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            ),
        ]));
        report_lines.push(Line::from(vec![
            Span::styled("LoginName: ", Style::default().fg(Color::DarkGray)),
            Span::raw(&rep.user_login_name),
        ]));
        report_lines.push(Line::from(vec![
            Span::styled(
                lang.tr("Nivel efectivo: ", "Effective level: "),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                &rep.effective_level_summary,
                Style::default().fg(level_color).add_modifier(Modifier::BOLD),
            ),
            if let Some(uniq) = rep.has_unique_role_assignments {
                Span::styled(
                    format!(
                        "  |  {}: {}",
                        lang.tr("Permisos únicos", "Unique perms"),
                        if uniq {
                            lang.tr("Sí", "Yes")
                        } else {
                            lang.tr("No (heredados)", "No (inherited)")
                        }
                    ),
                    Style::default().fg(Color::Yellow),
                )
            } else {
                Span::raw("")
            },
        ]));
        report_lines.push(Line::from(""));
        report_lines.push(Line::from(Span::styled(
            lang.tr("Otorgado a través de:", "Granted through:"),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )));
        if rep.sources.is_empty() {
            report_lines.push(Line::from(Span::styled(
                lang.tr(
                    "  (Ninguna asignación directa ni grupo de SharePoint visible)",
                    "  (No direct assignment or visible SharePoint group)",
                ),
                Style::default().fg(Color::DarkGray),
            )));
        } else {
            for src in &rep.sources {
                report_lines.push(Line::from(vec![
                    Span::styled(
                        format!("  • [{}] ", src.source_type),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(&src.source_name, Style::default().fg(Color::White)),
                    Span::styled(
                        format!(" => [{}]", src.roles.join(", ")),
                        Style::default().fg(Color::LightGreen),
                    ),
                ]));
            }
        }
        if !rep.other_user_groups.is_empty() {
            report_lines.push(Line::from(""));
            report_lines.push(Line::from(Span::styled(
                lang.tr(
                    "Otros grupos del usuario (sin rol directo en este ámbito):",
                    "Other user groups (no direct role on this scope):",
                ),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )));
            for grp in &rep.other_user_groups {
                report_lines.push(Line::from(vec![
                    Span::styled("  • ", Style::default().fg(Color::DarkGray)),
                    Span::styled(grp, Style::default().fg(Color::Gray)),
                ]));
            }
        }
        if let Some(ref mode) = rep.folder_scan_mode {
            report_lines.push(Line::from(""));
            let mode_str = if mode == "all" {
                lang.tr("todas las carpetas", "all folders")
            } else {
                lang.tr("permisos propios", "unique permissions")
            };
            report_lines.push(Line::from(Span::styled(
                format!(
                    "{} ({} — {}):",
                    lang.tr(
                        "Bibliotecas y carpetas con acceso",
                        "Accessible libraries & folders",
                    ),
                    rep.accessible_folders.len(),
                    mode_str
                ),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )));
            if rep.accessible_folders.is_empty() {
                report_lines.push(Line::from(Span::styled(
                    lang.tr(
                        "  (Ninguna biblioteca o carpeta con acceso)",
                        "  (No accessible library or folder)",
                    ),
                    Style::default().fg(Color::DarkGray),
                )));
            } else {
                for entry in &rep.accessible_folders {
                    let (tag, tag_color) = if !entry.has_access {
                        (lang.tr("[Revocada]", "[Revoked]"), Color::LightRed)
                    } else if entry.scope_kind == "Library" {
                        (lang.tr("[Biblioteca]", "[Library]"), Color::Cyan)
                    } else if entry.has_unique_permissions {
                        (lang.tr("[Única]", "[Unique]"), Color::Yellow)
                    } else {
                        (lang.tr("[Heredada]", "[Inherited]"), Color::Gray)
                    };
                    let target = if entry.relative_path.is_empty() {
                        entry.library.clone()
                    } else {
                        format!("{}/{}", entry.library, entry.relative_path)
                    };
                    let mut spans = vec![
                        Span::styled(format!("  {} ", tag), Style::default().fg(tag_color)),
                        Span::styled(target, Style::default().fg(Color::White)),
                        Span::styled(
                            format!(" => {}", entry.effective_level),
                            Style::default().fg(if entry.has_access {
                                Color::LightGreen
                            } else {
                                Color::LightRed
                            }),
                        ),
                    ];
                    if !entry.granted_via.is_empty() {
                        spans.push(Span::styled(
                            format!(" ({})", entry.granted_via.join(", ")),
                            Style::default().fg(Color::DarkGray),
                        ));
                    }
                    report_lines.push(Line::from(spans));
                }
            }
        }
        report_lines.push(Line::from(""));
        report_lines.push(Line::from(Span::styled(
            lang.tr("Permisos decodificados:", "Decoded permissions:"),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )));
        if rep.effective_permissions.is_empty() {
            report_lines.push(Line::from(Span::styled(
                lang.tr("  (Ninguno)", "  (None)"),
                Style::default().fg(Color::DarkGray),
            )));
        } else {
            for perm in &rep.effective_permissions {
                report_lines.push(Line::from(vec![
                    Span::styled("  • ", Style::default().fg(Color::DarkGray)),
                    Span::styled(perm, Style::default().fg(Color::White)),
                ]));
            }
        }
        for note in &rep.notes {
            report_lines.push(Line::from(""));
            report_lines.push(Line::from(Span::styled(
                format!("ℹ {}", note),
                Style::default().fg(Color::Yellow),
            )));
        }
    } else {
        report_lines.push(Line::from(Span::styled(
            lang.tr(
                "Pulsa 'u' para buscar un usuario en M365/SharePoint y comprobar sus permisos efectivos.",
                "Press 'u' to search for a user in M365/SharePoint and check their effective permissions.",
            ),
            Style::default().fg(Color::DarkGray),
        )));
    }

    let report_block = pane_block(
        lang.tr(
            " Resultado de Permisos [↑/↓: Scroll] ",
            " Permissions Result [↑/↓: Scroll] ",
        ),
        focused,
    );
    render_scrollable_paragraph(
        f,
        report_lines,
        report_block,
        split[1],
        &app.scroll.info_perms,
        focused,
    );
}

fn draw_info_recycle_bin_pane(f: &mut Frame<'_>, app: &App, area: Rect, focused: bool) {
    let lang = app.lang;
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(6),
            Constraint::Length(5),
        ])
        .split(area);

    let stage_lbl = match (app.info_recycle_bin_stage_filter, lang) {
        (RecycleBinStageFilter::All, Lang::Es) => "Todas",
        (RecycleBinStageFilter::FirstStage, Lang::Es) => "1ª etapa",
        (RecycleBinStageFilter::SecondStage, Lang::Es) => "2ª etapa",
        (RecycleBinStageFilter::All, Lang::En) => "All",
        (RecycleBinStageFilter::FirstStage, Lang::En) => "1st stage",
        (RecycleBinStageFilter::SecondStage, Lang::En) => "2nd stage",
    };
    let type_lbl = match (app.info_recycle_bin_type_filter, lang) {
        (RecycleBinTypeFilter::All, Lang::Es) => "Todos",
        (RecycleBinTypeFilter::Folders, Lang::Es) => "Carpetas",
        (RecycleBinTypeFilter::Files, Lang::Es) => "Ficheros",
        (RecycleBinTypeFilter::All, Lang::En) => "All",
        (RecycleBinTypeFilter::Folders, Lang::En) => "Folders",
        (RecycleBinTypeFilter::Files, Lang::En) => "Files",
    };
    let filter_lbl = if app.info_recycle_bin_filter.trim().is_empty() {
        lang.tr("(ninguno)", "(none)")
    } else {
        app.info_recycle_bin_filter.as_str()
    };
    let sort_lbl = match (app.info_recycle_bin_sort_by, lang) {
        (RecycleBinSortBy::DeletedDate, Lang::Es) => "Fecha",
        (RecycleBinSortBy::Name, Lang::Es) => "Nombre",
        (RecycleBinSortBy::Size, Lang::Es) => "Tamaño",
        (RecycleBinSortBy::Location, Lang::Es) => "Ubicación",
        (RecycleBinSortBy::DeletedDate, Lang::En) => "Date",
        (RecycleBinSortBy::Name, Lang::En) => "Name",
        (RecycleBinSortBy::Size, Lang::En) => "Size",
        (RecycleBinSortBy::Location, Lang::En) => "Location",
    };
    let sort_dir = if app.info_recycle_bin_sort_desc {
        "↓"
    } else {
        "↑"
    };

    let header_lines = if let Some(ref rb) = app.info_recycle_bin {
        vec![
            Line::from(vec![
                Span::styled(
                    lang.tr("Ámbito: ", "Scope: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    &rb.scope,
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    lang.tr(" | Elementos: ", " | Items: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format!(
                        "{} (1ª: {}, 2ª: {})",
                        rb.total_items, rb.first_stage_count, rb.second_stage_count
                    ),
                    Style::default().fg(Color::White),
                ),
                Span::styled(
                    lang.tr(" | Tamaño: ", " | Size: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format_bytes(rb.total_size_bytes),
                    Style::default()
                        .fg(Color::LightGreen)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("Etapa (s): ", "Stage (s): "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(stage_lbl, Style::default().fg(Color::Yellow)),
                Span::styled(
                    lang.tr(" | Tipo (t): ", " | Type (t): "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(type_lbl, Style::default().fg(Color::Yellow)),
                Span::styled(
                    lang.tr(" | Filtro (/): ", " | Filter (/): "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(filter_lbl, Style::default().fg(Color::White)),
                Span::styled(
                    lang.tr(" | Marcados: ", " | Marked: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format!("{}", app.info_recycle_bin_marked.len()),
                    Style::default()
                        .fg(Color::LightMagenta)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    lang.tr(" | Orden (o/d): ", " | Sort (o/d): "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format!("{} {}", sort_lbl, sort_dir),
                    Style::default().fg(Color::Cyan),
                ),
            ]),
        ]
    } else {
        vec![Line::from(Span::styled(
            lang.tr(
                "Pulsa 'r' o Enter para cargar la papelera de reciclaje del sitio.",
                "Press 'r' or Enter to load the site's Recycle Bin.",
            ),
            Style::default().fg(Color::DarkGray),
        ))]
    };

    let header_block = pane_block(
        lang.tr(" Papelera de Reciclaje ", " Recycle Bin "),
        focused,
    );
    f.render_widget(
        Paragraph::new(header_lines)
            .block(header_block)
            .wrap(Wrap { trim: true }),
        split[0],
    );

    let filtered = app.filtered_recycle_bin_items();
    let list_items: Vec<ListItem<'_>> = if filtered.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            if app.info_recycle_bin.is_none() {
                lang.tr("  (Sin cargar)", "  (Not loaded)")
            } else {
                lang.tr(
                    "  (No hay elementos que coincidan con el filtro)",
                    "  (No items match the current filter)",
                )
            },
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        filtered
            .iter()
            .map(|item| {
                let marked = app.info_recycle_bin_marked.contains(&item.id);
                let mark_str = if marked { "[✓]" } else { "[ ]" };
                let icon = if item.is_folder { "📁" } else { "📄" };
                let stage_tag = match (item.item_state, lang) {
                    (2, Lang::Es) => "[2ª]",
                    (2, Lang::En) => "[2nd]",
                    (_, Lang::Es) => "[1ª]",
                    (_, Lang::En) => "[1st]",
                };
                let date_short = item
                    .deleted_date
                    .get(..16)
                    .map(|s| s.replace('T', " "))
                    .unwrap_or_else(|| item.deleted_date.clone());
                let size_str = if item.is_folder && item.size_bytes == 0 {
                    "-".to_string()
                } else {
                    format_bytes(item.size_bytes)
                };
                let by = if item.deleted_by_name.is_empty() {
                    item.deleted_by_email.as_str()
                } else {
                    item.deleted_by_name.as_str()
                };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("{} ", mark_str),
                        Style::default().fg(if marked {
                            Color::LightMagenta
                        } else {
                            Color::DarkGray
                        }),
                    ),
                    Span::raw(format!("{} ", icon)),
                    Span::styled(
                        format!("{} ", stage_tag),
                        Style::default().fg(if item.item_state == 2 {
                            Color::LightRed
                        } else {
                            Color::Yellow
                        }),
                    ),
                    Span::styled(
                        item.leaf_name.clone(),
                        Style::default()
                            .fg(if item.is_folder {
                                Color::Cyan
                            } else {
                                Color::White
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("  ({})  {}  {}  {}", size_str, date_short, by, item.dir_name),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]))
            })
            .collect()
    };

    let list_block = pane_block(
        lang.tr(
            " Elementos eliminados [Espacio: Marcar | Enter/R: Restaurar] ",
            " Deleted Items [Space: Mark | Enter/R: Restore] ",
        ),
        focused,
    );

    let list_widget = List::new(list_items).block(list_block).highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    );
    render_scrollable_list(
        f,
        list_widget,
        split[1],
        &app.scroll.info_recycle_bin,
        filtered.len(),
        app.info_recycle_bin_selected_idx,
        focused,
    );

    let detail_lines = if let Some(sel) = filtered.get(app.info_recycle_bin_selected_idx) {
        let stage_full = match (sel.item_state, lang) {
            (2, Lang::Es) => "2ª etapa (Colección)",
            (2, Lang::En) => "2nd stage (Site Collection)",
            (_, Lang::Es) => "1ª etapa (Usuario)",
            (_, Lang::En) => "1st stage (User)",
        };
        let by_full = if sel.deleted_by_email.is_empty() {
            sel.deleted_by_name.clone()
        } else if sel.deleted_by_name.is_empty() {
            sel.deleted_by_email.clone()
        } else {
            format!("{} ({})", sel.deleted_by_name, sel.deleted_by_email)
        };
        vec![
            Line::from(vec![
                Span::styled(
                    lang.tr("Elemento: ", "Item: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    &sel.leaf_name,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  [{} | {} | {}]", sel.item_type_label, stage_full, format_bytes(sel.size_bytes)),
                    Style::default().fg(Color::Cyan),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("Ubicación original: ", "Original location: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(&sel.dir_name, Style::default().fg(Color::Yellow)),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("Eliminado por: ", "Deleted by: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(by_full),
                Span::styled(
                    lang.tr(" | Fecha: ", " | Date: "),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::raw(&sel.deleted_date),
            ]),
        ]
    } else {
        vec![Line::from(Span::styled(
            lang.tr(
                "Selecciona un fichero o carpeta para ver su ruta original y restaurarlo.",
                "Select a file or folder to view its original path and restore it.",
            ),
            Style::default().fg(Color::DarkGray),
        ))]
    };

    let detail_block = Block::default()
        .title(lang.tr(" Detalle del Elemento ", " Item Details "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(detail_lines)
            .block(detail_block)
            .wrap(Wrap { trim: true }),
        split[2],
    );
}

fn draw_info_role_definitions_pane(f: &mut Frame<'_>, app: &App, area: Rect, focused: bool) {
    let lang = app.lang;
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(7),
        ])
        .split(area);

    let custom_count = app
        .site_role_definitions
        .iter()
        .filter(|r| r.role_type_kind == 0 && !r.hidden)
        .count();
    let header_line = Line::from(vec![
        Span::styled(
            lang.tr("Niveles de permiso del sitio: ", "Site Permission Levels: "),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                "{} ({} {})",
                app.site_role_definitions.len(),
                custom_count,
                lang.tr("personalizado(s)", "custom")
            ),
            Style::default().fg(Color::White),
        ),
    ]);
    let header_block = pane_block(
        lang.tr(
            " Niveles de Permiso [n: Nuevo | e: Editar | d: Eliminar | x: Exportar JSON | i: Importar JSON | r: Recargar] ",
            " Permission Levels [n: New | e: Edit | d: Delete | x: Export JSON | i: Import JSON | r: Reload] ",
        ),
        focused,
    );
    f.render_widget(Paragraph::new(header_line).block(header_block), split[0]);

    let mut list_state = ratatui::widgets::ListState::default();
    if !app.site_role_definitions.is_empty() {
        let clamped = app
            .selected_role_def_idx
            .min(app.site_role_definitions.len().saturating_sub(1));
        list_state.select(Some(clamped));
    }

    let items: Vec<ListItem<'_>> = app
        .site_role_definitions
        .iter()
        .enumerate()
        .map(|(idx, rd)| {
            let is_sel = idx == app.selected_role_def_idx;
            let is_custom = rd.role_type_kind == 0;
            let badge = if is_custom { "[Custom]" } else { "[Built-in]" };
            let badge_color = if is_custom {
                Color::LightGreen
            } else {
                Color::DarkGray
            };
            let name_style = if is_sel && focused {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else if is_sel {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<11}", badge), Style::default().fg(badge_color)),
                Span::styled(format!("{} ", rd.name), name_style),
                Span::styled(
                    format!("(Id {}, High={}, Low={})", rd.id, rd.base_permissions_high, rd.base_permissions_low),
                    Style::default().fg(Color::DarkGray),
                ),
            ]))
        })
        .collect();

    let list_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if focused { Color::Cyan } else { Color::DarkGray }));
    f.render_stateful_widget(
        List::new(items).block(list_block),
        split[1],
        &mut list_state,
    );

    let detail_lines = if let Some(rd) = app.site_role_definitions.get(app.selected_role_def_idx) {
        let perms = crate::roles::decode_permission_bits(
            rd.base_permissions_high,
            rd.base_permissions_low,
        );
        let perms_text = if perms.is_empty() {
            lang.tr("(ninguno)", "(none)").to_string()
        } else {
            perms.join(", ")
        };
        vec![
            Line::from(vec![
                Span::styled(
                    format!("{} ", rd.name),
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if rd.role_type_kind == 0 {
                        lang.tr("(Personalizado — editable)", "(Custom — editable)")
                    } else {
                        lang.tr("(Integrado — solo lectura)", "(Built-in — read-only)")
                    },
                    Style::default().fg(Color::DarkGray),
                ),
            ]),
            Line::from(Span::styled(
                if rd.description.trim().is_empty() {
                    lang.tr("Sin descripción", "No description").to_string()
                } else {
                    rd.description.clone()
                },
                Style::default().fg(Color::White),
            )),
            Line::from(Span::styled(
                format!("{}: {}", lang.tr("Permisos", "Permissions"), perms_text),
                Style::default().fg(Color::Gray),
            )),
        ]
    } else {
        vec![Line::from(Span::styled(
            lang.tr(
                "No hay niveles de permiso cargados. Pulsa 'r' para recargar.",
                "No permission levels loaded. Press 'r' to reload.",
            ),
            Style::default().fg(Color::DarkGray),
        ))]
    };

    let detail_block = Block::default()
        .title(lang.tr(" Detalle del Nivel de Permiso ", " Permission Level Details "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(detail_lines)
            .block(detail_block)
            .wrap(Wrap { trim: true }),
        split[2],
    );
}
