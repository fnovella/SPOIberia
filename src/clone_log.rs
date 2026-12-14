use crate::i18n::Lang;
use crate::models::StagingOp;
use crate::staging::ExecutionReport;
use anyhow::Result;
use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Instant;

/// Format a millisecond duration into a compact human-readable string (`ms`, `s`, `m ss`, `h mm ss`).
pub fn format_duration_human(ms: u64) -> String {
    if ms < 1000 {
        return format!("{}ms", ms);
    }
    let total_secs = ms / 1000;
    if total_secs < 60 {
        return format!("{:.1}s", ms as f64 / 1000.0);
    }
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    if mins < 60 {
        return format!("{}m {:02}s", mins, secs);
    }
    let hours = mins / 60;
    let rem_mins = mins % 60;
    format!("{}h {:02}m {:02}s", hours, rem_mins, secs)
}

/// Outcome of post-execution destination verification for a single operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerificationStatus {
    Verified,
    Failed,
    Skipped,
}

/// Detailed result returned by verifying an operation at the target SharePoint site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationResult {
    pub status: VerificationStatus,
    pub detail: String,
}

/// Live execution & verification status of an individual step in the clone log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepRunStatus {
    Pending,
    Running,
    Verifying,
    VerifiedOk,
    VerifyFailed,
    Failed,
}

impl StepRunStatus {
    pub fn is_completed(&self) -> bool {
        matches!(
            self,
            StepRunStatus::VerifiedOk | StepRunStatus::VerifyFailed | StepRunStatus::Failed
        )
    }
}

/// Real-time progress events emitted by `TransactionExecutor::apply_queue_with_progress`.
#[derive(Debug, Clone)]
pub enum ExecutionProgressEvent {
    TransactionStarted {
        transaction_id: i64,
        total_ops: usize,
    },
    StepStarted {
        seq_order: usize,
        total_ops: usize,
        op_type: String,
        label: String,
    },
    StepExecuted {
        seq_order: usize,
        total_ops: usize,
        succeeded: bool,
        duration_ms: u64,
        detail: Option<String>,
        error: Option<String>,
    },
    StepVerifying {
        seq_order: usize,
        total_ops: usize,
    },
    StepVerified {
        seq_order: usize,
        total_ops: usize,
        verified: bool,
        detail: String,
        duration_ms: u64,
    },
}

/// Severity tag for timeline lines in `.log` output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Step,
    Ok,
    Warn,
    Error,
}

