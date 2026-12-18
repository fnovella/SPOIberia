use crate::api::graph::GraphClient;
use crate::api::spo::SpoClient;
use crate::i18n::Lang;
use crate::models::{UserEffectivePermissionsReport, UserFolderAccessEntry};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EmailSendMethod {
    Auto,
    Graph,
    SharePoint,
}

impl EmailSendMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            EmailSendMethod::Auto => "auto (Graph -> SharePoint)",
            EmailSendMethod::Graph => "Microsoft Graph",
            EmailSendMethod::SharePoint => "SharePoint SendEmail",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            EmailSendMethod::Auto => EmailSendMethod::Graph,
            EmailSendMethod::Graph => EmailSendMethod::SharePoint,
            EmailSendMethod::SharePoint => EmailSendMethod::Auto,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessEmailDraft {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub html_body: String,
    pub plain_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessEmailSendResult {
    pub method_used: String,
    pub fallback_note: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn parse_email_list(raw: &str) -> Result<Vec<String>> {
    let mut list = Vec::new();
    for part in raw.split([',', ';']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !trimmed.contains('@') || trimmed.contains(char::is_whitespace) {
            return Err(anyhow!("Dirección de correo inválida: '{}'", trimmed));
        }
        if !list.iter().any(|e: &String| e.eq_ignore_ascii_case(trimmed)) {
            list.push(trimmed.to_string());
        }
    }
    Ok(list)
}

pub fn default_access_email_subject(site_url: &str, lang: Lang) -> String {
    let site_slug = site_url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("SharePoint");
    match lang {
        Lang::Es => format!("Accesos en SharePoint — {}", site_slug),
        Lang::En => format!("SharePoint Access — {}", site_slug),
    }
}

/// Build an HTML + plain-text preview email summarizing the user's accessible libraries and folders.
pub fn build_access_email_draft(
    report: &UserEffectivePermissionsReport,
    lang: Lang,
    to_override: Option<&str>,
    cc_csv: Option<&str>,
    subject_override: Option<&str>,
) -> Result<AccessEmailDraft> {
    let raw_to = to_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(report.user_email.trim());
    let to = parse_email_list(raw_to)?;
    if to.is_empty() {
        return Err(anyhow!(
            "El usuario '{}' no tiene una dirección de correo válida; especifica --email-to.",
            report.user_title
        ));
    }

    let cc = match cc_csv.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => parse_email_list(raw)?,
        None => Vec::new(),
    };

    let subject = subject_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| default_access_email_subject(&report.site_url, lang));

    let libraries: Vec<&UserFolderAccessEntry> = report
        .accessible_folders
        .iter()
        .filter(|e| e.scope_kind == "Library" && e.has_access)
        .collect();
    let folders: Vec<&UserFolderAccessEntry> = report
        .accessible_folders
        .iter()
        .filter(|e| e.scope_kind == "Folder" && e.has_access)
        .collect();

    let mut html = String::new();
    let mut plain = String::new();

    html.push_str("<div style=\"font-family:Segoe UI,Arial,sans-serif;font-size:14px;color:#222;\">");
    let greeting = match lang {
        Lang::Es => format!("<p>Hola <strong>{}</strong>,</p>", escape_html(&report.user_title)),
        Lang::En => format!("<p>Hello <strong>{}</strong>,</p>", escape_html(&report.user_title)),
    };
    html.push_str(&greeting);

    let intro = match lang {
        Lang::Es => format!(
            "<p>A continuación tienes el resumen de tus accesos en el sitio SharePoint <a href=\"{0}\">{0}</a>:</p>",
            escape_html(&report.site_url)
        ),
        Lang::En => format!(
            "<p>Below is a summary of your access on the SharePoint site <a href=\"{0}\">{0}</a>:</p>",
            escape_html(&report.site_url)
        ),
    };
    html.push_str(&intro);
    plain.push_str(&format!("Sitio: {}\n", report.site_url));

    if libraries.is_empty() && folders.is_empty() {
        html.push_str(&format!(
            "<p><strong>{}:</strong> {} ({})</p>",
            lang.tr("Ámbito", "Scope"),
            escape_html(&report.scope_target),
            escape_html(&report.effective_level_summary)
        ));
        plain.push_str(&format!(
            "{}: {} ({})\n",
            lang.tr("Ámbito", "Scope"),
            report.scope_target,
            report.effective_level_summary
        ));
    } else {
        if !libraries.is_empty() {
            html.push_str(&format!(
                "<h3 style=\"margin:14px 0 6px;\">{}</h3><ul>",
                lang.tr("Bibliotecas con acceso", "Accessible libraries")
            ));
            plain.push_str(&format!("\n{}:\n", lang.tr("Bibliotecas con acceso", "Accessible libraries")));
            for lib in &libraries {
                let href = if lib.web_url.is_empty() {
                    &report.site_url
                } else {
                    &lib.web_url
                };
                html.push_str(&format!(
                    "<li><a href=\"{href}\">{name}</a> — <strong>{lvl}</strong></li>",
                    href = escape_html(href),
                    name = escape_html(&lib.library),
                    lvl = escape_html(&lib.effective_level),
                ));
                plain.push_str(&format!("  - {} => {} ({})\n", lib.library, lib.effective_level, href));
            }
            html.push_str("</ul>");
        }

        if !folders.is_empty() {
            html.push_str(&format!(
                "<h3 style=\"margin:14px 0 6px;\">{}</h3>",
                lang.tr("Carpetas con acceso", "Accessible folders")
            ));
            html.push_str("<table style=\"border-collapse:collapse;width:100%;max-width:800px;font-size:13px;\">");
            html.push_str(&format!(
                "<thead><tr style=\"background:#f3f4f6;text-align:left;\"><th style=\"padding:6px 10px;border:1px solid #ddd;\">{}</th><th style=\"padding:6px 10px;border:1px solid #ddd;\">{}</th><th style=\"padding:6px 10px;border:1px solid #ddd;\">{}</th></tr></thead><tbody>",
                lang.tr("Carpeta", "Folder"),
                lang.tr("Permiso", "Permission"),
                lang.tr("Origen", "Granted via")
            ));
            plain.push_str(&format!("\n{}:\n", lang.tr("Carpetas con acceso", "Accessible folders")));
            for fld in &folders {
                let display_path = format!("{}/{}", fld.library, fld.relative_path);
                let href = if fld.web_url.is_empty() {
                    &report.site_url
                } else {
                    &fld.web_url
                };
                let via = if fld.granted_via.is_empty() {
                    "-".to_string()
                } else {
                    fld.granted_via.join(", ")
                };
                html.push_str(&format!(
                    "<tr><td style=\"padding:6px 10px;border:1px solid #ddd;\"><a href=\"{href}\">{path}</a></td><td style=\"padding:6px 10px;border:1px solid #ddd;\">{lvl}</td><td style=\"padding:6px 10px;border:1px solid #ddd;\">{via}</td></tr>",
                    href = escape_html(href),
                    path = escape_html(&display_path),
                    lvl = escape_html(&fld.effective_level),
                    via = escape_html(&via),
                ));
                plain.push_str(&format!(
                    "  - {} => {} ({}) [{}]\n",
                    display_path, fld.effective_level, href, via
                ));
            }
            html.push_str("</tbody></table>");
        }
    }

    html.push_str(&format!(
        "<p style=\"margin-top:16px;font-size:12px;color:#666;\">{}</p></div>",
        lang.tr(
            "Correo generado automáticamente por SPOIberia.",
            "Email automatically generated by SPOIberia."
        )
    ));

    Ok(AccessEmailDraft {
        to,
        cc,
        subject,
        html_body: html,
        plain_preview: plain,
    })
}

