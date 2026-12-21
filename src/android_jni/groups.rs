use super::{get_core, get_str, make_temp_path, read_and_remove_temp, run_async};
use crate::group_export::{
    collect_groups_members, default_export_filename, virtual_sca_group, write_group_members_export,
    GroupExportFormat, GroupExportOptions,
};
use anyhow::anyhow;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;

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
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_exportGroupMembers(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    group_id: jlong,
    format: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let fmt_res = get_str(&mut env, &format);
    run_async(&mut env, || async move {
        let url = url_res?;
        let site = url.trim();
        let fmt_str = fmt_res?;
        let is_json = fmt_str.trim().eq_ignore_ascii_case("json");
        let export_fmt = if is_json {
            GroupExportFormat::Json
        } else {
            GroupExportFormat::Csv
        };
        let ext = if is_json { "json" } else { "csv" };
        let (_, _, spo) = get_core()?;
        let all_groups = spo.get_site_groups(site).await?;
        let (targets, single_title): (Vec<_>, Option<String>) = if group_id <= 0 {
            let mut list = vec![virtual_sca_group()];
            list.extend(all_groups);
            (list, None)
        } else {
            let found = all_groups
                .into_iter()
                .find(|g| g.id == group_id)
                .ok_or_else(|| anyhow!("Group not found: {}", group_id))?;
            let title = found.title.clone();
            (vec![found], Some(title))
        };
        let report = collect_groups_members(&spo, site, &targets).await?;
        let tmp = make_temp_path(ext)?;
        let summary =
            write_group_members_export(&report, &tmp, Some(export_fmt), &GroupExportOptions::default())?;
        let content = read_and_remove_temp(&tmp)?;
        let mut filename = default_export_filename(site, single_title.as_deref());
        if is_json && filename.ends_with(".csv") {
            filename.truncate(filename.len() - 4);
            filename.push_str(".json");
        }
        Ok(serde_json::json!({
            "filename": filename,
            "content": content,
            "rows": summary.total_rows
        }))
    })
}