impl LogLevel {
    pub fn tag(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Step => "STEP",
            LogLevel::Ok => "OK",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

/// Single timestamped line in the execution timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneLogLine {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

/// Per-step execution and destination verification record.
#[derive(Debug, Clone)]
pub struct CloneStepLogEntry {
    pub seq_order: usize,
    pub op_type: String,
    pub label: String,
    pub status: StepRunStatus,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub exec_duration_ms: Option<u64>,
    pub verify_duration_ms: Option<u64>,
    pub exec_detail: Option<String>,
    pub verification_detail: Option<String>,
    pub error: Option<String>,
}

/// Live and exportable state of a SharePoint site clone execution.
#[derive(Debug, Clone)]
pub struct CloneExecutionState {
    pub source_url: String,
    pub target_url: String,
    pub target_title: String,
    pub actor_upn: String,
    pub note: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub started_instant: Instant,
    pub total_duration_ms: Option<u64>,
    pub transaction_id: Option<i64>,
    pub finished: bool,
    pub final_status: Option<String>,
    pub steps: Vec<CloneStepLogEntry>,
    pub log_lines: Vec<CloneLogLine>,
    pub selected_idx: usize,
    pub auto_scroll: bool,
    pub exported_path: Option<String>,
    pub export_error: Option<String>,
}

impl CloneExecutionState {
    /// Initialize a new live clone execution tracker from the planned `StagingOp` slice.
    pub fn new(
        source_url: String,
        target_url: String,
        target_title: String,
        actor_upn: String,
        note: Option<String>,
        ops: &[StagingOp],
        lang: Lang,
    ) -> Self {
        let now = Utc::now().to_rfc3339();
        let steps = ops
            .iter()
            .enumerate()
            .map(|(i, op)| CloneStepLogEntry {
                seq_order: i + 1,
                op_type: op.op_type_code().to_string(),
                label: op.label_for(lang),
                status: StepRunStatus::Pending,
                started_at: None,
                finished_at: None,
                exec_duration_ms: None,
                verify_duration_ms: None,
                exec_detail: None,
                verification_detail: None,
                error: None,
            })
            .collect();

        let init_msg = match lang {
            Lang::Es => format!(
                "Iniciando clonado de '{}' -> '{}' ({} paso(s) planificados)",
                source_url,
                target_url,
                ops.len()
            ),
            Lang::En => format!(
                "Starting clone '{}' -> '{}' ({} planned step(s))",
                source_url,
                target_url,
                ops.len()
            ),
        };

        Self {
            source_url,
            target_url,
            target_title,
            actor_upn,
            note,
            started_at: now.clone(),
            finished_at: None,
            started_instant: Instant::now(),
            total_duration_ms: None,
            transaction_id: None,
            finished: false,
            final_status: None,
            steps,
            log_lines: vec![CloneLogLine {
                timestamp: now,
                level: LogLevel::Info,
                message: init_msg,
            }],
            selected_idx: 0,
            auto_scroll: true,
            exported_path: None,
            export_error: None,
        }
    }

    fn push_line(&mut self, level: LogLevel, message: String) {
        self.log_lines.push(CloneLogLine {
            timestamp: Utc::now().to_rfc3339(),
            level,
            message,
        });
    }

    /// Update step state and timeline from an incoming `ExecutionProgressEvent`.
    pub fn apply_progress_event(&mut self, ev: ExecutionProgressEvent, lang: Lang) {
        let now = Utc::now().to_rfc3339();
        match ev {
            ExecutionProgressEvent::TransactionStarted {
                transaction_id,
                total_ops,
            } => {
                self.transaction_id = Some(transaction_id);
                let msg = match lang {
                    Lang::Es => format!(
                        "Transacción SQLite #{} iniciada ({} paso(s))",
                        transaction_id, total_ops
                    ),
                    Lang::En => format!(
                        "SQLite transaction #{} started ({} step(s))",
                        transaction_id, total_ops
                    ),
                };
                self.push_line(LogLevel::Info, msg);
            }
            ExecutionProgressEvent::StepStarted {
                seq_order,
                total_ops,
                op_type,
                label,
            } => {
                let idx = seq_order.saturating_sub(1);
                if let Some(step) = self.steps.get_mut(idx) {
                    step.op_type = op_type.clone();
                    step.label = label.clone();
                    step.status = StepRunStatus::Running;
                    step.started_at = Some(now);
                }
                if self.auto_scroll && idx < self.steps.len() {
                    self.selected_idx = idx;
                }
                let msg = match lang {
                    Lang::Es => format!(
                        "[{}/{}] Ejecutando [{}]: {}",
                        seq_order, total_ops, op_type, label
                    ),
                    Lang::En => format!(
                        "[{}/{}] Executing [{}]: {}",
                        seq_order, total_ops, op_type, label
                    ),
                };
                self.push_line(LogLevel::Step, msg);
            }
            ExecutionProgressEvent::StepExecuted {
                seq_order,
                total_ops,
                succeeded,
                duration_ms,
                detail,
                error,
            } => {
                let idx = seq_order.saturating_sub(1);
                if let Some(step) = self.steps.get_mut(idx) {
                    step.exec_duration_ms = Some(duration_ms);
                    step.exec_detail = detail.clone();
                    if !succeeded {
                        step.status = StepRunStatus::Failed;
                        step.finished_at = Some(now);
                        step.error = error.clone();
                    }
                }
                if self.auto_scroll && idx < self.steps.len() {
                    self.selected_idx = idx;
                }
                if succeeded {
                    let extra = detail
                        .as_deref()
                        .map(|d| format!(" — {}", d))
                        .unwrap_or_default();
                    let msg = match lang {
                        Lang::Es => format!(
                            "[{}/{}] Operación ejecutada ({} ms){}",
                            seq_order, total_ops, duration_ms, extra
                        ),
                        Lang::En => format!(
                            "[{}/{}] Operation executed ({} ms){}",
                            seq_order, total_ops, duration_ms, extra
                        ),
                    };
                    self.push_line(LogLevel::Info, msg);
                } else {
                    let err_txt = error.unwrap_or_else(|| "Unknown error".to_string());
                    let msg = match lang {
                        Lang::Es => format!(
                            "[{}/{}] ERROR ejecutando operación ({} ms): {}",
                            seq_order, total_ops, duration_ms, err_txt
                        ),
                        Lang::En => format!(
                            "[{}/{}] ERROR executing operation ({} ms): {}",
                            seq_order, total_ops, duration_ms, err_txt
                        ),
                    };
                    self.push_line(LogLevel::Error, msg);
                }
            }
            ExecutionProgressEvent::StepVerifying {
                seq_order,
                total_ops,
            } => {
                let idx = seq_order.saturating_sub(1);
                if let Some(step) = self.steps.get_mut(idx) {
                    step.status = StepRunStatus::Verifying;
                }
                if self.auto_scroll && idx < self.steps.len() {
                    self.selected_idx = idx;
                }
                let msg = match lang {
                    Lang::Es => format!(
                        "[{}/{}] Comprobando resultado en destino...",
                        seq_order, total_ops
                    ),
                    Lang::En => format!(
                        "[{}/{}] Verifying destination state...",
                        seq_order, total_ops
                    ),
                };
                self.push_line(LogLevel::Info, msg);
            }
            ExecutionProgressEvent::StepVerified {
                seq_order,
                total_ops,
                verified,
                detail,
                duration_ms,
            } => {
                let idx = seq_order.saturating_sub(1);
                if let Some(step) = self.steps.get_mut(idx) {
                    step.verify_duration_ms = Some(duration_ms);
                    step.verification_detail = Some(detail.clone());
                    step.finished_at = Some(now);
                    step.status = if verified {
                        StepRunStatus::VerifiedOk
                    } else {
                        StepRunStatus::VerifyFailed
                    };
                }
                if self.auto_scroll && idx < self.steps.len() {
                    self.selected_idx = idx;
                }
                if verified {
                    let msg = match lang {
                        Lang::Es => format!(
                            "[{}/{}] VERIFICADO OK ({} ms): {}",
                            seq_order, total_ops, duration_ms, detail
                        ),
                        Lang::En => format!(
                            "[{}/{}] VERIFIED OK ({} ms): {}",
                            seq_order, total_ops, duration_ms, detail
                        ),
                    };
                    self.push_line(LogLevel::Ok, msg);
                } else {
                    let msg = match lang {
                        Lang::Es => format!(
                            "[{}/{}] VERIFICACIÓN FALLIDA ({} ms): {}",
                            seq_order, total_ops, duration_ms, detail
                        ),
                        Lang::En => format!(
                            "[{}/{}] VERIFICATION FAILED ({} ms): {}",
                            seq_order, total_ops, duration_ms, detail
                        ),
                    };
                    self.push_line(LogLevel::Warn, msg);
                }
            }
        }
    }

    /// Elapsed time in milliseconds (frozen at `total_duration_ms` once finished).
    pub fn elapsed_ms(&self) -> u64 {
        self.total_duration_ms
            .unwrap_or_else(|| self.started_instant.elapsed().as_millis() as u64)
    }

    /// Mark the clone execution finished using the final `ExecutionReport`.
    pub fn mark_finished(&mut self, report: &ExecutionReport, lang: Lang) {
        self.finished = true;
        self.finished_at = Some(Utc::now().to_rfc3339());
        self.total_duration_ms = report
            .total_duration_ms
            .or_else(|| Some(self.started_instant.elapsed().as_millis() as u64));
        if self.transaction_id.is_none() {
            self.transaction_id = report.transaction_id;
        }
        self.final_status = Some(report.status.clone());
        let (completed, verified_ok, verify_failed, failed, total) = self.counts();
        let dur_txt = format_duration_human(self.elapsed_ms());
        let msg = match lang {
            Lang::Es => format!(
                "Clonado finalizado [{}] (Tx #{}): {}/{} completados | {} verificados OK | {} verificación fallida | {} errores | Tiempo total: {}",
                report.status,
                self.transaction_id.unwrap_or(0),
                completed,
                total,
                verified_ok,
                verify_failed,
                failed,
                dur_txt
            ),
            Lang::En => format!(
                "Clone finished [{}] (Tx #{}): {}/{} completed | {} verified OK | {} verification failed | {} failed | Total time: {}",
                report.status,
                self.transaction_id.unwrap_or(0),
                completed,
                total,
                verified_ok,
                verify_failed,
                failed,
                dur_txt
            ),
        };
        let level = if failed > 0 {
            LogLevel::Error
        } else if verify_failed > 0 {
            LogLevel::Warn
        } else {
            LogLevel::Ok
        };
        self.push_line(level, msg);
    }

    /// Mark the clone execution aborted due to a fatal pre-flight or persistence error.
    pub fn mark_fatal_error(&mut self, err: &str, lang: Lang) {
        self.finished = true;
        self.finished_at = Some(Utc::now().to_rfc3339());
        self.total_duration_ms = Some(self.started_instant.elapsed().as_millis() as u64);
        self.final_status = Some("FAILED".to_string());
        let msg = match lang {
            Lang::Es => format!("Error fatal durante el clonado: {}", err),
            Lang::En => format!("Fatal error during cloning: {}", err),
        };
        self.push_line(LogLevel::Error, msg);
    }

    /// Return `(completed, verified_ok, verify_failed, failed, total)` step counts.
    pub fn counts(&self) -> (usize, usize, usize, usize, usize) {
        let mut completed = 0usize;
        let mut verified_ok = 0usize;
        let mut verify_failed = 0usize;
        let mut failed = 0usize;
        for s in &self.steps {
            match s.status {
                StepRunStatus::VerifiedOk => {
                    completed += 1;
                    verified_ok += 1;
                }
                StepRunStatus::VerifyFailed => {
                    completed += 1;
                    verify_failed += 1;
                }
                StepRunStatus::Failed => {
                    completed += 1;
                    failed += 1;
                }
                StepRunStatus::Pending | StepRunStatus::Running | StepRunStatus::Verifying => {}
            }
        }
        (completed, verified_ok, verify_failed, failed, self.steps.len())
    }

    /// Return the index of the currently active (`Running`/`Verifying`) or latest completed step.
    pub fn active_step_index(&self) -> Option<usize> {
        self.steps
            .iter()
            .position(|s| matches!(s.status, StepRunStatus::Running | StepRunStatus::Verifying))
            .or_else(|| self.steps.iter().rposition(|s| s.status.is_completed()))
    }

    /// Default filename suggestion when exporting the execution log from the TUI.
    pub fn default_log_filename(&self) -> String {
        format!(
            "./spoiberia-clone-{}.log",
            Local::now().format("%Y%m%d-%H%M%S")
        )
    }

    /// Format the full execution log and per-step verification report as UTF-8 text.
    pub fn format_log_text(&self, lang: Lang) -> String {
        let mut out = String::new();
        let (completed, verified_ok, verify_failed, failed, total) = self.counts();
        let status_label = self
            .final_status
            .as_deref()
            .unwrap_or(if self.finished { "FINISHED" } else { "IN_PROGRESS" });
        let tx_str = self
            .transaction_id
            .map(|id| format!("#{}", id))
            .unwrap_or_else(|| "-".to_string());

        match lang {
            Lang::Es => {
                out.push_str("================================================================================\n");
                out.push_str("SPOIberia — Log de Ejecución y Verificación de Clonado SharePoint\n");
                out.push_str("================================================================================\n");
                out.push_str(&format!("Inicio (UTC)     : {}\n", self.started_at));
                out.push_str(&format!(
                    "Fin (UTC)        : {}\n",
                    self.finished_at.as_deref().unwrap_or("-")
                ));
                let dur_ms = self.elapsed_ms();
                out.push_str(&format!(
                    "Duración Total   : {} ({} ms)\n",
                    format_duration_human(dur_ms),
                    dur_ms
                ));
                out.push_str(&format!("Estado Final     : {}\n", status_label));
                out.push_str(&format!("Transacción SQL  : {}\n", tx_str));
                out.push_str(&format!("Actor            : {}\n", self.actor_upn));
                out.push_str(&format!("Sitio Origen     : {}\n", self.source_url));
                out.push_str(&format!(
                    "Sitio Destino    : {} ({})\n",
                    self.target_url, self.target_title
                ));
                if let Some(ref note) = self.note {
                    out.push_str(&format!("Nota             : {}\n", note));
                }
                out.push_str(&format!(
                    "Resumen Pasos    : {}/{} completados | {} verificados OK | {} verificación fallida | {} errores\n",
                    completed, total, verified_ok, verify_failed, failed
                ));
                out.push_str("\n[CRONOLOGÍA DE EJECUCIÓN]\n");
            }
            Lang::En => {
                out.push_str("================================================================================\n");
                out.push_str("SPOIberia — SharePoint Clone Execution & Verification Log\n");
                out.push_str("================================================================================\n");
                out.push_str(&format!("Started (UTC)    : {}\n", self.started_at));
                out.push_str(&format!(
                    "Finished (UTC)   : {}\n",
                    self.finished_at.as_deref().unwrap_or("-")
                ));
                let dur_ms = self.elapsed_ms();
                out.push_str(&format!(
                    "Total Duration   : {} ({} ms)\n",
                    format_duration_human(dur_ms),
                    dur_ms
                ));
                out.push_str(&format!("Final Status     : {}\n", status_label));
                out.push_str(&format!("SQLite Tx        : {}\n", tx_str));
                out.push_str(&format!("Actor            : {}\n", self.actor_upn));
                out.push_str(&format!("Source Site      : {}\n", self.source_url));
                out.push_str(&format!(
                    "Target Site      : {} ({})\n",
                    self.target_url, self.target_title
                ));
                if let Some(ref note) = self.note {
                    out.push_str(&format!("Note             : {}\n", note));
                }
                out.push_str(&format!(
                    "Step Summary     : {}/{} completed | {} verified OK | {} verification failed | {} failed\n",
                    completed, total, verified_ok, verify_failed, failed
                ));
                out.push_str("\n[EXECUTION TIMELINE]\n");
            }
        }

        for line in &self.log_lines {
            out.push_str(&format!(
                "{} [{:<5}] {}\n",
                line.timestamp,
                line.level.tag(),
                line.message
            ));
        }

        out.push('\n');
        out.push_str(lang.tr("[DETALLE POR PASO]\n", "[STEP DETAILS]\n"));
        for step in &self.steps {
            let status_txt = match (step.status, lang) {
                (StepRunStatus::Pending, Lang::Es) => "PENDIENTE",
                (StepRunStatus::Pending, Lang::En) => "PENDING",
                (StepRunStatus::Running, Lang::Es) => "EJECUTANDO",
                (StepRunStatus::Running, Lang::En) => "RUNNING",
                (StepRunStatus::Verifying, Lang::Es) => "VERIFICANDO",
                (StepRunStatus::Verifying, Lang::En) => "VERIFYING",
                (StepRunStatus::VerifiedOk, Lang::Es) => "VERIFICADO_OK",
                (StepRunStatus::VerifiedOk, Lang::En) => "VERIFIED_OK",
                (StepRunStatus::VerifyFailed, Lang::Es) => "VERIFICACION_FALLIDA",
                (StepRunStatus::VerifyFailed, Lang::En) => "VERIFY_FAILED",
                (StepRunStatus::Failed, Lang::Es) => "ERROR",
                (StepRunStatus::Failed, Lang::En) => "FAILED",
            };
            let exec_ms = step
                .exec_duration_ms
                .map(|ms| format!("{}ms", ms))
                .unwrap_or_else(|| "-".to_string());
            let ver_ms = step
                .verify_duration_ms
                .map(|ms| format!("{}ms", ms))
                .unwrap_or_else(|| "-".to_string());
            out.push_str(&format!(
                "#{:03} [{}] [{}] {} (exec: {}, verify: {})\n",
                step.seq_order, status_txt, step.op_type, step.label, exec_ms, ver_ms
            ));
            if let Some(ref detail) = step.verification_detail {
                out.push_str(&format!(
                    "     {}: {}\n",
                    lang.tr("Verificación", "Verification"),
                    detail
                ));
            }
            if let Some(ref err) = step.error {
                out.push_str(&format!("     Error: {}\n", err));
            }
        }
        out
    }

    /// Write the formatted `.log` report to `path`, creating parent directories if needed.
    pub fn export_to_file(&self, path: &Path, lang: Lang) -> Result<String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let content = self.format_log_text(lang);
        fs::write(path, content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        Ok(path.display().to_string())
    }
}

/// Live status of an individual phase while planning a SharePoint site clone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanPhaseStatus {
    Pending,
    Running,
    Done,
}

/// Single phase entry displayed in `Modal::ClonePlanningProgress`.
#[derive(Debug, Clone)]
pub struct ClonePlanPhaseEntry {
    pub key: &'static str,
    pub label_es: &'static str,
    pub label_en: &'static str,
    pub status: PlanPhaseStatus,
    pub detail: Option<String>,
    pub ops_added: usize,
    pub duration_ms: Option<u64>,
}

impl ClonePlanPhaseEntry {
    pub fn label(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Es => self.label_es,
            Lang::En => self.label_en,
        }
    }
}

