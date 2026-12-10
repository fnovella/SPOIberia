use crate::i18n::Lang;
use crate::models::{
    SpoLibrary, StagingOp,
};


use super::*;

#[derive(Clone, Copy)]
enum SyncToastKind {
    LibSync,
    LibShortcuts,
    LibBoth,
    SiteSync,
    SiteShortcuts,
    SiteBoth,
    SiteSharing,
    SiteAll,
}

impl App {
    fn require_selected_library(&mut self) -> Option<(String, SpoLibrary)> {
        let site_url = self.current_site.as_ref().map(|s| s.url.clone())?;
        let Some(lib) = self.selected_library().cloned() else {
            self.status_toast = Some((
                self.lang
                    .tr("No hay ninguna biblioteca seleccionada", "No library selected")
                    .to_string(),
                true,
            ));
            return None;
        };
        Some((site_url, lib))
    }

    fn stage_library_sync_changes(
        &mut self,
        site_url: &str,
        lib: &SpoLibrary,
        sync_target: Option<bool>,
        shortcut_target: Option<bool>,
    ) {
        if let Some(target_exclude) = sync_target {
            self.staging.push(StagingOp::SetLibraryOfflineSync {
                site_url: site_url.to_string(),
                library_id: lib.id.clone(),
                library_title: lib.title.clone(),
                exclude_from_offline_client: target_exclude,
                apply_view_formatting: false,
            });
        }
        if let Some(target_hide) = shortcut_target {
            self.staging.push(StagingOp::SetLibraryOneDriveShortcuts {
                site_url: site_url.to_string(),
                library_id: lib.id.clone(),
                library_title: lib.title.clone(),
                hide_shortcut_button: target_hide,
            });
        }
    }

