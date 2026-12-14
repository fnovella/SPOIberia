use super::*;

impl TransactionExecutor {
    pub fn new(spo: SpoClient, db: Database) -> Self {
        Self { spo, db }
    }

    /// Execute (or dry-run) all operations in a `StagingQueue`, persisting the transaction and reverse payloads in SQLite.
    #[allow(clippy::too_many_arguments)]
    pub async fn apply_queue(
        &self,
        queue: &StagingQueue,
        actor_upn: &str,
        site_url: &str,
        site_title: &str,
        source: &str,
        note: Option<&str>,
        dry_run: bool,
    ) -> Result<ExecutionReport> {
        self.apply_queue_with_progress(
            queue,
            actor_upn,
            site_url,
            site_title,
            source,
            note,
            dry_run,
            false,
            Lang::Es,
            None,
        )
        .await
    }

    /// Execute (or dry-run) all operations in a `StagingQueue`, optionally verifying each step
    /// against the target SharePoint site and streaming `ExecutionProgressEvent`s.
    #[allow(clippy::too_many_arguments)]
    pub async fn apply_queue_with_progress(
        &self,
        queue: &StagingQueue,
        actor_upn: &str,
        site_url: &str,
        site_title: &str,
        source: &str,
        note: Option<&str>,
        dry_run: bool,
        verify_after_apply: bool,
        lang: Lang,
        progress_cb: Option<&(dyn Fn(ExecutionProgressEvent) + Send + Sync)>,
    ) -> Result<ExecutionReport> {
        let summary = queue.build_summary_for(lang);
        if dry_run {
            let operations = queue
                .ops
                .iter()
                .enumerate()
                .map(|(i, op)| ExecutedOpSummary {
                    op_id: None,
                    seq_order: (i + 1) as i32,
                    op_type: op.op_type_code().to_string(),
                    target: op.label_for(lang),
                    status: "DRY_RUN".to_string(),
                    error: None,
                    verified: None,
                    verification_detail: None,
                })
                .collect();
            return Ok(ExecutionReport {
                status: "DRY_RUN".to_string(),
                dry_run: true,
                transaction_id: None,
                site_url: site_url.to_string(),
                summary,
                total_duration_ms: None,
                operations,
            });
        }

        if queue.is_empty() {
            return Err(anyhow!(
                "{}",
                lang.tr(
                    "No hay cambios pendientes en la cola para aplicar",
                    "No pending changes in queue to apply"
                )
            ));
        }

        let preflight_reqs = queue_permission_requirements(queue);
        if preflight_reqs.requires_site_admin || preflight_reqs.requires_manage_permissions {
            let site_access = self.spo.check_user_site_role(site_url).await?;
            evaluate_preflight_access(
                preflight_reqs,
                site_access.as_ref(),
                site_url,
                actor_upn,
                lang,
            )?;
        }

        let tx_id = self.db.create_transaction(
            actor_upn,
            site_url,
            site_title,
            source,
            note,
            &summary,
        )?;
        let total_ops = queue.ops.len();
        if let Some(cb) = progress_cb {
            cb(ExecutionProgressEvent::TransactionStarted {
                transaction_id: tx_id,
                total_ops,
            });
        }

        let tx_t0 = Instant::now();
        let mut cache = TxLookupCache::default();
        let mut op_summaries = Vec::new();
        let mut success_count = 0usize;
        let mut fail_count = 0usize;
        let mut verify_fail_count = 0usize;

        for (idx, op) in queue.ops.iter().enumerate() {
            let seq_usize = idx + 1;
            let seq = seq_usize as i32;
            let op_type = op.op_type_code();
            let label = op.label_for(lang);
            let forward_json = serde_json::to_string(op).unwrap_or_else(|_| "{}".to_string());

            if let Some(cb) = progress_cb {
                cb(ExecutionProgressEvent::StepStarted {
                    seq_order: seq_usize,
                    total_ops,
                    op_type: op_type.to_string(),
                    label: label.clone(),
                });
            }

            let exec_t0 = Instant::now();
            let exec_res = self.execute_single_forward(&mut cache, op).await;
            let exec_ms = exec_t0.elapsed().as_millis() as u64;

            match exec_res {
                Ok(rev_payload) => {
                    success_count += 1;
                    let exec_detail = match &rev_payload {
                        ReversePayload::NoOp { reason } => Some(reason.clone()),
                        _ => None,
                    };
                    if let Some(cb) = progress_cb {
                        cb(ExecutionProgressEvent::StepExecuted {
                            seq_order: seq_usize,
                            total_ops,
                            succeeded: true,
                            duration_ms: exec_ms,
                            detail: exec_detail,
                            error: None,
                        });
                    }

                    if verify_after_apply {
                        if let Some(cb) = progress_cb {
                            cb(ExecutionProgressEvent::StepVerifying {
                                seq_order: seq_usize,
                                total_ops,
                            });
                        }
                        let ver_t0 = Instant::now();
                        let ver = self
                            .verify_single_op_with_retry_cached(&mut cache, op, lang)
                            .await;
                        let ver_ms = ver_t0.elapsed().as_millis() as u64;
                        let verified_ok = ver.status != VerificationStatus::Failed;

                        if let Some(cb) = progress_cb {
                            cb(ExecutionProgressEvent::StepVerified {
                                seq_order: seq_usize,
                                total_ops,
                                verified: verified_ok,
                                detail: ver.detail.clone(),
                                duration_ms: ver_ms,
                            });
                        }

                        // Keep DB status as APPLIED even if verification fails so LIFO Rollback
                        // can still revert the forward mutation; store verification warning in error_message.
                        let db_err_msg = if verified_ok {
                            None
                        } else {
                            verify_fail_count += 1;
                            Some(format!("[VERIFY_FAILED] {}", ver.detail))
                        };

                        let op_id = self.db.record_operation(
                            tx_id,
                            seq,
                            op_type,
                            &label,
                            &forward_json,
                            &rev_payload,
                            "APPLIED",
                            db_err_msg.as_deref(),
                        )?;
                        op_summaries.push(ExecutedOpSummary {
                            op_id: Some(op_id),
                            seq_order: seq,
                            op_type: op_type.to_string(),
                            target: label,
                            status: if verified_ok {
                                "APPLIED".to_string()
                            } else {
                                "VERIFY_FAILED".to_string()
                            },
                            error: db_err_msg,
                            verified: Some(verified_ok),
                            verification_detail: Some(ver.detail),
                        });
                    } else {
                        let op_id = self.db.record_operation(
                            tx_id,
                            seq,
                            op_type,
                            &label,
                            &forward_json,
                            &rev_payload,
                            "APPLIED",
                            None,
                        )?;
                        op_summaries.push(ExecutedOpSummary {
                            op_id: Some(op_id),
                            seq_order: seq,
                            op_type: op_type.to_string(),
                            target: label,
                            status: "APPLIED".to_string(),
                            error: None,
                            verified: None,
                            verification_detail: None,
                        });
                    }
                }
                Err(err) => {
                    fail_count += 1;
                    let err_str = err.to_string();
                    if let Some(cb) = progress_cb {
                        cb(ExecutionProgressEvent::StepExecuted {
                            seq_order: seq_usize,
                            total_ops,
                            succeeded: false,
                            duration_ms: exec_ms,
                            detail: None,
                            error: Some(err_str.clone()),
                        });
                    }
                    let noop = ReversePayload::NoOp {
                        reason: "Operación fallida durante la aplicación".to_string(),
                    };
                    let op_id = self.db.record_operation(
                        tx_id,
                        seq,
                        op_type,
                        &label,
                        &forward_json,
                        &noop,
                        "FAILED",
                        Some(&err_str),
                    )?;
                    op_summaries.push(ExecutedOpSummary {
                        op_id: Some(op_id),
                        seq_order: seq,
                        op_type: op_type.to_string(),
                        target: label,
                        status: "FAILED".to_string(),
                        error: Some(err_str),
                        verified: None,
                        verification_detail: None,
                    });
                }
            }
        }

        let final_status = match (success_count, fail_count, verify_fail_count) {
            (_, 0, 0) => "APPLIED",
            (0, _, _) => "FAILED",
            _ => "PARTIAL",
        };
        self.db.update_transaction_status(tx_id, final_status)?;

        Ok(ExecutionReport {
            status: final_status.to_string(),
            dry_run: false,
            transaction_id: Some(tx_id),
            site_url: site_url.to_string(),
            summary,
            total_duration_ms: Some(tx_t0.elapsed().as_millis() as u64),
            operations: op_summaries,
        })
    }