/// Real-time progress events emitted by `SiteClonerEngine::plan_clone_with_progress`.
#[derive(Debug, Clone)]
pub enum ClonePlanProgressEvent {
    PhaseStarted {
        key: &'static str,
        detail_es: String,
        detail_en: String,
        ops_total: usize,
        destructive_total: usize,
    },
    PhaseDetail {
        key: &'static str,
        detail_es: String,
        detail_en: String,
        ops_total: usize,
        destructive_total: usize,
    },
    PhaseCompleted {
        key: &'static str,
        detail_es: String,
        detail_en: String,
        ops_total: usize,
        destructive_total: usize,
        duration_ms: u64,
    },
}

/// Live state for the TUI clone planning progress modal.
#[derive(Debug, Clone)]
pub struct ClonePlanningState {
    pub source_url: String,
    pub target_url: String,
    pub mode: crate::models::CloneMode,
    pub export_path: Option<String>,
    pub started_instant: Instant,
    pub ops_total: usize,
    pub destructive_total: usize,
    pub phases: Vec<ClonePlanPhaseEntry>,
    pub recent_activity: Vec<String>,
    pub phase_start_ops: usize,
}

impl ClonePlanningState {
    pub fn new(cfg: &crate::models::CloneConfig, export_path: Option<String>) -> Self {
        let mut phases = vec![ClonePlanPhaseEntry {
            key: "metadata",
            label_es: "Analizando sitios origen y destino",
            label_en: "Analyzing source & target sites",
            status: PlanPhaseStatus::Pending,
            detail: None,
            ops_added: 0,
            duration_ms: None,
        }];
        if cfg.mode == crate::models::CloneMode::Destructive {
            phases.push(ClonePlanPhaseEntry {
                key: "destructive_cleanup",
                label_es: "Planificando limpieza destructiva en destino",
                label_en: "Planning destructive target cleanup",
                status: PlanPhaseStatus::Pending,
                detail: None,
                ops_added: 0,
                duration_ms: None,
            });
        }
        if cfg.include_groups || cfg.include_unique_permissions {
            phases.push(ClonePlanPhaseEntry {
                key: "roles",
                label_es: "Comparando niveles de permiso (Roles)",
                label_en: "Comparing permission levels (Roles)",
                status: PlanPhaseStatus::Pending,
                detail: None,
                ops_added: 0,
                duration_ms: None,
            });
        }
        if cfg.include_groups {
            phases.push(ClonePlanPhaseEntry {
                key: "groups",
                label_es: "Analizando grupos, miembros y SCAs",
                label_en: "Analyzing groups, members & SCAs",
                status: PlanPhaseStatus::Pending,
                detail: None,
                ops_added: 0,
                duration_ms: None,
            });
        }
        phases.push(ClonePlanPhaseEntry {
            key: "libraries",
            label_es: "Analizando bibliotecas, archivos y permisos únicos",
            label_en: "Analyzing libraries, files & unique permissions",
            status: PlanPhaseStatus::Pending,
            detail: None,
            ops_added: 0,
            duration_ms: None,
        });
        if export_path.is_some() {
            phases.push(ClonePlanPhaseEntry {
                key: "export",
                label_es: "Exportando plan de clonado a JSON",
                label_en: "Exporting clone plan to JSON",
                status: PlanPhaseStatus::Pending,
                detail: None,
                ops_added: 0,
                duration_ms: None,
            });
        }

        Self {
            source_url: cfg.source_site_url.clone(),
            target_url: cfg.target_site_url.clone(),
            mode: cfg.mode,
            export_path,
            started_instant: Instant::now(),
            ops_total: 0,
            destructive_total: 0,
            phases,
            recent_activity: Vec::new(),
            phase_start_ops: 0,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started_instant.elapsed().as_millis() as u64
    }

    pub fn completed_phases(&self) -> usize {
        self.phases
            .iter()
            .filter(|p| p.status == PlanPhaseStatus::Done)
            .count()
    }

    fn push_activity(&mut self, msg: String) {
        let now = Local::now().format("%H:%M:%S").to_string();
        self.recent_activity.push(format!("[{}] {}", now, msg));
        const MAX_LINES: usize = 24;
        if self.recent_activity.len() > MAX_LINES {
            let excess = self.recent_activity.len() - MAX_LINES;
            self.recent_activity.drain(0..excess);
        }
    }

    pub fn apply_event(&mut self, ev: ClonePlanProgressEvent, lang: Lang) {
        match ev {
            ClonePlanProgressEvent::PhaseStarted {
                key,
                detail_es,
                detail_en,
                ops_total,
                destructive_total,
            } => {
                self.ops_total = ops_total;
                self.destructive_total = destructive_total;
                self.phase_start_ops = ops_total;
                let detail = match lang {
                    Lang::Es => detail_es,
                    Lang::En => detail_en,
                };
                if let Some(p) = self.phases.iter_mut().find(|p| p.key == key) {
                    p.status = PlanPhaseStatus::Running;
                    p.detail = if detail.is_empty() {
                        None
                    } else {
                        Some(detail.clone())
                    };
                }
                if !detail.is_empty() {
                    self.push_activity(detail);
                }
            }
            ClonePlanProgressEvent::PhaseDetail {
                key,
                detail_es,
                detail_en,
                ops_total,
                destructive_total,
            } => {
                self.ops_total = ops_total;
                self.destructive_total = destructive_total;
                let detail = match lang {
                    Lang::Es => detail_es,
                    Lang::En => detail_en,
                };
                if let Some(p) = self.phases.iter_mut().find(|p| p.key == key) {
                    p.ops_added = ops_total.saturating_sub(self.phase_start_ops);
                    p.detail = if detail.is_empty() {
                        None
                    } else {
                        Some(detail.clone())
                    };
                }
                if !detail.is_empty() {
                    self.push_activity(detail);
                }
            }
            ClonePlanProgressEvent::PhaseCompleted {
                key,
                detail_es,
                detail_en,
                ops_total,
                destructive_total,
                duration_ms,
            } => {
                self.ops_total = ops_total;
                self.destructive_total = destructive_total;
                let detail = match lang {
                    Lang::Es => detail_es,
                    Lang::En => detail_en,
                };
                if let Some(p) = self.phases.iter_mut().find(|p| p.key == key) {
                    p.status = PlanPhaseStatus::Done;
                    p.ops_added = ops_total.saturating_sub(self.phase_start_ops);
                    p.duration_ms = Some(duration_ms);
                    p.detail = if detail.is_empty() {
                        None
                    } else {
                        Some(detail.clone())
                    };
                }
                if !detail.is_empty() {
                    self.push_activity(detail);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::staging::ExecutedOpSummary;

    fn sample_ops() -> Vec<StagingOp> {
        vec![
            StagingOp::CreateLibrary {
                site_url: "https://contoso.sharepoint.com/sites/Target".to_string(),
                library_title: "Planos".to_string(),
                description: "Clonada".to_string(),
            },
            StagingOp::CreateFolder {
                site_url: "https://contoso.sharepoint.com/sites/Target".to_string(),
                library_title: "Planos".to_string(),
                relative_folder_path: "01_Obra".to_string(),
            },
            StagingOp::CreateGroup {
                site_url: "https://contoso.sharepoint.com/sites/Target".to_string(),
                group_title: "Lectores Obra".to_string(),
                description: String::new(),
            },
        ]
    }

    #[test]
    fn test_clone_execution_lifecycle_counts_and_scroll() {
        let ops = sample_ops();
        let mut state = CloneExecutionState::new(
            "https://contoso.sharepoint.com/sites/Source".to_string(),
            "https://contoso.sharepoint.com/sites/Target".to_string(),
            "Target".to_string(),
            "admin@contoso.com".to_string(),
            Some("Prueba clonado".to_string()),
            &ops,
            Lang::Es,
        );
        assert_eq!(state.counts(), (0, 0, 0, 0, 3));
        assert!(state.auto_scroll);
        assert_eq!(state.selected_idx, 0);

        state.apply_progress_event(
            ExecutionProgressEvent::TransactionStarted {
                transaction_id: 42,
                total_ops: 3,
            },
            Lang::Es,
        );
        assert_eq!(state.transaction_id, Some(42));

        // Step 1 succeeds and verifies OK
        state.apply_progress_event(
            ExecutionProgressEvent::StepStarted {
                seq_order: 1,
                total_ops: 3,
                op_type: "CREATE_LIBRARY".to_string(),
                label: ops[0].label_for(Lang::Es),
            },
            Lang::Es,
        );
        assert_eq!(state.active_step_index(), Some(0));
        state.apply_progress_event(
            ExecutionProgressEvent::StepExecuted {
                seq_order: 1,
                total_ops: 3,
                succeeded: true,
                duration_ms: 120,
                detail: None,
                error: None,
            },
            Lang::Es,
        );
        state.apply_progress_event(
            ExecutionProgressEvent::StepVerifying {
                seq_order: 1,
                total_ops: 3,
            },
            Lang::Es,
        );
        state.apply_progress_event(
            ExecutionProgressEvent::StepVerified {
                seq_order: 1,
                total_ops: 3,
                verified: true,
                detail: "Biblioteca 'Planos' presente en destino".to_string(),
                duration_ms: 45,
            },
            Lang::Es,
        );

        // User disables auto_scroll manually (e.g. scrolled back to step 0)
        state.auto_scroll = false;
        state.selected_idx = 0;

        // Step 2 executes but verification fails
        state.apply_progress_event(
            ExecutionProgressEvent::StepStarted {
                seq_order: 2,
                total_ops: 3,
                op_type: "CREATE_FOLDER".to_string(),
                label: ops[1].label_for(Lang::Es),
            },
            Lang::Es,
        );
        // Should stay on user's manual selection 0
        assert_eq!(state.selected_idx, 0);
        assert_eq!(state.active_step_index(), Some(1));
        state.apply_progress_event(
            ExecutionProgressEvent::StepExecuted {
                seq_order: 2,
                total_ops: 3,
                succeeded: true,
                duration_ms: 80,
                detail: None,
                error: None,
            },
            Lang::Es,
        );
        state.apply_progress_event(
            ExecutionProgressEvent::StepVerified {
                seq_order: 2,
                total_ops: 3,
                verified: false,
                detail: "La carpeta no existe tras reintentos".to_string(),
                duration_ms: 2000,
            },
            Lang::Es,
        );

        // Step 3 fails during execution
        state.apply_progress_event(
            ExecutionProgressEvent::StepStarted {
                seq_order: 3,
                total_ops: 3,
                op_type: "CREATE_GROUP".to_string(),
                label: ops[2].label_for(Lang::Es),
            },
            Lang::Es,
        );
        state.apply_progress_event(
            ExecutionProgressEvent::StepExecuted {
                seq_order: 3,
                total_ops: 3,
                succeeded: false,
                duration_ms: 30,
                detail: None,
                error: Some("HTTP 403 Forbidden".to_string()),
            },
            Lang::Es,
        );

        assert_eq!(state.counts(), (3, 1, 1, 1, 3));

        let report = ExecutionReport {
            status: "PARTIAL".to_string(),
            dry_run: false,
            transaction_id: Some(42),
            site_url: state.target_url.clone(),
            summary: "1 ok, 1 verify failed, 1 failed".to_string(),
            total_duration_ms: Some(125_400),
            operations: vec![ExecutedOpSummary {
                op_id: Some(1),
                seq_order: 1,
                op_type: "CREATE_LIBRARY".to_string(),
                target: ops[0].label_for(Lang::Es),
                status: "APPLIED".to_string(),
                error: None,
                verified: Some(true),
                verification_detail: Some("OK".to_string()),
            }],
        };
        state.mark_finished(&report, Lang::Es);
        assert!(state.finished);
        assert_eq!(state.final_status.as_deref(), Some("PARTIAL"));

        let text_es = state.format_log_text(Lang::Es);
        assert!(text_es.contains("Log de Ejecución y Verificación de Clonado SharePoint"));
        assert!(text_es.contains("Duración Total   : 2m 05s (125400 ms)"));
        assert!(text_es.contains("Tiempo total: 2m 05s"));
        assert!(text_es.contains("[CRONOLOGÍA DE EJECUCIÓN]"));
        assert!(text_es.contains("[DETALLE POR PASO]"));
        assert!(text_es.contains("VERIFICADO_OK"));
        assert!(text_es.contains("VERIFICACION_FALLIDA"));
        assert!(text_es.contains("HTTP 403 Forbidden"));

        let text_en = state.format_log_text(Lang::En);
        assert!(text_en.contains("SharePoint Clone Execution & Verification Log"));
        assert!(text_en.contains("[EXECUTION TIMELINE]"));
        assert!(text_en.contains("[STEP DETAILS]"));
        assert!(text_en.contains("VERIFIED_OK"));
        assert!(text_en.contains("VERIFY_FAILED"));
    }

    #[test]
    fn test_clone_log_export_to_file() {
        let ops = sample_ops();
        let state = CloneExecutionState::new(
            "https://contoso.sharepoint.com/sites/Source".to_string(),
            "https://contoso.sharepoint.com/sites/Target".to_string(),
            "Target".to_string(),
            "admin@contoso.com".to_string(),
            None,
            &ops,
            Lang::En,
        );
        let dir = std::env::temp_dir().join(format!("spoiberia-clonelog-{}", std::process::id()));
        let path = dir.join("nested").join("clone-test.log");
        let saved = state.export_to_file(&path, Lang::En).unwrap();
        assert_eq!(saved, path.display().to_string());
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("SharePoint Clone Execution & Verification Log"));
        assert!(contents.contains("#001 [PENDING]"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_format_duration_human() {
        assert_eq!(format_duration_human(450), "450ms");
        assert_eq!(format_duration_human(12_340), "12.3s");
        assert_eq!(format_duration_human(125_000), "2m 05s");
        assert_eq!(format_duration_human(3_723_000), "1h 02m 03s");
    }

    #[test]
    fn test_clone_planning_state_phases_and_events() {
        use crate::models::{CloneConfig, CloneMode};

        let cfg_add = CloneConfig {
            source_site_url: "https://contoso.sharepoint.com/sites/Src".to_string(),
            target_site_url: "https://contoso.sharepoint.com/sites/Tgt".to_string(),
            libraries_filter: None,
            target_base_folder: String::new(),
            include_groups: true,
            include_files: true,
            include_unique_permissions: true,
            include_homepage: false,
            overwrite: false,
            note: None,
            mode: CloneMode::Additive,
            current_actor_upn: None,
        };
        let state_add = ClonePlanningState::new(&cfg_add, None);
        let keys_add: Vec<&str> = state_add.phases.iter().map(|p| p.key).collect();
        assert_eq!(keys_add, vec!["metadata", "roles", "groups", "libraries"]);

        let mut cfg_dest = cfg_add.clone();
        cfg_dest.mode = CloneMode::Destructive;
        let mut state_dest = ClonePlanningState::new(&cfg_dest, Some("/tmp/plan.json".to_string()));
        let keys_dest: Vec<&str> = state_dest.phases.iter().map(|p| p.key).collect();
        assert_eq!(
            keys_dest,
            vec![
                "metadata",
                "destructive_cleanup",
                "roles",
                "groups",
                "libraries",
                "export"
            ]
        );

        state_dest.apply_event(
            ClonePlanProgressEvent::PhaseStarted {
                key: "destructive_cleanup",
                detail_es: "Limpiando destino...".to_string(),
                detail_en: "Cleaning target...".to_string(),
                ops_total: 0,
                destructive_total: 0,
            },
            Lang::Es,
        );
        assert_eq!(state_dest.phases[1].status, PlanPhaseStatus::Running);

        state_dest.apply_event(
            ClonePlanProgressEvent::PhaseCompleted {
                key: "destructive_cleanup",
                detail_es: "4 operaciones destructivas encoladas".to_string(),
                detail_en: "4 destructive ops queued".to_string(),
                ops_total: 4,
                destructive_total: 4,
                duration_ms: 150,
            },
            Lang::Es,
        );
        assert_eq!(state_dest.phases[1].status, PlanPhaseStatus::Done);
        assert_eq!(state_dest.phases[1].ops_added, 4);
        assert_eq!(state_dest.phases[1].duration_ms, Some(150));
        assert_eq!(state_dest.ops_total, 4);
        assert_eq!(state_dest.destructive_total, 4);
        assert_eq!(state_dest.completed_phases(), 1);
        assert_eq!(state_dest.recent_activity.len(), 2);
    }
}