    fn set_sync_toggle_toast(
        &mut self,
        any_pending: bool,
        target_block: bool,
        kind: SyncToastKind,
        scope_label: &str,
    ) {
        let msg = match (kind, any_pending, target_block, self.lang) {
            (SyncToastKind::LibSync, false, _, Lang::Es) => format!(
                "Cancelado cambio pendiente de sync SharePoint en '{}' (neutralizado en Staging).",
                scope_label
            ),
            (SyncToastKind::LibSync, false, _, Lang::En) => format!(
                "Cancelled pending SharePoint sync change on '{}' (neutralized in Staging).",
                scope_label
            ),
            (SyncToastKind::LibSync, true, true, Lang::Es) => format!(
                "Encolado bloqueo de sync SharePoint en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::LibSync, true, true, Lang::En) => format!(
                "Queued SharePoint sync block on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::LibSync, true, false, Lang::Es) => format!(
                "Encolada activación de sync SharePoint en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::LibSync, true, false, Lang::En) => format!(
                "Queued SharePoint sync enable on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::LibShortcuts, false, _, Lang::Es) => format!(
                "Cancelado cambio pendiente de accesos OneDrive en '{}' (neutralizado en Staging).",
                scope_label
            ),
            (SyncToastKind::LibShortcuts, false, _, Lang::En) => format!(
                "Cancelled pending OneDrive shortcut change on '{}' (neutralized in Staging).",
                scope_label
            ),
            (SyncToastKind::LibShortcuts, true, true, Lang::Es) => format!(
                "Encolado ocultar acceso directo OneDrive en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::LibShortcuts, true, true, Lang::En) => format!(
                "Queued hiding OneDrive shortcut on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::LibShortcuts, true, false, Lang::Es) => format!(
                "Encolado mostrar acceso directo OneDrive en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::LibShortcuts, true, false, Lang::En) => format!(
                "Queued showing OneDrive shortcut on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::LibBoth, false, _, Lang::Es) => format!(
                "Cancelados cambios pendientes de sync/OneDrive en '{}' (neutralizado en Staging).",
                scope_label
            ),
            (SyncToastKind::LibBoth, false, _, Lang::En) => format!(
                "Cancelled pending sync/OneDrive changes on '{}' (neutralized in Staging).",
                scope_label
            ),
            (SyncToastKind::LibBoth, true, true, Lang::Es) => format!(
                "Encolado bloqueo de sync SharePoint y acceso directo OneDrive en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::LibBoth, true, true, Lang::En) => format!(
                "Queued blocking SharePoint sync and OneDrive shortcut on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::LibBoth, true, false, Lang::Es) => format!(
                "Encolada activación de sync SharePoint y acceso directo OneDrive en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::LibBoth, true, false, Lang::En) => format!(
                "Queued enabling SharePoint sync and OneDrive shortcut on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteSync, false, _, Lang::Es) => format!(
                "Cancelados los cambios pendientes de sync SharePoint en '{}' (Staging neutralizado).",
                scope_label
            ),
            (SyncToastKind::SiteSync, false, _, Lang::En) => format!(
                "Cancelled pending SharePoint sync changes on '{}' (Staging neutralized).",
                scope_label
            ),
            (SyncToastKind::SiteSync, true, true, Lang::Es) => format!(
                "Encolado bloqueo de sync SharePoint en sitio '{}' y sus bibliotecas. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteSync, true, true, Lang::En) => format!(
                "Queued blocking SharePoint sync on site '{}' and its libraries. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteSync, true, false, Lang::Es) => format!(
                "Encolada activación de sync SharePoint en sitio '{}' y sus bibliotecas. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteSync, true, false, Lang::En) => format!(
                "Queued enabling SharePoint sync on site '{}' and its libraries. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteShortcuts, false, _, Lang::Es) => format!(
                "Cancelados cambios pendientes de accesos OneDrive en '{}' (Staging neutralizado).",
                scope_label
            ),
            (SyncToastKind::SiteShortcuts, false, _, Lang::En) => format!(
                "Cancelled pending OneDrive shortcut changes on '{}' (Staging neutralized).",
                scope_label
            ),
            (SyncToastKind::SiteShortcuts, true, true, Lang::Es) => format!(
                "Encolado ocultar accesos directos OneDrive en bibliotecas de '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteShortcuts, true, true, Lang::En) => format!(
                "Queued hiding OneDrive shortcuts on libraries of '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteShortcuts, true, false, Lang::Es) => format!(
                "Encolado mostrar accesos directos OneDrive en bibliotecas de '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteShortcuts, true, false, Lang::En) => format!(
                "Queued showing OneDrive shortcuts on libraries of '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteBoth, false, _, Lang::Es) => format!(
                "Cancelados cambios pendientes de sync/OneDrive en '{}' (Staging neutralizado).",
                scope_label
            ),
            (SyncToastKind::SiteBoth, false, _, Lang::En) => format!(
                "Cancelled pending sync/OneDrive changes on '{}' (Staging neutralized).",
                scope_label
            ),
            (SyncToastKind::SiteBoth, true, true, Lang::Es) => format!(
                "Encolado bloqueo de sync SharePoint y accesos OneDrive en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteBoth, true, true, Lang::En) => format!(
                "Queued blocking SharePoint sync and OneDrive shortcuts on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteBoth, true, false, Lang::Es) => format!(
                "Encolada activación de sync SharePoint y accesos OneDrive en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteBoth, true, false, Lang::En) => format!(
                "Queued enabling SharePoint sync and OneDrive shortcuts on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteSharing, false, _, Lang::Es) => format!(
                "Cancelado cambio pendiente de compartir por miembros en '{}' (Staging neutralizado).",
                scope_label
            ),
            (SyncToastKind::SiteSharing, false, _, Lang::En) => format!(
                "Cancelled pending member sharing change on '{}' (Staging neutralized).",
                scope_label
            ),
            (SyncToastKind::SiteSharing, true, true, Lang::Es) => format!(
                "Encolado bloqueo de compartir por miembros en sitio '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteSharing, true, true, Lang::En) => format!(
                "Queued blocking member sharing on site '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteSharing, true, false, Lang::Es) => format!(
                "Encolada activación de compartir por miembros en sitio '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteSharing, true, false, Lang::En) => format!(
                "Queued allowing member sharing on site '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteAll, false, _, Lang::Es) => format!(
                "Cancelados cambios pendientes de sync/OneDrive/compartir en '{}' (Staging neutralizado).",
                scope_label
            ),
            (SyncToastKind::SiteAll, false, _, Lang::En) => format!(
                "Cancelled pending sync/OneDrive/sharing changes on '{}' (Staging neutralized).",
                scope_label
            ),
            (SyncToastKind::SiteAll, true, true, Lang::Es) => format!(
                "Encolado bloqueo de sync, accesos OneDrive y compartir en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteAll, true, true, Lang::En) => format!(
                "Queued blocking sync, OneDrive shortcuts, and sharing on '{}'. Press 'A' to Apply.",
                scope_label
            ),
            (SyncToastKind::SiteAll, true, false, Lang::Es) => format!(
                "Encolada activación de sync, accesos OneDrive y compartir en '{}'. Pulsa 'A' para Aplicar.",
                scope_label
            ),
            (SyncToastKind::SiteAll, true, false, Lang::En) => format!(
                "Queued enabling sync, OneDrive shortcuts, and sharing on '{}'. Press 'A' to Apply.",
                scope_label
            ),
        };
        self.status_toast = Some((msg, false));
    }

