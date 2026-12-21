use super::{get_core, get_str, make_temp_path, read_and_remove_temp, run_async};
use crate::access_email::{build_access_email_draft, send_access_email, EmailSendMethod};
use crate::group_export::{
    default_user_perms_export_filename, write_user_permissions_export, GroupExportFormat,
};
use crate::i18n::Lang;
use crate::models::SpoGroup;
use anyhow::anyhow;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring, JNI_TRUE};
use jni::JNIEnv;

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
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_checkUserPermissions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    user: JString,
    library: JString,
    relative_path: JString,
    include_folders: jboolean,
    include_inherited: jboolean,
    max_depth: jint,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let user_res = get_str(&mut env, &user);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let inc = include_folders == JNI_TRUE;
    let inc_inh = include_inherited == JNI_TRUE;
    let depth = if max_depth >= 0 {
        Some(max_depth as usize)
    } else {
        None
    };
    run_async(&mut env, || async move {
        let url = url_res?;
        let usr = user_res?;
        let lib = lib_res?;
        let rel = path_res?;
        let lib_opt = if lib.trim().is_empty() { None } else { Some(lib) };
        let rel_opt = if rel.trim().is_empty() { None } else { Some(rel) };
        let (_, _, spo) = get_core()?;
        let report = spo
            .check_user_permissions_with_folders(
                url.trim(),
                usr.trim(),
                lib_opt.as_deref().map(str::trim),
                rel_opt.as_deref().map(str::trim),
                inc,
                inc_inh,
                depth,
            )
            .await?;
        Ok(report)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_exportUserPermissions(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    user: JString,
    library: JString,
    relative_path: JString,
    include_folders: jboolean,
    include_inherited: jboolean,
    max_depth: jint,
    format: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let user_res = get_str(&mut env, &user);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let fmt_res = get_str(&mut env, &format);
    let inc = include_folders == JNI_TRUE;
    let inc_inh = include_inherited == JNI_TRUE;
    let depth = if max_depth >= 0 {
        Some(max_depth as usize)
    } else {
        None
    };
    run_async(&mut env, || async move {
        let url = url_res?;
        let usr = user_res?;
        let lib = lib_res?;
        let rel = path_res?;
        let fmt_str = fmt_res?;
        let is_json = fmt_str.trim().eq_ignore_ascii_case("json");
        let export_fmt = if is_json {
            GroupExportFormat::Json
        } else {
            GroupExportFormat::Csv
        };
        let ext = if is_json { "json" } else { "csv" };
        let lib_opt = if lib.trim().is_empty() { None } else { Some(lib) };
        let rel_opt = if rel.trim().is_empty() { None } else { Some(rel) };
        let (_, _, spo) = get_core()?;
        let report = spo
            .check_user_permissions_with_folders(
                url.trim(),
                usr.trim(),
                lib_opt.as_deref().map(str::trim),
                rel_opt.as_deref().map(str::trim),
                inc,
                inc_inh,
                depth,
            )
            .await?;
        let tmp = make_temp_path(ext)?;
        let summary = write_user_permissions_export(&report, &tmp, Some(export_fmt))?;
        let content = read_and_remove_temp(&tmp)?;
        let mut filename = default_user_perms_export_filename(url.trim(), usr.trim());
        if is_json && filename.ends_with(".csv") {
            filename.truncate(filename.len() - 4);
            filename.push_str(".json");
        }
        Ok(serde_json::json!({
            "filename": filename,
            "content": content,
            "rows": summary.rows_written
        }))
    })
}

#[no_mangle]
pub extern "system" fn Java_com_spoiberia_app_bridge_SpoIberiaNative_sendAccessEmail(
    mut env: JNIEnv,
    _class: JClass,
    site_url: JString,
    user: JString,
    library: JString,
    relative_path: JString,
    include_folders: jboolean,
    include_inherited: jboolean,
    max_depth: jint,
    lang_code: JString,
    to_override: JString,
    cc_csv: JString,
    subject_override: JString,
) -> jstring {
    let url_res = get_str(&mut env, &site_url);
    let user_res = get_str(&mut env, &user);
    let lib_res = get_str(&mut env, &library);
    let path_res = get_str(&mut env, &relative_path);
    let lang_res = get_str(&mut env, &lang_code);
    let to_res = get_str(&mut env, &to_override);
    let cc_res = get_str(&mut env, &cc_csv);
    let subj_res = get_str(&mut env, &subject_override);
    let inc = include_folders == JNI_TRUE;
    let inc_inh = include_inherited == JNI_TRUE;
    let depth = if max_depth >= 0 {
        Some(max_depth as usize)
    } else {
        None
    };
    run_async(&mut env, || async move {
        let url = url_res?;
        let usr = user_res?;
        let lib = lib_res?;
        let rel = path_res?;
        let lang_str = lang_res?;
        let to = to_res?;
        let cc = cc_res?;
        let subj = subj_res?;
        let lang = if lang_str.trim().eq_ignore_ascii_case("es") {
            Lang::Es
        } else {
            Lang::En
        };
        let lib_opt = if lib.trim().is_empty() { None } else { Some(lib) };
        let rel_opt = if rel.trim().is_empty() { None } else { Some(rel) };
        let to_opt = if to.trim().is_empty() { None } else { Some(to) };
        let cc_opt = if cc.trim().is_empty() { None } else { Some(cc) };
        let subj_opt = if subj.trim().is_empty() { None } else { Some(subj) };
        let (_, graph, spo) = get_core()?;
        let report = spo
            .check_user_permissions_with_folders(
                url.trim(),
                usr.trim(),
                lib_opt.as_deref().map(str::trim),
                rel_opt.as_deref().map(str::trim),
                inc,
                inc_inh,
                depth,
            )
            .await?;
        let draft = build_access_email_draft(
            &report,
            lang,
            to_opt.as_deref(),
            cc_opt.as_deref(),
            subj_opt.as_deref(),
        )?;
        let sent = send_access_email(&graph, &spo, url.trim(), &draft, EmailSendMethod::Auto)
            .await?;
        Ok(sent)
    })
}

