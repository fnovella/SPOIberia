use super::{execute_ops, get_core, get_core_with_db, get_str, run_async};
use crate::models::StagingOp;
use crate::staging::{StagingQueue, TransactionExecutor};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jstring, JNI_TRUE};
use jni::JNIEnv;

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
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let site_title = spo.get_web_title(site).await.unwrap_or_default();
        execute_ops(
            site,
            "ANDROID_POLICIES",
            None,
            vec![StagingOp::SetSiteOfflineSync {
                site_url: site.to_string(),
                site_title,
                exclude_from_offline_client: is_exclude,
            }],
        )
        .await?;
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
        let site = url.trim();
        let lib_id = lib_id_res?;
        let lib_id = lib_id.trim();
        let (_, _, spo) = get_core()?;
        let lib_title = spo
            .get_document_libraries(site)
            .await
            .ok()
            .and_then(|libs| libs.into_iter().find(|l| l.id == lib_id).map(|l| l.title))
            .unwrap_or_else(|| lib_id.to_string());
        execute_ops(
            site,
            "ANDROID_POLICIES",
            None,
            vec![StagingOp::SetLibraryOfflineSync {
                site_url: site.to_string(),
                library_id: lib_id.to_string(),
                library_title: lib_title,
                exclude_from_offline_client: is_exclude,
                apply_view_formatting: false,
            }],
        )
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
        let site = url.trim();
        let lib_id = lib_id_res?;
        let lib_id = lib_id.trim();
        let (_, _, spo) = get_core()?;
        let lib_title = spo
            .get_document_libraries(site)
            .await
            .ok()
            .and_then(|libs| libs.into_iter().find(|l| l.id == lib_id).map(|l| l.title))
            .unwrap_or_else(|| lib_id.to_string());
        execute_ops(
            site,
            "ANDROID_POLICIES",
            None,
            vec![StagingOp::SetLibraryOneDriveShortcuts {
                site_url: site.to_string(),
                library_id: lib_id.to_string(),
                library_title: lib_title,
                hide_shortcut_button: hide,
            }],
        )
        .await?;
        Ok(serde_json::json!({ "updated_views": 1 }))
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
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let site_title = spo.get_web_title(site).await.unwrap_or_default();
        execute_ops(
            site,
            "ANDROID_POLICIES",
            None,
            vec![StagingOp::SetSiteMembersCanShare {
                site_url: site.to_string(),
                site_title,
                members_can_share: is_allow,
            }],
        )
        .await?;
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