    pub fn open_sync_menu(&mut self, scope: SyncMenuScope) {
        if scope == SyncMenuScope::SelectedLibrary && self.selected_library().is_none() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "No hay ninguna biblioteca seleccionada",
                        "No library selected",
                    )
                    .to_string(),
                true,
            ));
            return;
        }
        self.modal = Modal::SyncControlMenu {
            scope,
            selected_idx: 0,
        };
    }

    pub fn effective_library_sync_excluded(&self, lib: &SpoLibrary) -> bool {
        let Some(site_url) = self.current_site.as_ref().map(|s| s.url.as_str()) else {
            return lib.exclude_from_offline_client;
        };
        self.staging
            .library_sync_staging_state(site_url, &lib.id)
            .unwrap_or(lib.exclude_from_offline_client)
    }

    pub fn effective_library_shortcuts_hidden(&self, lib: &SpoLibrary) -> bool {
        let Some(site_url) = self.current_site.as_ref().map(|s| s.url.as_str()) else {
            return lib.shortcut_button_hidden;
        };
        self.staging
            .library_shortcut_staging_state(site_url, &lib.id)
            .unwrap_or(lib.shortcut_button_hidden)
    }

    pub fn effective_site_sync_excluded(&self) -> bool {
        let Some(site_url) = self.current_site.as_ref().map(|s| s.url.as_str()) else {
            return self.site_exclude_from_offline_client.unwrap_or(false);
        };
        self.staging
            .site_sync_staging_state(site_url)
            .or(self.site_exclude_from_offline_client)
            .unwrap_or(false)
    }

    pub fn effective_all_libraries_sync_excluded(&self) -> bool {
        self.effective_site_sync_excluded()
            && self
                .libraries
                .iter()
                .all(|l| self.effective_library_sync_excluded(l))
    }

    pub fn effective_all_libraries_shortcuts_hidden(&self) -> bool {
        !self.libraries.is_empty()
            && self
                .libraries
                .iter()
                .all(|l| self.effective_library_shortcuts_hidden(l))
    }

    pub fn effective_site_members_can_share(&self) -> bool {
        let Some(site_url) = self.current_site.as_ref().map(|s| s.url.as_str()) else {
            return self.site_members_can_share.unwrap_or(true);
        };
        self.staging
            .site_sharing_staging_state(site_url)
            .or(self.site_members_can_share)
            .unwrap_or(true)
    }

    /// Toggle SharePoint offline synchronization (`ExcludeFromOfflineClient`) for the currently selected document library in Staging.
    pub fn toggle_selected_library_offline_sync(&mut self) {
        let Some((site_url, lib)) = self.require_selected_library() else {
            return;
        };
        let target_exclude = !self.effective_library_sync_excluded(&lib);
        self.stage_library_sync_changes(&site_url, &lib, Some(target_exclude), None);
        let pending = self.staging.library_sync_staging_state(&site_url, &lib.id);
        self.set_sync_toggle_toast(
            pending.is_some(),
            pending.unwrap_or(false),
            SyncToastKind::LibSync,
            &lib.title,
        );
    }

    /// Toggle OneDrive shortcut button visibility (`CustomFormatter`) for the currently selected document library in Staging.
    pub fn toggle_selected_library_onedrive_shortcuts(&mut self) {
        let Some((site_url, lib)) = self.require_selected_library() else {
            return;
        };
        let target_hide = !self.effective_library_shortcuts_hidden(&lib);
        self.stage_library_sync_changes(&site_url, &lib, None, Some(target_hide));
        let pending = self
            .staging
            .library_shortcut_staging_state(&site_url, &lib.id);
        self.set_sync_toggle_toast(
            pending.is_some(),
            pending.unwrap_or(false),
            SyncToastKind::LibShortcuts,
            &lib.title,
        );
    }

    /// Toggle both SharePoint offline sync and OneDrive shortcut buttons for the selected library.
    pub fn toggle_selected_library_sync_and_shortcuts(&mut self) {
        let Some((site_url, lib)) = self.require_selected_library() else {
            return;
        };
        let sync_eff = self.effective_library_sync_excluded(&lib);
        let od_eff = self.effective_library_shortcuts_hidden(&lib);
        let target_block = !(sync_eff && od_eff);

        self.stage_library_sync_changes(
            &site_url,
            &lib,
            (sync_eff != target_block).then_some(target_block),
            (od_eff != target_block).then_some(target_block),
        );

        let any_pending = self
            .staging
            .library_sync_staging_state(&site_url, &lib.id)
            .is_some()
            || self
                .staging
                .library_shortcut_staging_state(&site_url, &lib.id)
                .is_some();
        self.set_sync_toggle_toast(any_pending, target_block, SyncToastKind::LibBoth, &lib.title);
    }

    /// Toggle SharePoint offline synchronization (`ExcludeFromOfflineClient`) for the whole site (`SP.Web`) and all its loaded libraries in Staging.
    pub fn toggle_site_and_libraries_offline_sync(&mut self) {
        let Some((site_url, site_title)) = self
            .current_site
            .as_ref()
            .map(|s| (s.url.clone(), s.title.clone()))
        else {
            return;
        };

        let site_eff = self.effective_site_sync_excluded();
        let all_libs_excluded = self
            .libraries
            .iter()
            .all(|l| self.effective_library_sync_excluded(l));
        let target_exclude = !(site_eff && all_libs_excluded);

        if site_eff != target_exclude {
            self.staging.push(StagingOp::SetSiteOfflineSync {
                site_url: site_url.clone(),
                site_title: site_title.clone(),
                exclude_from_offline_client: target_exclude,
            });
        }

        for lib in self.libraries.clone() {
            if self.effective_library_sync_excluded(&lib) != target_exclude {
                self.stage_library_sync_changes(&site_url, &lib, Some(target_exclude), None);
            }
        }

        let any_sync_pending = self.staging.site_sync_staging_state(&site_url).is_some()
            || self
                .libraries
                .iter()
                .any(|l| self.staging.library_sync_staging_state(&site_url, &l.id).is_some());
        self.set_sync_toggle_toast(
            any_sync_pending,
            target_exclude,
            SyncToastKind::SiteSync,
            &site_title,
        );
    }

    /// Toggle OneDrive shortcut buttons (`CustomFormatter`) for all loaded libraries of the current site in Staging.
    pub fn toggle_site_and_libraries_onedrive_shortcuts(&mut self) {
        let Some((site_url, site_title)) = self
            .current_site
            .as_ref()
            .map(|s| (s.url.clone(), s.title.clone()))
        else {
            return;
        };

        if self.libraries.is_empty() {
            self.status_toast = Some((
                self.lang
                    .tr(
                        "No hay bibliotecas cargadas en este sitio para gestionar accesos directos OneDrive",
                        "No libraries loaded in this site to manage OneDrive shortcuts",
                    )
                    .to_string(),
                true,
            ));
            return;
        }

        let target_hide = !self.effective_all_libraries_shortcuts_hidden();
        for lib in self.libraries.clone() {
            if self.effective_library_shortcuts_hidden(&lib) != target_hide {
                self.stage_library_sync_changes(&site_url, &lib, None, Some(target_hide));
            }
        }

        let any_pending = self
            .libraries
            .iter()
            .any(|l| self.staging.library_shortcut_staging_state(&site_url, &l.id).is_some());
        self.set_sync_toggle_toast(
            any_pending,
            target_hide,
            SyncToastKind::SiteShortcuts,
            &site_title,
        );
    }

    /// Toggle both SharePoint offline sync and OneDrive shortcut buttons for the whole site and all its libraries.
    pub fn toggle_site_and_libraries_sync_and_shortcuts(&mut self) {
        let Some((site_url, site_title)) = self
            .current_site
            .as_ref()
            .map(|s| (s.url.clone(), s.title.clone()))
        else {
            return;
        };

        let sync_all = self.effective_all_libraries_sync_excluded();
        let od_all = if self.libraries.is_empty() {
            sync_all
        } else {
            self.effective_all_libraries_shortcuts_hidden()
        };
        let target_block = !(sync_all && od_all);

        if self.effective_site_sync_excluded() != target_block {
            self.staging.push(StagingOp::SetSiteOfflineSync {
                site_url: site_url.clone(),
                site_title: site_title.clone(),
                exclude_from_offline_client: target_block,
            });
        }

        for lib in self.libraries.clone() {
            let sync_diff = self.effective_library_sync_excluded(&lib) != target_block;
            let od_diff = self.effective_library_shortcuts_hidden(&lib) != target_block;
            self.stage_library_sync_changes(
                &site_url,
                &lib,
                sync_diff.then_some(target_block),
                od_diff.then_some(target_block),
            );
        }

        let any_pending = self.staging.site_sync_staging_state(&site_url).is_some()
            || self.libraries.iter().any(|l| {
                self.staging
                    .library_sync_staging_state(&site_url, &l.id)
                    .is_some()
                    || self
                        .staging
                        .library_shortcut_staging_state(&site_url, &l.id)
                        .is_some()
            });
        self.set_sync_toggle_toast(
            any_pending,
            target_block,
            SyncToastKind::SiteBoth,
            &site_title,
        );
    }

    /// Toggle member sharing (`SP.Web.MembersCanShare`) for the current site in Staging.
    pub fn toggle_site_members_can_share(&mut self) {
        let Some((site_url, site_title)) = self
            .current_site
            .as_ref()
            .map(|s| (s.url.clone(), s.title.clone()))
        else {
            return;
        };

        let target_members_can_share = !self.effective_site_members_can_share();
        self.staging.push(StagingOp::SetSiteMembersCanShare {
            site_url: site_url.clone(),
            site_title: site_title.clone(),
            members_can_share: target_members_can_share,
        });

        let pending = self.staging.site_sharing_staging_state(&site_url);
        let target_block = !pending.unwrap_or(target_members_can_share);
        self.set_sync_toggle_toast(
            pending.is_some(),
            target_block,
            SyncToastKind::SiteSharing,
            &site_title,
        );
    }

    /// Toggle SharePoint offline sync, OneDrive shortcut buttons, and member sharing together for the site.
    pub fn toggle_site_all_controls(&mut self) {
        let Some((site_url, site_title)) = self
            .current_site
            .as_ref()
            .map(|s| (s.url.clone(), s.title.clone()))
        else {
            return;
        };

        let sync_all = self.effective_all_libraries_sync_excluded();
        let od_all = if self.libraries.is_empty() {
            sync_all
        } else {
            self.effective_all_libraries_shortcuts_hidden()
        };
        let sharing_blocked = !self.effective_site_members_can_share();
        let target_block = !(sync_all && od_all && sharing_blocked);

        if self.effective_site_sync_excluded() != target_block {
            self.staging.push(StagingOp::SetSiteOfflineSync {
                site_url: site_url.clone(),
                site_title: site_title.clone(),
                exclude_from_offline_client: target_block,
            });
        }

        if self.effective_site_members_can_share() != !target_block {
            self.staging.push(StagingOp::SetSiteMembersCanShare {
                site_url: site_url.clone(),
                site_title: site_title.clone(),
                members_can_share: !target_block,
            });
        }

        for lib in self.libraries.clone() {
            let sync_diff = self.effective_library_sync_excluded(&lib) != target_block;
            let od_diff = self.effective_library_shortcuts_hidden(&lib) != target_block;
            self.stage_library_sync_changes(
                &site_url,
                &lib,
                sync_diff.then_some(target_block),
                od_diff.then_some(target_block),
            );
        }

        let any_pending = self.staging.site_sync_staging_state(&site_url).is_some()
            || self.staging.site_sharing_staging_state(&site_url).is_some()
            || self.libraries.iter().any(|l| {
                self.staging
                    .library_sync_staging_state(&site_url, &l.id)
                    .is_some()
                    || self
                        .staging
                        .library_shortcut_staging_state(&site_url, &l.id)
                        .is_some()
            });
        self.set_sync_toggle_toast(
            any_pending,
            target_block,
            SyncToastKind::SiteAll,
            &site_title,
        );
    }

}
