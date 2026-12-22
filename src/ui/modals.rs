use super::centered_rect;
use super::widgets::{render_scrollable_list, render_scrollable_table};
use crate::app::{
    App, FolderAccessStatus, FolderAddGroupPicker, Modal, SyncMenuScope, STANDARD_ROLES,
};
use crate::clone_log::StepRunStatus;
use crate::i18n::Lang;
use crate::models::{
    analyze_permission_change_impact, DirectoryUser, FolderInheritanceSummary,
    FolderPermissionEntry, RecycleBinItem,
};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Clear, Gauge, List, ListItem, Paragraph, Row, Table, Wrap,
    },
    Frame,
};
use std::collections::HashSet;

fn modal_block<'a>(title: impl Into<Line<'a>>, color: Color) -> Block<'a> {
    Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(Style::default().fg(color).add_modifier(Modifier::BOLD))
}

pub(super) fn draw_modal(f: &mut Frame<'_>, app: &App) {
    let lang = app.lang;
    match &app.modal {
        Modal::None => {}
        Modal::Help => draw_help_modal(f, lang),
        Modal::TextInput {
            title,
            prompt,
            value,
            ..
        } => draw_text_input_modal(f, lang, title, prompt, value),
        Modal::AddUserToGroup {
            group_title,
            query,
            results,
            selected_idx,
            marked_identifiers,
            searching,
            ..
        } => {
            let status = if *searching {
                lang.tr(" (Buscando...)", " (Searching...)")
            } else {
                ""
            };
            let search_title = match lang {
                Lang::Es => format!(" Asignar Usuario(s) al Grupo '{}'{} ", group_title, status),
                Lang::En => format!(" Add User(s) to Group '{}'{} ", group_title, status),
            };
            let list_title = match lang {
                Lang::Es => format!(
                    " Resultados del Directorio ({}) — Seleccionados: {} ",
                    results.len(),
                    marked_identifiers.len()
                ),
                Lang::En => format!(
                    " Directory Results ({}) — Selected: {} ",
                    results.len(),
                    marked_identifiers.len()
                ),
            };
            draw_directory_user_picker_modal(
                f,
                app,
                DirectoryPickerView {
                    search_title,
                    border_color: Color::LightGreen,
                    query,
                    results,
                    selected_idx: *selected_idx,
                    marked_identifiers: Some(marked_identifiers),
                    list_title,
                    help_text: lang.tr(
                        " [↑/↓] Mover | [Tab] Marcar varios | [Ctrl+S] Buscar ahora | [Enter] Encolar en Staging | [Esc] Cancelar",
                        " [↑/↓] Move | [Tab] Multi-select | [Ctrl+S] Search now | [Enter] Queue in Staging | [Esc] Cancel",
                    ),
                },
            );
        }
        Modal::ManageGroupSiteRoles {
            group_title,
            roles,
            selected_idx,
            ..
        } => draw_manage_group_site_roles_modal(f, app, group_title, roles, *selected_idx),
        Modal::GrantFolderPermission {
            library_title,
            relative_folder_path,
            target_has_unique_roles,
            target_current_roles,
            inheritance,
            group_name,
            available_groups,
            group_picker_idx,
            available_roles,
            role_idx,
            copy_parent_roles,
            replace_inherited_roles,
            clear_subscopes,
            create_group_if_missing,
            active_field,
        } => draw_grant_permission_modal(
            f,
            lang,
            library_title,
            relative_folder_path,
            *target_has_unique_roles,
            target_current_roles,
            inheritance,
            group_name,
            available_groups,
            *group_picker_idx,
            available_roles,
            *role_idx,
            *copy_parent_roles,
            *replace_inherited_roles,
            *clear_subscopes,
            *create_group_if_missing,
            *active_field,
        ),
        Modal::ManageFolderPermissions {
            library_title,
            relative_folder_path,
            target_has_unique_roles,
            inheritance,
            entries,
            available_roles,
            selected_idx,
            add_picker,
            ..
        } => draw_manage_folder_permissions_modal(
            f,
            app,
            library_title,
            relative_folder_path,
            *target_has_unique_roles,
            inheritance,
            entries,
            available_roles,
            *selected_idx,
            add_picker.as_ref(),
        ),
        Modal::ConfirmResetFolderInheritance {
            library_title,
            relative_folder_path,
            inheritance,
        } => draw_confirm_reset_inheritance_modal(
            f,
            lang,
            library_title,
            relative_folder_path,
            inheritance,
        ),
        Modal::ConfirmApplyStaging { note } => draw_confirm_apply_modal(f, app, note),
        Modal::ConfirmRevertTransaction {
            tx_id,
            only_op_id,
            summary,
        } => draw_confirm_revert_modal(f, lang, *tx_id, *only_op_id, summary),
        Modal::ConfirmDeleteGroup {
            group_id,
            group_title,
            ..
        } => draw_confirm_delete_group_modal(f, lang, *group_id, group_title),
        Modal::ConfirmDeleteLibrary {
            library_title,
            item_count,
            ..
        } => draw_confirm_delete_library_modal(f, lang, library_title, *item_count),
        Modal::SyncControlMenu {
            scope,
            selected_idx,
        } => draw_sync_control_modal(f, app, *scope, *selected_idx),
        Modal::ConfirmDestructiveClone {
            source_url,
            target_url,
            typed_confirm,
        } => draw_confirm_destructive_clone_modal(f, lang, source_url, target_url, typed_confirm),
        Modal::ConfirmDestructiveCloneImport {
            plan_path,
            source_url,
            target_url,
            ops,
            destructive_count,
            typed_confirm,
        } => draw_confirm_destructive_clone_import_modal(
            f,
            lang,
            plan_path,
            source_url,
            target_url,
            ops.len(),
            *destructive_count,
            typed_confirm,
        ),
        Modal::CheckUserPermissionsPicker {
            query,
            results,
            selected_idx,
            searching,
        } => {
            let status = if *searching {
                lang.tr(" (Buscando...)", " (Searching...)")
            } else {
                ""
            };
            let search_title = match lang {
                Lang::Es => format!(" Comprobar Permisos de Usuario{} ", status),
                Lang::En => format!(" Check User Permissions{} ", status),
            };
            let list_title = match lang {
                Lang::Es => format!(" Resultados del Directorio ({}) ", results.len()),
                Lang::En => format!(" Directory Results ({}) ", results.len()),
            };
            draw_directory_user_picker_modal(
                f,
                app,
                DirectoryPickerView {
                    search_title,
                    border_color: Color::Cyan,
                    query,
                    results,
                    selected_idx: *selected_idx,
                    marked_identifiers: None,
                    list_title,
                    help_text: lang.tr(
                        " [↑/↓] Mover | [Ctrl+S / Tab] Buscar ahora | [Enter] Comprobar usuario | [Esc] Cancelar",
                        " [↑/↓] Move | [Ctrl+S / Tab] Search now | [Enter] Check user | [Esc] Cancel",
                    ),
                },
            );
        }
        Modal::ConfirmRestoreRecycleBin { items } => {
            draw_confirm_restore_recycle_bin_modal(f, lang, items)
        }
        Modal::EditRoleDefinition {
            is_new,
            name,
            description,
            high,
            low,
            cursor,
            editing_field,
            ..
        } => draw_edit_role_definition_modal(
            f,
            lang,
            *is_new,
            name,
            description,
            *high,
            *low,
            *cursor,
            *editing_field,
        ),
        Modal::ClonePlanningProgress => draw_clone_planning_modal(f, app),
        Modal::CloneExecutionLog => draw_clone_execution_modal(f, app),
        Modal::ConfirmSendAccessEmail {
            to,
            cc,
            subject,
            method,
            active_field,
        } => draw_confirm_send_access_email_modal(
            f,
            app,
            to,
            cc,
            subject,
            *method,
            *active_field,
        ),
    }
}

