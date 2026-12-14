use super::*;

impl TransactionExecutor {
    /// Verify a forward operation against the target SharePoint site with brief retries
    /// (`0 ms`, `500 ms`, `1500 ms`) to absorb SharePoint Online eventual consistency.
    pub async fn verify_single_op_with_retry(
        &self,
        op: &StagingOp,
        lang: Lang,
    ) -> VerificationResult {
        let mut cache = TxLookupCache::default();
        self.verify_single_op_with_retry_cached(&mut cache, op, lang)
            .await
    }

    pub(super) async fn verify_single_op_with_retry_cached(
        &self,
        cache: &mut TxLookupCache,
        op: &StagingOp,
        lang: Lang,
    ) -> VerificationResult {
        const RETRY_DELAYS_MS: [u64; 3] = [0, 500, 1500];
        let mut last_res = VerificationResult {
            status: VerificationStatus::Failed,
            detail: String::new(),
        };
        for (attempt, delay_ms) in RETRY_DELAYS_MS.iter().enumerate() {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(*delay_ms)).await;
            }
            let res = self.verify_single_op_cached(cache, op, lang).await;
            if res.status != VerificationStatus::Failed {
                return res;
            }
            last_res = res;
        }
        last_res
    }

    pub(super) async fn resolve_folder_server_relative_url(
        &self,
        cache: &mut TxLookupCache,
        site_url: &str,
        library_title: &str,
        relative_folder_path: &str,
    ) -> Result<String> {
        let lib = self
            .resolve_library_cached(cache, site_url, library_title)
            .await?;
        let lib_root = lib.server_relative_url.trim_end_matches('/');
        let clean_rel = relative_folder_path.trim_matches('/');
        if clean_rel.is_empty() {
            Ok(lib_root.to_string())
        } else {
            Ok(format!("{}/{}", lib_root, clean_rel))
        }
    }

    /// Perform a single destination verification check for `op` against SharePoint Online.
    pub async fn verify_single_op(&self, op: &StagingOp, lang: Lang) -> VerificationResult {
        let mut cache = TxLookupCache::default();
        self.verify_single_op_cached(&mut cache, op, lang).await
    }

    pub(super) async fn verify_single_op_cached(
        &self,
        cache: &mut TxLookupCache,
        op: &StagingOp,
        lang: Lang,
    ) -> VerificationResult {
        let ok = |detail: String| VerificationResult {
            status: VerificationStatus::Verified,
            detail,
        };
        let fail = |detail: String| VerificationResult {
            status: VerificationStatus::Failed,
            detail,
        };

        match op {
            StagingOp::AddUserToGroup {
                site_url,
                group_id,
                group_title,
                user_identifier,
                ..
            } => {
                let target_gid = match self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await
                {
                    Ok(gid) => gid,
                    Err(e) => {
                        return fail(match lang {
                            Lang::Es => format!("No se pudo resolver el grupo '{}': {}", group_title, e),
                            Lang::En => format!("Could not resolve group '{}': {}", group_title, e),
                        });
                    }
                };
                match self.spo.get_group_members(site_url, target_gid).await {
                    Ok(members) if members.iter().any(|u| user_matches_identifier(u, user_identifier)) => {
                        ok(match lang {
                            Lang::Es => format!("Usuario '{}' confirmado en el grupo '{}'", user_identifier, group_title),
                            Lang::En => format!("User '{}' confirmed in group '{}'", user_identifier, group_title),
                        })
                    }
                    Ok(_) => fail(match lang {
                        Lang::Es => format!("Usuario '{}' no encontrado en el grupo '{}'", user_identifier, group_title),
                        Lang::En => format!("User '{}' not found in group '{}'", user_identifier, group_title),
                    }),
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::RemoveUserFromGroup {
                site_url,
                group_id,
                group_title,
                user_id,
                user_identifier,
                ..
            } => {
                let target_gid = match self
                    .resolve_target_group_id(cache, site_url, *group_id, group_title)
                    .await
                {
                    Ok(gid) => gid,
                    Err(e) => {
                        return fail(match lang {
                            Lang::Es => format!("No se pudo resolver el grupo '{}': {}", group_title, e),
                            Lang::En => format!("Could not resolve group '{}': {}", group_title, e),
                        });
                    }
                };
                match self.spo.get_group_members(site_url, target_gid).await {
                    Ok(members) => {
                        let still_present = members.iter().any(|u| {
                            (*user_id == Some(u.id)) || user_matches_identifier(u, user_identifier)
                        });
                        if still_present {
                            fail(match lang {
                                Lang::Es => format!("Usuario '{}' sigue presente en el grupo '{}'", user_identifier, group_title),
                                Lang::En => format!("User '{}' is still present in group '{}'", user_identifier, group_title),
                            })
                        } else {
                            ok(match lang {
                                Lang::Es => format!("Baja confirmada: '{}' ya no pertenece a '{}'", user_identifier, group_title),
                                Lang::En => format!("Removal confirmed: '{}' is no longer in '{}'", user_identifier, group_title),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::CreateGroup {
                site_url,
                group_title,
                ..
            } => match self.spo.resolve_group(site_url, group_title).await {
                Ok(g) => ok(match lang {
                    Lang::Es => format!("Grupo '{}' confirmado en destino (Id {})", g.title, g.id),
                    Lang::En => format!("Group '{}' confirmed at target (Id {})", g.title, g.id),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::CreateRoleDefinition {
                site_url,
                role_name,
                base_permissions_high,
                base_permissions_low,
                ..
            } => match self.spo.get_role_definitions(site_url).await {
                Ok(defs) => match defs
                    .iter()
                    .find(|d| d.name.trim().eq_ignore_ascii_case(role_name.trim()))
                {
                    Some(found)
                        if found.base_permissions_high == *base_permissions_high
                            && found.base_permissions_low == *base_permissions_low =>
                    {
                        ok(match lang {
                            Lang::Es => format!(
                                "Nivel de permiso '{}' confirmado en destino (Id {}, High={}, Low={})",
                                found.name, found.id, found.base_permissions_high, found.base_permissions_low
                            ),
                            Lang::En => format!(
                                "Permission level '{}' confirmed at target (Id {}, High={}, Low={})",
                                found.name, found.id, found.base_permissions_high, found.base_permissions_low
                            ),
                        })
                    }
                    Some(found) => fail(match lang {
                        Lang::Es => format!(
                            "Nivel de permiso '{}' existe en destino con máscara diferente (esperado High={}, Low={}; actual High={}, Low={})",
                            found.name,
                            base_permissions_high,
                            base_permissions_low,
                            found.base_permissions_high,
                            found.base_permissions_low
                        ),
                        Lang::En => format!(
                            "Permission level '{}' exists at target with different mask (expected High={}, Low={}; got High={}, Low={})",
                            found.name,
                            base_permissions_high,
                            base_permissions_low,
                            found.base_permissions_high,
                            found.base_permissions_low
                        ),
                    }),
                    None => fail(match lang {
                        Lang::Es => format!(
                            "No se encontró el nivel de permiso '{}' en destino",
                            role_name
                        ),
                        Lang::En => format!(
                            "Permission level '{}' not found at target",
                            role_name
                        ),
                    }),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::UpdateRoleDefinition {
                site_url,
                role_name,
                new_name,
                base_permissions_high,
                base_permissions_low,
                ..
            } => {
                let expected_name = new_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(role_name.trim());
                match self.spo.get_role_definitions(site_url).await {
                    Ok(defs) => match defs
                        .iter()
                        .find(|d| d.name.trim().eq_ignore_ascii_case(expected_name))
                    {
                        Some(found)
                            if found.base_permissions_high == *base_permissions_high
                                && found.base_permissions_low == *base_permissions_low =>
                        {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Nivel de permiso '{}' actualizado y verificado (High={}, Low={})",
                                    found.name, found.base_permissions_high, found.base_permissions_low
                                ),
                                Lang::En => format!(
                                    "Permission level '{}' updated and verified (High={}, Low={})",
                                    found.name, found.base_permissions_high, found.base_permissions_low
                                ),
                            })
                        }
                        Some(found) => fail(match lang {
                            Lang::Es => format!(
                                "Nivel '{}' actualizado pero su máscara difiere (High={}, Low={})",
                                found.name, found.base_permissions_high, found.base_permissions_low
                            ),
                            Lang::En => format!(
                                "Permission level '{}' updated but mask differs (High={}, Low={})",
                                found.name, found.base_permissions_high, found.base_permissions_low
                            ),
                        }),
                        None => fail(match lang {
                            Lang::Es => format!("Nivel de permiso '{}' no encontrado", expected_name),
                            Lang::En => format!("Permission level '{}' not found", expected_name),
                        }),
                    },
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::DeleteRoleDefinition {
                site_url,
                role_name,
                ..
            } => match self.spo.get_role_definitions(site_url).await {
                Ok(defs) => {
                    if defs
                        .iter()
                        .any(|d| d.name.trim().eq_ignore_ascii_case(role_name.trim()))
                    {
                        fail(match lang {
                            Lang::Es => format!("Nivel de permiso '{}' sigue existiendo", role_name),
                            Lang::En => format!("Permission level '{}' still exists", role_name),
                        })
                    } else {
                        ok(match lang {
                            Lang::Es => format!("Nivel de permiso '{}' eliminado y verificado", role_name),
                            Lang::En => format!("Permission level '{}' deleted and verified", role_name),
                        })
                    }
                }
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteGroup {
                site_url,
                group_id,
                group_title,
            } => match self.spo.get_site_groups(site_url).await {
                Ok(groups) if groups.iter().any(|g| g.id == *group_id) => fail(match lang {
                    Lang::Es => format!("El grupo '{}' (Id {}) aún existe en destino", group_title, group_id),
                    Lang::En => format!("Group '{}' (Id {}) still exists at target", group_title, group_id),
                }),
                Ok(_) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: grupo '{}' ya no existe", group_title),
                    Lang::En => format!("Deletion confirmed: group '{}' no longer exists", group_title),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::AssignSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = match self.spo.resolve_group(site_url, group_title).await {
                    Ok(g) => g,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                if grp
                    .permission_levels
                    .iter()
                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                {
                    ok(match lang {
                        Lang::Es => format!("Rol '{}' confirmado en grupo '{}' en el sitio", role_name, group_title),
                        Lang::En => format!("Role '{}' confirmed on group '{}' at site level", role_name, group_title),
                    })
                } else {
                    fail(match lang {
                        Lang::Es => format!(
                            "El grupo '{}' no muestra el rol '{}' en destino (roles actuales: {:?})",
                            group_title, role_name, grp.permission_levels
                        ),
                        Lang::En => format!(
                            "Group '{}' does not show role '{}' at target (current roles: {:?})",
                            group_title, role_name, grp.permission_levels
                        ),
                    })
                }
            }
            StagingOp::RemoveSiteRole {
                site_url,
                group_title,
                role_name,
            } => {
                let grp = match self.spo.resolve_group(site_url, group_title).await {
                    Ok(g) => g,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                let still_has_role = grp
                    .permission_levels
                    .iter()
                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()));
                if still_has_role {
                    fail(match lang {
                        Lang::Es => format!(
                            "El grupo '{}' aún conserva el rol '{}' en destino",
                            group_title, role_name
                        ),
                        Lang::En => format!(
                            "Group '{}' still has role '{}' at target",
                            group_title, role_name
                        ),
                    })
                } else {
                    ok(match lang {
                        Lang::Es => format!(
                            "Revocación confirmada: '{}' ya no tiene el rol '{}' en el sitio",
                            group_title, role_name
                        ),
                        Lang::En => format!(
                            "Revocation confirmed: '{}' no longer has site role '{}'",
                            group_title, role_name
                        ),
                    })
                }
            }
            StagingOp::CreateLibrary {
                site_url,
                library_title,
                ..
            } => match self.spo.get_document_libraries(site_url).await {
                Ok(libs) if libs.iter().any(|l| l.title.eq_ignore_ascii_case(library_title)) => {
                    ok(match lang {
                        Lang::Es => format!("Biblioteca '{}' confirmada en destino", library_title),
                        Lang::En => format!("Library '{}' confirmed at target", library_title),
                    })
                }
                Ok(_) => fail(match lang {
                    Lang::Es => format!("No se encontró la biblioteca '{}' en destino", library_title),
                    Lang::En => format!("Library '{}' not found at target", library_title),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteLibrary {
                site_url,
                library_id,
                library_title,
            } => match self.spo.get_document_libraries(site_url).await {
                Ok(libs) if libs.iter().any(|l| l.id.eq_ignore_ascii_case(library_id)) => {
                    fail(match lang {
                        Lang::Es => format!("La biblioteca '{}' ({}) aún existe en destino", library_title, library_id),
                        Lang::En => format!("Library '{}' ({}) still exists at target", library_title, library_id),
                    })
                }
                Ok(_) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: biblioteca '{}' no existe en destino", library_title),
                    Lang::En => format!("Deletion confirmed: library '{}' no longer exists at target", library_title),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::CreateFolder {
                site_url,
                library_title,
                relative_folder_path,
            } => match self
                .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                .await
            {
                Ok(srv_url) => match self.spo.folder_exists(site_url, &srv_url).await {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!("Carpeta '{}' confirmada en destino", srv_url),
                        Lang::En => format!("Folder '{}' confirmed at target", srv_url),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!("La carpeta '{}' no existe en destino", srv_url),
                        Lang::En => format!("Folder '{}' does not exist at target", srv_url),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteFolder {
                site_url,
                folder_server_relative_url,
            } => match self.spo.folder_exists(site_url, folder_server_relative_url).await {
                Ok(false) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: carpeta '{}' no existe", folder_server_relative_url),
                    Lang::En => format!("Deletion confirmed: folder '{}' removed", folder_server_relative_url),
                }),
                Ok(true) => fail(match lang {
                    Lang::Es => format!("La carpeta '{}' sigue existiendo en destino", folder_server_relative_url),
                    Lang::En => format!("Folder '{}' still exists at target", folder_server_relative_url),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::DeleteFile {
                site_url,
                file_server_relative_url,
            } => match self.spo.file_exists(site_url, file_server_relative_url).await {
                Ok(false) => ok(match lang {
                    Lang::Es => format!("Eliminación confirmada: archivo '{}' no existe", file_server_relative_url),
                    Lang::En => format!("Deletion confirmed: file '{}' removed", file_server_relative_url),
                }),
                Ok(true) => fail(match lang {
                    Lang::Es => format!("El archivo '{}' sigue existiendo en destino", file_server_relative_url),
                    Lang::En => format!("File '{}' still exists at target", file_server_relative_url),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::ServerSideCopy {
                target_site_url,
                source_server_relative_url,
                target_folder_server_relative_url,
                is_folder,
                ..
            } => {
                let copied_dest = compute_copy_dest_path(
                    source_server_relative_url,
                    target_folder_server_relative_url,
                );
                let exists_res = if *is_folder {
                    self.spo.folder_exists(target_site_url, &copied_dest).await
                } else {
                    self.spo.file_exists(target_site_url, &copied_dest).await
                };
                match exists_res {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!("Elemento copiado verificado en '{}'", copied_dest),
                        Lang::En => format!("Copied item verified at '{}'", copied_dest),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!("No se encontró el elemento copiado en '{}'", copied_dest),
                        Lang::En => format!("Copied item not found at '{}'", copied_dest),
                    }),
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::BreakFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
                ..
            } => match self
                .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                .await
            {
                Ok(srv_url) => match self.spo.folder_has_unique_roles(site_url, &srv_url).await {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!("Herencia rota confirmada (HasUniqueRoleAssignments=true) en '{}'", srv_url),
                        Lang::En => format!("Broken inheritance confirmed (HasUniqueRoleAssignments=true) on '{}'", srv_url),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!("La carpeta '{}' sigue heredando permisos del padre", srv_url),
                        Lang::En => format!("Folder '{}' still inherits parent permissions", srv_url),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::ResetFolderInheritance {
                site_url,
                library_title,
                relative_folder_path,
            } => match self
                .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                .await
            {
                Ok(srv_url) => match self.spo.folder_has_unique_roles(site_url, &srv_url).await {
                    Ok(false) => ok(match lang {
                        Lang::Es => format!("Herencia restaurada confirmada (HasUniqueRoleAssignments=false) en '{}'", srv_url),
                        Lang::En => format!("Restored inheritance confirmed (HasUniqueRoleAssignments=false) on '{}'", srv_url),
                    }),
                    Ok(true) => fail(match lang {
                        Lang::Es => format!("La carpeta '{}' mantiene permisos únicos", srv_url),
                        Lang::En => format!("Folder '{}' still has unique permissions", srv_url),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::AssignFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } => {
                let srv_url = match self
                    .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                    .await
                {
                    Ok(u) => u,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_folder_role_assignments(site_url, &srv_url).await {
                    Ok(assignments) => {
                        let found = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if found {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Permiso '{}' para '{}' verificado en '{}'",
                                    role_name, principal_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' verified on '{}'",
                                    role_name, principal_name, srv_url
                                ),
                            })
                        } else {
                            fail(match lang {
                                Lang::Es => format!(
                                    "No se encontró el permiso '{}' para '{}' en '{}'",
                                    role_name, principal_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' not found on '{}'",
                                    role_name, principal_name, srv_url
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::RemoveFolderRole {
                site_url,
                library_title,
                relative_folder_path,
                principal_name,
                role_name,
                ..
            } => {
                let srv_url = match self
                    .resolve_folder_server_relative_url(
                    cache,
                    site_url,
                    library_title,
                    relative_folder_path,
                )
                    .await
                {
                    Ok(u) => u,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_folder_role_assignments(site_url, &srv_url).await {
                    Ok(assignments) => {
                        let still_present = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if still_present {
                            fail(match lang {
                                Lang::Es => format!(
                                    "El permiso '{}' para '{}' sigue asignado en '{}'",
                                    role_name, principal_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' is still assigned on '{}'",
                                    role_name, principal_name, srv_url
                                ),
                            })
                        } else {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Revocación confirmada: '{}' ya no tiene '{}' en '{}'",
                                    principal_name, role_name, srv_url
                                ),
                                Lang::En => format!(
                                    "Revocation confirmed: '{}' no longer has '{}' on '{}'",
                                    principal_name, role_name, srv_url
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::BreakLibraryInheritance {
                site_url,
                library_title,
                ..
            } => match self
                .resolve_library_cached(cache, site_url, library_title)
                .await
            {
                Ok(lib) => match self.spo.library_has_unique_roles(site_url, &lib.id).await {
                    Ok(true) => ok(match lang {
                        Lang::Es => format!(
                            "Herencia rota confirmada (HasUniqueRoleAssignments=true) en biblioteca '{}'",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Broken inheritance confirmed (HasUniqueRoleAssignments=true) on library '{}'",
                            lib.title
                        ),
                    }),
                    Ok(false) => fail(match lang {
                        Lang::Es => format!(
                            "La biblioteca '{}' sigue heredando permisos del sitio",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Library '{}' still inherits site permissions",
                            lib.title
                        ),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::ResetLibraryInheritance {
                site_url,
                library_title,
            } => match self
                .resolve_library_cached(cache, site_url, library_title)
                .await
            {
                Ok(lib) => match self.spo.library_has_unique_roles(site_url, &lib.id).await {
                    Ok(false) => ok(match lang {
                        Lang::Es => format!(
                            "Herencia restaurada confirmada (HasUniqueRoleAssignments=false) en biblioteca '{}'",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Restored inheritance confirmed (HasUniqueRoleAssignments=false) on library '{}'",
                            lib.title
                        ),
                    }),
                    Ok(true) => fail(match lang {
                        Lang::Es => format!(
                            "La biblioteca '{}' mantiene permisos únicos",
                            lib.title
                        ),
                        Lang::En => format!(
                            "Library '{}' still has unique permissions",
                            lib.title
                        ),
                    }),
                    Err(e) => fail(e.to_string()),
                },
                Err(e) => fail(e.to_string()),
            },
            StagingOp::AssignLibraryRole {
                site_url,
                library_title,
                principal_name,
                role_name,
                ..
            } => {
                let lib = match self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await
                {
                    Ok(l) => l,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_library_role_assignments(site_url, &lib.id).await {
                    Ok(assignments) => {
                        let found = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if found {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Permiso '{}' para '{}' verificado en biblioteca '{}'",
                                    role_name, principal_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' verified on library '{}'",
                                    role_name, principal_name, lib.title
                                ),
                            })
                        } else {
                            fail(match lang {
                                Lang::Es => format!(
                                    "No se encontró el permiso '{}' para '{}' en biblioteca '{}'",
                                    role_name, principal_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' not found on library '{}'",
                                    role_name, principal_name, lib.title
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::RemoveLibraryRole {
                site_url,
                library_title,
                principal_name,
                role_name,
                ..
            } => {
                let lib = match self
                    .resolve_library_cached(cache, site_url, library_title)
                    .await
                {
                    Ok(l) => l,
                    Err(e) => return fail(e.to_string()),
                };
                let resolved_role = self
                    .resolve_role_definition_cached(cache, site_url, role_name)
                    .await
                    .ok()
                    .map(|r| r.name);
                match self.spo.get_library_role_assignments(site_url, &lib.id).await {
                    Ok(assignments) => {
                        let still_present = assignments.iter().any(|entry| {
                            principal_matches(entry, principal_name)
                                && entry
                                    .roles
                                    .iter()
                                    .any(|r| role_matches(r, role_name, resolved_role.as_deref()))
                        });
                        if still_present {
                            fail(match lang {
                                Lang::Es => format!(
                                    "El permiso '{}' para '{}' sigue asignado en biblioteca '{}'",
                                    role_name, principal_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Permission '{}' for '{}' is still assigned on library '{}'",
                                    role_name, principal_name, lib.title
                                ),
                            })
                        } else {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Revocación confirmada: '{}' ya no tiene '{}' en biblioteca '{}'",
                                    principal_name, role_name, lib.title
                                ),
                                Lang::En => format!(
                                    "Revocation confirmed: '{}' no longer has '{}' on library '{}'",
                                    principal_name, role_name, lib.title
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::SetSiteOfflineSync {
                site_url,
                site_title,
                exclude_from_offline_client,
            } => match self.spo.get_web_offline_sync(site_url).await {
                Ok((_, actual)) if actual == *exclude_from_offline_client => ok(match lang {
                    Lang::Es => format!("Sitio '{}': ExcludeFromOfflineClient={} verificado", site_title, actual),
                    Lang::En => format!("Site '{}': ExcludeFromOfflineClient={} verified", site_title, actual),
                }),
                Ok((_, actual)) => fail(match lang {
                    Lang::Es => format!(
                        "Sitio '{}': se esperaba ExcludeFromOfflineClient={}, pero es {}",
                        site_title, exclude_from_offline_client, actual
                    ),
                    Lang::En => format!(
                        "Site '{}': expected ExcludeFromOfflineClient={}, got {}",
                        site_title, exclude_from_offline_client, actual
                    ),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::SetSiteMembersCanShare {
                site_url,
                site_title,
                members_can_share,
            } => match self.spo.get_web_members_can_share(site_url).await {
                Ok((_, actual)) if actual == *members_can_share => ok(match lang {
                    Lang::Es => format!("Sitio '{}': MembersCanShare={} verificado", site_title, actual),
                    Lang::En => format!("Site '{}': MembersCanShare={} verified", site_title, actual),
                }),
                Ok((_, actual)) => fail(match lang {
                    Lang::Es => format!(
                        "Sitio '{}': se esperaba MembersCanShare={}, pero es {}",
                        site_title, members_can_share, actual
                    ),
                    Lang::En => format!(
                        "Site '{}': expected MembersCanShare={}, got {}",
                        site_title, members_can_share, actual
                    ),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::CopyHomePage {
                target_site_url, ..
            } => match self.spo.get_welcome_page(target_site_url).await {
                Ok(tgt) if !tgt.trim().is_empty() => ok(match lang {
                    Lang::Es => format!("WelcomePage verificado en destino: '{}'", tgt),
                    Lang::En => format!("Target WelcomePage verified: '{}'", tgt),
                }),
                Ok(_) => fail(match lang {
                    Lang::Es => "WelcomePage en destino está vacío".to_string(),
                    Lang::En => "Target WelcomePage is empty".to_string(),
                }),
                Err(e) => fail(e.to_string()),
            },
            StagingOp::SetLibraryOfflineSync {
                site_url,
                library_id,
                library_title,
                exclude_from_offline_client,
                ..
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    match self
                        .resolve_library_cached(cache, site_url, library_title)
                        .await
                    {
                        Ok(lib) => lib.id,
                        Err(e) => return fail(e.to_string()),
                    }
                } else {
                    library_id.clone()
                };
                match self
                    .spo
                    .get_library_offline_sync(site_url, &resolved_lib_id)
                    .await
                {
                    Ok(actual) if actual == *exclude_from_offline_client => ok(match lang {
                        Lang::Es => format!(
                            "Biblioteca '{}': ExcludeFromOfflineClient={} verificado",
                            library_title, actual
                        ),
                        Lang::En => format!(
                            "Library '{}': ExcludeFromOfflineClient={} verified",
                            library_title, actual
                        ),
                    }),
                    Ok(actual) => fail(match lang {
                        Lang::Es => format!(
                            "Biblioteca '{}': se esperaba ExcludeFromOfflineClient={}, pero es {}",
                            library_title, exclude_from_offline_client, actual
                        ),
                        Lang::En => format!(
                            "Library '{}': expected ExcludeFromOfflineClient={}, got {}",
                            library_title, exclude_from_offline_client, actual
                        ),
                    }),
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::SetLibraryOneDriveShortcuts {
                site_url,
                library_id,
                library_title,
                hide_shortcut_button,
            } => {
                let resolved_lib_id = if library_id.trim().is_empty() {
                    match self
                        .resolve_library_cached(cache, site_url, library_title)
                        .await
                    {
                        Ok(lib) => lib.id,
                        Err(e) => return fail(e.to_string()),
                    }
                } else {
                    library_id.clone()
                };
                match self
                    .spo
                    .get_library_views(site_url, &resolved_lib_id)
                    .await
                {
                    Ok(views) => {
                        let all_match = views.iter().all(|v| {
                            SpoClient::view_formatter_hides_shortcut(v.custom_formatter.as_deref())
                                == *hide_shortcut_button
                        });
                        if all_match {
                            ok(match lang {
                                Lang::Es => format!(
                                    "Biblioteca '{}': accesos directos OneDrive (ocultos={}) verificados en {} vista(s)",
                                    library_title, hide_shortcut_button, views.len()
                                ),
                                Lang::En => format!(
                                    "Library '{}': OneDrive shortcuts (hidden={}) verified across {} view(s)",
                                    library_title, hide_shortcut_button, views.len()
                                ),
                            })
                        } else {
                            fail(match lang {
                                Lang::Es => format!(
                                    "Biblioteca '{}': algunas vistas no reflejan hide_shortcut_button={}",
                                    library_title, hide_shortcut_button
                                ),
                                Lang::En => format!(
                                    "Library '{}': some views do not reflect hide_shortcut_button={}",
                                    library_title, hide_shortcut_button
                                ),
                            })
                        }
                    }
                    Err(e) => fail(e.to_string()),
                }
            }
            StagingOp::SetSiteAdmin {
                site_url,
                user_identifier,
                is_site_admin,
                ..
            } => match self.spo.get_site_collection_admins(site_url).await {
                Ok(admins) => {
                    let is_present = admins
                        .iter()
                        .any(|u| user_matches_identifier(u, user_identifier));
                    if is_present == *is_site_admin {
                        ok(match (lang, *is_site_admin) {
                            (Lang::Es, true) => format!(
                                "Admin de colección '{}' confirmado en destino",
                                user_identifier
                            ),
                            (Lang::En, true) => format!(
                                "Site Collection Admin '{}' confirmed at target",
                                user_identifier
                            ),
                            (Lang::Es, false) => format!(
                                "Baja de Admin de colección '{}' confirmada en destino",
                                user_identifier
                            ),
                            (Lang::En, false) => format!(
                                "Removal of Site Collection Admin '{}' confirmed at target",
                                user_identifier
                            ),
                        })
                    } else {
                        fail(match (lang, *is_site_admin) {
                            (Lang::Es, true) => format!(
                                "'{}' no aparece como Admin de colección en destino",
                                user_identifier
                            ),
                            (Lang::En, true) => format!(
                                "'{}' is not listed as Site Collection Admin at target",
                                user_identifier
                            ),
                            (Lang::Es, false) => format!(
                                "'{}' sigue siendo Admin de colección en destino",
                                user_identifier
                            ),
                            (Lang::En, false) => format!(
                                "'{}' is still a Site Collection Admin at target",
                                user_identifier
                            ),
                        })
                    }
                }
                Err(e) => fail(e.to_string()),
            },
        }
    }
}

pub(crate) fn user_matches_identifier(user: &SpoUser, ident: &str) -> bool {
    let clean = ident.trim();
    if clean.is_empty() {
        return false;
    }
    let clean_suffix = clean.split('|').next_back().unwrap_or(clean);
    let user_login_suffix = user
        .login_name
        .split('|')
        .next_back()
        .unwrap_or(&user.login_name);
    user.clean_identifier().eq_ignore_ascii_case(clean)
        || user.email.eq_ignore_ascii_case(clean)
        || user
            .upn
            .as_deref()
            .map(|u| u.eq_ignore_ascii_case(clean))
            .unwrap_or(false)
        || user.login_name.eq_ignore_ascii_case(clean)
        || user_login_suffix.eq_ignore_ascii_case(clean_suffix)
}

pub(crate) fn role_matches(
    actual: &str,
    requested: &str,
    resolved_def_name: Option<&str>,
) -> bool {
    let a = actual.trim();
    let r = requested.trim();
    if a.eq_ignore_ascii_case(r) {
        return true;
    }
    if let Some(def_name) = resolved_def_name {
        if a.eq_ignore_ascii_case(def_name.trim()) {
            return true;
        }
    }
    match (
        SpoClient::role_name_to_kind(a),
        SpoClient::role_name_to_kind(r),
    ) {
        (Some(ka), Some(kr)) => ka == kr,
        _ => false,
    }
}

pub(crate) fn principal_matches(entry: &FolderPermissionEntry, principal_name: &str) -> bool {
    let clean = principal_name.trim();
    if clean.is_empty() {
        return false;
    }
    let clean_suffix = clean.split('|').next_back().unwrap_or(clean);
    let entry_login_suffix = entry
        .principal_login_name
        .split('|')
        .next_back()
        .unwrap_or(&entry.principal_login_name);
    entry.principal_title.eq_ignore_ascii_case(clean)
        || entry.principal_login_name.eq_ignore_ascii_case(clean)
        || entry_login_suffix.eq_ignore_ascii_case(clean_suffix)
}
