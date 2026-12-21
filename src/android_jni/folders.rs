use super::{get_core, get_str, run_async};
use crate::models::FolderPermissionEntry;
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
        let title = title_res?;
        let desc = desc_res?;
        let (_, _, spo) = get_core()?;
        let lib = spo
            .create_document_library(url.trim(), title.trim(), desc.trim())
            .await?;
        Ok(lib)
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
        let rel = path_res?;
        let folder = name_res?;
        let folder = folder.trim().trim_matches('/');
        if folder.is_empty() {
            return Err(anyhow!("Folder name cannot be empty"));
        }
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;
        let base = lib.server_relative_url.trim_end_matches('/');
        let rel_trimmed = rel.trim().trim_matches('/');
        let target = if rel_trimmed.is_empty() {
            format!("{}/{}", base, folder)
        } else {
            format!("{}/{}/{}", base, rel_trimmed, folder)
        };
        let created = spo.ensure_single_folder(site, &target).await?;
        Ok(serde_json::json!({ "created": created }))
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
        let rel = path_res?;
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;

        if rel.trim().is_empty() {
            let unique = spo.library_has_unique_roles(site, &lib.id).await?;
            if !unique {
                spo.break_library_inheritance(site, &lib.id, copy_parent, false)
                    .await?;
            }
            spo.add_library_role_assignment(site, &lib.id, group_id, role_def_id)
                .await?;
        } else {
            let server_rel = format!(
                "{}/{}",
                lib.server_relative_url.trim_end_matches('/'),
                rel.trim().trim_start_matches('/')
            );
            let unique = spo.folder_has_unique_roles(site, &server_rel).await?;
            if !unique {
                spo.break_folder_inheritance(site, &server_rel, copy_parent, false)
                    .await?;
            }
            spo.add_folder_role_assignment(site, &server_rel, group_id, role_def_id)
                .await?;
        }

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
        let role_filter = role_res?;
        let role_filter = role_filter.trim();
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;
        let is_root = rel.trim().is_empty();
        let server_rel = format!(
            "{}/{}",
            lib.server_relative_url.trim_end_matches('/'),
            rel.trim().trim_start_matches('/')
        );

        let role_names: Vec<String> = if !role_filter.is_empty() {
            vec![role_filter.to_string()]
        } else {
            let entries = if is_root {
                spo.get_library_role_assignments(site, &lib.id).await?
            } else {
                spo.get_folder_role_assignments(site, &server_rel).await?
            };
            entries
                .into_iter()
                .find(|e| e.principal_id == principal_id)
                .map(|e| e.roles)
                .unwrap_or_default()
        };

        for name in role_names {
            let role_def = spo.resolve_role_definition(site, &name).await?;
            if is_root {
                spo.remove_library_role_assignment(site, &lib.id, principal_id, role_def.id)
                    .await?;
            } else {
                spo.remove_folder_role_assignment(site, &server_rel, principal_id, role_def.id)
                    .await?;
            }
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
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;
        if rel.trim().is_empty() {
            spo.reset_library_inheritance(site, &lib.id).await?;
        } else {
            let server_rel = format!(
                "{}/{}",
                lib.server_relative_url.trim_end_matches('/'),
                rel.trim().trim_start_matches('/')
            );
            spo.reset_folder_inheritance(site, &server_rel).await?;
        }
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
        let (_, _, spo) = get_core()?;
        let lib = spo.resolve_library(site, lib_name.trim()).await?;
        if rel.trim().is_empty() {
            spo.break_library_inheritance(site, &lib.id, copy_roles, clear_subs)
                .await?;
        } else {
            let server_rel = format!(
                "{}/{}",
                lib.server_relative_url.trim_end_matches('/'),
                rel.trim().trim_start_matches('/')
            );
            spo.break_folder_inheritance(site, &server_rel, copy_roles, clear_subs)
                .await?;
        }
        Ok(serde_json::json!({ "broken": true }))
    })
}

