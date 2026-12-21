use super::{execute_ops, get_core, get_str, make_temp_path, read_and_remove_temp, run_async};
use crate::group_export::{
    collect_groups_members, default_export_filename, virtual_sca_group, write_group_members_export,
    GroupExportFormat, GroupExportOptions,
};
use crate::models::StagingOp;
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
    let q_res = get_str(&mut env, &query);
    run_async(&mut env, || async move {
        let url = url_res?;
        let q = q_res?;
        let (_, graph, spo) = get_core()?;
        let users = match graph.search_directory_users(q.trim()).await {
            Ok(list) if !list.is_empty() => list,
            _ => spo
                .search_people_picker(url.trim(), q.trim())
                .await
                .unwrap_or_default(),
        };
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
        let site = url.trim();
        let login = login_res?;
        let login = login.trim();
        let (_, _, spo) = get_core()?;
        let group_title = spo
            .get_site_groups(site)
            .await
            .ok()
            .and_then(|gs| gs.into_iter().find(|g| g.id == group_id).map(|g| g.title))
            .unwrap_or_else(|| format!("Group {}", group_id));
        execute_ops(
            site,
            "ANDROID_GROUP_MEMBER",
            None,
            vec![StagingOp::AddUserToGroup {
                site_url: site.to_string(),
                group_id,
                group_title,
                user_identifier: login.to_string(),
                user_display_name: login.to_string(),
            }],
        )
        .await?;
        let ensured = spo.ensure_user(site, login).await?;
        Ok(ensured)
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
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let group_title = spo
            .get_site_groups(site)
            .await
            .ok()
            .and_then(|gs| gs.into_iter().find(|g| g.id == group_id).map(|g| g.title))
            .unwrap_or_else(|| format!("Group {}", group_id));
        let user = spo
            .get_group_members(site, group_id)
            .await
            .ok()
            .and_then(|ms| ms.into_iter().find(|m| m.id == user_id));
        let (user_identifier, user_display_name) = user
            .map(|u| {
                let id_str = if !u.login_name.is_empty() {
                    u.login_name
                } else {
                    u.email
                };
                (id_str, u.title)
            })
            .unwrap_or_else(|| (user_id.to_string(), format!("User {}", user_id)));
        execute_ops(
            site,
            "ANDROID_GROUP_MEMBER",
            None,
            vec![StagingOp::RemoveUserFromGroup {
                site_url: site.to_string(),
                group_id,
                group_title,
                user_id: Some(user_id),
                user_identifier,
                user_display_name,
            }],
        )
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
        let site = url.trim();
        let title = title_res?;
        let title = title.trim();
        let desc = desc_res?;
        let desc = desc.trim();
        execute_ops(
            site,
            "ANDROID_GROUP_CRUD",
            None,
            vec![StagingOp::CreateGroup {
                site_url: site.to_string(),
                group_title: title.to_string(),
                description: desc.to_string(),
            }],
        )
        .await?;
        let (_, _, spo) = get_core()?;
        let created = spo.resolve_group(site, title).await?;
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
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let group_title = spo
            .get_site_groups(site)
            .await
            .ok()
            .and_then(|gs| gs.into_iter().find(|g| g.id == group_id).map(|g| g.title))
            .unwrap_or_else(|| format!("Group {}", group_id));
        execute_ops(
            site,
            "ANDROID_GROUP_CRUD",
            None,
            vec![StagingOp::DeleteGroup {
                site_url: site.to_string(),
                group_id,
                group_title,
            }],
        )
        .await?;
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
        let group_title = spo
            .get_site_groups(site)
            .await?
            .into_iter()
            .find(|g| g.id == group_id)
            .map(|g| g.title)
            .ok_or_else(|| anyhow!("Group not found: {}", group_id))?;
        let role_name = spo
            .get_role_definitions(site)
            .await?
            .into_iter()
            .find(|r| r.id == role_def_id)
            .map(|r| r.name)
            .ok_or_else(|| anyhow!("Role not found: {}", role_def_id))?;
        let op = if is_grant {
            StagingOp::AssignSiteRole {
                site_url: site.to_string(),
                group_title,
                role_name,
            }
        } else {
            StagingOp::RemoveSiteRole {
                site_url: site.to_string(),
                group_title,
                role_name,
            }
        };
        execute_ops(site, "ANDROID_GROUP_ROLE", None, vec![op]).await?;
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
        let site = url.trim();
        let user = user_res?;
        let user = user.trim();
        execute_ops(
            site,
            "ANDROID_SCA",
            None,
            vec![StagingOp::SetSiteAdmin {
                site_url: site.to_string(),
                user_identifier: user.to_string(),
                user_display_name: user.to_string(),
                is_site_admin: true,
            }],
        )
        .await?;
        Ok(serde_json::json!({ "added": true }))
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
        let site = url.trim();
        let (_, _, spo) = get_core()?;
        let admin = spo
            .get_site_collection_admins(site)
            .await?
            .into_iter()
            .find(|u| u.id == user_id)
            .ok_or_else(|| anyhow!("Site admin not found: {}", user_id))?;
        let identifier = if !admin.login_name.is_empty() {
            admin.login_name
        } else {
            admin.email
        };
        execute_ops(
            site,
            "ANDROID_SCA",
            None,
            vec![StagingOp::SetSiteAdmin {
                site_url: site.to_string(),
                user_identifier: identifier,
                user_display_name: admin.title,
                is_site_admin: false,
            }],
        )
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
        let summary = write_group_members_export(
            &report,
            &tmp,
            Some(export_fmt),
            &GroupExportOptions::default(),
        )?;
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
