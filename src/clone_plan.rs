use crate::api::{
    validate_guid, validate_relative_folder_path, validate_server_relative_url,
    validate_sharepoint_site_url,
};
use crate::cloner::canonical_site_url;
use crate::models::{CloneMode, StagingOp};
use crate::staging::StagingQueue;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const CLONE_PLAN_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ClonePlanSummary {
    pub total_ops: usize,
    pub destructive_ops: usize,
    pub groups: usize,
    pub roles: usize,
    pub libraries: usize,
    pub folders_and_files: usize,
    pub folder_permissions: usize,
    pub settings: usize,
}

impl ClonePlanSummary {
    pub fn from_ops(ops: &[StagingOp]) -> Self {
        let mut summary = Self {
            total_ops: ops.len(),
            ..Default::default()
        };
        for op in ops {
            if op.is_destructive() {
                summary.destructive_ops += 1;
            }
            match op {
                StagingOp::AddUserToGroup { .. }
                | StagingOp::RemoveUserFromGroup { .. }
                | StagingOp::CreateGroup { .. }
                | StagingOp::DeleteGroup { .. }
                | StagingOp::AssignSiteRole { .. }
                | StagingOp::RemoveSiteRole { .. }
                | StagingOp::SetSiteAdmin { .. } => {
                    summary.groups += 1;
                }
                StagingOp::CreateRoleDefinition { .. }
                | StagingOp::UpdateRoleDefinition { .. }
                | StagingOp::DeleteRoleDefinition { .. } => {
                    summary.roles += 1;
                }
                StagingOp::CreateLibrary { .. }
                | StagingOp::DeleteLibrary { .. }
                | StagingOp::BreakLibraryInheritance { .. }
                | StagingOp::ResetLibraryInheritance { .. }
                | StagingOp::AssignLibraryRole { .. }
                | StagingOp::RemoveLibraryRole { .. } => {
                    summary.libraries += 1;
                }
                StagingOp::CreateFolder { .. }
                | StagingOp::ServerSideCopy { .. }
                | StagingOp::CopyHomePage { .. }
                | StagingOp::DeleteFolder { .. }
                | StagingOp::DeleteFile { .. } => {
                    summary.folders_and_files += 1;
                }
                StagingOp::BreakFolderInheritance { .. }
                | StagingOp::AssignFolderRole { .. }
                | StagingOp::RemoveFolderRole { .. }
                | StagingOp::ResetFolderInheritance { .. } => {
                    summary.folder_permissions += 1;
                }
                StagingOp::SetSiteOfflineSync { .. }
                | StagingOp::SetLibraryOfflineSync { .. }
                | StagingOp::SetLibraryOneDriveShortcuts { .. }
                | StagingOp::SetSiteMembersCanShare { .. } => {
                    summary.settings += 1;
                }
            }
        }
        summary
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClonePlanFile {
    pub version: u32,
    pub generated_at: String,
    pub source_site: String,
    pub target_site: String,
    pub mode: CloneMode,
    #[serde(default)]
    pub note: Option<String>,
    pub summary: ClonePlanSummary,
    pub ops: Vec<StagingOp>,
}

impl ClonePlanFile {
    pub fn from_queue(
        source_site: String,
        target_site: String,
        mode: CloneMode,
        note: Option<String>,
        queue: &StagingQueue,
    ) -> Self {
        Self {
            version: CLONE_PLAN_VERSION,
            generated_at: chrono::Utc::now().to_rfc3339(),
            source_site,
            target_site,
            mode,
            note,
            summary: ClonePlanSummary::from_ops(&queue.ops),
            ops: queue.ops.clone(),
        }
    }

    /// Convert directly into a `StagingQueue` without invoking `StagingQueue::push`,
    /// preserving intentional destructive + recreate operation sequences.
    pub fn into_queue(self) -> StagingQueue {
        StagingQueue { ops: self.ops }
    }
}

pub fn export_clone_plan_to_file(path: &Path, plan: &ClonePlanFile) -> Result<String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| {
                format!(
                    "No se pudo crear el directorio para exportar el plan '{}'",
                    path.display()
                )
            })?;
        }
    }
    let json = serde_json::to_string_pretty(plan)
        .context("No se pudo serializar el plan de clonado a JSON")?;
    fs::write(path, json).with_context(|| {
        format!(
            "No se pudo escribir el fichero de plan de clonado '{}'",
            path.display()
        )
    })?;
    Ok(path.display().to_string())
}

