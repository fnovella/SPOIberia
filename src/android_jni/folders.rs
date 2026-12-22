use super::{execute_ops, get_core, get_str, run_async};
use crate::models::{FolderPermissionEntry, StagingOp};
use anyhow::anyhow;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listLibraries(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let libs = spo.get_document_libraries(url.trim()).await?;
        Ok(libs)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_createLibrary(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    title: JString,
    description: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let title_res = get_str(&mut env, &title);
    let desc_res = get_str(&mut env, &description);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let title = title_res?;
        let title = title.trim();
        let desc = desc_res?;
        let desc = desc.trim();
        execute_ops(
            site,
            "ANDROID_LIBRARY_CRUD",
            None,
            vec![StagingOp::CreateLibrary {
                site_url: site.to_string(),
                library_title: title.to_string(),
                description: desc.to_string(),
            }],
        )
        .await?;
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, title).await?;
        Ok(lib)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_deleteLibrary(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library_id: JString,
    library_title: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let id_res = get_str(&mut env, &library_id);
    let title_res = get_str(&mut env, &library_title);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_id = id_res?;
        let lib_id = lib_id.trim();
        let lib_title = title_res?;
        let lib_title = lib_title.trim();
        let (_, _, spo) = get_core()?;
        if let Some(found) = spo
            .get_document_libraries(site)
            .await?
            .into_iter()
            .find(|l| l.id == lib_id)
        {
            if found.is_default_documents {
                return Err(anyhow!(
                    "Cannot delete the default Documents library '{}'",
                    found.title
                ));
            }
        }
        execute_ops(
            site,
            "ANDROID_LIBRARY_DELETE",
            None,
            vec![StagingOp::DeleteLibrary {
                site_url: site.to_string(),
                library_id: lib_id.to_string(),
                library_title: lib_title.to_string(),
            }],
        )
        .await?;
        Ok(serde_json::json!({ "deleted": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listFolders(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    run_async(&mut env, || async move {
        let url = url_res?;
        let lib = lib_res?;
        let path = path_res?;
        let (_, _, spo) = get_core()?;
        let sub = if path.trim().is_empty() {
            None
        } else {
            Some(path.trim())
        };
        let folders = spo.list_folders(url.trim(), lib.trim(), sub).await?;
        Ok(folders)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_createFolder(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
    folder_name: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let name_res = get_str(&mut env, &folder_name);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_name = lib_res?;
        let lib_name = lib_name.trim();
        let rel = path_res?;
        let folder = name_res?;
        let folder = folder.trim().trim_matches('/');
        if folder.is_empty() {
            return Err(anyhow!("Folder name cannot be empty"));
        }
        let rel_trimmed = rel.trim().trim_matches('/');
        let target_rel = if rel_trimmed.is_empty() {
            folder.to_string()
        } else {
            format!("{}/{}", rel_trimmed, folder)
        };
        execute_ops(
            site,
            "ANDROID_FOLDER_CRUD",
            None,
            vec![StagingOp::CreateFolder {
                site_url: site.to_string(),
                library_title: lib_name.to_string(),
                relative_folder_path: target_rel,
            }],
        )
        .await?;
        Ok(serde_json::json!({ "created": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_getFolderPermissions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_name = lib_res?;
        let rel = path_res?;
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;

        let (has_unique, entries): (bool, Vec<FolderPermissionEntry>) = if rel.trim().is_empty() {
            let unique = spo.library_has_unique_roles(site, &lib.id).await?;
            let roles = spo.get_library_role_assignments(site, &lib.id).await?;
            (unique, roles)
        } else {
            let server_rel = format!(
                "{}/{}",
                lib.server_relative_url.trim_end_matches('/'),
                rel.trim().trim_start_matches('/')
            );
            let unique = spo.folder_has_unique_roles(site, &server_rel).await?;
            let roles = spo.get_folder_role_assignments(site, &server_rel).await?;
            (unique, roles)
        };

        Ok(serde_json::json!({
            "has_unique_permissions": has_unique,
            "assignments": entries
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listRoles(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let roles = spo.get_role_definitions(url.trim()).await?;
        Ok(roles)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_grantFolderPermission(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
    group_id: jlong,
    role_def_id: jlong,
    copy_parent_roles: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let copy_parent = copy_parent_roles == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_name = lib_res?;
        let lib_name = lib_name.trim();
        let rel = path_res?;
        let rel_trimmed = rel.trim().trim_matches('/');
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name).await?;
        let group_title = spo
            .get_site_groups(site)
            .await?
            .into_iter()
            .find(|g| g.id == group_id)
            .map(|g| g.title)
            .ok_or_else(|| anyhow!("Group not found: {}", group_id))?;
        let role_name = spo
            .get_role_definitions(site)
            .await?
            .into_iter()
            .find(|r| r.id == role_def_id)
            .map(|r| r.name)
            .ok_or_else(|| anyhow!("Role not found: {}", role_def_id))?;

        let mut ops = Vec::new();
        if rel_trimmed.is_empty() {
            let unique = spo.library_has_unique_roles(site, &lib.id).await?;
            if !unique {
                ops.push(StagingOp::BreakLibraryInheritance {
                    site_url: site.to_string(),
                    library_title: lib.title.clone(),
                    copy_parent_roles: copy_parent,
                    clear_subscopes: false,
                });
            }
            ops.push(StagingOp::AssignLibraryRole {
                site_url: site.to_string(),
                library_title: lib.title,
                principal_name: group_title,
                principal_type: "SharePointGroup".to_string(),
                role_name,
                create_group_if_missing: false,
            });
        } else {
            let server_rel = format!(
                "{}/{}",
                lib.server_relative_url.trim_end_matches('/'),
                rel_trimmed
            );
            let unique = spo.folder_has_unique_roles(site, &server_rel).await?;
            if !unique {
                ops.push(StagingOp::BreakFolderInheritance {
                    site_url: site.to_string(),
                    library_title: lib.title.clone(),
                    relative_folder_path: rel_trimmed.to_string(),
                    copy_parent_roles: copy_parent,
                    clear_subscopes: false,
                });
            }
            ops.push(StagingOp::AssignFolderRole {
                site_url: site.to_string(),
                library_title: lib.title,
                relative_folder_path: rel_trimmed.to_string(),
                principal_name: group_title,
                principal_type: "SharePointGroup".to_string(),
                role_name,
                create_group_if_missing: false,
            });
        }

        execute_ops(site, "ANDROID_PERMISSION_GRANT", None, ops).await?;
        Ok(serde_json::json!({ "granted": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_revokeFolderPermission(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
    principal_id: jlong,
    role_name: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let role_res = get_str(&mut env, &role_name);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_name = lib_res?;
        let rel = path_res?;
        let rel_trimmed = rel.trim().trim_matches('/');
        let role_filter = role_res?;
        let role_filter = role_filter.trim();
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;
        let is_root = rel_trimmed.is_empty();
        let server_rel = format!(
            "{}/{}",
            lib.server_relative_url.trim_end_matches('/'),
            rel_trimmed
        );

        let entries = if is_root {
            spo.get_library_role_assignments(site, &lib.id).await?
        } else {
            spo.get_folder_role_assignments(site, &server_rel).await?
        };
        let entry = entries
            .into_iter()
            .find(|e| e.principal_id == principal_id)
            .ok_or_else(|| anyhow!("Principal not found: {}", principal_id))?;

        let role_names: Vec<String> = if !role_filter.is_empty() {
            vec![role_filter.to_string()]
        } else {
            entry.roles
        };

        let principal_name = if entry.principal_type == "SharePointGroup" {
            entry.principal_title
        } else if !entry.principal_login_name.is_empty() {
            entry.principal_login_name
        } else {
            entry.principal_title
        };

        let ops: Vec<StagingOp> = role_names
            .into_iter()
            .map(|r_name| {
                if is_root {
                    StagingOp::RemoveLibraryRole {
                        site_url: site.to_string(),
                        library_title: lib.title.clone(),
                        principal_name: principal_name.clone(),
                        principal_type: entry.principal_type.clone(),
                        role_name: r_name,
                    }
                } else {
                    StagingOp::RemoveFolderRole {
                        site_url: site.to_string(),
                        library_title: lib.title.clone(),
                        relative_folder_path: rel_trimmed.to_string(),
                        principal_name: principal_name.clone(),
                        principal_type: entry.principal_type.clone(),
                        role_name: r_name,
                    }
                }
            })
            .collect();

        if !ops.is_empty() {
            execute_ops(site, "ANDROID_PERMISSION_REVOKE", None, ops).await?;
        }
        Ok(serde_json::json!({ "revoked": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_resetFolderInheritance(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_name = lib_res?;
        let rel = path_res?;
        let rel_trimmed = rel.trim().trim_matches('/');
        let op = if rel_trimmed.is_empty() {
            StagingOp::ResetLibraryInheritance {
                site_url: site.to_string(),
                library_title: lib_name.trim().to_string(),
            }
        } else {
            StagingOp::ResetFolderInheritance {
                site_url: site.to_string(),
                library_title: lib_name.trim().to_string(),
                relative_folder_path: rel_trimmed.to_string(),
            }
        };
        execute_ops(site, "ANDROID_INHERITANCE_RESET", None, vec![op]).await?;
        Ok(serde_json::json!({ "reset": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_breakFolderInheritance(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    relative_path: JString,
    copy_role_assignments: jboolean,
    clear_subscopes: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let copy_roles = copy_role_assignments == JNI_TRUE;
    let clear_subs = clear_subscopes == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib_name = lib_res?;
        let rel = path_res?;
        let rel_trimmed = rel.trim().trim_matches('/');
        let op = if rel_trimmed.is_empty() {
            StagingOp::BreakLibraryInheritance {
                site_url: site.to_string(),
                library_title: lib_name.trim().to_string(),
                copy_parent_roles: copy_roles,
                clear_subscopes: clear_subs,
            }
        } else {
            StagingOp::BreakFolderInheritance {
                site_url: site.to_string(),
                library_title: lib_name.trim().to_string(),
                relative_folder_path: rel_trimmed.to_string(),
                copy_parent_roles: copy_roles,
                clear_subscopes: clear_subs,
            }
        };
        execute_ops(site, "ANDROID_INHERITANCE_BREAK", None, vec![op]).await?;
        Ok(serde_json::json!({ "broken": true }))
    })
}