fn draw_help_modal(f: &mut Frame<'_>, lang: Lang) {
    let area = centered_rect(78, 88, f.area());
    f.render_widget(Clear, area);
    let lines = match lang {
        Lang::Es => vec![
            Line::from(Span::styled(
                "Atajos de Teclado de SPOIberia",
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("• Selector de Sitios:"),
            Line::from("  Enter       Abrir sitio SharePoint seleccionado"),
            Line::from("  /           Filtrar lista local de sitios"),
            Line::from("  s           Buscar sitios en todo el tenant M365 y verificar permisos"),
            Line::from("  u           Abrir un sitio introduciendo su URL manualmente"),
            Line::from("  c           Marcar sitio seleccionado como Origen para Clonado"),
            Line::from(""),
            Line::from("• Módulo 1 — Grupos y Usuarios (Pestaña 1):"),
            Line::from("  a           Buscar usuario M365 y encolar alta en el grupo (o en [SCA])"),
            Line::from("  d / Supr    Borrar grupo custom (panel izq., con confirmación; protege estándar/SCA) o baja de usuario (panel der.)"),
            Line::from("  g           Crear nuevo grupo de SharePoint en el sitio"),
            Line::from("  p           Editar niveles de permiso del grupo en el sitio (Leer, Editar, ...)"),
            Line::from("  Espacio     Marcar/desmarcar varios grupos para exportar (panel izq.)"),
            Line::from("  e / E       Exportar miembros de grupo(s) marcado(s)/actual (e) o todos (E) a CSV/JSON"),
            Line::from(""),
            Line::from("• Módulo 2 — Bibliotecas, Carpetas y Sync Offline (Pestaña 2):"),
            Line::from("  Enter       Entrar en carpeta seleccionada (o subir si '..' está seleccionado)"),
            Line::from("  Backspace/u Subir un nivel en el árbol de carpetas"),
            Line::from("  n / b       Crear nueva carpeta en nivel actual (n) o nueva biblioteca (b)"),
            Line::from("  D           Eliminar biblioteca personalizada seleccionada (con confirmación; protege la predeterminada)"),
            Line::from("  o / O       Abrir menú Sync/OneDrive en biblioteca (o) o Sync/OneDrive/Compartir/Bibliotecas en sitio (O)"),
            Line::from("  p / d       Permisos de carpeta o biblioteca raíz (←/→ nivel, a añadir grupo, d quitar)"),
            Line::from("  P / x       Permisos avanzados de herencia (P) o restaurar herencia (x) en carpeta/biblioteca"),
            Line::from("  i / e       Importar matriz de carpetas/permisos CSV/JSON (i) o exportar (e)"),
            Line::from(""),
            Line::from("• Módulo 3 — Clonar Sitio (Pestaña 3):"),
            Line::from("  Espacio     Activar/desactivar opciones y alternar modo Aditivo / Destructivo"),
            Line::from("  s / Enter   Fijar URL Origen (s) y planificar con progreso en vivo en Staging (Enter)"),
            Line::from("  e / i       Exportar plan a JSON con progreso en vivo (e) o importar plan JSON validado (i)"),
            Line::from("  L           Abrir log de ejecución/verificación y tiempo total (f auto-scroll, e exportar .log)"),
            Line::from(""),
            Line::from("• Módulo 4 — Otros (Pestaña 4):"),
            Line::from("  ↑ / ↓ (j/k) Métrica de almacenamiento, Comprobar permisos, Papelera y Roles (Niveles de permiso)"),
            Line::from("              Permisos: u usuario, s ámbito, p carpeta, f carpetas (únicas), i heredadas, e exportar CSV/JSON, m enviar correo"),
            Line::from("              Papelera: Espacio marcar, Enter/R restaurar, / filtrar, s etapa, t tipo, o/d ordenar, r recargar"),
            Line::from("              Roles: n nuevo, Enter/e editar, d eliminar, x exportar JSON, i importar JSON"),
            Line::from(""),
            Line::from("• Staging y Transacciones SQLite (Pestaña 5 / Global):"),
            Line::from("  A           APLICAR todos los cambios en Staging y registrar transacción en SQLite"),
            Line::from("  d / X       Descartar ítem de Staging (d) o vaciar la cola (X)"),
            Line::from("  R / r / L   Revertir transacción (R) u operación (r); reabrir último log de clonado (L)"),
            Line::from(""),
            Line::from(Span::styled(
                "Pulsa Esc o ? para cerrar esta ayuda",
                Style::default().fg(Color::Yellow),
            )),
        ],
        Lang::En => vec![
            Line::from(Span::styled(
                "SPOIberia Keyboard Shortcuts",
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("• Site Selector:"),
            Line::from("  Enter       Open selected SharePoint site"),
            Line::from("  /           Filter local site list"),
            Line::from("  s           Search sites across M365 tenant and verify permissions"),
            Line::from("  u           Open a site by entering its URL manually"),
            Line::from("  c           Mark selected site as Clone Source"),
            Line::from(""),
            Line::from("• Module 1 — Groups & Users (Tab 1):"),
            Line::from("  a           Search M365 user and queue addition to group (or [SCA])"),
            Line::from("  d / Del     Delete custom group (left pane, with confirmation; protects standard/SCA) or remove user (right pane)"),
            Line::from("  g           Create new SharePoint group on site"),
            Line::from("  p           Edit site permission levels for the selected group (Read, Edit, ...)"),
            Line::from("  Space       Mark/unmark multiple groups for export (left pane)"),
            Line::from("  e / E       Export marked/selected group(s) (e) or all groups (E) members to CSV/JSON"),
            Line::from(""),
            Line::from("• Module 2 — Libraries, Folders & Offline Sync (Tab 2):"),
            Line::from("  Enter       Open selected folder (or go up when '..' is selected)"),
            Line::from("  Backspace/u Go up one level in folder tree"),
            Line::from("  n / b       Create new folder in current level (n) or new library (b)"),
            Line::from("  D           Delete selected custom library (with confirmation; protects default library)"),
            Line::from("  o / O       Open Sync/OneDrive menu for library (o) or site Sync/OneDrive/Sharing/Libraries (O)"),
            Line::from("  p / d       Manage folder or root library permissions (←/→ level, a add group, d remove)"),
            Line::from("  P / x       Advanced inheritance options (P) or reset inheritance (x) on folder/library"),
            Line::from("  i / e       Import folders/permissions CSV/JSON matrix (i) or export (e)"),
            Line::from(""),
            Line::from("• Module 3 — Clone Site (Tab 3):"),
            Line::from("  Space       Toggle options and switch between Additive / Destructive mode"),
            Line::from("  s / Enter   Set Source URL (s) and build clone plan with live progress in Staging (Enter)"),
            Line::from("  e / i       Export JSON clone plan with live progress (e) or import validated JSON plan (i)"),
            Line::from("  L           Open clone execution/verification log & total time (f auto-scroll, e export .log)"),
            Line::from(""),
            Line::from("• Module 4 — Other (Tab 4):"),
            Line::from("  ↑ / ↓ (j/k) Storage metrics, Check permissions, Recycle Bin, and Roles (Permission levels)"),
            Line::from("              Perms: u user, s scope, p folder, f folders (unique), i inherited, e export CSV/JSON, m send email"),
            Line::from("              Recycle Bin: Space mark, Enter/R restore, / filter, s stage, t type, o/d sort, r refresh"),
            Line::from("              Roles: n new, Enter/e edit, d delete, x export JSON, i import JSON"),
            Line::from(""),
            Line::from("• Staging & SQLite Transactions (Tab 5 / Global):"),
            Line::from("  A           APPLY all Staging changes and record transaction in SQLite"),
            Line::from("  d / X       Discard item from Staging (d) or clear queue (X)"),
            Line::from("  R / r / L   Revert full transaction (R) or operation (r); reopen last clone log (L)"),
            Line::from(""),
            Line::from(Span::styled(
                "Press Esc or ? to close this help",
                Style::default().fg(Color::Yellow),
            )),
        ],
    };
    let block = modal_block(lang.tr(" Ayuda de SPOIberia ", " SPOIberia Help "), Color::Yellow);
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_text_input_modal(f: &mut Frame<'_>, lang: Lang, title: &str, prompt: &str, value: &str) {
    let area = centered_rect(65, 28, f.area());
    f.render_widget(Clear, area);
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(prompt, Style::default().fg(Color::Cyan))),
        Line::from(""),
        Line::from(Span::styled(
            format!(" > {}█", value),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                " [Enter] Confirmar   [Esc] Cancelar",
                " [Enter] Confirm   [Esc] Cancel",
            ),
            Style::default().fg(Color::Gray),
        )),
    ];
    let block = modal_block(format!(" {} ", title), Color::Yellow);
    f.render_widget(Paragraph::new(lines).block(block), area);
}

#[allow(clippy::too_many_arguments)]
fn draw_manage_group_site_roles_modal(
    f: &mut Frame<'_>,
    app: &App,
    group_title: &str,
    roles: &[(String, String, bool)],
    selected_idx: usize,
) {
    let lang = app.lang;
    let area = centered_rect(76, 65, f.area());
    f.render_widget(Clear, area);

    let outer = modal_block(
        match lang {
            Lang::Es => format!(" Niveles de Permiso del Grupo '{}' ", group_title),
            Lang::En => format!(" Permission Levels for Group '{}' ", group_title),
        },
        Color::Cyan,
    );

    let inner = outer.inner(area);
    f.render_widget(outer, area);

    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(5)])
        .split(inner);

    let header = Paragraph::new(vec![
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    " Grupo: {} — Marca o desmarca niveles de permiso a nivel de sitio:",
                    group_title
                ),
                Lang::En => format!(
                    " Group: {} — Toggle site-level permission levels:",
                    group_title
                ),
            },
            Style::default().fg(Color::Yellow),
        )),
        Line::from(Span::styled(
            lang.tr(
                " [↑/↓] Mover | [Espacio / Enter] Alternar en Staging | [Esc] Cerrar",
                " [↑/↓] Move | [Space / Enter] Toggle in Staging | [Esc] Close",
            ),
            Style::default().fg(Color::Gray),
        )),
    ]);
    f.render_widget(header, parts[0]);

    let site_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("");

    let items: Vec<ListItem<'_>> = roles
        .iter()
        .enumerate()
        .map(|(idx, (role_name, desc, currently_assigned))| {
            let staged = app
                .staging
                .site_role_staging_state(site_url, group_title, role_name);
            let is_sel = idx == selected_idx;
            let bg = if is_sel {
                super::SELECTION_BG
            } else {
                Color::Reset
            };

            let (tag, tag_style) = match staged {
                Some(true) => (
                    "[+ STAGED]",
                    Style::default()
                        .fg(Color::LightGreen)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Some(false) => (
                    "[- STAGED]",
                    Style::default()
                        .fg(Color::LightRed)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD | Modifier::CROSSED_OUT),
                ),
                None if *currently_assigned => (
                    lang.tr("[✓ ACTIVO]", "[✓ ACTIVE]"),
                    Style::default()
                        .fg(Color::Cyan)
                        .bg(bg)
                        .add_modifier(Modifier::BOLD),
                ),
                None => (
                    "[        ]",
                    Style::default().fg(Color::DarkGray).bg(bg),
                ),
            };

            let name_style = if staged == Some(false) {
                Style::default()
                    .fg(Color::LightRed)
                    .bg(bg)
                    .add_modifier(Modifier::CROSSED_OUT)
            } else {
                Style::default()
                    .fg(Color::White)
                    .bg(bg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    })
            };

            let mut spans = vec![
                Span::styled(format!(" {} ", tag), tag_style),
                Span::styled(format!("{:<22}", role_name), name_style),
            ];
            if !desc.is_empty() {
                let short_desc: String = desc.chars().take(48).collect();
                spans.push(Span::styled(
                    format!(" — {}", short_desc),
                    Style::default().fg(Color::Gray).bg(bg),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    render_scrollable_list(
        f,
        List::new(items).block(Block::default().borders(Borders::TOP).border_style(Style::default().fg(Color::DarkGray))),
        parts[1],
        &app.scroll.modal_group_roles,
        roles.len(),
        selected_idx,
        true,
    );
}

struct DirectoryPickerView<'a> {
    search_title: String,
    border_color: Color,
    query: &'a str,
    results: &'a [DirectoryUser],
    selected_idx: usize,
    marked_identifiers: Option<&'a HashSet<String>>,
    list_title: String,
    help_text: &'a str,
}

fn draw_directory_user_picker_modal(
    f: &mut Frame<'_>,
    app: &App,
    view: DirectoryPickerView<'_>,
) {
    let lang = app.lang;
    let area = centered_rect(76, 70, f.area());
    f.render_widget(Clear, area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    let search_block = modal_block(view.search_title, view.border_color);
    let search_line = Line::from(vec![
        Span::styled(
            lang.tr(
                " Buscar en directorio (o escribe email/UPN): ",
                " Search directory (or type email/UPN): ",
            ),
            Style::default().fg(Color::Cyan),
        ),
        Span::styled(
            format!("{}█", view.query),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    f.render_widget(Paragraph::new(search_line).block(search_block), chunks[0]);

    let items: Vec<ListItem<'_>> = view
        .results
        .iter()
        .enumerate()
        .map(|(idx, u)| {
            let ident = u.identifier();
            let is_marked = view
                .marked_identifiers
                .is_some_and(|set| set.contains(ident));
            let is_sel = idx == view.selected_idx;
            let prefix = if view.marked_identifiers.is_some() {
                if is_marked {
                    " [✓] "
                } else {
                    " [ ] "
                }
            } else if is_sel {
                "▸ "
            } else {
                "  "
            };
            let style = if is_sel {
                super::selected_row_style()
            } else if is_marked {
                Style::default().fg(Color::LightGreen)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(Span::styled(
                format!(
                    "{}{:<30} <{}> ({})",
                    prefix,
                    u.display_name,
                    ident,
                    u.department.as_deref().unwrap_or("-")
                ),
                style,
            )))
        })
        .collect();

    let list_block = modal_block(view.list_title, Color::Cyan);
    render_scrollable_list(
        f,
        List::new(items).block(list_block),
        chunks[1],
        &app.scroll.modal_users,
        view.results.len(),
        view.selected_idx,
        true,
    );

    let help_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(Style::default().fg(Color::Gray));
    f.render_widget(Paragraph::new(view.help_text).block(help_block), chunks[2]);
}

#[allow(clippy::too_many_arguments)]
fn draw_grant_permission_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    library_title: &str,
    relative_folder_path: &str,
    target_has_unique_roles: bool,
    target_current_roles: &[FolderPermissionEntry],
    inheritance: &FolderInheritanceSummary,
    group_name: &str,
    available_groups: &[String],
    group_picker_idx: Option<usize>,
    available_roles: &[String],
    role_idx: usize,
    copy_parent_roles: bool,
    replace_inherited_roles: bool,
    clear_subscopes: bool,
    create_group_if_missing: bool,
    active_field: usize,
) {
    let area = centered_rect(82, 78, f.area());
    f.render_widget(Clear, area);
    let role_name = available_roles
        .get(role_idx)
        .map(|s| s.as_str())
        .or_else(|| STANDARD_ROLES.get(role_idx).copied())
        .unwrap_or("Read");
    let roles_total = if available_roles.is_empty() {
        STANDARD_ROLES.len()
    } else {
        available_roles.len()
    };
    let group_hint = if available_groups.is_empty() {
        String::new()
    } else if let Some(idx) = group_picker_idx {
        format!(" [←/→ {}/{}]", idx + 1, available_groups.len())
    } else {
        match lang {
            Lang::Es => format!(" (←/→ elegir de {} grupos)", available_groups.len()),
            Lang::En => format!(" (←/→ pick from {} groups)", available_groups.len()),
        }
    };
    let impact = analyze_permission_change_impact(
        target_has_unique_roles,
        target_current_roles,
        inheritance,
        group_name,
        role_name,
        copy_parent_roles,
        clear_subscopes,
    );

    let field_style = |idx: usize| -> Style {
        if active_field == idx {
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        }
    };

    let yes = lang.tr("Sí", "Yes");
    let no = "No";
    let state_badge = if target_has_unique_roles {
        lang.tr(
            "Permisos ÚNICOS (herencia ya rota)",
            "UNIQUE permissions (inheritance already broken)",
        )
        .to_string()
    } else {
        match lang {
            Lang::Es => format!("Hereda actualmente de: {}", inheritance.inherited_from_label),
            Lang::En => format!("Currently inherits from: {}", inheritance.inherited_from_label),
        }
    };

    let target_display = if relative_folder_path.trim_matches('/').is_empty() {
        match lang {
            Lang::Es => format!("Biblioteca raíz '{}'", library_title),
            Lang::En => format!("Library root '{}'", library_title),
        }
    } else {
        format!("{}/{}", library_title, relative_folder_path)
    };
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                if relative_folder_path.trim_matches('/').is_empty() {
                    lang.tr("  Biblioteca:      ", "  Target library: ")
                } else {
                    lang.tr("  Carpeta destino: ", "  Target folder: ")
                },
                Style::default().fg(Color::Gray),
            ),
            Span::styled(
                target_display,
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                lang.tr("  Estado actual:   ", "  Current state: "),
                Style::default().fg(Color::Gray),
            ),
            Span::styled(
                state_badge,
                Style::default().fg(if target_has_unique_roles {
                    Color::Yellow
                } else {
                    Color::LightGreen
                }),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  1. Grupo SharePoint (auto-crear={}): {}█{}",
                    create_group_if_missing, group_name, group_hint
                ),
                Lang::En => format!(
                    "  1. SharePoint Group (auto-create={}): {}█{}",
                    create_group_if_missing, group_name, group_hint
                ),
            },
            field_style(0),
        )),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  2. Nivel de Permiso (←/→ para cambiar): < {} > [{}/{}]",
                    role_name,
                    role_idx + 1,
                    roles_total
                ),
                Lang::En => format!(
                    "  2. Permission Level (←/→ to change): < {} > [{}/{}]",
                    role_name,
                    role_idx + 1,
                    roles_total
                ),
            },
            field_style(1),
        )),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  3. CopyParentRoles (copiar permisos heredados al romper): [{}]",
                    if copy_parent_roles { yes } else { no }
                ),
                Lang::En => format!(
                    "  3. CopyParentRoles (copy inherited roles on break):       [{}]",
                    if copy_parent_roles { yes } else { no }
                ),
            },
            field_style(2),
        )),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  4. Reemplazar rol previo del mismo grupo (evita suma):     [{}]",
                    if replace_inherited_roles { yes } else { no }
                ),
                Lang::En => format!(
                    "  4. Replace existing role for same group (avoid union):     [{}]",
                    if replace_inherited_roles { yes } else { no }
                ),
            },
            field_style(3),
        )),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  5. ClearSubscopes (resetear permisos únicos en subcarpetas):[{}]",
                    if clear_subscopes { yes } else { no }
                ),
                Lang::En => format!(
                    "  5. ClearSubscopes (wipe unique roles on child folders):    [{}]",
                    if clear_subscopes { yes } else { no }
                ),
            },
            field_style(4),
        )),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr("  ── Impacto en herencias ──", "  ── Inheritance Impact ──"),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )),
    ];

    if impact.disconnects_from_parent {
        lines.push(Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  • Romperá la herencia desde '{}': cambios futuros arriba NO se propagarán aquí.",
                    inheritance.inherited_from_label
                ),
                Lang::En => format!(
                    "  • Will break inheritance from '{}': future parent changes will NOT propagate here.",
                    inheritance.inherited_from_label
                ),
            },
            Style::default().fg(Color::Cyan),
        )));
    }
    if !impact.conflicting_roles.is_empty() {
        let old_str = impact.conflicting_roles.join(", ");
        if replace_inherited_roles {
            lines.push(Line::from(Span::styled(
                match lang {
                    Lang::Es => format!(
                        "  ✓ '{}' ya tenía [{}]: se revocará antes de asignar [{}].",
                        group_name.trim(), old_str, role_name
                    ),
                    Lang::En => format!(
                        "  ✓ '{}' already had [{}]: will revoke it before granting [{}].",
                        group_name.trim(), old_str, role_name
                    ),
                },
                Style::default().fg(Color::LightGreen),
            )));
        } else {
            lines.push(Line::from(Span::styled(
                match lang {
                    Lang::Es => format!(
                        "  ⚠ '{}' ya tiene [{}]: en SharePoint los roles se SUMAN si no los reemplazas.",
                        group_name.trim(), old_str
                    ),
                    Lang::En => format!(
                        "  ⚠ '{}' already has [{}]: SharePoint UNIONS roles unless replaced.",
                        group_name.trim(), old_str
                    ),
                },
                Style::default().fg(Color::Yellow),
            )));
        }
    }
    if impact.will_lose_parent_roles {
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  ⚠ CopyParentRoles=No eliminará aquí los permisos heredados de otros grupos (ej. Owners/Members).",
                "  ⚠ CopyParentRoles=No will drop inherited permissions for all other groups on this folder.",
            ),
            Style::default().fg(Color::LightRed),
        )));
    }
    if impact.triggers_limited_access_upward {
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  ℹ Este grupo no existe en niveles superiores: SharePoint añadirá 'Acceso limitado' arriba.",
                "  ℹ Group is not on parent scopes: SharePoint will grant 'Limited Access' on ancestors.",
            ),
            Style::default().fg(Color::Gray),
        )));
    }
    if impact.wipes_child_unique_scopes {
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  ⚠ ClearSubscopes=Sí borrará los permisos únicos ya configurados en subcarpetas descendientes.",
                "  ⚠ ClearSubscopes=Yes will wipe existing unique permissions on descendant subfolders.",
            ),
            Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.tr(
            "  [Tab / ↑ / ↓] Campo | [Espacio] Alternar | [←/→] Rol | [Enter] Encolar | [Esc] Cancelar",
            "  [Tab / ↑ / ↓] Field | [Space] Toggle | [←/→] Role | [Enter] Queue | [Esc] Cancel",
        ),
        Style::default().fg(Color::Gray),
    )));

    let block = modal_block(
        lang.tr(
            " Asignar Permiso Único a Carpeta ",
            " Grant Unique Folder Permission ",
        ),
        Color::Yellow,
    );
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