pub fn load_and_validate_clone_plan(
    path: &Path,
    expected_target_site: Option<&str>,
) -> Result<ClonePlanFile> {
    let raw = fs::read_to_string(path).with_context(|| {
        format!(
            "No se pudo leer el fichero de plan de clonado '{}'",
            path.display()
        )
    })?;
    let mut plan: ClonePlanFile = serde_json::from_str(&raw).with_context(|| {
        format!(
            "El fichero '{}' no es un plan de clonado JSON válido",
            path.display()
        )
    })?;

    if plan.version != CLONE_PLAN_VERSION {
        return Err(anyhow!(
            "Versión de plan de clonado no soportada: {} (esperada {})",
            plan.version,
            CLONE_PLAN_VERSION
        ));
    }

    validate_sharepoint_site_url(&plan.target_site)
        .with_context(|| "URL de sitio destino inválida en el plan de clonado")?;

    if !plan.source_site.trim().is_empty() {
        validate_sharepoint_site_url(&plan.source_site)
            .with_context(|| "URL de sitio origen inválida en el plan de clonado")?;
    }

    if let Some(expected) = expected_target_site {
        validate_sharepoint_site_url(expected)
            .with_context(|| "URL de sitio destino esperada inválida")?;
        if canonical_site_url(&plan.target_site) != canonical_site_url(expected) {
            return Err(anyhow!(
                "El plan apunta al sitio destino '{}', que no coincide con el sitio destino activo '{}'",
                plan.target_site,
                expected
            ));
        }
    }

    let canonical_target = canonical_site_url(&plan.target_site);
    for (idx, op) in plan.ops.iter().enumerate() {
        validate_staging_op(idx, op, &canonical_target)?;
    }

    // Recompute summary from actual ops so tampered/stale summaries cannot hide destructive ops.
    plan.summary = ClonePlanSummary::from_ops(&plan.ops);
    Ok(plan)
}

