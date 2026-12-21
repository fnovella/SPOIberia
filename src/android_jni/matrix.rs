use super::{
    actor_from_auth, get_core, get_core_with_db, get_str, make_temp_path, read_and_remove_temp,
    run_async, run_sync, staging_lock,
};
use crate::importer::MatrixImporter;
use crate::staging::TransactionExecutor;
use anyhow::anyhow;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::collections::BTreeSet;

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_exportLibraryMatrix(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    library: JString,
    format: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let lib_res = get_str(&mut env, &library);
    let fmt_res = get_str(&mut env, &format);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let lib = lib_res?;
        let lib = lib.trim();
        let fmt_str = fmt_res?;
        let is_json = fmt_str.trim().eq_ignore_ascii_case("json");
        let ext = if is_json { "json" } else { "csv" };
        let (_, _, spo) = get_core()?;
        let tmp = make_temp_path(ext)?;
        let count = MatrixImporter::export_library_permissions_to_file(&spo, site, lib, &tmp).await?;
        let content = read_and_remove_temp(&tmp)?;
        let slug: String = lib
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        let filename = format!("matrix-{}.{}", slug.trim_matches('-'), ext);
        Ok(serde_json::json!({
            "filename": filename,
            "content": content,
            "rows": count
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_previewMatrixImport(
    mut env: JNIEnv,
    _class: JClass,
    content: JString,
    format: JString,
) -> jstring {
    run_sync(&mut env, |env| {
        let raw = get_str(env, &content)?;
        let fmt_str = get_str(env, &format)?;
        let specs = if fmt_str.trim().eq_ignore_ascii_case("json") {
            MatrixImporter::parse_json(&raw, None)?
        } else {
            MatrixImporter::parse_csv(&raw, None)?
        };
        let grants_count: usize = specs.iter().map(|s| s.permissions.len()).sum();
        let libs: Vec<String> = specs
            .iter()
            .map(|s| s.library.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let preview_paths: Vec<String> = specs
            .iter()
            .take(15)
            .map(|s| format!("{}/{}", s.library, s.relative_folder_path))
            .collect();
        Ok(serde_json::json!({
            "specs_count": specs.len(),
            "grants_count": grants_count,
            "libraries": libs,
            "preview_paths": preview_paths
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_applyMatrixImport(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    content: JString,
    format: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let content_res = get_str(&mut env, &content);
    let fmt_res = get_str(&mut env, &format);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let raw = content_res?;
        let fmt_str = fmt_res?;
        let specs = if fmt_str.trim().eq_ignore_ascii_case("json") {
            MatrixImporter::parse_json(&raw, None)?
        } else {
            MatrixImporter::parse_csv(&raw, None)?
        };
        let q = MatrixImporter::specs_to_staging_queue(site, &specs);
        let applied_ops = q.len();
        if !q.is_empty() {
            let (auth, _, spo, db) = get_core_with_db()?;
            let actor = actor_from_auth(&auth);
            let title = spo.get_web_title(site).await.unwrap_or_default();
            TransactionExecutor::new(spo, db)
                .apply_queue(&q, &actor, site, &title, "ANDROID_MATRIX_IMPORT", None, false)
                .await?;
        }
        Ok(serde_json::json!({ "applied_ops": applied_ops }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_stageMatrixImport(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    content: JString,
    format: JString,
) -> jstring {
    run_sync(&mut env, |env| {
        let url = get_str(env, &site_url)?;
        let raw = get_str(env, &content)?;
        let fmt_str = get_str(env, &format)?;
        let specs = if fmt_str.trim().eq_ignore_ascii_case("json") {
            MatrixImporter::parse_json(&raw, None)?
        } else {
            MatrixImporter::parse_csv(&raw, None)?
        };
        let staged = MatrixImporter::specs_to_staging_queue(url.trim(), &specs);
        let staged_ops = staged.len();
        let mut q = staging_lock()
            .lock()
            .map_err(|_| anyhow!("Staging queue locked"))?;
        for op in staged.ops {
            q.push(op);
        }
        Ok(serde_json::json!({
            "staged_ops": staged_ops,
            "total_queued": q.len()
        }))
    })
}
