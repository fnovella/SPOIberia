use super::*;


    #[test]
    fn test_staging_queue_neutralization() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AddUserToGroup {
            site_url: site.to_string(),
            group_id: 7,
            group_title: "Owners".to_string(),
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.user_group_staging_state(site, 7, "ana@contoso.com"), Some(true));

        // Now push the opposite operation (Remove) for the same user & group -> should neutralize
        q.push(StagingOp::RemoveUserFromGroup {
            site_url: site.to_string(),
            group_id: 7,
            group_title: "Owners".to_string(),
            user_id: None,
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert!(q.is_empty());
        assert_eq!(q.user_group_staging_state(site, 7, "ana@contoso.com"), None);
    }

    #[test]
    fn test_staging_queue_unresolved_group_neutralization_uses_group_title() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AddUserToGroup {
            site_url: site.to_string(),
            group_id: 0,
            group_title: "01-RO".to_string(),
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });

        // Different unresolved group (group_id: 0, different title) must NOT neutralize
        q.push(StagingOp::RemoveUserFromGroup {
            site_url: site.to_string(),
            group_id: 0,
            group_title: "01-RW".to_string(),
            user_id: None,
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert_eq!(q.len(), 2);

        // Matching unresolved group (case-insensitive group_title) DOES neutralize
        q.push(StagingOp::RemoveUserFromGroup {
            site_url: site.to_string(),
            group_id: 0,
            group_title: "01-ro".to_string(),
            user_id: None,
            user_identifier: "ana@contoso.com".to_string(),
            user_display_name: "Ana".to_string(),
        });
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn test_staging_queue_offline_sync_neutralization() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";
        let lib_id = "11111111-2222-3333-4444-555555555555";

        q.push(StagingOp::SetSiteOfflineSync {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            exclude_from_offline_client: true,
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.site_sync_staging_state(site), Some(true));

        // Duplicate toggle in same direction (even with trailing slash / different title) should not duplicate
        q.push(StagingOp::SetSiteOfflineSync {
            site_url: format!("{}/", site),
            site_title: "Test Site".to_string(),
            exclude_from_offline_client: true,
        });
        assert_eq!(q.len(), 1);

        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        assert_eq!(q.len(), 2);
        assert_eq!(q.library_sync_staging_state(site, lib_id), Some(true));
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), None);
        assert!(q.build_summary().contains("2 cambio(s) sync SharePoint"));

        // OneDrive shortcut op on the same library is tracked independently
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            hide_shortcut_button: true,
        });
        assert_eq!(q.len(), 3);
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), Some(true));
        assert!(q.build_summary().contains("1 cambio(s) accesos OneDrive"));

        // Opposite site toggle neutralizes the pending site op
        q.push(StagingOp::SetSiteOfflineSync {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            exclude_from_offline_client: false,
        });
        assert_eq!(q.len(), 2);
        assert_eq!(q.site_sync_staging_state(site), None);

        // Opposite library sync toggle neutralizes only the sync op, leaving the shortcut op
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            exclude_from_offline_client: false,
            apply_view_formatting: false,
        });
        assert_eq!(q.len(), 1);
        assert_eq!(q.library_sync_staging_state(site, lib_id), None);
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), Some(true));

        // Opposite shortcut toggle neutralizes the shortcut op
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: lib_id.to_string(),
            library_title: "Documentos".to_string(),
            hide_shortcut_button: false,
        });
        assert!(q.is_empty());
        assert_eq!(q.library_shortcut_staging_state(site, lib_id), None);
    }

    #[test]
    fn test_staging_queue_members_can_share_neutralization_and_serde() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        let op_disable = StagingOp::SetSiteMembersCanShare {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            members_can_share: false,
        };
        q.push(op_disable.clone());
        assert_eq!(q.len(), 1);
        assert_eq!(q.site_sharing_staging_state(site), Some(false));
        assert!(q.build_summary().contains("1 cambio(s) compartir"));

        // Duplicate toggle with trailing slash does not duplicate
        q.push(StagingOp::SetSiteMembersCanShare {
            site_url: format!("{}/", site),
            site_title: "Test Site".to_string(),
            members_can_share: false,
        });
        assert_eq!(q.len(), 1);

        // Opposite toggle neutralizes the pending op
        q.push(StagingOp::SetSiteMembersCanShare {
            site_url: site.to_string(),
            site_title: "Test".to_string(),
            members_can_share: true,
        });
        assert_eq!(q.len(), 0);
        assert_eq!(q.site_sharing_staging_state(site), None);

        // Serde roundtrip for StagingOp & ReversePayload
        let op_json = serde_json::to_string(&op_disable).unwrap();
        let op_back: StagingOp = serde_json::from_str(&op_json).unwrap();
        assert_eq!(op_back, op_disable);

        let rev = ReversePayload::RestoreSiteMembersCanShare {
            site_url: site.to_string(),
            previous_members_can_share: true,
        };
        let rev_json = serde_json::to_string(&rev).unwrap();
        let rev_back: ReversePayload = serde_json::from_str(&rev_json).unwrap();
        match rev_back {
            ReversePayload::RestoreSiteMembersCanShare {
                site_url,
                previous_members_can_share,
            } => {
                assert_eq!(site_url, site);
                assert!(previous_members_can_share);
            }
            other => panic!("unexpected variant: {:?}", other),
        }
    }

    #[test]
    fn test_staging_queue_library_sync_and_shortcuts_with_empty_library_id() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Destino";

        // Two newly created libraries with empty library_id must stay separate by library_title
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Planos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Contratos".to_string(),
            exclude_from_offline_client: true,
            apply_view_formatting: false,
        });
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Planos".to_string(),
            hide_shortcut_button: true,
        });
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "Contratos".to_string(),
            hide_shortcut_button: true,
        });
        assert_eq!(q.len(), 4);

        // Opposing toggle for "Planos" (case-insensitive) neutralizes only "Planos"
        q.push(StagingOp::SetLibraryOfflineSync {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "planos".to_string(),
            exclude_from_offline_client: false,
            apply_view_formatting: false,
        });
        q.push(StagingOp::SetLibraryOneDriveShortcuts {
            site_url: site.to_string(),
            library_id: String::new(),
            library_title: "PLANOS".to_string(),
            hide_shortcut_button: false,
        });
        assert_eq!(q.len(), 2);
        assert!(q.ops.iter().all(|op| matches!(
            op,
            StagingOp::SetLibraryOfflineSync { library_title, .. }
            | StagingOp::SetLibraryOneDriveShortcuts { library_title, .. }
            if library_title == "Contratos"
        )));
    }

    #[test]
    fn test_staging_queue_destructive_ops_counting_and_summary() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Destino";
        assert!(!q.has_destructive_ops());
        assert_eq!(q.destructive_ops_count(), 0);

        q.push(StagingOp::DeleteLibrary {
            site_url: site.to_string(),
            library_id: "1111".to_string(),
            library_title: "Planos".to_string(),
        });
        q.push(StagingOp::DeleteFolder {
            site_url: site.to_string(),
            folder_server_relative_url: "/sites/Destino/Shared Documents/Vieja".to_string(),
        });
        q.push(StagingOp::DeleteFile {
            site_url: site.to_string(),
            file_server_relative_url: "/sites/Destino/Shared Documents/old.docx".to_string(),
        });
        q.push(StagingOp::DeleteGroup {
            site_url: site.to_string(),
            group_id: 42,
            group_title: "GrupoViejo".to_string(),
        });
        q.push(StagingOp::CreateLibrary {
            site_url: site.to_string(),
            library_title: "Nueva".to_string(),
            description: String::new(),
        });

        assert!(q.has_destructive_ops());
        assert_eq!(q.destructive_ops_count(), 4);
        assert!(q
            .build_summary()
            .contains("-4 eliminación(es) DESTRUCTIVA(S)"));
    }

    #[test]
    fn test_staging_queue_folder_role_neutralization_and_summary() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AssignFolderRole {
            site_url: site.to_string(),
            library_title: "Documents".to_string(),
            relative_folder_path: "01_Dir/Sub".to_string(),
            principal_name: "Site Members".to_string(),
            principal_type: "SharePointGroup".to_string(),
            role_name: "Read".to_string(),
            create_group_if_missing: false,
        });
        assert_eq!(q.len(), 1);

        // Opposite RemoveFolderRole cancels out the pending AssignFolderRole
        q.push(StagingOp::RemoveFolderRole {
            site_url: site.to_string(),
            library_title: "Documents".to_string(),
            relative_folder_path: "/01_Dir/Sub/".to_string(),
            principal_name: "site members".to_string(),
            principal_type: "SharePointGroup".to_string(),
            role_name: "read".to_string(),
        });
        assert!(q.is_empty());

        // ResetFolderInheritance counts under permissions in summary
        q.push(StagingOp::ResetFolderInheritance {
            site_url: site.to_string(),
            library_title: "Documents".to_string(),
            relative_folder_path: "01_Dir/Sub".to_string(),
        });
        assert_eq!(q.len(), 1);
        assert!(q.build_summary().contains("1 permiso(s)"));
    }

    #[test]
    fn test_staging_queue_site_role_neutralization() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Test";

        q.push(StagingOp::AssignSiteRole {
            site_url: site.to_string(),
            group_title: "Custom Group".to_string(),
            role_name: "Editar".to_string(),
        });
        assert_eq!(
            q.site_role_staging_state(site, "custom group", "editar"),
            Some(true)
        );
        assert_eq!(q.count_site_role_ops_for_group(site, "Custom Group"), 1);
        assert!(q.build_summary().contains("1 permiso(s)"));

        // Opposite RemoveSiteRole cancels out AssignSiteRole
        q.push(StagingOp::RemoveSiteRole {
            site_url: format!("{}/", site),
            group_title: "custom group".to_string(),
            role_name: "editar".to_string(),
        });
        assert!(q.is_empty());
        assert_eq!(q.site_role_staging_state(site, "Custom Group", "Editar"), None);
        assert_eq!(q.count_site_role_ops_for_group(site, "Custom Group"), 0);

        // Queueing RemoveSiteRole alone sets state to Some(false) and is cancelled by AssignSiteRole
        q.push(StagingOp::RemoveSiteRole {
            site_url: site.to_string(),
            group_title: "Custom Group".to_string(),
            role_name: "Leer".to_string(),
        });
        assert_eq!(
            q.site_role_staging_state(site, "Custom Group", "Leer"),
            Some(false)
        );
        assert_eq!(q.count_site_role_ops_for_group(site, "Custom Group"), 1);
        assert!(q.build_summary_for(crate::i18n::Lang::En).contains("1 permission(s)"));

        q.push(StagingOp::AssignSiteRole {
            site_url: site.to_string(),
            group_title: "Custom Group".to_string(),
            role_name: "Leer".to_string(),
        });
        assert!(q.is_empty());
    }

    #[test]
    fn test_verification_matching_helpers() {
        let user = SpoUser {
            id: 11,
            title: "Ana Perez".to_string(),
            email: "ana.perez@contoso.com".to_string(),
            login_name: "i:0#.f|membership|ana.perez@contoso.com".to_string(),
            upn: Some("ana.perez@contoso.com".to_string()),
            is_site_admin: false,
            principal_type: 1,
        };
        assert!(user_matches_identifier(&user, "ana.perez@contoso.com"));
        assert!(user_matches_identifier(
            &user,
            "i:0#.f|membership|ANA.PEREZ@contoso.com"
        ));
        assert!(!user_matches_identifier(&user, "otro@contoso.com"));

        assert!(role_matches("Lectura", "Read", Some("Lectura")));
        assert!(role_matches("Editar", "Edit", None));
        assert!(role_matches("Control total", "Full Control", None));
        assert!(!role_matches("Lectura", "Edit", None));

        let entry = FolderPermissionEntry {
            principal_id: 9,
            principal_title: "Equipo Obra".to_string(),
            principal_login_name: "c:0o.c|federateddirectoryclaimprovider|abc".to_string(),
            principal_type: "SharePointGroup".to_string(),
            roles: vec!["Lectura".to_string()],
        };
        assert!(principal_matches(&entry, "equipo obra"));
        assert!(principal_matches(&entry, "abc"));
        assert!(!principal_matches(&entry, "Otro Grupo"));
    }

    #[test]
    fn test_library_permission_ops_summary_and_reverse_roundtrip() {
        let mut q = StagingQueue::new();
        q.push(StagingOp::ResetLibraryInheritance {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
        });
        q.push(StagingOp::BreakLibraryInheritance {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
            copy_parent_roles: false,
            clear_subscopes: true,
        });
        q.push(StagingOp::AssignLibraryRole {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
            principal_name: "Propietarios TGT".to_string(),
            principal_type: "SharePointGroup".to_string(),
            role_name: "Full Control".to_string(),
            create_group_if_missing: true,
        });
        q.push(StagingOp::RemoveLibraryRole {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_title: "Documentos".to_string(),
            principal_name: "admin@contoso.com".to_string(),
            principal_type: "User".to_string(),
            role_name: "Full Control".to_string(),
        });
        let summary = q.build_summary_for(Lang::En);
        assert!(summary.contains("4 perm"), "unexpected summary: {summary}");

        let rev = ReversePayload::RestoreLibraryUniqueRoles {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            library_id: "12345678-1234-1234-1234-1234567890ab".to_string(),
            had_unique_roles_before: true,
            previous_assignments: vec![],
        };
        let json = serde_json::to_string(&rev).unwrap();
        let back: ReversePayload = serde_json::from_str(&json).unwrap();
        assert!(matches!(back, ReversePayload::RestoreLibraryUniqueRoles { .. }));
    }

    #[test]
    fn test_tx_lookup_cache_invalidation() {
        let mut cache = TxLookupCache::default();
        let site = "https://contoso.sharepoint.com/sites/Tgt/";
        let sk = TxLookupCache::site_key(site);
        assert_eq!(sk, "https://contoso.sharepoint.com/sites/tgt");

        let lib = SpoLibrary {
            id: "lib-1".to_string(),
            title: "Documentos".to_string(),
            server_relative_url: "/sites/tgt/Shared Documents".to_string(),
            item_count: 0,
            is_default_documents: true,
            exclude_from_offline_client: false,
            views_total: 1,
            views_hiding_shortcut: 0,
            views_hiding_sync: 0,
            shortcut_button_hidden: false,
        };
        cache.insert_library(site, "Documentos", &lib);
        assert!(cache.libraries.contains_key(&(sk.clone(), "documentos".to_string())));

        cache.confirmed_folders.insert(
            (sk.clone(), "documentos".to_string(), "01. a".to_string()),
            "/sites/tgt/Shared Documents/01. A".to_string(),
        );
        cache.confirmed_folders.insert(
            (sk.clone(), "documentos".to_string(), "01. a/sub".to_string()),
            "/sites/tgt/Shared Documents/01. A/Sub".to_string(),
        );
        cache.confirmed_folders.insert(
            (sk.clone(), "documentos".to_string(), "02. b".to_string()),
            "/sites/tgt/Shared Documents/02. B".to_string(),
        );

        // Deleting folder 01. A removes it and its child, keeping sibling 02. B
        cache.invalidate_folder_tree(site, "/sites/tgt/Shared Documents/01. A");
        assert_eq!(cache.confirmed_folders.len(), 1);
        assert!(cache
            .confirmed_folders
            .contains_key(&(sk.clone(), "documentos".to_string(), "02. b".to_string())));

        // Deleting library clears both library entry and remaining confirmed_folders
        cache.invalidate_library(site, "Documentos");
        assert!(!cache.libraries.contains_key(&(sk.clone(), "documentos".to_string())));
        assert!(cache.confirmed_folders.is_empty());

        let grp = SpoGroup {
            id: 42,
            title: "Equipo".to_string(),
            description: String::new(),
            owner_title: "Owner".to_string(),
            kind: crate::models::GroupKind::Custom,
            permission_levels: vec![],
        };
        cache.insert_group(site, &grp);
        assert!(cache.groups.contains_key(&(sk.clone(), "equipo".to_string())));
        cache.invalidate_group(site, "Equipo");
        assert!(cache.groups.is_empty());

        cache.role_defs.insert(
            (sk.clone(), "read".to_string()),
            SpoRoleDefinition {
                id: 1,
                name: "Read".to_string(),
                description: String::new(),
                order: 0,
                role_type_kind: 2,
                hidden: false,
                base_permissions_high: 0,
                base_permissions_low: 0,
            },
        );
        cache.invalidate_role_defs_for_site(site);
        assert!(cache.role_defs.is_empty());
    }

    #[test]
    fn test_set_site_admin_staging_neutralization() {
        let mut q = StagingQueue::new();
        q.push(StagingOp::SetSiteAdmin {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        // Duplicate is ignored
        q.push(StagingOp::SetSiteAdmin {
            site_url: "https://contoso.sharepoint.com/sites/Tgt/".to_string(),
            user_identifier: "ALICE@CONTOSO.COM".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        assert_eq!(q.len(), 1);

        // Opposite neutralizes
        q.push(StagingOp::SetSiteAdmin {
            site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: false,
        });
        assert!(q.is_empty());
    }

    #[test]
    fn test_sca_staging_visual_feedback_helpers() {
        let site = "https://contoso.sharepoint.com/sites/Tgt";
        let mut q = StagingQueue::new();
        q.push(StagingOp::SetSiteAdmin {
            site_url: format!("{}/", site),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        q.push(StagingOp::SetSiteAdmin {
            site_url: site.to_string(),
            user_identifier: "bob@contoso.com".to_string(),
            user_display_name: "Bob".to_string(),
            is_site_admin: false,
        });

        // Additions & states appear for SITE_COLLECTION_ADMINS_GROUP_ID
        let adds = q.pending_additions_for_group(site, SITE_COLLECTION_ADMINS_GROUP_ID);
        assert_eq!(adds, vec![("Alice".to_string(), "alice@contoso.com".to_string())]);
        assert_eq!(
            q.user_group_staging_state(site, SITE_COLLECTION_ADMINS_GROUP_ID, "ALICE@contoso.com"),
            Some(true)
        );
        assert_eq!(
            q.user_group_staging_state(site, SITE_COLLECTION_ADMINS_GROUP_ID, "bob@contoso.com"),
            Some(false)
        );
        assert_eq!(q.count_for_group(site, SITE_COLLECTION_ADMINS_GROUP_ID), 2);

        // Must not leak into regular group IDs or i64::MIN
        assert!(q.pending_additions_for_group(site, 5).is_empty());
        assert!(q.pending_additions_for_group(site, i64::MIN).is_empty());
        assert_eq!(q.user_group_staging_state(site, 5, "alice@contoso.com"), None);
        assert_eq!(q.count_for_group(site, 5), 0);
        assert_eq!(q.count_for_group(site, i64::MIN), 0);
    }

    #[test]
    fn test_preflight_permission_requirements_and_evaluation() {
        let site_url = "https://contoso.sharepoint.com/sites/Tgt";
        let actor = "op@contoso.com";

        let owner_only = SpoSite {
            title: "Tgt".to_string(),
            url: site_url.to_string(),
            description: None,
            role: crate::models::SiteRole::Owner,
            is_site_admin: false,
        };
        let site_admin = SpoSite {
            title: "Tgt".to_string(),
            url: site_url.to_string(),
            description: None,
            role: crate::models::SiteRole::SiteAdmin,
            is_site_admin: true,
        };

        // 1. Member-only queue requires neither
        let mut q_members = StagingQueue::new();
        q_members.push(StagingOp::AddUserToGroup {
            site_url: site_url.to_string(),
            group_id: 5,
            group_title: "Members".to_string(),
            user_identifier: "u@contoso.com".to_string(),
            user_display_name: "U".to_string(),
        });
        let reqs_m = queue_permission_requirements(&q_members);
        assert!(!reqs_m.requires_site_admin);
        assert!(!reqs_m.requires_manage_permissions);
        assert!(evaluate_preflight_access(reqs_m, None, site_url, actor, Lang::Es).is_ok());

        // 2. Destructive / group / library queue requires manage_permissions only
        let mut q_admin_ops = StagingQueue::new();
        q_admin_ops.push(StagingOp::DeleteGroup {
            site_url: site_url.to_string(),
            group_id: 10,
            group_title: "Custom".to_string(),
        });
        let reqs_a = queue_permission_requirements(&q_admin_ops);
        assert!(!reqs_a.requires_site_admin);
        assert!(reqs_a.requires_manage_permissions);
        assert!(evaluate_preflight_access(reqs_a, None, site_url, actor, Lang::Es).is_err());
        let reqs_a2 = queue_permission_requirements(&q_admin_ops);
        assert!(evaluate_preflight_access(reqs_a2, Some(&owner_only), site_url, actor, Lang::Es).is_ok());

        // 3. Queue with SetSiteAdmin requires IsSiteAdmin=true
        let mut q_sca = StagingQueue::new();
        q_sca.push(StagingOp::SetSiteAdmin {
            site_url: site_url.to_string(),
            user_identifier: "alice@contoso.com".to_string(),
            user_display_name: "Alice".to_string(),
            is_site_admin: true,
        });
        let reqs_s = queue_permission_requirements(&q_sca);
        assert!(reqs_s.requires_site_admin);
        assert!(reqs_s.requires_manage_permissions);
        assert!(evaluate_preflight_access(reqs_s, None, site_url, actor, Lang::Es).is_err());
        let reqs_s2 = queue_permission_requirements(&q_sca);
        assert!(evaluate_preflight_access(reqs_s2, Some(&owner_only), site_url, actor, Lang::En).is_err());
        let reqs_s3 = queue_permission_requirements(&q_sca);
        assert!(evaluate_preflight_access(reqs_s3, Some(&site_admin), site_url, actor, Lang::Es).is_ok());
    }

    #[test]
    fn test_role_definition_staging_neutralization_and_serde() {
        let mut q = StagingQueue::new();
        let site = "https://contoso.sharepoint.com/sites/Roles";

        q.push(StagingOp::CreateRoleDefinition {
            site_url: site.into(),
            role_name: "Solo Subir".into(),
            description: "Custom".into(),
            order: 128,
            base_permissions_high: 0,
            base_permissions_low: 3,
        });
        assert_eq!(q.len(), 1);

        // Deleting a newly staged creation neutralizes it
        q.push(StagingOp::DeleteRoleDefinition {
            site_url: site.into(),
            role_def_id: None,
            role_name: "Solo Subir".into(),
        });
        assert!(q.is_empty());

        q.push(StagingOp::UpdateRoleDefinition {
            site_url: site.into(),
            role_def_id: Some(9001),
            role_name: "Solo Subir".into(),
            new_name: None,
            description: "Updated".into(),
            order: 128,
            base_permissions_high: 0,
            base_permissions_low: 7,
        });
        assert_eq!(q.len(), 1);

        let rev = ReversePayload::RestoreRoleDefinition {
            site_url: site.into(),
            role_def_id: 9001,
            previous_name: "Solo Subir".into(),
            previous_description: "Custom".into(),
            previous_order: 128,
            previous_high: 0,
            previous_low: 3,
        };
        let json = serde_json::to_string(&rev).unwrap();
        let back: ReversePayload = serde_json::from_str(&json).unwrap();
        assert!(matches!(back, ReversePayload::RestoreRoleDefinition { role_def_id: 9001, .. }));
    }