fn validate_staging_op(idx: usize, op: &StagingOp, canonical_target: &str) -> Result<()> {
    let op_site = op.site_url();
    validate_sharepoint_site_url(op_site).with_context(|| {
        format!(
            "Operación #{} ({}) contiene una URL de sitio inválida: '{}'",
            idx + 1,
            op.op_type_code(),
            op_site
        )
    })?;
    if canonical_site_url(op_site) != canonical_target {
        return Err(anyhow!(
            "Operación #{} ({}) apunta a '{}' en lugar del sitio destino del plan",
            idx + 1,
            op.op_type_code(),
            op_site
        ));
    }

    match op {
        StagingOp::ServerSideCopy {
            source_site_url,
            target_site_url,
            source_server_relative_url,
            target_folder_server_relative_url,
            ..
        } => {
            validate_sharepoint_site_url(source_site_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene source_site_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
            validate_sharepoint_site_url(target_site_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene target_site_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
            validate_server_relative_url(source_server_relative_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene source_server_relative_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
            validate_server_relative_url(target_folder_server_relative_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene target_folder_server_relative_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
        }
        StagingOp::CopyHomePage {
            source_site_url,
            target_site_url,
            ..
        } => {
            validate_sharepoint_site_url(source_site_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene source_site_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
            validate_sharepoint_site_url(target_site_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene target_site_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
        }
        StagingOp::DeleteFolder {
            folder_server_relative_url,
            ..
        } => {
            validate_server_relative_url(folder_server_relative_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene folder_server_relative_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
        }
        StagingOp::DeleteFile {
            file_server_relative_url,
            ..
        } => {
            validate_server_relative_url(file_server_relative_url).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene file_server_relative_url inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
        }
        StagingOp::CreateFolder {
            relative_folder_path,
            ..
        }
        | StagingOp::BreakFolderInheritance {
            relative_folder_path,
            ..
        }
        | StagingOp::AssignFolderRole {
            relative_folder_path,
            ..
        }
        | StagingOp::RemoveFolderRole {
            relative_folder_path,
            ..
        }
        | StagingOp::ResetFolderInheritance {
            relative_folder_path,
            ..
        } => {
            validate_relative_folder_path(relative_folder_path).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene relative_folder_path inválida",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
        }
        StagingOp::SetLibraryOfflineSync { library_id, .. }
        | StagingOp::SetLibraryOneDriveShortcuts { library_id, .. }
        | StagingOp::DeleteLibrary { library_id, .. }
            if !library_id.trim().is_empty() =>
        {
            validate_guid(library_id).with_context(|| {
                format!(
                    "Operación #{} ({}) tiene library_id GUID inválido",
                    idx + 1,
                    op.op_type_code()
                )
            })?;
        }
        _ => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_plan_path(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "spoiberia-clone-plan-{}-{}-{}.json",
            name,
            std::process::id(),
            nanos
        ))
    }

    fn sample_queue(target: &str, source: &str) -> StagingQueue {
        StagingQueue {
            ops: vec![
                StagingOp::CreateRoleDefinition {
                    site_url: target.to_string(),
                    role_name: "CustomReview".to_string(),
                    description: "Review only".to_string(),
                    order: 100,
                    base_permissions_high: 0,
                    base_permissions_low: 1,
                },
                StagingOp::RemoveUserFromGroup {
                    site_url: target.to_string(),
                    group_id: 5,
                    group_title: "Members".to_string(),
                    user_id: Some(10),
                    user_identifier: "old@contoso.com".to_string(),
                    user_display_name: "Old User".to_string(),
                },
                StagingOp::AddUserToGroup {
                    site_url: target.to_string(),
                    group_id: 5,
                    group_title: "Members".to_string(),
                    user_identifier: "old@contoso.com".to_string(),
                    user_display_name: "Old User".to_string(),
                },
                StagingOp::ServerSideCopy {
                    source_site_url: source.to_string(),
                    target_site_url: target.to_string(),
                    source_server_relative_url: "/sites/Src/Shared Documents/A".to_string(),
                    target_folder_server_relative_url: "/sites/Tgt/Shared Documents".to_string(),
                    is_folder: true,
                    overwrite: false,
                },
                StagingOp::AssignFolderRole {
                    site_url: target.to_string(),
                    library_title: "Documents".to_string(),
                    relative_folder_path: "A/Sub".to_string(),
                    principal_name: "Members".to_string(),
                    principal_type: "SharePointGroup".to_string(),
                    role_name: "Read".to_string(),
                    create_group_if_missing: true,
                },
            ],
        }
    }

    #[test]
    fn test_export_import_roundtrip_preserves_order_and_recreate_pairs() {
        let src = "https://contoso.sharepoint.com/sites/Src";
        let tgt = "https://contoso.sharepoint.com/sites/Tgt";
        let queue = sample_queue(tgt, src);
        let plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Additive,
            Some("Test plan".to_string()),
            &queue,
        );

        let path = temp_plan_path("roundtrip");
        export_clone_plan_to_file(&path, &plan).unwrap();

        // Canonical URL equivalence: different case, trailing slash, %20
        let tgt_equiv = "https://Contoso.SharePoint.com/sites/Tgt/";
        let loaded = load_and_validate_clone_plan(&path, Some(tgt_equiv)).unwrap();
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.version, CLONE_PLAN_VERSION);
        assert_eq!(loaded.summary.total_ops, 5);
        assert_eq!(loaded.summary.destructive_ops, 0);
        assert_eq!(loaded.summary.roles, 1);
        assert_eq!(loaded.summary.groups, 2);
        assert_eq!(loaded.summary.folders_and_files, 1);
        assert_eq!(loaded.summary.folder_permissions, 1);

        let restored = loaded.into_queue();
        assert_eq!(restored.ops.len(), 5);
        assert!(matches!(
            restored.ops[1],
            StagingOp::RemoveUserFromGroup { .. }
        ));
        assert!(matches!(restored.ops[2], StagingOp::AddUserToGroup { .. }));
    }

    #[test]
    fn test_load_rejects_target_site_mismatch() {
        let src = "https://contoso.sharepoint.com/sites/Src";
        let tgt = "https://contoso.sharepoint.com/sites/TgtA";
        let plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Additive,
            None,
            &sample_queue(tgt, src),
        );
        let path = temp_plan_path("mismatch");
        export_clone_plan_to_file(&path, &plan).unwrap();

        let err = load_and_validate_clone_plan(&path, Some("https://contoso.sharepoint.com/sites/TgtB"))
            .unwrap_err();
        let _ = fs::remove_file(&path);
        assert!(err.to_string().contains("no coincide"));
    }

    #[test]
    fn test_load_rejects_tampered_op_site_url() {
        let src = "https://contoso.sharepoint.com/sites/Src";
        let tgt = "https://contoso.sharepoint.com/sites/Tgt";
        let mut queue = sample_queue(tgt, src);
        queue.ops.push(StagingOp::CreateGroup {
            site_url: "https://contoso.sharepoint.com/sites/OtherSite".to_string(),
            group_title: "Hack".to_string(),
            description: String::new(),
        });
        let plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Additive,
            None,
            &queue,
        );
        let path = temp_plan_path("tampered-site");
        export_clone_plan_to_file(&path, &plan).unwrap();

        let err = load_and_validate_clone_plan(&path, Some(tgt)).unwrap_err();
        let _ = fs::remove_file(&path);
        assert!(err.to_string().contains("en lugar del sitio destino"));
    }

    #[test]
    fn test_load_rejects_invalid_urls_paths_guids_and_version() {
        let tgt = "https://contoso.sharepoint.com/sites/Tgt";
        let src = "https://contoso.sharepoint.com/sites/Src";

        // 1. Unsupported version
        let mut bad_ver = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Additive,
            None,
            &StagingQueue::new(),
        );
        bad_ver.version = 99;
        let path_ver = temp_plan_path("bad-ver");
        export_clone_plan_to_file(&path_ver, &bad_ver).unwrap();
        assert!(load_and_validate_clone_plan(&path_ver, None)
            .unwrap_err()
            .to_string()
            .contains("Versión"));
        let _ = fs::remove_file(&path_ver);

        // 2. Non-SPO / HTTP URL
        let bad_url = ClonePlanFile::from_queue(
            src.to_string(),
            "http://evil.example.com/sites/Tgt".to_string(),
            CloneMode::Additive,
            None,
            &StagingQueue::new(),
        );
        let path_url = temp_plan_path("bad-url");
        export_clone_plan_to_file(&path_url, &bad_url).unwrap();
        assert!(load_and_validate_clone_plan(&path_url, None).is_err());
        let _ = fs::remove_file(&path_url);

        // 3. Traversal in relative_folder_path
        let bad_path_q = StagingQueue {
            ops: vec![StagingOp::CreateFolder {
                site_url: tgt.to_string(),
                library_title: "Documents".to_string(),
                relative_folder_path: "../../escape".to_string(),
            }],
        };
        let bad_path_plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Additive,
            None,
            &bad_path_q,
        );
        let path_trav = temp_plan_path("bad-trav");
        export_clone_plan_to_file(&path_trav, &bad_path_plan).unwrap();
        assert!(load_and_validate_clone_plan(&path_trav, Some(tgt)).is_err());
        let _ = fs::remove_file(&path_trav);

        // 4. Invalid server-relative URL
        let bad_srv_q = StagingQueue {
            ops: vec![StagingOp::DeleteFolder {
                site_url: tgt.to_string(),
                folder_server_relative_url: "relative/without/leading/slash".to_string(),
            }],
        };
        let bad_srv_plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Destructive,
            None,
            &bad_srv_q,
        );
        let path_srv = temp_plan_path("bad-srv");
        export_clone_plan_to_file(&path_srv, &bad_srv_plan).unwrap();
        assert!(load_and_validate_clone_plan(&path_srv, Some(tgt)).is_err());
        let _ = fs::remove_file(&path_srv);

        // 5. Invalid GUID in DeleteLibrary
        let bad_guid_q = StagingQueue {
            ops: vec![StagingOp::DeleteLibrary {
                site_url: tgt.to_string(),
                library_id: "not-a-guid' or 1=1".to_string(),
                library_title: "Bad".to_string(),
            }],
        };
        let bad_guid_plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Destructive,
            None,
            &bad_guid_q,
        );
        let path_guid = temp_plan_path("bad-guid");
        export_clone_plan_to_file(&path_guid, &bad_guid_plan).unwrap();
        assert!(load_and_validate_clone_plan(&path_guid, Some(tgt)).is_err());
        let _ = fs::remove_file(&path_guid);
    }

    #[test]
    fn test_load_recomputes_destructive_summary_when_tampered() {
        let src = "https://contoso.sharepoint.com/sites/Src";
        let tgt = "https://contoso.sharepoint.com/sites/Tgt";
        let q = StagingQueue {
            ops: vec![
                StagingOp::DeleteLibrary {
                    site_url: tgt.to_string(),
                    library_id: "11111111-2222-3333-4444-555555555555".to_string(),
                    library_title: "OldLib".to_string(),
                },
                StagingOp::DeleteFolder {
                    site_url: tgt.to_string(),
                    folder_server_relative_url: "/sites/Tgt/Shared Documents/Old".to_string(),
                },
            ],
        };
        let mut plan = ClonePlanFile::from_queue(
            src.to_string(),
            tgt.to_string(),
            CloneMode::Additive,
            None,
            &q,
        );
        // Simulate a tampered JSON claiming 0 destructive ops
        plan.summary.destructive_ops = 0;

        let path = temp_plan_path("tampered-summary");
        export_clone_plan_to_file(&path, &plan).unwrap();
        let loaded = load_and_validate_clone_plan(&path, Some(tgt)).unwrap();
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.summary.destructive_ops, 2);
        assert!(loaded.into_queue().has_destructive_ops());
    }

    #[test]
    fn test_sample_clone_plan_example_is_valid() {
        let example_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join("sample-clone-plan.json");
        let loaded = load_and_validate_clone_plan(
            &example_path,
            Some("https://contoso.sharepoint.com/sites/NuevaObra"),
        )
        .unwrap();
        assert_eq!(loaded.version, CLONE_PLAN_VERSION);
        assert_eq!(loaded.summary.total_ops, 8);
        assert_eq!(loaded.summary.destructive_ops, 0);
    }
}
