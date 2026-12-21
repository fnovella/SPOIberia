use super::{get_core, get_str, run_async};
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listRecycleBin(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let (_, _, spo) = get_core()?;
        let report = spo.get_recycle_bin_items(url.trim()).await?;
        Ok(report)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_restoreRecycleBinItems(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    item_ids_json: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let ids_res = get_str(&mut env, &item_ids_json);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let ids_raw = ids_res?;
        let item_ids: Vec<String> = serde_json::from_str(&ids_raw)?;
        let (_, _, spo) = get_core()?;
        let mut restored = 0usize;
        let mut failed: Vec<String> = Vec::new();
        for id in item_ids {
            match spo.restore_recycle_bin_item(site, id.trim()).await {
                Ok(()) => restored += 1,
                Err(e) => failed.push(format!("{}: {}", id, e)),
            }
        }
        Ok(serde_json::json!({
            "restored": restored,
            "failed": failed
        }))
    })
}