#[allow(clippy::too_many_arguments)]
fn draw_manage_folder_permissions_modal(
    f: &mut Frame<'_>,
    app: &App,
    library_title: &str,
    relative_folder_path: &str,
    target_has_unique_roles: bool,
    inheritance: &FolderInheritanceSummary,
    entries: &[(String, String, String)],
    available_roles: &[String],
    selected_idx: usize,
    add_picker: Option<&FolderAddGroupPicker>,
) {
    let lang = app.lang;
    let area = centered_rect(86, 76, f.area());
    f.render_widget(Clear, area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    let note_line = if target_has_unique_roles {
        Line::from(Span::styled(
            lang.tr(
                "  Estado: Permisos ÚNICOS (herencia ya rota en esta carpeta)",
                "  State: UNIQUE permissions (inheritance broken on this folder)",
            ),
            Style::default().fg(Color::Yellow),
        ))
    } else {
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  Estado: Hereda de '{}' (cualquier cambio romperá la herencia con CopyParentRoles=Sí)",
                    inheritance.inherited_from_label
                ),
                Lang::En => format!(
                    "  State: Inherits from '{}' (any change breaks inheritance with CopyParentRoles=Yes)",
                    inheritance.inherited_from_label
                ),
            },
            Style::default().fg(Color::Cyan),
        ))
    };

    let is_library_root = relative_folder_path.trim_matches('/').is_empty();
    let header_target = if is_library_root {
        match lang {
            Lang::Es => format!("  Biblioteca raíz: {}", library_title),
            Lang::En => format!("  Library root: {}", library_title),
        }
    } else {
        format!("  {}/{}", library_title, relative_folder_path)
    };
    let modal_title = if is_library_root {
        lang.tr(
            " Gestionar Permisos de Biblioteca Raíz ",
            " Manage Root Library Permissions ",
        )
    } else {
        lang.tr(" Gestionar Permisos de Carpeta ", " Manage Folder Permissions ")
    };
    let header = Paragraph::new(vec![
        Line::from(Span::styled(
            header_target,
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        )),
        note_line,
    ])
    .block(modal_block(modal_title, Color::Yellow));
    f.render_widget(header, chunks[0]);

    if let Some(picker) = add_picker {
        let picker_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(4), Constraint::Min(4)])
            .split(chunks[1]);

        let role_name = available_roles
            .get(picker.role_idx)
            .map(|s| s.as_str())
            .or_else(|| STANDARD_ROLES.get(picker.role_idx).copied())
            .unwrap_or("Read");
        let roles_total = if available_roles.is_empty() {
            STANDARD_ROLES.len()
        } else {
            available_roles.len()
        };

        let controls = Paragraph::new(vec![
            Line::from(vec![
                Span::styled(
                    lang.tr("  Filtrar o escribir grupo nuevo: ", "  Filter or type new group: "),
                    Style::default().fg(Color::Cyan),
                ),
                Span::styled(
                    format!("{}█", picker.filter),
                    Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    lang.tr("  Nivel de Acceso (←/→): ", "  Access Level (←/→): "),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(
                    format!("< {} > [{}/{}]", role_name, picker.role_idx + 1, roles_total),
                    Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
                ),
            ]),
        ])
        .block(modal_block(
            lang.tr(" Añadir Grupo a Carpeta ", " Add Group to Folder "),
            Color::Cyan,
        ));
        f.render_widget(controls, picker_chunks[0]);

        let q = picker.filter.trim().to_lowercase();
        let filtered: Vec<&String> = picker
            .available_groups
            .iter()
            .filter(|g| q.is_empty() || g.to_lowercase().contains(&q))
            .collect();

        let mut items: Vec<ListItem<'_>> = filtered
            .iter()
            .enumerate()
            .map(|(idx, grp)| {
                let is_sel = idx == picker.selected_group_idx;
                let style = if is_sel {
                    Style::default()
                        .bg(super::SELECTION_BG)
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                };
                ListItem::new(format!("  {}", grp)).style(style)
            })
            .collect();

        if items.is_empty() {
            let msg = if picker.filter.trim().is_empty() {
                lang.tr(
                    "  (Todos los grupos del sitio ya tienen acceso; escribe un nombre para crear uno nuevo)",
                    "  (All site groups already have access; type a name to create a new one)",
                )
                .to_string()
            } else {
                match lang {
                    Lang::Es => format!(
                        "  (Sin coincidencias — pulsa Enter para crear y añadir el grupo '{}')",
                        picker.filter.trim()
                    ),
                    Lang::En => format!(
                        "  (No matches — press Enter to create and add group '{}')",
                        picker.filter.trim()
                    ),
                }
            };
            items.push(ListItem::new(Line::from(Span::styled(
                msg,
                Style::default().fg(Color::Yellow),
            ))));
        }

        render_scrollable_list(
            f,
            List::new(items).block(
                Block::default()
                    .title(lang.tr(" Grupos Disponibles del Sitio ", " Available Site Groups "))
                    .borders(Borders::ALL)
                    .border_type(BorderType::Thick)
                    .border_style(Style::default().fg(Color::DarkGray)),
            ),
            picker_chunks[1],
            &app.scroll.modal_folder_add_group,
            filtered.len().max(1),
            picker.selected_group_idx,
            true,
        );

        let footer = Paragraph::new(lang.tr(
            " [↑/↓] Elegir Grupo | [←/→] Nivel de Acceso | [Escribe] Filtrar/Nuevo | [Enter] Añadir | [Esc] Volver",
            " [↑/↓] Pick Group | [←/→] Access Level | [Type] Filter/New | [Enter] Add | [Esc] Back",
        ))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Thick)
                .border_style(Style::default().fg(Color::Gray)),
        );
        f.render_widget(footer, chunks[2]);
        return;
    }

    let site_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("");
    let rows = app.folder_access_rows(site_url, library_title, relative_folder_path, entries);

    let table_header = Row::new(vec![
        lang.tr("Estado", "Status"),
        lang.tr("Grupo / Principal", "Group / Principal"),
        lang.tr("Tipo", "Type"),
        lang.tr("Nivel de Acceso (←/→)", "Access Level (←/→)"),
    ])
    .style(
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )
    .bottom_margin(1);

    let table_rows: Vec<Row<'_>> = if rows.is_empty() {
        vec![Row::new(vec![
            "-".to_string(),
            lang.tr(
                "(Sin grupos asignados — pulsa 'a' para añadir)",
                "(No assigned groups — press 'a' to add)",
            )
            .to_string(),
            "-".to_string(),
            "-".to_string(),
        ])
        .style(Style::default().fg(Color::DarkGray))]
    } else {
        rows.iter()
            .enumerate()
            .map(|(idx, r)| {
                let is_sel = idx == selected_idx;
                let bg = if is_sel {
                    super::SELECTION_BG
                } else {
                    Color::Reset
                };
                let (status_label, mut style) = match r.status {
                    FolderAccessStatus::Active => (
                        lang.tr("Activo", "Active"),
                        Style::default().fg(Color::White).bg(bg),
                    ),
                    FolderAccessStatus::Added => (
                        lang.tr("[+ ALTA]", "[+ ADD]"),
                        Style::default()
                            .fg(Color::LightGreen)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    FolderAccessStatus::Changed => (
                        lang.tr("[~ CAMBIO]", "[~ EDIT]"),
                        Style::default()
                            .fg(Color::Yellow)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    FolderAccessStatus::Removed => (
                        lang.tr("[- BAJA]", "[- REMOVE]"),
                        Style::default()
                            .fg(Color::LightRed)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD | Modifier::CROSSED_OUT),
                    ),
                };
                if is_sel {
                    style = style.add_modifier(Modifier::BOLD);
                }

                let role_cell = match r.status {
                    FolderAccessStatus::Changed => {
                        let orig = r.original_role.as_deref().unwrap_or("-");
                        if is_sel {
                            format!("< {} → {} >", orig, r.effective_role)
                        } else {
                            format!("{} → {}", orig, r.effective_role)
                        }
                    }
                    FolderAccessStatus::Removed => r.effective_role.clone(),
                    _ => {
                        if is_sel {
                            format!("< {} >", r.effective_role)
                        } else {
                            r.effective_role.clone()
                        }
                    }
                };

                Row::new(vec![
                    status_label.to_string(),
                    r.principal_name.clone(),
                    r.principal_type.clone(),
                    role_cell,
                ])
                .style(style)
            })
            .collect()
    };

    let table = Table::new(
        table_rows,
        [
            Constraint::Length(12),
            Constraint::Percentage(40),
            Constraint::Length(18),
            Constraint::Percentage(30),
        ],
    )
    .header(table_header)
    .block(modal_block(
        match lang {
            Lang::Es => format!(" Grupos con Acceso ({}) ", rows.len()),
            Lang::En => format!(" Groups with Access ({}) ", rows.len()),
        },
        Color::Cyan,
    ));

    render_scrollable_table(
        f,
        table,
        chunks[1],
        &app.scroll.modal_folder_perms,
        rows.len().max(1),
        selected_idx,
        true,
    );

    let footer = Paragraph::new(lang.tr(
        " [↑/↓] Grupo | [←/→] Cambiar Nivel | [a] Añadir Grupo | [d] Quitar Grupo | [Esc] Cerrar",
        " [↑/↓] Group | [←/→] Change Level | [a] Add Group | [d] Remove Group | [Esc] Close",
    ))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Thick)
            .border_style(Style::default().fg(Color::Gray)),
    );
    f.render_widget(footer, chunks[2]);
}

