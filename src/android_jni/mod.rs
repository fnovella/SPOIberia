pub mod auth;
pub mod folders;
pub mod groups;
pub mod matrix;
pub mod policies;
pub mod recycle_bin;
pub mod roles;
pub mod sites;
pub mod tx;

use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::auth::{AuthManager, PendingPkceLogin};
use crate::db::Database;
use crate::models::StagingOp;
use crate::staging::{ExecutionReport, StagingQueue, TransactionExecutor};
use anyhow::{anyhow, Result};
use jni::objects::JString;
use jni::sys::jstring;
use jni::JNIEnv;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tokio::runtime::Runtime;

pub(super) struct CoreState {
    pub(super) auth: AuthManager,
    pub(super) graph: GraphClient,
    pub(super) spo: SpoClient,
    pub(super) db: Database,
    pub(super) data_dir: PathBuf,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static CORE: OnceLock<Mutex<Option<CoreState>>> = OnceLock::new();
static PENDING_PKCE: OnceLock<tokio::sync::Mutex<Option<PendingPkceLogin>>> = OnceLock::new();
static STAGING: OnceLock<Mutex<StagingQueue>> = OnceLock::new();

pub(super) fn runtime() -> Result<&'static Runtime> {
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

pub(super) fn core_lock() -> &'static Mutex<Option<CoreState>> {
    CORE.get_or_init(|| Mutex::new(None))
}

pub(super) fn pending_pkce_lock() -> &'static tokio::sync::Mutex<Option<PendingPkceLogin>> {
    PENDING_PKCE.get_or_init(|| tokio::sync::Mutex::new(None))
}

pub(super) fn staging_lock() -> &'static Mutex<StagingQueue> {
    STAGING.get_or_init(|| Mutex::new(StagingQueue::new()))
}

pub(super) async fn execute_ops(
    site_url: &str,
    source: &str,
    note: Option<&str>,
    ops: Vec<StagingOp>,
) -> Result<ExecutionReport> {
    let (auth, _, spo, db) = get_core_with_db()?;
    let mut q = StagingQueue::new();
    for op in ops {
        q.push(op);
    }
    let actor = actor_from_auth(&auth);
    let title = spo.get_web_title(site_url).await.unwrap_or_default();
    let report = TransactionExecutor::new(spo, db)
        .apply_queue(&q, &actor, site_url, &title, source, note, false)
        .await?;
    if let Some(failed) = report.operations.iter().find(|op| op.status == "FAILED") {
        let msg = failed
            .error
            .clone()
            .unwrap_or_else(|| format!("Operation failed: {}", failed.target));
        return Err(anyhow!(msg));
    }
    Ok(report)
}

pub(super) fn get_core() -> Result<(AuthManager, GraphClient, SpoClient)> {
    let guard = core_lock()
        .lock()
        .map_err(|_| anyhow!("Estado interno bloqueado"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow!("SPOIberia no inicializado (llama primero a init)"))?;
    Ok((state.auth.clone(), state.graph.clone(), state.spo.clone()))
}

pub(super) fn get_core_with_db() -> Result<(AuthManager, GraphClient, SpoClient, Database)> {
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

pub(super) fn get_data_dir() -> Result<PathBuf> {
    let guard = core_lock()
        .lock()
        .map_err(|_| anyhow!("Estado interno bloqueado"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow!("SPOIberia no inicializado (llama primero a init)"))?;
    Ok(state.data_dir.clone())
}

pub(super) fn make_temp_path(ext: &str) -> Result<PathBuf> {
    let tmp_dir = get_data_dir()?.join("tmp");
    std::fs::create_dir_all(&tmp_dir)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let clean_ext = ext.trim().trim_start_matches('.');
    Ok(tmp_dir.join(format!("spo-{}.{}", nanos, clean_ext)))
}

pub(super) fn read_and_remove_temp(path: &std::path::Path) -> Result<String> {
    let res = std::fs::read_to_string(path);
    let _ = std::fs::remove_file(path);
    Ok(res?)
}

pub(super) fn actor_from_auth(auth: &AuthManager) -> String {
    auth.load_session()
        .ok()
        .flatten()
        .and_then(|s| s.user_upn)
        .unwrap_or_else(|| "android".to_string())
}

pub(super) fn get_str(env: &mut JNIEnv, s: &JString) -> Result<String> {
    if s.is_null() {
        return Ok(String::new());
    }
    let jstr = env.get_string(s)?;
    Ok(jstr.into())
}

pub(super) fn to_jstring(env: &mut JNIEnv, value: &str) -> jstring {
    match env.new_string(value) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

pub(super) fn ok_json<T: Serialize>(data: &T) -> String {
    serde_json::json!({ "ok": true, "data": data }).to_string()
}

pub(super) fn err_json(msg: &str) -> String {
    serde_json::json!({ "ok": false, "error": msg }).to_string()
}

pub(super) fn run_sync<F, T>(env: &mut JNIEnv, f: F) -> jstring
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

pub(super) fn run_async<F, Fut, T>(env: &mut JNIEnv, f: F) -> jstring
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
