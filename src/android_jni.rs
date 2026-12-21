use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::auth::{AuthManager, PendingPkceLogin};
use crate::db::Database;
use crate::models::{FolderPermissionEntry, SpoGroup};
use crate::staging::{StagingQueue, TransactionExecutor};
use anyhow::{anyhow, Result};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tokio::runtime::Runtime;

struct CoreState {
    auth: AuthManager,
    graph: GraphClient,
    spo: SpoClient,
    db: Database,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static CORE: OnceLock<Mutex<Option<CoreState>>> = OnceLock::new();
static PENDING_PKCE: OnceLock<tokio::sync::Mutex<Option<PendingPkceLogin>>> = OnceLock::new();

fn runtime() -> Result<&'static Runtime> {
    if let Some(rt) = RUNTIME.get() {
        return Ok(rt);
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let _ = RUNTIME.set(rt);
    RUNTIME
        .get()
        .ok_or_else(|| anyhow!("No se pudo inicializar el runtime Tokio"))
}

fn core_lock() -> &'static Mutex<Option<CoreState>> {
    CORE.get_or_init(|| Mutex::new(None))
}

fn pending_pkce_lock() -> &'static tokio::sync::Mutex<Option<PendingPkceLogin>> {
    PENDING_PKCE.get_or_init(|| tokio::sync::Mutex::new(None))
}

fn get_core() -> Result<(AuthManager, GraphClient, SpoClient)> {
    let guard = core_lock()
        .lock()
        .map_err(|_| anyhow!("Estado interno bloqueado"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow!("SPOIberia no inicializado (llama primero a init)"))?;
    Ok((state.auth.clone(), state.graph.clone(), state.spo.clone()))
}

fn get_core_with_db() -> Result<(AuthManager, GraphClient, SpoClient, Database)> {
    let guard = core_lock()
        .lock()
        .map_err(|_| anyhow!("Estado interno bloqueado"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow!("SPOIberia no inicializado (llama primero a init)"))?;
    Ok((
        state.auth.clone(),
        state.graph.clone(),
        state.spo.clone(),
        state.db.clone(),
    ))
}

fn get_str(env: &mut JNIEnv, s: &JString) -> Result<String> {
    if s.is_null() {
        return Ok(String::new());
    }
    let jstr = env.get_string(s)?;
    Ok(jstr.into())
}

fn to_jstring(env: &mut JNIEnv, value: &str) -> jstring {
    match env.new_string(value) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn ok_json<T: Serialize>(data: &T) -> String {
    serde_json::json!({ "ok": true, "data": data }).to_string()
}

fn err_json(msg: &str) -> String {
    serde_json::json!({ "ok": false, "error": msg }).to_string()
}

fn run_sync<F, T>(env: &mut JNIEnv, f: F) -> jstring
where
    F: FnOnce(&mut JNIEnv) -> Result<T>,
    T: Serialize,
{
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(env)));
    let payload = match res {
        Ok(Ok(val)) => ok_json(&val),
        Ok(Err(e)) => err_json(&e.to_string()),
        Err(_) => err_json("Error interno inesperado en el núcleo Rust"),
    };
    to_jstring(env, &payload)
}

fn run_async<F, Fut, T>(env: &mut JNIEnv, f: F) -> jstring
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
    T: Serialize,
{
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<T> {
        let rt = runtime()?;
        rt.block_on(f())
    }));
    let payload = match res {
        Ok(Ok(val)) => ok_json(&val),
        Ok(Err(e)) => err_json(&e.to_string()),
        Err(_) => err_json("Error interno inesperado en el núcleo Rust"),
    };
    to_jstring(env, &payload)
}

#[derive(Serialize)]
struct AuthStatusDto {
    authenticated: bool,
    tenant_id: Option<String>,
    client_id: Option<String>,
    user_upn: Option<String>,
    user_display_name: Option<String>,
    root_site_url: Option<String>,
}