fn draw_confirm_reset_inheritance_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    library_title: &str,
    relative_folder_path: &str,
    inheritance: &FolderInheritanceSummary,
) {
    let area = centered_rect(76, 46, f.area());
    f.render_widget(Clear, area);
    let inherited_roles_str = if inheritance.inherited_roles.is_empty() {
        lang.tr("(los roles actuales del padre)", "(current parent roles)")
            .to_string()
    } else {
        inheritance
            .inherited_roles
            .iter()
            .map(|r| format!("{}: [{}]", r.principal_title, r.roles.join(",")))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let is_library_root = relative_folder_path.trim_matches('/').is_empty();
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            if is_library_root {
                match lang {
                    Lang::Es => format!("  Biblioteca raíz: {}", library_title),
                    Lang::En => format!("  Library root:    {}", library_title),
                }
            } else {
                match lang {
                    Lang::Es => format!("  Carpeta: {}/{}", library_title, relative_folder_path),
                    Lang::En => format!("  Folder:  {}/{}", library_title, relative_folder_path),
                }
            },
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  Volverá a heredar permisos de: {}",
                    inheritance.inherited_from_label
                ),
                Lang::En => format!(
                    "  Will resume inheriting permissions from: {}",
                    inheritance.inherited_from_label
                ),
            },
            Style::default().fg(Color::Yellow),
        )),
        Line::from(Span::styled(
            format!("  ↳ {}", inherited_roles_str),
            Style::default().fg(Color::Gray),
        )),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  Los permisos únicos actuales de esta carpeta se perderán (reversible vía SQLite Rollback).",
                "  Current unique permissions on this folder will be cleared (reversible via SQLite Rollback).",
            ),
            Style::default().fg(Color::White),
        )),
        Line::from(""),
        Line::from(Span::styled(
            match lang {
                Lang::Es => "  ¿Encolar restauración de herencia?  [S / Enter] Sí   [N / Esc] No",
                Lang::En => "  Queue inheritance reset?           [Y / Enter] Yes  [N / Esc] No",
            },
            Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
        )),
    ];
    let block = modal_block(
        lang.tr(
            " Restaurar Herencia de Carpeta ",
            " Reset Folder Inheritance ",
        ),
        Color::Yellow,
    );
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_confirm_apply_modal(f: &mut Frame<'_>, app: &App, note: &str) {
    let lang = app.lang;
    let destructive_cnt = app.staging.destructive_ops_count();
    let is_destructive = destructive_cnt > 0;
    let area = centered_rect(76, if is_destructive { 66 } else { 60 }, f.area());
    f.render_widget(Clear, area);
    let mut lines = vec![Line::from("")];
    if is_destructive {
        lines.push(Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  ⚠⚠⚠ ALERTA: {} operación(es) DESTRUCTIVA(S) borrarán datos/grupos en SharePoint (NO reversible) ⚠⚠⚠",
                    destructive_cnt
                ),
                Lang::En => format!(
                    "  ⚠⚠⚠ ALERT: {} DESTRUCTIVE operation(s) will delete data/groups in SharePoint (NOT reversible) ⚠⚠⚠",
                    destructive_cnt
                ),
            },
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        match lang {
            Lang::Es => format!(
                "  Se van a ejecutar {} operación(es) en SharePoint Online y registrar la transacción en SQLite:",
                app.staging.len()
            ),
            Lang::En => format!(
                "  About to execute {} operation(s) in SharePoint Online and record transaction in SQLite:",
                app.staging.len()
            ),
        },
        Style::default()
            .fg(if is_destructive {
                Color::LightRed
            } else {
                Color::LightGreen
            })
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(match lang {
        Lang::Es => format!("  Resumen: {}", app.staging.build_summary_for(lang)),
        Lang::En => format!("  Summary: {}", app.staging.build_summary_for(lang)),
    }));
    lines.push(Line::from(""));

    for (i, op) in app.staging.ops.iter().take(8).enumerate() {
        let op_style = if op.is_destructive() {
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        lines.push(Line::from(Span::styled(
            format!("   {:>2}. {}", i + 1, op.label_for(lang)),
            op_style,
        )));
    }
    if app.staging.len() > 8 {
        lines.push(Line::from(match lang {
            Lang::Es => format!("   ... y {} operación(es) más", app.staging.len() - 8),
            Lang::En => format!("   ... and {} more operation(s)", app.staging.len() - 8),
        }));
    }

    if app.last_staging_source.starts_with("SITE_CLONE:") {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  ℹ Modo Clonado: verás cada paso en vivo, se verificará el destino y podrás exportar un fichero .log al finalizar.",
                "  ℹ Clone Mode: live step-by-step window with destination verification and .log export upon completion.",
            ),
            Style::default().fg(Color::Cyan),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(
            lang.tr("  Nota / Motivo (opcional): ", "  Note / Reason (optional): "),
            Style::default().fg(Color::Cyan),
        ),
        Span::styled(format!("{}█", note), Style::default().fg(Color::White)),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.tr(
            "  [Enter] APLICAR CAMBIOS AHORA   [Esc] Cancelar",
            "  [Enter] APPLY CHANGES NOW   [Esc] Cancel",
        ),
        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
    )));

    let block = modal_block(
        if is_destructive {
            lang.tr(
                " ⚠ CONFIRMAR APLICACIÓN DESTRUCTIVA (BORRARÁ DATOS EN DESTINO) ",
                " ⚠ CONFIRM DESTRUCTIVE APPLY (WILL DELETE TARGET DATA) ",
            )
        } else {
            lang.tr(
                " Confirmar Aplicación de Cambios (Transacción SQLite) ",
                " Confirm Apply Changes (SQLite Transaction) ",
            )
        },
        if is_destructive {
            Color::LightRed
        } else {
            Color::LightGreen
        },
    );
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_confirm_revert_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    tx_id: i64,
    only_op_id: Option<i64>,
    summary: &str,
) {
    let area = centered_rect(65, 35, f.area());
    f.render_widget(Clear, area);
    let target_desc = match (only_op_id, lang) {
        (Some(op_id), Lang::Es) => format!("la operación #{} de la transacción #{}", op_id, tx_id),
        (Some(op_id), Lang::En) => format!("operation #{} of transaction #{}", op_id, tx_id),
        (None, Lang::Es) => format!("TODA la transacción #{} (en orden inverso LIFO)", tx_id),
        (None, Lang::En) => format!("ENTIRE transaction #{} (in reverse LIFO order)", tx_id),
    };
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!("  ¿Seguro que deseas REVERTIR (Rollback) {}?", target_desc),
                Lang::En => format!("  Are you sure you want to REVERT (Rollback) {}?", target_desc),
            },
            Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(match lang {
            Lang::Es => format!("  Detalle: {}", summary),
            Lang::En => format!("  Detail: {}", summary),
        }),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  [Enter / y / s] Sí, Revertir en SharePoint   [Esc / n] Cancelar",
                "  [Enter / y] Yes, Revert in SharePoint   [Esc / n] Cancel",
            ),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )),
    ];
    let block = modal_block(
        lang.tr(
            " Confirmar Reversión (Rollback) ",
            " Confirm Revert (Rollback) ",
        ),
        Color::LightRed,
    );
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_confirm_delete_group_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    group_id: i64,
    group_title: &str,
) {
    let area = centered_rect(65, 34, f.area());
    f.render_widget(Clear, area);
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  ¿Seguro que deseas ELIMINAR el grupo custom '{}' (ID: {})?",
                    group_title, group_id
                ),
                Lang::En => format!(
                    "  Are you sure you want to DELETE custom group '{}' (ID: {})?",
                    group_title, group_id
                ),
            },
            Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(lang.tr(
            "  Acción DESTRUCTIVA: esta operación no es reversible desde SQLite.",
            "  DESTRUCTIVE action: this operation is not reversible from SQLite.",
        )),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  [Enter / y / s] Sí, encolar borrado   [Esc / n] Cancelar",
                "  [Enter / y] Yes, queue deletion   [Esc / n] Cancel",
            ),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )),
    ];
    let block = modal_block(
        lang.tr(" Confirmar Borrado de Grupo ", " Confirm Group Deletion "),
        Color::LightRed,
    );
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_confirm_delete_library_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    library_title: &str,
    item_count: u64,
) {
    let area = centered_rect(68, 36, f.area());
    f.render_widget(Clear, area);
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "  ¿Seguro que deseas ELIMINAR la biblioteca '{}' ({} ítems)?",
                    library_title, item_count
                ),
                Lang::En => format!(
                    "  Are you sure you want to DELETE library '{}' ({} items)?",
                    library_title, item_count
                ),
            },
            Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(lang.tr(
            "  Acción DESTRUCTIVA: no es reversible desde SQLite (recuperable en Papelera de SharePoint).",
            "  DESTRUCTIVE action: not reversible from SQLite (recoverable from SharePoint Recycle Bin).",
        )),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  [Enter / y / s] Sí, encolar borrado   [Esc / n] Cancelar",
                "  [Enter / y] Yes, queue deletion   [Esc / n] Cancel",
            ),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )),
    ];
    let block = modal_block(
        lang.tr(
            " Confirmar Borrado de Biblioteca ",
            " Confirm Library Deletion ",
        ),
        Color::LightRed,
    );
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn format_sync_toggle_labels(
    lang: Lang,
    sync_eff: bool,
    sync_staged: bool,
    od_eff: bool,
    od_staged: bool,
    plural_od: bool,
    both_blocked: bool,
) -> (String, String, String) {
    let sync_star = if sync_staged { "*" } else { "" };
    let od_star = if od_staged { "*" } else { "" };
    let sync_txt = format!(
        "{}{} -> {}",
        if sync_eff {
            lang.tr("Bloqueada", "Blocked")
        } else {
            lang.tr("Activa", "Active")
        },
        sync_star,
        if sync_eff {
            lang.tr("Permitir", "Allow")
        } else {
            lang.tr("Bloquear", "Block")
        }
    );
    let od_hidden = if plural_od {
        lang.tr("Ocultos", "Hidden")
    } else {
        lang.tr("Oculto", "Hidden")
    };
    let od_visible = if plural_od {
        lang.tr("Visibles", "Visible")
    } else {
        lang.tr("Visible", "Visible")
    };
    let od_txt = format!(
        "{}{} -> {}",
        if od_eff { od_hidden } else { od_visible },
        od_star,
        if od_eff {
            lang.tr("Mostrar", "Show")
        } else {
            lang.tr("Ocultar", "Hide")
        }
    );
    let comb_txt = if both_blocked {
        lang.tr("Permitir ambos", "Allow both").to_string()
    } else {
        lang.tr("Bloquear ambos", "Block both").to_string()
    };
    (sync_txt, od_txt, comb_txt)
}

