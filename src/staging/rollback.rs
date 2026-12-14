use super::*;

impl TransactionExecutor {
    /// Revert an entire transaction (or a specific operation `only_op_id`) in LIFO order (`seq_order DESC`).
    pub async fn revert_transaction(
        &self,
        transaction_id: i64,
        only_op_id: Option<i64>,
        dry_run: bool,
    ) -> Result<(TransactionRecord, Vec<ExecutedOpSummary>)> {
        let tx = self
            .db
            .get_transaction(transaction_id)?
            .ok_or_else(|| anyhow!("No existe la transacción #{}", transaction_id))?;

        let mut ops: Vec<TransactionOpRecord> =
            self.db.get_transaction_operations(transaction_id)?;
        // Reverse order (LIFO) for safe rollback
        ops.reverse();

        if let Some(target_op) = only_op_id {
            ops.retain(|o| o.id == target_op);
            if ops.is_empty() {
                return Err(anyhow!(
                    "No se encontró la operación #{} dentro de la transacción #{}",
                    target_op,
                    transaction_id
                ));
            }
        }

        let mut summaries = Vec::new();

        for op in ops {
            if op.status != "APPLIED" {
                summaries.push(ExecutedOpSummary {
                    op_id: Some(op.id),
                    seq_order: op.seq_order,
                    op_type: op.op_type.clone(),
                    target: op.target_label.clone(),
                    status: format!("SKIPPED ({})", op.status),
                    error: None,
                    verified: None,
                    verification_detail: None,
                });
                continue;
            }

            if dry_run {
                summaries.push(ExecutedOpSummary {
                    op_id: Some(op.id),
                    seq_order: op.seq_order,
                    op_type: op.op_type.clone(),
                    target: format!("REVERT: {}", op.target_label),
                    status: "DRY_RUN_REVERT".to_string(),
                    error: None,
                    verified: None,
                    verification_detail: None,
                });
                continue;
            }

            let rev: ReversePayload = serde_json::from_str(&op.reverse_payload)?;
            match self.execute_single_reverse(&rev).await {
                Ok(()) => {
                    self.db.update_operation_status(op.id, "REVERTED", None)?;
                    summaries.push(ExecutedOpSummary {
                        op_id: Some(op.id),
                        seq_order: op.seq_order,
                        op_type: op.op_type.clone(),
                        target: op.target_label.clone(),
                        status: "REVERTED".to_string(),
                        error: None,
                        verified: None,
                        verification_detail: None,
                    });
                }
                Err(e) => {
                    let msg = e.to_string();
                    self.db
                        .update_operation_status(op.id, "APPLIED", Some(&msg))?;
                    summaries.push(ExecutedOpSummary {
                        op_id: Some(op.id),
                        seq_order: op.seq_order,
                        op_type: op.op_type.clone(),
                        target: op.target_label.clone(),
                        status: "REVERT_FAILED".to_string(),
                        error: Some(msg),
                        verified: None,
                        verification_detail: None,
                    });
                }
            }
        }

        if !dry_run {
            let all_ops = self.db.get_transaction_operations(transaction_id)?;
            let any_applied = all_ops.iter().any(|o| o.status == "APPLIED");
            let any_reverted = all_ops.iter().any(|o| o.status == "REVERTED");
            let new_tx_status = match (any_applied, any_reverted) {
                (false, true) => "REVERTED",
                (true, true) => "PARTIAL",
                _ => &tx.status,
            };
            self.db
                .update_transaction_status(transaction_id, new_tx_status)?;
        }

        let updated_tx = self
            .db
            .get_transaction(transaction_id)?
            .unwrap_or(tx);
        Ok((updated_tx, summaries))
    }