fn build_auth_status(auth: &AuthManager) -> Result<AuthStatusDto> {
    if let Some(sess) = auth.load_session()? {
        Ok(AuthStatusDto {
            authenticated: true,
            tenant_id: Some(sess.tenant_id),
            client_id: Some(sess.client_id),
            user_upn: sess.user_upn,
            user_display_name: sess.user_display_name,
            root_site_url: sess.root_site_url,
        })
    } else {
        Ok(AuthStatusDto {
            authenticated: false,
            tenant_id: None,
            client_id: None,
            user_upn: None,
            user_display_name: None,
            root_site_url: None,
        })
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_init(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) -> jstring {
    run_sync(&mut env, |env| {
        let dir_str = get_str(env, &data_dir)?;
        let dir = PathBuf::from(dir_str.trim());
        let auth = AuthManager::new_with_data_dir(dir.clone())?;
        let db = Database::open_at(dir.join("spoiberia.db"))?;
        let graph = GraphClient::new(auth.clone())?;
        let spo = SpoClient::new(auth.clone())?;
        let mut guard = core_lock()
            .lock()
            .map_err(|_| anyhow!("Estado interno bloqueado"))?;
        *guard = Some(CoreState {
            auth,
            graph,
            spo,
            db,
        });
        Ok(serde_json::json!({ "initialized": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_authStatus(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_sync(&mut env, |_| {
        let (auth, _, _) = get_core()?;
        build_auth_status(&auth)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_startPkceLogin(
    mut env: JNIEnv,
    _class: JClass,
    tenant_or_email: JString,
    client_id: JString,
) -> jstring {
    let tenant_res = get_str(&mut env, &tenant_or_email);
    let client_res = get_str(&mut env, &client_id);
    run_async(&mut env, || async move {
        let tenant = tenant_res?;
        let cid = client_res?;
        let (auth, _, _) = get_core()?;
        let t_opt = if tenant.trim().is_empty() {
            None
        } else {
            Some(tenant.trim())
        };
        let c_opt = if cid.trim().is_empty() {
            None
        } else {
            Some(cid.trim())
        };
        let pending = auth.start_pkce_browser_login(t_opt, c_opt).await?;
        let auth_url = pending.auth_url.clone();
        let port = pending.port;
        {
            let mut lock = pending_pkce_lock().lock().await;
            *lock = Some(pending);
        }
        Ok(serde_json::json!({
            "auth_url": auth_url,
            "port": port
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_awaitPkceLogin(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_async(&mut env, || async move {
        let (auth, graph, _) = get_core()?;
        let pending = {
            let mut lock = pending_pkce_lock().lock().await;
            lock.take()
        }
        .ok_or_else(|| anyhow!("No hay ningún inicio de sesión PKCE en curso"))?;

        let mut session = auth
            .complete_pkce_browser_login(pending, std::time::Duration::from_secs(180))
            .await?;

        if let Ok((me, root_site)) = graph.get_me_and_root_site().await {
            if let Some(upn) = me.user_principal_name.or(me.mail) {
                session.user_upn = Some(upn);
            }
            if let Some(name) = me.display_name {
                session.user_display_name = Some(name);
            }
            if !root_site.web_url.is_empty() {
                session.root_site_url = Some(root_site.web_url);
            }
            let _ = auth.save_session(&session);
        }

        build_auth_status(&auth)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_cancelPkceLogin(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_async(&mut env, || async move {
        let mut lock = pending_pkce_lock().lock().await;
        *lock = None;
        Ok(serde_json::json!({ "cancelled": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_logout(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_sync(&mut env, |_| {
        let (auth, _, _) = get_core()?;
        auth.logout()?;
        Ok(serde_json::json!({ "logged_out": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listSites(
    mut env: JNIEnv,
    _class: JClass,
    query: JString,
) -> jstring {
    let query_res = get_str(&mut env, &query);
    run_async(&mut env, || async move {
        let q = query_res?;
        let (_, graph, spo) = get_core()?;
        let trimmed = q.trim();
        let filter = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        let sites = spo.discover_admin_and_owner_sites(&graph, filter).await?;
        Ok(sites)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_checkSite(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let site = spo
            .check_user_site_role(url.trim())
            .await?
            .ok_or_else(|| anyhow!("No tienes acceso al sitio o la URL no existe"))?;
        Ok(site)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_siteAdmins(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site_url = url.trim();
        let (_, graph, spo) = get_core()?;
        let scas = spo.get_site_collection_admins(site_url).await?;
        let groups = spo.get_site_groups(site_url).await.unwrap_or_default();
        let owner_group: Option<SpoGroup> = groups
            .into_iter()
            .find(|g| g.title.to_ascii_lowercase().contains("owner")
                || g.title.to_ascii_lowercase().contains("propietario"));
        let owner_members = match owner_group.as_ref() {
            Some(g) => spo.get_group_members(site_url, g.id).await.unwrap_or_default(),
            None => Vec::new(),
        };
        let m365_group_id = spo
            .get_site_m365_group_id(site_url)
            .await
            .ok()
            .flatten();
        let m365_owners = match m365_group_id.as_deref() {
            Some(gid) => graph.get_m365_group_owners(gid).await.unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(serde_json::json!({
            "site_url": site_url,
            "site_collection_admins": scas,
            "associated_owner_group_title": owner_group.map(|g| g.title),
            "associated_owner_members": owner_members,
            "m365_group_id": m365_group_id,
            "m365_group_owners": m365_owners
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_checkUserPermissions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    user: JString,
    include_folders: jboolean,
    max_depth: jint,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let user_res = get_str(&mut env, &user);
    let inc = include_folders == JNI_TRUE;
    let depth = if max_depth >= 0 {
        Some(max_depth as usize)
    } else {
        None
    };
    run_async(&mut env, || async move {
        let url = url_res?;
        let usr = user_res?;
        let (_, _, spo) = get_core()?;
        let report = spo
            .check_user_permissions_with_folders(
                url.trim(),
                usr.trim(),
                None,
                None,
                inc,
                false,
                depth,
            )
            .await?;
        Ok(report)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listGroups(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let groups = spo.get_site_groups(url.trim()).await?;
        Ok(groups)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listGroupMembers(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    group_id: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let members = spo.get_group_members(url.trim(), group_id).await?;
        Ok(members)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_searchUsers(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    query: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let query_res = get_str(&mut env, &query);
    run_async(&mut env, || async move {
        let url = url_res?;
        let q = query_res?;
        let (_, graph, spo) = get_core()?;
        let mut users = graph
            .search_directory_users(q.trim())
            .await
            .unwrap_or_default();
        if users.is_empty() && !url.trim().is_empty() {
            users = spo
                .search_people_picker(url.trim(), q.trim())
                .await
                .unwrap_or_default();
        }
        Ok(users)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_addGroupMember(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    group_id: jlong,
    login_name: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let login_res = get_str(&mut env, &login_name);
    run_async(&mut env, || async move {
        let url = url_res?;
        let login = login_res?;
        let (_, _, spo) = get_core()?;
        let user = spo.add_user_to_group(url.trim(), group_id, login.trim()).await?;
        Ok(user)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_removeGroupMember(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    group_id: jlong,
    user_id: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        spo.remove_user_from_group(url.trim(), group_id, Some(user_id), "")
            .await?;
        Ok(serde_json::json!({ "removed": true }))
    })
}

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
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_siteStorageMetrics(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let metrics = spo
            .get_site_storage_metrics(url.trim(), None, None)
            .await?;
        Ok(metrics)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_createGroup(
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
        let created = spo
            .create_group(url.trim(), title.trim(), desc.trim())
            .await?;
        Ok(created)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_deleteGroup(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    group_id: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        spo.delete_group(url.trim(), group_id).await?;
        Ok(serde_json::json!({ "deleted": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_setGroupSiteRole(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    group_id: jlong,
    role_def_id: jlong,
    grant: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let is_grant = grant == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        if is_grant {
            spo.add_site_role_assignment(site, group_id, role_def_id)
                .await?;
        } else {
            spo.remove_site_role_assignment(site, group_id, role_def_id)
                .await?;
        }
        Ok(serde_json::json!({ "updated": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_addSiteAdmin(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    user_identifier: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let user_res = get_str(&mut env, &user_identifier);
    run_async(&mut env, || async move {
        let url = url_res?;
        let user = user_res?;
        let (_, _, spo) = get_core()?;
        let (user_id, previous) = spo
            .set_site_collection_admin(url.trim(), user.trim(), true)
            .await?;
        Ok(serde_json::json!({ "user_id": user_id, "previous": previous }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_removeSiteAdmin(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    user_id: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        spo.set_site_collection_admin_by_id(url.trim(), user_id, false)
            .await?;
        Ok(serde_json::json!({ "removed": true }))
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

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_getSitePolicies(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let sync_status = spo.get_site_sync_status(site, false).await?;
        let member_restriction = spo
            .get_site_members_library_restriction_status(site, false, true, true)
            .await?;
        Ok(serde_json::json!({
            "sync_status": sync_status,
            "member_restriction": member_restriction
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_setSiteOfflineSync(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    exclude: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let is_exclude = exclude == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        spo.set_web_offline_sync(url.trim(), is_exclude).await?;
        Ok(serde_json::json!({ "updated": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_setLibraryOfflineSync(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library_id: JString,
    exclude: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_id_res = get_str(&mut env, &library_id);
    let is_exclude = exclude == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let lib_id = lib_id_res?;
        let (_, _, spo) = get_core()?;
        spo.set_library_offline_sync(url.trim(), lib_id.trim(), is_exclude)
            .await?;
        Ok(serde_json::json!({ "updated": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_setLibraryOneDriveShortcuts(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library_id: JString,
    hide_shortcut: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_id_res = get_str(&mut env, &library_id);
    let hide = hide_shortcut == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let lib_id = lib_id_res?;
        let (_, _, spo) = get_core()?;
        let backups = spo
            .apply_library_shortcut_view_formatting(url.trim(), lib_id.trim(), hide)
            .await?;
        Ok(serde_json::json!({ "updated_views": backups.len() }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_setMembersCanShare(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    allow: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let is_allow = allow == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        spo.set_web_members_can_share(url.trim(), is_allow).await?;
        Ok(serde_json::json!({ "updated": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_setMembersLibraryRestriction(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    restrict: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let do_restrict = restrict == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let (auth, _, spo, db) = get_core_with_db()?;
        let actor = auth
            .load_session()
            .ok()
            .flatten()
            .and_then(|s| s.user_upn)
            .unwrap_or_else(|| "android".to_string());
        let status = spo
            .get_site_members_library_restriction_status(site, false, do_restrict, do_restrict)
            .await?;
        let mut q = StagingQueue::new();
        crate::api::spo::stage_members_library_restriction_ops(
            &status,
            do_restrict,
            do_restrict,
            do_restrict,
            &mut q,
        );
        let applied_ops = q.len();
        if !q.is_empty() {
            TransactionExecutor::new(spo, db)
                .apply_queue(
                    &q,
                    &actor,
                    site,
                    &status.site_title,
                    "ANDROID_MEMBER_MANAGE",
                    None,
                    false,
                )
                .await?;
        }
        Ok(serde_json::json!({ "applied_ops": applied_ops }))
    })
}
