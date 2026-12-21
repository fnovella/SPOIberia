use super::{
    execute_ops, get_core, get_str, make_temp_path, read_and_remove_temp, run_async, run_sync,
};
use crate::models::StagingOp;
use crate::roles::{
    export_role_definitions_to_file, load_role_definitions_from_file, plan_role_definitions_import,
    PERMISSION_BITS,
};
use anyhow::anyhow;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_listPermissionBits(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_sync(&mut env, |_| {
        let list: Vec<serde_json::Value> = PERMISSION_BITS
            .iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "label_es": p.label_es,
                    "label_en": p.label_en,
                    "is_high": p.is_high,
                    "bit": p.bit
                })
            })
            .collect();
        Ok(list)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_createRoleDefinition(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    name: JString,
    description: JString,
    order: jint,
    high: jlong,
    low: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let name_res = get_str(&mut env, &name);
    let desc_res = get_str(&mut env, &description);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let n = name_res?;
        let n = n.trim();
        let d = desc_res?;
        let d = d.trim();
        execute_ops(
            site,
            "ANDROID_ROLE_CRUD",
            None,
            vec![StagingOp::CreateRoleDefinition {
                site_url: site.to_string(),
                role_name: n.to_string(),
                description: d.to_string(),
                order,
                base_permissions_high: high as u64,
                base_permissions_low: low as u64,
            }],
        )
        .await?;
        let (_, _, spo) = get_core()?;
        let created = spo
            .get_role_definitions(site)
            .await?
            .into_iter()
            .find(|r| r.name.eq_ignore_ascii_case(n))
            .ok_or_else(|| anyhow!("Created role not found: {}", n))?;
        Ok(created)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_updateRoleDefinition(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    role_def_id: jlong,
    name: JString,
    description: JString,
    order: jint,
    high: jlong,
    low: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let name_res = get_str(&mut env, &name);
    let desc_res = get_str(&mut env, &description);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let n = name_res?;
        let n = n.trim();
        let d = desc_res?;
        let d = d.trim();
        let (_, _, spo) = get_core()?;
        let existing_name = spo
            .get_role_definitions(site)
            .await?
            .into_iter()
            .find(|r| r.id == role_def_id)
            .map(|r| r.name)
            .unwrap_or_else(|| n.to_string());
        let new_name = if existing_name.eq_ignore_ascii_case(n) {
            None
        } else {
            Some(n.to_string())
        };
        execute_ops(
            site,
            "ANDROID_ROLE_CRUD",
            None,
            vec![StagingOp::UpdateRoleDefinition {
                site_url: site.to_string(),
                role_def_id: Some(role_def_id),
                role_name: existing_name,
                new_name,
                description: d.to_string(),
                order,
                base_permissions_high: high as u64,
                base_permissions_low: low as u64,
            }],
        )
        .await?;
        Ok(serde_json::json!({ "updated": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_deleteRoleDefinition(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    role_def_id: jlong,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let role_name = spo
            .get_role_definitions(site)
            .await?
            .into_iter()
            .find(|r| r.id == role_def_id)
            .map(|r| r.name)
            .unwrap_or_else(|| format!("Role {}", role_def_id));
        execute_ops(
            site,
            "ANDROID_ROLE_CRUD",
            None,
            vec![StagingOp::DeleteRoleDefinition {
                site_url: site.to_string(),
                role_def_id: Some(role_def_id),
                role_name,
            }],
        )
        .await?;
        Ok(serde_json::json!({ "deleted": true }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_exportRoleDefinitions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    include_builtin: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let inc_builtin = include_builtin == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let roles = spo.get_role_definitions(site).await?;
        let tmp = make_temp_path("json")?;
        let count = export_role_definitions_to_file(&tmp, site, &roles, inc_builtin)?;
        let content = read_and_remove_temp(&tmp)?;
        Ok(serde_json::json!({
            "filename": "spoiberia-roles.json",
            "content": content,
            "rows": count
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_importRoleDefinitions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    json_content: JString,
    update_existing: jboolean,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let content_res = get_str(&mut env, &json_content);
    let do_update = update_existing == JNI_TRUE;
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let json_str = content_res?;
        let tmp = make_temp_path("json")?;
        std::fs::write(&tmp, json_str.as_bytes())?;
        let specs_res = load_role_definitions_from_file(&tmp);
        let _ = std::fs::remove_file(&tmp);
        let specs = specs_res?;
        let (_, _, spo) = get_core()?;
        let existing = spo.get_role_definitions(site).await?;
        let (ops, warnings) = plan_role_definitions_import(site, &specs, &existing, do_update)?;
        let applied_ops = ops.len();
        if !ops.is_empty() {
            execute_ops(site, "ANDROID_ROLES_IMPORT", None, ops).await?;
        }
        Ok(serde_json::json!({
            "applied_ops": applied_ops,
            "warnings": warnings
        }))
    })
}