fn draw_sync_control_modal(
    f: &mut Frame<'_>,
    app: &App,
    scope: SyncMenuScope,
    selected_idx: usize,
) {
    let lang = app.lang;
    let area = centered_rect(78, 58, f.area());
    f.render_widget(Clear, area);

    let site_url = app
        .current_site
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or("");

    let (title, scope_desc, options, keys_hint) = match scope {
        SyncMenuScope::SelectedLibrary => {
            let lib = app.selected_library();
            let lib_name = lib.map(|l| l.title.as_str()).unwrap_or("-");
            let sync_eff = lib
                .map(|l| app.effective_library_sync_excluded(l))
                .unwrap_or(false);
            let od_eff = lib
                .map(|l| app.effective_library_shortcuts_hidden(l))
                .unwrap_or(false);
            let sync_staged = lib
                .and_then(|l| app.staging.library_sync_staging_state(site_url, &l.id))
                .is_some();
            let od_staged = lib
                .and_then(|l| app.staging.library_shortcut_staging_state(site_url, &l.id))
                .is_some();
            let (sync_state, od_state, combined_state) = format_sync_toggle_labels(
                lang,
                sync_eff,
                sync_staged,
                od_eff,
                od_staged,
                false,
                sync_eff && od_eff,
            );
            let opts = match lang {
                Lang::Es => vec![
                    format!(
                        "  [1] Sincronización SharePoint (ExcludeFromOfflineClient)   [{}]",
                        sync_state
                    ),
                    format!(
                        "  [2] Accesos directos a OneDrive (Botón barra de comandos)  [{}]",
                        od_state
                    ),
                    format!(
                        "  [3] Ambos (Sincronización SharePoint + Accesos OneDrive)   [{}]",
                        combined_state
                    ),
                ],
                Lang::En => vec![
                    format!(
                        "  [1] SharePoint Sync (ExcludeFromOfflineClient)             [{}]",
                        sync_state
                    ),
                    format!(
                        "  [2] OneDrive Shortcuts (Command bar button)                [{}]",
                        od_state
                    ),
                    format!(
                        "  [3] Both (SharePoint Sync + OneDrive Shortcuts)            [{}]",
                        combined_state
                    ),
                ],
            };
            (
                match lang {
                    Lang::Es => format!(
                        " Control Sync / Accesos OneDrive — Biblioteca '{}' ",
                        lib_name
                    ),
                    Lang::En => format!(
                        " Sync / OneDrive Shortcuts Control — Library '{}' ",
                        lib_name
                    ),
                },
                match lang {
                    Lang::Es => format!("Ámbito: Biblioteca '{}'", lib_name),
                    Lang::En => format!("Scope: Library '{}'", lib_name),
                },
                opts,
                lang.tr(
                    "  [↑/↓] Mover | [Enter / 1 / 2 / 3] Encolar en Staging | [Esc] Cancelar",
                    "  [↑/↓] Move | [Enter / 1 / 2 / 3] Queue in Staging | [Esc] Cancel",
                ),
            )
        }
        SyncMenuScope::SiteAndLibraries => {
            let site_name = app
                .current_site
                .as_ref()
                .map(|s| s.title.as_str())
                .unwrap_or("-");
            let sync_eff = app.effective_all_libraries_sync_excluded();
            let od_eff = app.effective_all_libraries_shortcuts_hidden();
            let sharing_eff = app.effective_site_members_can_share();
            let sharing_blocked = !sharing_eff;
            let sync_staged = app.staging.site_sync_staging_state(site_url).is_some()
                || app
                    .libraries
                    .iter()
                    .any(|l| app.staging.library_sync_staging_state(site_url, &l.id).is_some());
            let od_staged = app.libraries.iter().any(|l| {
                app.staging
                    .library_shortcut_staging_state(site_url, &l.id)
                    .is_some()
            });
            let sharing_staged = app.staging.site_sharing_staging_state(site_url).is_some();
            let (sync_state, od_state, _) = format_sync_toggle_labels(
                lang,
                sync_eff,
                sync_staged,
                od_eff,
                od_staged,
                true,
                sync_eff && (app.libraries.is_empty() || od_eff),
            );
            let sharing_star = if sharing_staged { "*" } else { "" };
            let sharing_state = format!(
                "{}{} -> {}",
                if sharing_blocked {
                    lang.tr("Bloqueado", "Blocked")
                } else {
                    lang.tr("Activo", "Active")
                },
                sharing_star,
                if sharing_blocked {
                    lang.tr("Permitir", "Allow")
                } else {
                    lang.tr("Bloquear", "Block")
                }
            );
            let libs_manage_opt = app.effective_site_members_can_manage_lists();
            let (_, custom_manage_count) = app.unrestricted_non_owner_groups_summary();
            let libs_manage_blocked = !libs_manage_opt.unwrap_or(false);
            let libs_manage_star = if app.site_members_manage_lists_staged() {
                "*"
            } else {
                ""
            };
            let libs_manage_state = match libs_manage_opt {
                None => lang.tr("N/D (sin grupos)", "N/A (no groups)").to_string(),
                Some(true) => {
                    let extra = if custom_manage_count > 0 {
                        format!(" (+{} grp)", custom_manage_count)
                    } else {
                        String::new()
                    };
                    format!(
                        "{}{}{} -> {}",
                        lang.tr("Activo", "Active"),
                        extra,
                        libs_manage_star,
                        lang.tr("Bloquear", "Block")
                    )
                }
                Some(false) => format!(
                    "{}{} -> {}",
                    lang.tr("Bloqueado", "Blocked"),
                    libs_manage_star,
                    lang.tr("Permitir", "Allow")
                ),
            };
            let all_blocked = sync_eff
                && (app.libraries.is_empty() || od_eff)
                && sharing_blocked
                && libs_manage_blocked;
            let all_state = if all_blocked {
                lang.tr("Permitir todos", "Allow all").to_string()
            } else {
                lang.tr("Bloquear todos", "Block all").to_string()
            };
            let opts = match lang {
                Lang::Es => vec![
                    format!(
                        "  [1] Sincronización SharePoint (ExcludeFromOfflineClient)    [{}]",
                        sync_state
                    ),
                    format!(
                        "  [2] Accesos directos a OneDrive (Botón barra de comandos)   [{}]",
                        od_state
                    ),
                    format!(
                        "  [3] Compartir por miembros (MembersCanShare)                [{}]",
                        sharing_state
                    ),
                    format!(
                        "  [4] Crear/gestionar bibliotecas por Integrantes (Edit→Contr)[{}]",
                        libs_manage_state
                    ),
                    format!(
                        "  [5] Todos (Sync + OneDrive + Compartir + Bloq. bibliotecas) [{}]",
                        all_state
                    ),
                ],
                Lang::En => vec![
                    format!(
                        "  [1] SharePoint Sync (ExcludeFromOfflineClient)              [{}]",
                        sync_state
                    ),
                    format!(
                        "  [2] OneDrive Shortcuts (Command bar button)                 [{}]",
                        od_state
                    ),
                    format!(
                        "  [3] Member Sharing (MembersCanShare)                        [{}]",
                        sharing_state
                    ),
                    format!(
                        "  [4] Members create/manage libraries (Edit→Contribute)       [{}]",
                        libs_manage_state
                    ),
                    format!(
                        "  [5] All (Sync + OneDrive + Sharing + Block lib management)  [{}]",
                        all_state
                    ),
                ],
            };
            (
                match lang {
                    Lang::Es => format!(
                        " Control Sync / OneDrive / Compartir / Bibliotecas — '{}' ",
                        site_name
                    ),
                    Lang::En => format!(
                        " Sync / OneDrive / Sharing / Libraries Control — '{}' ",
                        site_name
                    ),
                },
                match lang {
                    Lang::Es => format!(
                        "Ámbito: Sitio '{}' y sus {} biblioteca(s)",
                        site_name,
                        app.libraries.len()
                    ),
                    Lang::En => format!(
                        "Scope: Site '{}' and its {} library/libraries",
                        site_name,
                        app.libraries.len()
                    ),
                },
                opts,
                lang.tr(
                    "  [↑/↓] Mover | [Enter / 1..5] Encolar en Staging | [Esc] Cancelar",
                    "  [↑/↓] Move | [Enter / 1..5] Queue in Staging | [Esc] Cancel",
                ),
            )
        }
    };

    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("  {}", scope_desc),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )),
        Line::from(lang.tr(
            "  Selecciona qué subopción quieres alternar en Staging:",
            "  Select which suboption to toggle in Staging:",
        )),
        Line::from(""),
    ];

    for (idx, text) in options.iter().enumerate() {
        let style = if idx == selected_idx {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        lines.push(Line::from(Span::styled(text.clone(), style)));
    }

    lines.push(Line::from(""));
    if scope == SyncMenuScope::SelectedLibrary {
        lines.push(Line::from(Span::styled(
            lang.tr(
                "  Nota: Compartir por miembros (MembersCanShare) aplica a todo el sitio; gestiónalo con [O].",
                "  Note: Member sharing (MembersCanShare) applies to the whole site; manage it with [O].",
            ),
            Style::default().fg(Color::Yellow),
        )));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        keys_hint,
        Style::default().fg(Color::Gray),
    )));

    let block = modal_block(title, Color::Cyan);
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_confirm_destructive_clone_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    source_url: &str,
    target_url: &str,
    typed_confirm: &str,
) {
    let area = centered_rect(78, 56, f.area());
    f.render_widget(Clear, area);
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  ⚠⚠⚠ ADVERTENCIA: CLONADO EN MODO DESTRUCTIVO ⚠⚠⚠",
                "  ⚠⚠⚠ WARNING: DESTRUCTIVE CLONE MODE ⚠⚠⚠",
            ),
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(match lang {
            Lang::Es => format!("  Sitio ORIGEN:  {}", source_url),
            Lang::En => format!("  SOURCE Site: {}", source_url),
        }),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!("  Sitio DESTINO: {}", target_url),
                Lang::En => format!("  TARGET Site: {}", target_url),
            },
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(lang.tr(
            "  Al aplicar el plan en Staging se ELIMINARÁN en el sitio DESTINO:",
            "  When applying the Staging plan, the following will be DELETED at TARGET:",
        )),
        Line::from(lang.tr(
            "    • Bibliotecas no predeterminadas, carpetas y archivos actuales",
            "    • Non-default libraries, existing folders and files",
        )),
        Line::from(lang.tr(
            "    • Grupos personalizados no presentes en origen y miembros actuales",
            "    • Custom groups missing in source and current group members",
        )),
        Line::from(Span::styled(
            lang.tr(
                "  Estas eliminaciones NO son reversibles mediante Rollback en SQLite.",
                "  These deletions are NOT reversible via SQLite Rollback.",
            ),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                lang.tr(
                    "  Escribe BORRAR para generar el plan en Staging: ",
                    "  Type DELETE to generate the Staging plan: ",
                ),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}█", typed_confirm),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  [Enter] Generar plan en Staging   [Esc] Cancelar",
                "  [Enter] Generate Staging plan   [Esc] Cancel",
            ),
            Style::default().fg(Color::Gray),
        )),
    ];
    let block = modal_block(
        lang.tr(
            " ⚠ CONFIRMAR CLONADO DESTRUCTIVO ⚠ ",
            " ⚠ CONFIRM DESTRUCTIVE CLONE ⚠ ",
        ),
        Color::LightRed,
    );
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