    pub(super) async fn resolve_library_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        library_title: &str,
    ) -> Result<SpoLibrary> {
        let key = (
            TxLookupCache::site_key(site_url),
            library_title.trim().to_ascii_lowercase(),
        );
        if let Some(lib) = cache.libraries.get(&key) {
            return Ok(lib.clone());
        }
        let lib = self.spo.resolve_library(site_url, library_title).await?;
        cache.insert_library(site_url, library_title, &lib);
        Ok(lib)
    }

    pub(super) async fn resolve_role_definition_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        role_name: &str,
    ) -> Result<SpoRoleDefinition> {
        let key = (
            TxLookupCache::site_key(site_url),
            role_name.trim().to_ascii_lowercase(),
        );
        if let Some(rd) = cache.role_defs.get(&key) {
            return Ok(rd.clone());
        }
        let rd = self.spo.resolve_role_definition(site_url, role_name).await?;
        cache.role_defs.insert(key, rd.clone());
        Ok(rd)
    }

    pub(super) async fn resolve_group_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        group_title: &str,
    ) -> Result<SpoGroup> {
        let key = (
            TxLookupCache::site_key(site_url),
            group_title.trim().to_ascii_lowercase(),
        );
        if let Some(grp) = cache.groups.get(&key) {
            return Ok(grp.clone());
        }
        let grp = self.spo.resolve_group(site_url, group_title).await?;
        cache.insert_group(site_url, &grp);
        Ok(grp)
    }

    pub(super) async fn ensure_user_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        principal_name: &str,
    ) -> Result<i64> {
        let key = (
            TxLookupCache::site_key(site_url),
            principal_name.trim().to_ascii_lowercase(),
        );
        if let Some(&id) = cache.ensured_users.get(&key) {
            return Ok(id);
        }
        let ensured = self.spo.ensure_user(site_url, principal_name).await?;
        cache.ensured_users.insert(key, ensured.id);
        Ok(ensured.id)
    }

    pub(super) async fn ensure_folder_path_cached(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
    ) -> Result<String> {
        let key = (
            TxLookupCache::site_key(site_url),
            library_title.trim().to_ascii_lowercase(),
            relative_folder_path.trim_matches('/').to_ascii_lowercase(),
        );
        if let Some(srv_url) = cache.confirmed_folders.get(&key) {
            return Ok(srv_url.clone());
        }
        let (srv_url, _) = self
            .spo
            .ensure_folder_path(site_url, library_title, relative_folder_path)
            .await?;
        cache.confirmed_folders.insert(key, srv_url.clone());
        Ok(srv_url)
    }

    pub(super) async fn resolve_principal_id(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        principal_name: &str,
        principal_type: &str,
        create_group_if_missing: bool,
    ) -> Result<i64> {
        if principal_type.eq_ignore_ascii_case("SharePointGroup") {
            match self
                .resolve_group_cached(cache, site_url, principal_name)
                .await
            {
                Ok(g) => Ok(g.id),
                Err(_) if create_group_if_missing => {
                    let created = self
                        .spo
                        .create_group(
                            site_url,
                            principal_name,
                            "Grupo creado automáticamente por SPOIberia",
                        )
                        .await?;
                    cache.insert_group(site_url, &created);
                    Ok(created.id)
                }
                Err(e) => Err(e),
            }
        } else {
            self.ensure_user_cached(cache, site_url, principal_name)
                .await
        }
    }

    pub(super) async fn resolve_target_group_id(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        group_id: i64,
        group_title: &str,
    ) -> Result<i64> {
        if group_id > 0 {
            Ok(group_id)
        } else {
            Ok(self
                .resolve_group_cached(cache, site_url, group_title)
                .await?
                .id)
        }
    }

    pub(super) async fn execute_single_forward(
        &self,
        cache: &mut TxLookupCache,
        op: &StagingOp,
    ) -> Result<ReversePayload> {
        match op {
            StagingOp::AddUserToGroup {
                site_url,
                group_id,
                group_title,
                user_identifier,
                ..
            } => {
                let resolved_gid = self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await?;
                let added = self
                    .spo
                    .add_user_to_group(site_url, resolved_gid, user_identifier)
                    .await?;
                Ok(ReversePayload::RemoveAddedUser {
                    site_url: site_url.clone(),
                    group_id: resolved_gid,
                    user_id: Some(added.id),
                    login_name: added.login_name,
                })
            }
            StagingOp::RemoveUserFromGroup {
                site_url,
                group_id,
                group_title,
                user_id,
                user_identifier,
                ..
            } => {
                let resolved_gid = self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await?;
                let canonical_login = self
                    .spo
                    .remove_user_from_group(site_url, resolved_gid, *user_id, user_identifier)
                    .await?;
                Ok(ReversePayload::RestoreRemovedUser {
                    site_url: site_url.clone(),
                    group_id: resolved_gid,
                    login_name: canonical_login,
                })
            }
            StagingOp::CreateLibrary {
                site_url,
                library_title,
                description,
            } => {
                if let Ok(existing) = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await
                {
                    if existing.title.eq_ignore_ascii_case(library_title) {
                        return Ok(ReversePayload::NoOp {
                            reason: format!("La biblioteca '{}' ya existía", library_title),
                        });
                    }
                }
                let created = self
                    .spo
                    .create_document_library(site_url, library_title, description)
                    .await?;
                cache.insert_library(site_url, library_title, &created);
                Ok(ReversePayload::DeleteCreatedLibrary {
                    site_url: site_url.clone(),
                    library_id: created.id,
                })
            }
            StagingOp::CreateGroup {
                site_url,
                group_title,
                description,
            } => {
                if self
                    .resolve_group_cached(cache, site_url, group_title)
                    .await
                    .is_ok()
                {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("El grupo '{}' ya existía", group_title),
                    });
                }
                let created = self
                    .spo
                    .create_group(site_url, group_title, description)
                    .await?;
                cache.insert_group(site_url, &created);
                Ok(ReversePayload::DeleteCreatedGroup {
                    site_url: site_url.clone(),
                    group_id: created.id,
                })
            }
            StagingOp::CreateRoleDefinition {
                site_url,
                role_name,
                description,
                order,
                base_permissions_high,
                base_permissions_low,
            } => {
                let existing = self.spo.get_role_definitions(site_url).await?;
                if existing
                    .iter()
                    .any(|d| d.name.trim().eq_ignore_ascii_case(role_name.trim()))
                {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("El nivel de permiso '{}' ya existía en el destino", role_name),
                    });
                }
                let created = self
                    .spo
                    .create_role_definition(
                        site_url,
                        role_name,
                        description,
                        *order,
                        *base_permissions_high,
                        *base_permissions_low,
                    )
                    .await?;
                cache.invalidate_role_defs_for_site(site_url);
                Ok(ReversePayload::DeleteCreatedRoleDefinition {
                    site_url: site_url.clone(),
                    role_def_id: created.id,
                })
            }
            StagingOp::UpdateRoleDefinition {
                site_url,
                role_def_id,
                role_name,
                new_name,
                description,
                order,
                base_permissions_high,
                base_permissions_low,
            } => {
                let existing = self.spo.get_role_definitions(site_url).await?;
                let found = existing
                    .iter()
                    .find(|d| {
                        role_def_id.is_some_and(|id| d.id == id)
                            || d.name.trim().eq_ignore_ascii_case(role_name.trim())
                    })
                    .ok_or_else(|| {
                        anyhow!(
                            "No se encontró el nivel de permiso '{}' en '{}'",
                            role_name,
                            site_url
                        )
                    })?;
                if found.role_type_kind != 0 {
                    return Err(anyhow!(
                        "No se puede modificar el nivel de permiso integrado '{}'",
                        found.name
                    ));
                }
                let target_name = new_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&found.name);
                self.spo
                    .update_role_definition(
                        site_url,
                        found.id,
                        target_name,
                        description,
                        *order,
                        *base_permissions_high,
                        *base_permissions_low,
                    )
                    .await?;
                cache.invalidate_role_defs_for_site(site_url);
                Ok(ReversePayload::RestoreRoleDefinition {
                    site_url: site_url.clone(),
                    role_def_id: found.id,
                    previous_name: found.name.clone(),
                    previous_description: found.description.clone(),
                    previous_order: found.order,
                    previous_high: found.base_permissions_high,
                    previous_low: found.base_permissions_low,
                })
            }
            StagingOp::DeleteRoleDefinition {
                site_url,
                role_def_id,
                role_name,
            } => {
                let existing = self.spo.get_role_definitions(site_url).await?;
                let Some(found) = existing.iter().find(|d| {
                    role_def_id.is_some_and(|id| d.id == id)
                        || d.name.trim().eq_ignore_ascii_case(role_name.trim())
                }) else {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "El nivel de permiso '{}' ya no existía en '{}'",
                            role_name, site_url
                        ),
                    });
                };
                if found.role_type_kind != 0 {
                    return Err(anyhow!(
                        "No se puede eliminar el nivel de permiso integrado '{}'",
                        found.name
                    ));
                }
                self.spo.delete_role_definition(site_url, found.id).await?;
                cache.invalidate_role_defs_for_site(site_url);
                Ok(ReversePayload::RecreateRoleDefinition {
                    site_url: site_url.clone(),
                    role_name: found.name.clone(),
                    description: found.description.clone(),
                    order: found.order,
                    base_permissions_high: found.base_permissions_high,
                    base_permissions_low: found.base_permissions_low,
                })
            }
            StagingOp::CreateFolder {
                site_url,
                library_title,
                relative_folder_path,
            } => {
                let (srv_url, created_new) = self
                    .spo
                    .ensure_folder_path(site_url, library_title, relative_folder_path)
                    .await?;
                cache.confirmed_folders.insert(
                    (
                        TxLookupCache::site_key(site_url),
                        library_title.trim().to_ascii_lowercase(),
                        relative_folder_path.trim_matches('/').to_ascii_lowercase(),
                    ),
                    srv_url.clone(),
                );
                if created_new {
                    Ok(ReversePayload::DeleteCreatedFolder {
                        site_url: site_url.clone(),
                        folder_server_relative_url: srv_url,
                    })
                } else {
                    Ok(ReversePayload::NoOp {
                        reason: format!("La carpeta '{}' ya existía", srv_url),
                    })
                }
            }
            StagingOp::BreakFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
                copy_parent_roles,
                clear_subscopes,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let had_unique_before = self
                    .spo
                    .folder_has_unique_roles(site_url, &srv_url)
                    .await
                    .unwrap_or(false);
                if had_unique_before && !*clear_subscopes {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("La carpeta '{}' ya tenía permisos únicos", srv_url),
                    });
                }
                self.spo
                    .break_folder_inheritance(
                        site_url,
                        &srv_url,
                        *copy_parent_roles,
                        *clear_subscopes,
                    )
                    .await?;
                Ok(ReversePayload::ResetFolderInheritance {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    had_unique_roles_before: had_unique_before,
                })
            }
            StagingOp::AssignFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                principal_type,
                role_name,
                create_group_if_missing,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(
                        cache,
                        site_url,
                        principal_name,
                        principal_type,
                        *create_group_if_missing,
                    )
                    .await?;

                self.spo
                    .add_folder_role_assignment(site_url, &srv_url, principal_id, role_def.id)
                    .await?;

                Ok(ReversePayload::RemoveFolderRoleAssignment {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::RemoveFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                principal_type,
                role_name,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(cache, site_url, principal_name, principal_type, false)
                    .await?;

                self.spo
                    .remove_folder_role_assignment(site_url, &srv_url, principal_id, role_def.id)
                    .await?;

                Ok(ReversePayload::RestoreFolderRoleAssignment {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::ResetFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
            } => {
                let srv_url = self
                    .ensure_folder_path_cached(cache, site_url, library_title, relative_folder_path)
                    .await?;
                let had_unique_before = self
                    .spo
                    .folder_has_unique_roles(site_url, &srv_url)
                    .await
                    .unwrap_or(false);
                let previous_assignments = if had_unique_before {
                    self.spo
                        .get_folder_role_assignments(site_url, &srv_url)
                        .await
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                if had_unique_before {
                    self.spo.reset_folder_inheritance(site_url, &srv_url).await?;
                }
                Ok(ReversePayload::RestoreFolderUniqueRoles {
                    site_url: site_url.clone(),
                    folder_server_relative_url: srv_url,
                    had_unique_roles_before: had_unique_before,
                    previous_assignments,
                })
            }
            StagingOp::BreakLibraryInheritance {
                site_url,
                library_title,
                copy_parent_roles,
                clear_subscopes,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let had_unique_before = self
                    .spo
                    .library_has_unique_roles(site_url, &lib.id)
                    .await
                    .unwrap_or(false);
                if had_unique_before && !*clear_subscopes {
                    return Ok(ReversePayload::NoOp {
                        reason: format!("La biblioteca '{}' ya tenía permisos únicos", lib.title),
                    });
                }
                self.spo
                    .break_library_inheritance(
                        site_url,
                        &lib.id,
                        *copy_parent_roles,
                        *clear_subscopes,
                    )
                    .await?;
                Ok(ReversePayload::ResetLibraryInheritance {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    had_unique_roles_before: had_unique_before,
                })
            }
            StagingOp::ResetLibraryInheritance {
                site_url,
                library_title,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let had_unique_before = self
                    .spo
                    .library_has_unique_roles(site_url, &lib.id)
                    .await
                    .unwrap_or(false);
                if !had_unique_before {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "La biblioteca '{}' ya heredaba permisos del sitio",
                            lib.title
                        ),
                    });
                }
                let previous_assignments = self
                    .spo
                    .get_library_role_assignments(site_url, &lib.id)
                    .await
                    .unwrap_or_default();
                self.spo
                    .reset_library_inheritance(site_url, &lib.id)
                    .await?;
                Ok(ReversePayload::RestoreLibraryUniqueRoles {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    had_unique_roles_before: true,
                    previous_assignments,
                })
            }
            StagingOp::AssignLibraryRole {
                site_url,
                library_title,
                principal_name,
                principal_type,
                role_name,
                create_group_if_missing,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(
                        cache,
                        site_url,
                        principal_name,
                        principal_type,
                        *create_group_if_missing,
                    )
                    .await?;
                self.spo
                    .add_library_role_assignment(site_url, &lib.id, principal_id, role_def.id)
                    .await?;
                Ok(ReversePayload::RemoveLibraryRoleAssignment {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::RemoveLibraryRole {
                site_url,
                library_title,
                principal_name,
                principal_type,
                role_name,
            } => {
                let lib = self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                let principal_id = self
                    .resolve_principal_id(cache, site_url, principal_name, principal_type, false)
                    .await?;
                self.spo
                    .remove_library_role_assignment(site_url, &lib.id, principal_id, role_def.id)
                    .await?;
                Ok(ReversePayload::RestoreLibraryRoleAssignment {
                    site_url: site_url.clone(),
                    library_id: lib.id,
                    principal_id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::AssignSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = self
                    .resolve_group_cached(cache, site_url, group_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                self.spo
                    .add_site_role_assignment(site_url, grp.id, role_def.id)
                    .await?;
                Ok(ReversePayload::RemoveSiteRoleAssignment {
                    site_url: site_url.clone(),
                    principal_id: grp.id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::RemoveSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = self
                    .resolve_group_cached(cache, site_url, group_title)
                    .await?;
                let role_def = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await?;
                self.spo
                    .remove_site_role_assignment(site_url, grp.id, role_def.id)
                    .await?;
                Ok(ReversePayload::RestoreSiteRoleAssignment {
                    site_url: site_url.clone(),
                    principal_id: grp.id,
                    role_def_id: role_def.id,
                })
            }
            StagingOp::ServerSideCopy {
                source_site_url,
                target_site_url,
                source_server_relative_url,
                target_folder_server_relative_url,
                is_folder,
                overwrite,
            } => {
                self.spo
                    .server_side_copy_item(
                        source_site_url,
                        source_server_relative_url,
                        target_site_url,
                        target_folder_server_relative_url,
                        *is_folder,
                        *overwrite,
                    )
                    .await?;
                let copied_dest = compute_copy_dest_path(
                    source_server_relative_url,
                    target_folder_server_relative_url,
                );
                if *is_folder {
                    Ok(ReversePayload::DeleteCreatedFolder {
                        site_url: target_site_url.clone(),
                        folder_server_relative_url: copied_dest,
                    })
                } else {
                    Ok(ReversePayload::NoOp {
                        reason: format!("Archivo copiado server-side en '{}'", copied_dest),
                    })
                }
            }
            StagingOp::SetSiteOfflineSync {
                site_url,
                site_title,
                exclude_from_offline_client,
            } => {
                let (_, prev) = self.spo.get_web_offline_sync(site_url).await?;
                if prev == *exclude_from_offline_client {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "El sitio '{}' ya tenía ExcludeFromOfflineClient={}",
                            site_title, prev
                        ),
                    });
                }
                self.spo
                    .set_web_offline_sync(site_url, *exclude_from_offline_client)
                    .await?;
                Ok(ReversePayload::RestoreSiteOfflineSync {
                    site_url: site_url.clone(),
                    previous_exclude_from_offline_client: prev,
                })
            }
            StagingOp::SetSiteMembersCanShare {
                site_url,
                site_title,
                members_can_share,
            } => {
                let (_, prev) = self.spo.get_web_members_can_share(site_url).await?;
                if prev == *members_can_share {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "El sitio '{}' ya tenía MembersCanShare={}",
                            site_title, prev
                        ),
                    });
                }
                self.spo
                    .set_web_members_can_share(site_url, *members_can_share)
                    .await?;
                Ok(ReversePayload::RestoreSiteMembersCanShare {
                    site_url: site_url.clone(),
                    previous_members_can_share: prev,
                })
            }
            StagingOp::CopyHomePage {
                source_site_url,
                target_site_url,
                overwrite,
            } => {
                let res = self
                    .spo
                    .copy_homepage(source_site_url, target_site_url, *overwrite)
                    .await?;
                if res.previous_target_welcome_page.is_empty() {
                    Ok(ReversePayload::NoOp {
                        reason: format!(
                            "Página de inicio '{}' copiada y activada en '{}' ({} campo(s) reescritos)",
                            res.target_welcome_page, target_site_url, res.rewritten_fields
                        ),
                    })
                } else {
                    Ok(ReversePayload::RestoreWelcomePage {
                        site_url: target_site_url.clone(),
                        previous_welcome_page: res.previous_target_welcome_page,
                    })
                }
            }
            StagingOp::SetLibraryOfflineSync {
                site_url,
                library_id,
                library_title,
                exclude_from_offline_client,
                apply_view_formatting,
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    self.resolve_library_cached(cache, site_url, library_title)
                        .await?
                        .id
                } else {
                    library_id.clone()
                };
                let prev_exclude = self
                    .spo
                    .get_library_offline_sync(site_url, &resolved_lib_id)
                    .await?;
                let mut changed_exclude = false;
                if prev_exclude != *exclude_from_offline_client {
                    self.spo
                        .set_library_offline_sync(
                            site_url,
                            &resolved_lib_id,
                            *exclude_from_offline_client,
                        )
                        .await?;
                    changed_exclude = true;
                }
                let view_backups = if *apply_view_formatting {
                    self.spo
                        .apply_library_sync_view_formatting(
                            site_url,
                            &resolved_lib_id,
                            *exclude_from_offline_client,
                        )
                        .await?
                } else {
                    self.spo
                        .apply_library_sync_button_view_formatting(
                            site_url,
                            &resolved_lib_id,
                            *exclude_from_offline_client,
                        )
                        .await?
                };
                if !changed_exclude && view_backups.is_empty() {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "La biblioteca '{}' ya tenía el estado solicitado (ExcludeFromOfflineClient={} y vistas actualizadas)",
                            library_title, prev_exclude
                        ),
                    });
                }
                Ok(ReversePayload::RestoreLibraryOfflineSync {
                    site_url: site_url.clone(),
                    library_id: resolved_lib_id,
                    previous_exclude_from_offline_client: prev_exclude,
                    restore_exclude_flag: changed_exclude,
                    previous_view_formatters: view_backups,
                })
            }
            StagingOp::SetLibraryOneDriveShortcuts {
                site_url,
                library_id,
                library_title,
                hide_shortcut_button,
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    self.resolve_library_cached(cache, site_url, library_title)
                        .await?
                        .id
                } else {
                    library_id.clone()
                };
                let view_backups = self
                    .spo
                    .apply_library_shortcut_view_formatting(
                        site_url,
                        &resolved_lib_id,
                        *hide_shortcut_button,
                    )
                    .await?;
                if view_backups.is_empty() {
                    return Ok(ReversePayload::NoOp {
                        reason: format!(
                            "La biblioteca '{}' ya tenía los accesos directos a OneDrive en el estado solicitado (ocultos={})",
                            library_title, hide_shortcut_button
                        ),
                    });
                }
                Ok(ReversePayload::RestoreLibraryOneDriveShortcuts {
                    site_url: site_url.clone(),
                    library_id: resolved_lib_id,
                    previous_view_formatters: view_backups,
                })
            }
            StagingOp::DeleteLibrary {
                site_url,
                library_id,
                library_title,
            } => {
                self.spo
                    .delete_document_library(site_url, library_id)
                    .await?;
                cache.invalidate_library(site_url, library_title);
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de biblioteca '{}' (no reversible desde SQLite)",
                        library_title
                    ),
                })
            }
            StagingOp::DeleteFolder {
                site_url,
                folder_server_relative_url,
            } => {
                self.spo
                    .delete_folder(site_url, folder_server_relative_url)
                    .await?;
                cache.invalidate_folder_tree(site_url, folder_server_relative_url);
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de carpeta '{}' (no reversible desde SQLite)",
                        folder_server_relative_url
                    ),
                })
            }
            StagingOp::DeleteFile {
                site_url,
                file_server_relative_url,
            } => {
                self.spo
                    .delete_file(site_url, file_server_relative_url)
                    .await?;
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de archivo '{}' (no reversible desde SQLite)",
                        file_server_relative_url
                    ),
                })
            }
            StagingOp::DeleteGroup {
                site_url,
                group_id,
                group_title,
            } => {
                self.spo.delete_group(site_url, *group_id).await?;
                cache.invalidate_group(site_url, group_title);
                Ok(ReversePayload::NoOp {
                    reason: format!(
                        "Eliminación destructiva de grupo '{}' (no reversible desde SQLite)",
                        group_title
                    ),
                })
            }
            StagingOp::SetSiteAdmin {
                site_url,
                user_identifier,
                user_display_name,
                is_site_admin,
            } => {
                let (user_id, prev) = self
                    .spo
                    .set_site_collection_admin(site_url, user_identifier, *is_site_admin)
                    .await?;
                if prev == *is_site_admin {
                    Ok(ReversePayload::NoOp {
                        reason: format!(
                            "'{}' ({}) ya tenía IsSiteAdmin={}",
                            user_display_name, user_identifier, prev
                        ),
                    })
                } else {
                    Ok(ReversePayload::RestoreSiteAdmin {
                        site_url: site_url.clone(),
                        user_id,
                        previous_is_site_admin: prev,
                    })
                }
            }
        }
    }
}
