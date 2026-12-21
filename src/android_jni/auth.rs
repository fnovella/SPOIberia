use super::{core_lock, get_core, get_str, pending_pkce_lock, run_async, run_sync, CoreState};
use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::auth::AuthManager;
use crate::db::Database;
use anyhow::{anyhow, Result};
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use serde::Serialize;
use std::path::PathBuf;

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
            data_dir: dir,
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