#[allow(clippy::too_many_arguments)]
fn draw_confirm_destructive_clone_import_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    plan_path: &str,
    source_url: &str,
    target_url: &str,
    total_ops: usize,
    destructive_count: usize,
    typed_confirm: &str,
) {
    let area = centered_rect(78, 58, f.area());
    f.render_widget(Clear, area);
    let src_display = if source_url.trim().is_empty() {
        "-"
    } else {
        source_url
    };
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  ⚠⚠⚠ ADVERTENCIA: PLAN IMPORTADO CON OPERACIONES DESTRUCTIVAS ⚠⚠⚠",
                "  ⚠⚠⚠ WARNING: IMPORTED PLAN CONTAINS DESTRUCTIVE OPERATIONS ⚠⚠⚠",
            ),
            Style::default()
                .fg(Color::White)
                .bg(Color::Red)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(match lang {
            Lang::Es => format!("  Fichero:       {}", plan_path),
            Lang::En => format!("  Plan file:     {}", plan_path),
        }),
        Line::from(match lang {
            Lang::Es => format!("  Sitio ORIGEN:  {}", src_display),
            Lang::En => format!("  SOURCE Site:   {}", src_display),
        }),
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!("  Sitio DESTINO: {}", target_url),
                Lang::En => format!("  TARGET Site:   {}", target_url),
            },
            Style::default()
                .fg(Color::LightRed)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(match lang {
            Lang::Es => format!(
                "  Operaciones:   {} total ({} destructiva(s))",
                total_ops, destructive_count
            ),
            Lang::En => format!(
                "  Operations:    {} total ({} destructive)",
                total_ops, destructive_count
            ),
        }),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  Las eliminaciones destructivas NO son reversibles mediante Rollback en SQLite.",
                "  Destructive deletions are NOT reversible via SQLite Rollback.",
            ),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                lang.tr(
                    "  Escribe BORRAR para cargar este plan en Staging: ",
                    "  Type DELETE to load this plan into Staging: ",
                ),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}█", typed_confirm),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            lang.tr(
                "  [Enter] Cargar plan en Staging   [Esc] Cancelar",
                "  [Enter] Load plan into Staging   [Esc] Cancel",
            ),
            Style::default().fg(Color::Gray),
        )),
    ];
    let block = modal_block(
        lang.tr(
            " ⚠ CONFIRMAR IMPORTACIÓN DESTRUCTIVA ⚠ ",
            " ⚠ CONFIRM DESTRUCTIVE IMPORT ⚠ ",
        ),
        Color::LightRed,
    );
    f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

