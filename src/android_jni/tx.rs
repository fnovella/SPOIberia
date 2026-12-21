use super::{execute_ops, get_core_with_db, get_str, run_async, run_sync, staging_lock};
use crate::i18n::Lang;
use crate::staging::TransactionExecutor;
use anyhow::anyhow;
use jni::objects::{JClass, JString};
use jni::sys::{jint, jlong, jstring};
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listTransactions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    limit: jint,
) -> jstring {
    run_sync(&mut env, |env| {
        let url = get_str(env, &site_url)?;
        let filter = if url.trim().is_empty() {
            None
        } else {
            Some(url.trim())
        };
        let (_, _, _, db) = get_core_with_db()?;
        let lim = if limit > 0 { limit as usize } else { 50 };
        let list = db.list_transactions(filter, lim)?;
        Ok(list)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_getTransactionOps(
    mut env: JNIEnv,
    _class: JClass,
    tx_id: jlong,
) -> jstring {
    run_sync(&mut env, |_| {
        let (_, _, _, db) = get_core_with_db()?;
        let ops = db.get_transaction_operations(tx_id)?;
        Ok(ops)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_revertTransaction(
    mut env: JNIEnv,
    _class: JClass,
    tx_id: jlong,
) -> jstring {
    run_async(&mut env, || async move {
        let (_, _, spo, db) = get_core_with_db()?;
        let (tx, summaries) = TransactionExecutor::new(spo, db)
            .revert_transaction(tx_id, None, false)
            .await?;
        Ok(serde_json::json!({
            "transaction": tx,
            "reverted_ops": summaries
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_revertOperation(
    mut env: JNIEnv,
    _class: JClass,
    tx_id: jlong,
    op_id: jlong,
) -> jstring {
    run_async(&mut env, || async move {
        let (_, _, spo, db) = get_core_with_db()?;
        let (tx, summaries) = TransactionExecutor::new(spo, db)
            .revert_transaction(tx_id, Some(op_id), false)
            .await?;
        Ok(serde_json::json!({
            "transaction": tx,
            "reverted_ops": summaries
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_stagingList(
    mut env: JNIEnv,
    _class: JClass,
    lang_code: JString,
) -> jstring {
    run_sync(&mut env, |env| {
        let lang_str = get_str(env, &lang_code)?;
        let lang = if lang_str.trim().eq_ignore_ascii_case("es") {
            Lang::Es
        } else {
            Lang::En
        };
        let q = staging_lock()
            .lock()
            .map_err(|_| anyhow!("Staging queue locked"))?;
        let items: Vec<serde_json::Value> = q
            .ops
            .iter()
            .enumerate()
            .map(|(index, op)| {
                serde_json::json!({
                    "index": index,
                    "op_type": op.op_type_code(),
                    "label": op.label_for(lang),
                    "site_url": op.site_url(),
                    "is_destructive": op.is_destructive()
                })
            })
            .collect();
        Ok(items)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_stagingRemove(
    mut env: JNIEnv,
    _class: JClass,
    index: jint,
) -> jstring {
    run_sync(&mut env, |_| {
        let mut q = staging_lock()
            .lock()
            .map_err(|_| anyhow!("Staging queue locked"))?;
        if index >= 0 {
            let _ = q.remove_at(index as usize);
        }
        Ok(serde_json::json!({ "remaining": q.len() }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_stagingClear(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_sync(&mut env, |_| {
        let mut q = staging_lock()
            .lock()
            .map_err(|_| anyhow!("Staging queue locked"))?;
        q.clear();
        Ok(serde_json::json!({ "cleared": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_stagingApply(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    note: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let note_res = get_str(&mut env, &note);
    run_async(&mut env, || async move {
        let url = url_res?;
        let note_str = note_res?;
        let note_opt = if note_str.trim().is_empty() {
            None
        } else {
            Some(note_str.trim().to_string())
        };
        let ops = {
            let mut q = staging_lock()
                .lock()
                .map_err(|_| anyhow!("Staging queue locked"))?;
            std::mem::take(&mut q.ops)
        };
        if ops.is_empty() {
            return Err(anyhow!("Staging queue is empty"));
        }
        let report = execute_ops(url.trim(), "ANDROID_STAGING", note_opt.as_deref(), ops).await?;
        let succeeded = report
            .operations
            .iter()
            .filter(|op| op.status == "APPLIED")
            .count();
        let failed = report
            .operations
            .iter()
            .filter(|op| op.status == "FAILED")
            .count();
        Ok(serde_json::json!({
            "transaction_id": report.transaction_id,
            "succeeded": succeeded,
            "failed": failed
        }))
    })
}