/// Send the generated access email using the requested backend (`Auto` tries Graph then SharePoint).
pub async fn send_access_email(
    graph: &GraphClient,
    spo: &SpoClient,
    site_url: &str,
    draft: &AccessEmailDraft,
    method: EmailSendMethod,
) -> Result<AccessEmailSendResult> {
    match method {
        EmailSendMethod::Graph => {
            graph
                .send_mail(&draft.to, &draft.cc, &draft.subject, &draft.html_body)
                .await?;
            Ok(AccessEmailSendResult {
                method_used: "Microsoft Graph".to_string(),
                fallback_note: None,
                to: draft.to.clone(),
                cc: draft.cc.clone(),
                subject: draft.subject.clone(),
            })
        }
        EmailSendMethod::SharePoint => {
            spo.send_sharepoint_email(
                site_url,
                &draft.to,
                &draft.cc,
                &draft.subject,
                &draft.html_body,
            )
            .await?;
            Ok(AccessEmailSendResult {
                method_used: "SharePoint SendEmail".to_string(),
                fallback_note: None,
                to: draft.to.clone(),
                cc: draft.cc.clone(),
                subject: draft.subject.clone(),
            })
        }
        EmailSendMethod::Auto => {
            match graph
                .send_mail(&draft.to, &draft.cc, &draft.subject, &draft.html_body)
                .await
            {
                Ok(()) => Ok(AccessEmailSendResult {
                    method_used: "Microsoft Graph".to_string(),
                    fallback_note: None,
                    to: draft.to.clone(),
                    cc: draft.cc.clone(),
                    subject: draft.subject.clone(),
                }),
                Err(graph_err) => {
                    spo.send_sharepoint_email(
                        site_url,
                        &draft.to,
                        &draft.cc,
                        &draft.subject,
                        &draft.html_body,
                    )
                    .await
                    .map_err(|spo_err| {
                        anyhow!(
                            "Fallaron ambos métodos de envío. Graph: {} | SharePoint: {}",
                            graph_err,
                            spo_err
                        )
                    })?;
                    Ok(AccessEmailSendResult {
                        method_used: "SharePoint SendEmail".to_string(),
                        fallback_note: Some(format!(
                            "Graph no disponible ({}); enviado mediante SharePoint SendEmail.",
                            graph_err
                        )),
                        to: draft.to.clone(),
                        cc: draft.cc.clone(),
                        subject: draft.subject.clone(),
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PermissionSource;

    fn sample_report() -> UserEffectivePermissionsReport {
        UserEffectivePermissionsReport {
            site_url: "https://contoso.sharepoint.com/sites/C3078E".to_string(),
            scope_kind: "Site".to_string(),
            scope_target: "https://contoso.sharepoint.com/sites/C3078E".to_string(),
            has_unique_role_assignments: None,
            user_title: "Jaime <script>alert(1)</script>".to_string(),
            user_email: "jareinoso@acciona.com".to_string(),
            user_login_name: "i:0#.f|membership|jareinoso@acciona.com".to_string(),
            is_site_admin: false,
            has_any_access: true,
            effective_level_summary: "Edit".to_string(),
            effective_permissions: vec!["ViewListItems".to_string()],
            permission_mask_high: 0,
            permission_mask_low: 1,
            sources: vec![PermissionSource {
                source_type: "SharePointGroup".to_string(),
                source_name: "Estudios-RW".to_string(),
                roles: vec!["Editar".to_string()],
            }],
            other_user_groups: vec![],
            notes: vec![],
            folder_scan_mode: Some("unique".to_string()),
            accessible_folders: vec![
                UserFolderAccessEntry {
                    library: "Documentos".to_string(),
                    relative_path: String::new(),
                    web_url: "https://contoso.sharepoint.com/sites/C3078E/Documentos%20compartidos".to_string(),
                    scope_kind: "Library".to_string(),
                    has_unique_permissions: false,
                    has_access: true,
                    effective_level: "Limited Access".to_string(),
                    granted_via: vec![],
                },
                UserFolderAccessEntry {
                    library: "Documentos".to_string(),
                    relative_path: "Estudios".to_string(),
                    web_url: "https://contoso.sharepoint.com/sites/C3078E/Documentos%20compartidos/Estudios".to_string(),
                    scope_kind: "Folder".to_string(),
                    has_unique_permissions: true,
                    has_access: true,
                    effective_level: "Contribute".to_string(),
                    granted_via: vec!["Estudios-RW (Colaborar)".to_string()],
                },
            ],
        }
    }

    #[test]
    fn test_build_access_email_draft_escapes_html_and_includes_links() {
        let rep = sample_report();
        let draft = build_access_email_draft(
            &rep,
            Lang::Es,
            None,
            Some("boss@acciona.com; admin@acciona.com"),
            None,
        )
        .unwrap();

        assert_eq!(draft.to, vec!["jareinoso@acciona.com"]);
        assert_eq!(draft.cc, vec!["boss@acciona.com", "admin@acciona.com"]);
        assert_eq!(draft.subject, "Accesos en SharePoint — C3078E");
        assert!(!draft.html_body.contains("<script>"));
        assert!(draft.html_body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(draft.html_body.contains("https://contoso.sharepoint.com/sites/C3078E/Documentos%20compartidos"));
        assert!(draft.html_body.contains("https://contoso.sharepoint.com/sites/C3078E/Documentos%20compartidos/Estudios"));
        assert!(draft.plain_preview.contains("Documentos/Estudios => Contribute"));
    }

    #[test]
    fn test_build_access_email_draft_rejects_invalid_recipient() {
        let mut rep = sample_report();
        rep.user_email.clear();
        assert!(build_access_email_draft(&rep, Lang::Es, None, None, None).is_err());
        assert!(build_access_email_draft(&rep, Lang::Es, Some("not-an-email"), None, None).is_err());
    }
}