fn draw_confirm_restore_recycle_bin_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    items: &[RecycleBinItem],
) {
    let area = centered_rect(72, 58, f.area());
    f.render_widget(Clear, area);

    let mut lines = vec![
        Line::from(Span::styled(
            match lang {
                Lang::Es => format!(
                    "Se restaurarán {} elemento(s) a su ubicación original en SharePoint:",
                    items.len()
                ),
                Lang::En => format!(
                    "{} item(s) will be restored to their original SharePoint location:",
                    items.len()
                ),
            },
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];

    for item in items.iter().take(8) {
        let icon = if item.is_folder { "📁" } else { "📄" };
        let stage = match (item.item_state, lang) {
            (2, Lang::Es) => "2ª",
            (2, Lang::En) => "2nd",
            (_, Lang::Es) => "1ª",
            (_, Lang::En) => "1st",
        };
        lines.push(Line::from(vec![
            Span::raw(format!("  {} [{}] ", icon, stage)),
            Span::styled(
                item.leaf_name.clone(),
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  <-  {}", item.dir_name),
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    }
    if items.len() > 8 {
        lines.push(Line::from(Span::styled(
            match lang {
                Lang::Es => format!("  ... y {} elemento(s) más", items.len() - 8),
                Lang::En => format!("  ... and {} more item(s)", items.len() - 8),
            },
            Style::default().fg(Color::Yellow),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.tr(
            "  [Enter / y] Confirmar restauración   [Esc / n] Cancelar",
            "  [Enter / y] Confirm restore          [Esc / n] Cancel",
        ),
        Style::default()
            .fg(Color::LightGreen)
            .add_modifier(Modifier::BOLD),
    )));

    let block = modal_block(
        lang.tr(
            " Restaurar de la Papelera de Reciclaje ",
            " Restore from Recycle Bin ",
        ),
        Color::Cyan,
    );
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_clone_planning_modal(f: &mut Frame<'_>, app: &App) {
    use crate::clone_log::PlanPhaseStatus;
    use crate::models::CloneMode;

    let lang = app.lang;
    let Some(ref state) = app.clone_plan_state else {
        return;
    };

    let area = centered_rect(86, 80, f.area());
    f.render_widget(Clear, area);

    let is_destructive = state.mode == CloneMode::Destructive || state.destructive_total > 0;
    let border_color = if is_destructive {
        Color::LightRed
    } else {
        Color::Cyan
    };

    let title = if state.export_path.is_some() {
        lang.tr(
            " Generando y Exportando Plan de Clonado (EN VIVO) ",
            " Generating & Exporting Clone Plan (LIVE) ",
        )
    } else {
        lang.tr(
            " Planificando Clonado SharePoint (EN VIVO) ",
            " Planning SharePoint Clone (LIVE) ",
        )
    };

    let outer_block = modal_block(title, border_color);
    let inner = outer_block.inner(area);
    f.render_widget(outer_block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5), // Header summary
            Constraint::Length(3), // Progress gauge
            Constraint::Min(6),    // Phase list
            Constraint::Length(5), // Live recent activity
            Constraint::Length(3), // Footer note
        ])
        .split(inner);

    let mode_badge = match (state.mode, lang) {
        (CloneMode::Destructive, Lang::Es) => "DESTRUCTIVO",
        (CloneMode::Destructive, Lang::En) => "DESTRUCTIVE",
        (CloneMode::Additive, Lang::Es) => "ADITIVO",
        (CloneMode::Additive, Lang::En) => "ADDITIVE",
    };
    let elapsed_txt = crate::clone_log::format_duration_human(state.elapsed_ms());
    let completed = state.completed_phases();
    let total = state.phases.len();

    let header_lines = vec![
        Line::from(vec![
            Span::styled(
                lang.tr(" Origen : ", " Source : "),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&state.source_url, Style::default().fg(Color::Yellow)),
        ]),
        Line::from(vec![
            Span::styled(
                lang.tr(" Destino: ", " Target : "),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&state.target_url, Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled(
                format!(" [{}]  |  ", mode_badge),
                Style::default().fg(border_color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                match lang {
                    Lang::Es => format!(
                        "{} operación(es) encolada(s) ({} destructiva(s))",
                        state.ops_total, state.destructive_total
                    ),
                    Lang::En => format!(
                        "{} operation(s) queued ({} destructive)",
                        state.ops_total, state.destructive_total
                    ),
                },
                Style::default().fg(Color::White),
            ),
        ]),
    ];
    let header_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(header_lines)
            .block(header_block)
            .wrap(Wrap { trim: false }),
        chunks[0],
    );

    const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let spinner = SPINNER_FRAMES[app.tick_count % SPINNER_FRAMES.len()];

    let ratio = if total == 0 {
        0.0
    } else {
        (completed as f64 / total as f64).clamp(0.0, 1.0)
    };
    let pct = (ratio * 100.0).round() as usize;
    let gauge_label = match lang {
        Lang::Es => format!(
            "{} {}/{} fases completadas ({}%) — ⏱ {}",
            spinner, completed, total, pct, elapsed_txt
        ),
        Lang::En => format!(
            "{} {}/{} phases completed ({}%) — ⏱ {}",
            spinner, completed, total, pct, elapsed_txt
        ),
    };
    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(lang.tr(" Progreso de Planificación ", " Planning Progress "))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::DarkGray)),
        )
        .gauge_style(
            Style::default()
                .fg(border_color)
                .bg(Color::Black)
                .add_modifier(Modifier::BOLD),
        )
        .ratio(ratio)
        .label(gauge_label);
    f.render_widget(gauge, chunks[1]);

    let phase_items: Vec<ListItem<'_>> = state
        .phases
        .iter()
        .enumerate()
        .map(|(idx, phase)| {
            let (icon, status_style) = match phase.status {
                PlanPhaseStatus::Pending => ("•", Style::default().fg(Color::DarkGray)),
                PlanPhaseStatus::Running => (
                    spinner,
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                ),
                PlanPhaseStatus::Done => (
                    "✓",
                    Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
                ),
            };
            let mut spans = vec![
                Span::styled(format!(" {} ", icon), status_style),
                Span::styled(
                    format!("{}. {} ", idx + 1, phase.label(lang)),
                    if phase.status == PlanPhaseStatus::Pending {
                        Style::default().fg(Color::Gray)
                    } else {
                        Style::default().fg(Color::White).add_modifier(Modifier::BOLD)
                    },
                ),
            ];
            if let Some(ms) = phase.duration_ms {
                spans.push(Span::styled(
                    format!(
                        "[+{} ops, {}]",
                        phase.ops_added,
                        crate::clone_log::format_duration_human(ms)
                    ),
                    Style::default().fg(Color::Cyan),
                ));
            } else if phase.status == PlanPhaseStatus::Running && phase.ops_added > 0 {
                spans.push(Span::styled(
                    format!("[+{} ops]", phase.ops_added),
                    Style::default().fg(Color::Yellow),
                ));
            }
            if let Some(ref detail) = phase.detail {
                spans.push(Span::styled(
                    format!(" — {}", detail),
                    Style::default().fg(Color::Gray),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let phases_list = List::new(phase_items).block(
        Block::default()
            .title(lang.tr(" Fases de Análisis ", " Analysis Phases "))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    f.render_widget(phases_list, chunks[2]);

    let activity_lines: Vec<Line<'_>> = if state.recent_activity.is_empty() {
        vec![Line::from(Span::styled(
            lang.tr(
                " Iniciando análisis de solo lectura...",
                " Starting read-only analysis...",
            ),
            Style::default().fg(Color::Gray),
        ))]
    } else {
        state
            .recent_activity
            .iter()
            .rev()
            .take(3)
            .rev()
            .map(|msg| Line::from(Span::styled(format!(" {}", msg), Style::default().fg(Color::Gray))))
            .collect()
    };
    let activity_block = Block::default()
        .title(lang.tr(" Actividad en Vivo ", " Live Activity "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(activity_lines)
            .block(activity_block)
            .wrap(Wrap { trim: false }),
        chunks[3],
    );

    let footer_text = if let Some(ref exp) = state.export_path {
        match lang {
            Lang::Es => format!(
                " Modo solo lectura: analizando sitios para exportar '{}' (sin cambios en SharePoint) | Ctrl+C cancelar",
                exp
            ),
            Lang::En => format!(
                " Read-only mode: analyzing sites to export '{}' (no changes applied yet) | Ctrl+C cancel",
                exp
            ),
        }
    } else {
        lang.tr(
            " Modo solo lectura: generando plan para Staging (no se aplican cambios aún) | Ctrl+C cancelar",
            " Read-only mode: building Staging plan (no changes applied yet) | Ctrl+C cancel",
        )
        .to_string()
    };
    let footer_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            footer_text,
            Style::default().fg(Color::Gray),
        )))
        .block(footer_block),
        chunks[4],
    );
}

fn draw_clone_execution_modal(f: &mut Frame<'_>, app: &App) {
    let lang = app.lang;
    let Some(ref exec) = app.clone_exec else {
        return;
    };

    let area = centered_rect(92, 88, f.area());
    f.render_widget(Clear, area);

    let (completed, verified_ok, verify_failed, failed, total) = exec.counts();
    let border_color = if !exec.finished {
        Color::Cyan
    } else if failed > 0 {
        Color::LightRed
    } else if verify_failed > 0 {
        Color::Yellow
    } else {
        Color::LightGreen
    };

    let title = if !exec.finished {
        lang.tr(
            " Ejecución y Verificación de Clonado SharePoint (EN VIVO) ",
            " SharePoint Clone Execution & Verification (LIVE) ",
        )
    } else {
        lang.tr(
            " Resultado de Clonado SharePoint — Log y Verificación en Destino ",
            " SharePoint Clone Result — Log & Destination Verification ",
        )
    };

    let outer_block = modal_block(title, border_color);
    let inner = outer_block.inner(area);
    f.render_widget(outer_block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4), // Header summary
            Constraint::Length(3), // Progress gauge
            Constraint::Min(5),    // Step list
            Constraint::Length(6), // Selected step detail + export status
            Constraint::Length(3), // Controls bar
        ])
        .split(inner);

    // 1. Header summary
    let pending_cnt = total.saturating_sub(completed);
    let tx_label = exec
        .transaction_id
        .map(|id| format!("#{}", id))
        .unwrap_or_else(|| "-".to_string());
    let final_badge = exec
        .final_status
        .as_deref()
        .unwrap_or(lang.tr("EN CURSO", "RUNNING"));
    let elapsed_txt = crate::clone_log::format_duration_human(exec.elapsed_ms());

    let header_lines = vec![
        Line::from(vec![
            Span::styled(
                lang.tr(" Origen: ", " Source: "),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&exec.source_url, Style::default().fg(Color::Yellow)),
            Span::styled("  ->  ", Style::default().fg(Color::Gray)),
            Span::styled(
                lang.tr("Destino: ", "Target: "),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&exec.target_url, Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled(
                format!(" Tx SQLite: {}  |  ", tx_label),
                Style::default().fg(Color::Gray),
            ),
            Span::styled(
                format!("[{}]  ", final_badge),
                Style::default().fg(border_color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                match lang {
                    Lang::Es => format!(
                        "✓ {} verificados   ! {} verif. fallida   ✗ {} errores   • {} pendientes",
                        verified_ok, verify_failed, failed, pending_cnt
                    ),
                    Lang::En => format!(
                        "✓ {} verified   ! {} verify failed   ✗ {} failed   • {} pending",
                        verified_ok, verify_failed, failed, pending_cnt
                    ),
                },
                Style::default().fg(Color::White),
            ),
        ]),
    ];
    let header_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(header_lines)
            .block(header_block)
            .wrap(Wrap { trim: false }),
        chunks[0],
    );

    // 2. Progress gauge
    let ratio = if total == 0 {
        if exec.finished {
            1.0
        } else {
            0.0
        }
    } else {
        (completed as f64 / total as f64).clamp(0.0, 1.0)
    };
    let pct = (ratio * 100.0).round() as usize;
    let gauge_label = match lang {
        Lang::Es => format!(
            "{}/{} pasos completados ({}%) — ⏱ {}",
            completed, total, pct, elapsed_txt
        ),
        Lang::En => format!(
            "{}/{} steps completed ({}%) — ⏱ {}",
            completed, total, pct, elapsed_txt
        ),
    };
    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(lang.tr(" Progreso Global ", " Overall Progress "))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::DarkGray)),
        )
        .gauge_style(
            Style::default()
                .fg(border_color)
                .bg(Color::Black)
                .add_modifier(Modifier::BOLD),
        )
        .ratio(ratio)
        .label(gauge_label);
    f.render_widget(gauge, chunks[1]);

    // 3. Step-by-step list
    const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let spinner = SPINNER_FRAMES[app.tick_count % SPINNER_FRAMES.len()];

    let step_items: Vec<ListItem<'_>> = if exec.steps.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            lang.tr("  (Sin pasos en el plan)", "  (No steps in plan)"),
            Style::default().fg(Color::DarkGray),
        )))]
    } else {
        exec.steps
            .iter()
            .enumerate()
            .map(|(idx, step)| {
                let is_sel = idx == exec.selected_idx;
                let (badge, status_tag, fg) = match step.status {
                    StepRunStatus::Pending => (
                        "[ ]".to_string(),
                        lang.tr("PENDIENTE", "PENDING"),
                        Color::DarkGray,
                    ),
                    StepRunStatus::Running => (
                        format!("[{}]", spinner),
                        lang.tr("EJECUTANDO", "RUNNING"),
                        Color::Yellow,
                    ),
                    StepRunStatus::Verifying => (
                        "[?]".to_string(),
                        lang.tr("VERIFICANDO", "VERIFYING"),
                        Color::Cyan,
                    ),
                    StepRunStatus::VerifiedOk => (
                        "[✓]".to_string(),
                        lang.tr("VERIFICADO OK", "VERIFIED OK"),
                        Color::LightGreen,
                    ),
                    StepRunStatus::VerifyFailed => (
                        "[!]".to_string(),
                        lang.tr("VERIF. FALLIDA", "VERIFY FAILED"),
                        Color::LightYellow,
                    ),
                    StepRunStatus::Failed => (
                        "[✗]".to_string(),
                        lang.tr("ERROR", "FAILED"),
                        Color::LightRed,
                    ),
                };

                let dur = match (step.exec_duration_ms, step.verify_duration_ms) {
                    (Some(e), Some(v)) => format!(" ({}ms + {}ms)", e, v),
                    (Some(e), None) => format!(" ({}ms)", e),
                    _ => String::new(),
                };

                let bg = if is_sel {
                    super::SELECTION_BG
                } else {
                    Color::Reset
                };
                let text_fg = if is_sel { Color::White } else { fg };
                let mod_flag = if is_sel
                    || matches!(
                        step.status,
                        StepRunStatus::Running | StepRunStatus::Verifying
                    ) {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                };

                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("{:>3}. {} ", step.seq_order, badge),
                        Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("[{}] ", status_tag),
                        Style::default().fg(fg).bg(bg).add_modifier(mod_flag),
                    ),
                    Span::styled(
                        format!("{}{}", step.label, dur),
                        Style::default().fg(text_fg).bg(bg).add_modifier(mod_flag),
                    ),
                ]))
            })
            .collect()
    };

    let steps_block = Block::default()
        .title(match lang {
            Lang::Es => format!(
                " Pasos del Clonado ({}/{}) — Seguimiento: {} ",
                completed,
                total,
                if exec.auto_scroll { "AUTO" } else { "MANUAL" }
            ),
            Lang::En => format!(
                " Clone Steps ({}/{}) — Follow: {} ",
                completed,
                total,
                if exec.auto_scroll { "AUTO" } else { "MANUAL" }
            ),
        })
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Cyan));

    render_scrollable_list(
        f,
        List::new(step_items).block(steps_block),
        chunks[2],
        &app.scroll.modal_clone_log,
        exec.steps.len(),
        exec.selected_idx,
        true,
    );

    // 4. Selected step detail + export banner
    let mut detail_lines = Vec::new();
    if let Some(step) = exec.steps.get(exec.selected_idx) {
        let timing = match (step.exec_duration_ms, step.verify_duration_ms) {
            (Some(e), Some(v)) => format!("exec: {} ms | verify: {} ms", e, v),
            (Some(e), None) => format!("exec: {} ms", e),
            _ => "-".to_string(),
        };
        detail_lines.push(Line::from(vec![
            Span::styled(
                format!(" #{:>03} [{}] ", step.seq_order, step.op_type),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ),
            Span::styled(&step.label, Style::default().fg(Color::White)),
            Span::styled(format!("  ({})", timing), Style::default().fg(Color::DarkGray)),
        ]));
        if let Some(ref ver_detail) = step.verification_detail {
            let ver_color = if step.status == StepRunStatus::VerifyFailed {
                Color::Yellow
            } else {
                Color::LightGreen
            };
            detail_lines.push(Line::from(Span::styled(
                format!(
                    " {}: {}",
                    lang.tr("Verificación en destino", "Destination verification"),
                    ver_detail
                ),
                Style::default().fg(ver_color),
            )));
        } else if let Some(ref exec_detail) = step.exec_detail {
            detail_lines.push(Line::from(Span::styled(
                format!(" {}: {}", lang.tr("Detalle", "Detail"), exec_detail),
                Style::default().fg(Color::Gray),
            )));
        }
        if let Some(ref err) = step.error {
            detail_lines.push(Line::from(Span::styled(
                format!(" Error: {}", err),
                Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
            )));
        }
    }
    if let Some(ref path) = exec.exported_path {
        detail_lines.push(Line::from(Span::styled(
            match lang {
                Lang::Es => format!(" ✓ Log exportado en: {}", path),
                Lang::En => format!(" ✓ Log exported to: {}", path),
            },
            Style::default()
                .fg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        )));
    } else if let Some(ref exp_err) = exec.export_error {
        detail_lines.push(Line::from(Span::styled(
            match lang {
                Lang::Es => format!(" ✗ Error exportando log: {}", exp_err),
                Lang::En => format!(" ✗ Log export error: {}", exp_err),
            },
            Style::default().fg(Color::LightRed),
        )));
    }

    let detail_block = Block::default()
        .title(lang.tr(
            " Detalle del Paso y Comprobación en Destino ",
            " Step Detail & Destination Verification ",
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(detail_lines)
            .block(detail_block)
            .wrap(Wrap { trim: false }),
        chunks[3],
    );

    // 5. Controls bar
    let controls_text = if !exec.finished {
        lang.tr(
            " [↑/↓/PgUp/PgDn] Revisar pasos | [f] Seguir paso activo | Ejecutando y comprobando cada paso en destino...",
            " [↑/↓/PgUp/PgDn] Inspect steps | [f] Follow active step | Executing and verifying each step at target...",
        )
    } else {
        lang.tr(
            " [e] Exportar log (.log) | [↑/↓/PgUp/PgDn] Revisar pasos | [Esc / Enter / q] Cerrar y recargar sitio",
            " [e] Export log (.log) | [↑/↓/PgUp/PgDn] Inspect steps | [Esc / Enter / q] Close and reload site",
        )
    };
    let controls_style = if exec.finished {
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Cyan)
    };
    let controls_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(controls_text, controls_style))).block(controls_block),
        chunks[4],
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_edit_role_definition_modal(
    f: &mut Frame<'_>,
    lang: Lang,
    is_new: bool,
    name: &str,
    description: &str,
    high: u64,
    low: u64,
    cursor: usize,
    editing_field: Option<crate::app::RoleEditField>,
) {
    let area = centered_rect(82, 82, f.area());
    f.render_widget(Clear, area);

    let title = if is_new {
        lang.tr(
            " Nuevo Nivel de Permiso Personalizado ",
            " New Custom Permission Level ",
        )
    } else {
        lang.tr(
            " Editar Nivel de Permiso Personalizado ",
            " Edit Custom Permission Level ",
        )
    };
    let block = modal_block(title, Color::Cyan);
    let inner = block.inner(area);
    f.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(inner);

    let name_marker = if editing_field == Some(crate::app::RoleEditField::Name) {
        "▌"
    } else {
        ""
    };
    let desc_marker = if editing_field == Some(crate::app::RoleEditField::Description) {
        "▌"
    } else {
        ""
    };
    let header_lines = vec![
        Line::from(vec![
            Span::styled(
                lang.tr(" Nombre [n]: ", " Name [n]: "),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}{}", name, name_marker),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                lang.tr(" Descripción [d]: ", " Description [d]: "),
                Style::default().fg(Color::Yellow),
            ),
            Span::styled(
                format!("{}{}", description, desc_marker),
                Style::default().fg(Color::White),
            ),
        ]),
        Line::from(Span::styled(
            format!(" High={} | Low={}", high, low),
            Style::default().fg(Color::DarkGray),
        )),
    ];
    f.render_widget(Paragraph::new(header_lines), chunks[0]);

    let bits = crate::roles::PERMISSION_BITS;
    let visible_rows = chunks[1].height.saturating_sub(2) as usize;
    let total = bits.len();
    let clamped = cursor.min(total.saturating_sub(1));
    let start = if visible_rows == 0 || total <= visible_rows {
        0
    } else {
        clamped
            .saturating_sub(visible_rows / 2)
            .min(total.saturating_sub(visible_rows))
    };

    let items: Vec<ListItem<'_>> = bits
        .iter()
        .enumerate()
        .skip(start)
        .take(visible_rows.max(1))
        .map(|(idx, def)| {
            let checked = crate::roles::has_permission_bit(high, low, def);
            let box_str = if checked { "[x]" } else { "[ ]" };
            let label = match lang {
                Lang::Es => def.label_es,
                Lang::En => def.label_en,
            };
            let style = if idx == clamped && editing_field.is_none() {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else if checked {
                Style::default().fg(Color::LightGreen)
            } else {
                Style::default().fg(Color::White)
            };
            ListItem::new(Line::from(Span::styled(
                format!(" {} {:<24} — {}", box_str, def.name, label),
                style,
            )))
        })
        .collect();

    let list_block = Block::default()
        .title(lang.tr(" Permisos (SP.PermissionKind) ", " Permissions (SP.PermissionKind) "))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray));
    f.render_widget(List::new(items).block(list_block), chunks[1]);

    let hint = if editing_field.is_some() {
        lang.tr(
            " Escribiendo texto | [Enter/Esc] Terminar edición de campo",
            " Typing text | [Enter/Esc] Finish editing field",
        )
    } else {
        lang.tr(
            " [↑/↓] Mover | [Espacio] Marcar/Desmarcar | [n] Nombre | [d] Descripción | [Enter] Encolar en Staging | [Esc] Cancelar",
            " [↑/↓] Move | [Space] Toggle | [n] Name | [d] Description | [Enter] Queue in Staging | [Esc] Cancel",
        )
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(Color::Gray))))
            .wrap(Wrap { trim: true }),
        chunks[2],
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_confirm_send_access_email_modal(
    f: &mut Frame<'_>,
    app: &App,
    to: &str,
    cc: &str,
    subject: &str,
    method: crate::access_email::EmailSendMethod,
    active_field: usize,
) {
    let lang = app.lang;
    let area = centered_rect(72, 56, f.area());
    f.render_widget(Clear, area);

    let block = Block::default()
        .title(lang.tr(
            " Enviar Correo con Accesos y Enlaces ",
            " Send Access Summary Email ",
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let field_style = |idx: usize| {
        if active_field == idx {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        }
    };
    let cursor = |idx: usize| if active_field == idx { "_" } else { "" };

    let mut lines = vec![
        Line::from(vec![
            Span::styled(lang.tr("Para:   ", "To:     "), Style::default().fg(Color::Cyan)),
            Span::styled(format!("{}{}", to, cursor(0)), field_style(0)),
        ]),
        Line::from(vec![
            Span::styled("CC:     ", Style::default().fg(Color::Cyan)),
            Span::styled(format!("{}{}", cc, cursor(1)), field_style(1)),
        ]),
        Line::from(vec![
            Span::styled(lang.tr("Asunto: ", "Subject:"), Style::default().fg(Color::Cyan)),
            Span::styled(format!("{}{}", subject, cursor(2)), field_style(2)),
        ]),
        Line::from(vec![
            Span::styled(lang.tr("Método: ", "Method: "), Style::default().fg(Color::Cyan)),
            Span::styled(
                format!("< {} >", method.as_str()),
                field_style(3),
            ),
        ]),
        Line::from(""),
    ];

    if let Some(ref rep) = app.info_perm_report {
        let libs_cnt = rep
            .accessible_folders
            .iter()
            .filter(|e| e.scope_kind == "Library" && e.has_access)
            .count();
        let fld_cnt = rep
            .accessible_folders
            .iter()
            .filter(|e| e.scope_kind == "Folder" && e.has_access)
            .count();
        if rep.folder_scan_mode.is_none() {
            lines.push(Line::from(Span::styled(
                lang.tr(
                    "ℹ Aún no has escaneado carpetas (pulsa 'f' antes si quieres incluir el listado de carpetas).",
                    "ℹ Folders not scanned yet (press 'f' first if you want to include the folder list).",
                ),
                Style::default().fg(Color::Yellow),
            )));
        } else {
            lines.push(Line::from(Span::styled(
                match lang {
                    Lang::Es => format!(
                        "Contenido: {} biblioteca(s) y {} carpeta(s) con enlace directo.",
                        libs_cnt, fld_cnt
                    ),
                    Lang::En => format!(
                        "Content: {} library(ies) and {} folder(s) with direct links.",
                        libs_cnt, fld_cnt
                    ),
                },
                Style::default().fg(Color::LightGreen),
            )));
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.tr(
            "[Enter] Enviar | [Tab/↑↓] Campo | [←/→/Espacio] Cambiar método | [Esc] Cancelar",
            "[Enter] Send | [Tab/↑↓] Field | [←/→/Space] Switch method | [Esc] Cancel",
        ),
        Style::default().fg(Color::DarkGray),
    )));

    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}