    pub(super) async fn execute_single_reverse(&self, rev: &ReversePayload) -> Result<()> {
        match rev {
            ReversePayload::RemoveAddedUser {
                site_url,
                group_id,
                user_id,
                login_name,
            } => {
                self.spo
                    .remove_user_from_group(site_url, *group_id, *user_id, login_name)
                    .await?;
                Ok(())
            }
            ReversePayload::RestoreRemovedUser {
                site_url,
                group_id,
                login_name,
            } => {
                self.spo
                    .add_user_to_group(site_url, *group_id, login_name)
                    .await?;
                Ok(())
            }
            ReversePayload::DeleteCreatedGroup { site_url, group_id } => {
                self.spo.delete_group(site_url, *group_id).await
            }
            ReversePayload::DeleteCreatedRoleDefinition {
                site_url,
                role_def_id,
            } => {
                self.spo
                    .delete_role_definition(site_url, *role_def_id)
                    .await
            }
            ReversePayload::RestoreRoleDefinition {
                site_url,
                role_def_id,
                previous_name,
                previous_description,
                previous_order,
                previous_high,
                previous_low,
            } => {
                self.spo
                    .update_role_definition(
                        site_url,
                        *role_def_id,
                        previous_name,
                        previous_description,
                        *previous_order,
                        *previous_high,
                        *previous_low,
                    )
                    .await
            }
            ReversePayload::RecreateRoleDefinition {
                site_url,
                role_name,
                description,
                order,
                base_permissions_high,
                base_permissions_low,
            } => {
                let _ = self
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
                Ok(())
            }
            ReversePayload::DeleteCreatedLibrary {
                site_url,
                library_id,
            } => self.spo.delete_document_library(site_url, library_id).await,
            ReversePayload::DeleteCreatedFolder {
                site_url,
                folder_server_relative_url,
            } => {
                self.spo
                    .delete_folder(site_url, folder_server_relative_url)
                    .await
            }
            ReversePayload::ResetFolderInheritance {
                site_url,
                folder_server_relative_url,
                had_unique_roles_before,
            } => {
                if !had_unique_roles_before {
                    self.spo
                        .reset_folder_inheritance(site_url, folder_server_relative_url)
                        .await?;
                }
                Ok(())
            }
            ReversePayload::RemoveFolderRoleAssignment {
                site_url,
                folder_server_relative_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .remove_folder_role_assignment(
                        site_url,
                        folder_server_relative_url,
                        *principal_id,
                        *role_def_id,
                    )
                    .await
            }
            ReversePayload::RestoreFolderRoleAssignment {
                site_url,
                folder_server_relative_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .add_folder_role_assignment(
                        site_url,
                        folder_server_relative_url,
                        *principal_id,
                        *role_def_id,
                    )
                    .await
            }
            ReversePayload::RestoreFolderUniqueRoles {
                site_url,
                folder_server_relative_url,
                had_unique_roles_before,
                previous_assignments,
            } => {
                if *had_unique_roles_before {
                    self.spo
                        .break_folder_inheritance(
                            site_url,
                            folder_server_relative_url,
                            false,
                            false,
                        )
                        .await?;
                    for entry in previous_assignments {
                        for role_name in &entry.roles {
                            if let Ok(role_def) =
                                self.spo.resolve_role_definition(site_url, role_name).await
                            {
                                self.spo
                                    .add_folder_role_assignment(
                                        site_url,
                                        folder_server_relative_url,
                                        entry.principal_id,
                                        role_def.id,
                                    )
                                    .await?;
                            }
                        }
                    }
                }
                Ok(())
            }
            ReversePayload::ResetLibraryInheritance {
                site_url,
                library_id,
                had_unique_roles_before,
            } => {
                if !had_unique_roles_before {
                    self.spo
                        .reset_library_inheritance(site_url, library_id)
                        .await?;
                }
                Ok(())
            }
            ReversePayload::RemoveLibraryRoleAssignment {
                site_url,
                library_id,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .remove_library_role_assignment(site_url, library_id, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreLibraryRoleAssignment {
                site_url,
                library_id,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .add_library_role_assignment(site_url, library_id, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreLibraryUniqueRoles {
                site_url,
                library_id,
                had_unique_roles_before,
                previous_assignments,
            } => {
                if *had_unique_roles_before {
                    self.spo
                        .break_library_inheritance(site_url, library_id, false, false)
                        .await?;
                    for entry in previous_assignments {
                        for role_name in &entry.roles {
                            if let Ok(role_def) =
                                self.spo.resolve_role_definition(site_url, role_name).await
                            {
                                self.spo
                                    .add_library_role_assignment(
                                        site_url,
                                        library_id,
                                        entry.principal_id,
                                        role_def.id,
                                    )
                                    .await?;
                            }
                        }
                    }
                }
                Ok(())
            }
            ReversePayload::RestoreSiteAdmin {
                site_url,
                user_id,
                previous_is_site_admin,
            } => {
                self.spo
                    .set_site_collection_admin_by_id(site_url, *user_id, *previous_is_site_admin)
                    .await
            }
            ReversePayload::RemoveSiteRoleAssignment {
                site_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .remove_site_role_assignment(site_url, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreSiteRoleAssignment {
                site_url,
                principal_id,
                role_def_id,
            } => {
                self.spo
                    .add_site_role_assignment(site_url, *principal_id, *role_def_id)
                    .await
            }
            ReversePayload::RestoreSiteOfflineSync {
                site_url,
                previous_exclude_from_offline_client,
            } => {
                self.spo
                    .set_web_offline_sync(site_url, *previous_exclude_from_offline_client)
                    .await
            }
            ReversePayload::RestoreSiteMembersCanShare {
                site_url,
                previous_members_can_share,
            } => {
                self.spo
                    .set_web_members_can_share(site_url, *previous_members_can_share)
                    .await
            }
            ReversePayload::RestoreWelcomePage {
                site_url,
                previous_welcome_page,
            } => {
                self.spo
                    .set_welcome_page(site_url, previous_welcome_page)
                    .await
            }
            ReversePayload::RestoreLibraryOfflineSync {
                site_url,
                library_id,
                previous_exclude_from_offline_client,
                restore_exclude_flag,
                previous_view_formatters,
            } => {
                if *restore_exclude_flag {
                    self.spo
                        .set_library_offline_sync(
                            site_url,
                            library_id,
                            *previous_exclude_from_offline_client,
                        )
                        .await?;
                }
                for backup in previous_view_formatters {
                    self.spo
                        .set_view_custom_formatter(
                            site_url,
                            library_id,
                            &backup.view_id,
                            &backup.previous_custom_formatter,
                        )
                        .await?;
                }
                Ok(())
            }
            ReversePayload::RestoreLibraryOneDriveShortcuts {
                site_url,
                library_id,
                previous_view_formatters,
            } => {
                for backup in previous_view_formatters {
                    self.spo
                        .set_view_custom_formatter(
                            site_url,
                            library_id,
                            &backup.view_id,
                            &backup.previous_custom_formatter,
                        )
                        .await?;
                }
                Ok(())
            }
            ReversePayload::NoOp { .. } => Ok(()),
        }
    }
}
