use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

const MAX_ROTATED_LOGS: usize = 5;
const MAX_MEMORY_ENTRIES: usize = 1200;
const MAX_RPC_PAYLOAD_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogCategory {
    State,
    AcpRpc,
    Error,
    Warn,
    General,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogFilter {
    All,
    State,
    AcpRpc,
    Errors,
}

impl LogFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::State => "Estado",
            Self::AcpRpc => "ACP RPC",
            Self::Errors => "Erros",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcDirection {
    Tx,
    Rx,
    Stderr,
}

impl RpcDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::Stderr => "STDERR",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub ts_ms: i64,
    pub time_label: String,
    pub category: LogCategory,
    pub level: String,
    pub session_id: Option<Uuid>,
    pub message: String,
}

pub struct DiagnosticsHub {
    logs_dir: PathBuf,
    latest_log_path: PathBuf,
    acp_jsonl_path: PathBuf,
    copilot_version: RwLock<Option<String>>,
    entries: Mutex<VecDeque<LogEntry>>,
    text_writer: Mutex<Option<File>>,
    rpc_writer: Mutex<Option<File>>,
}

impl DiagnosticsHub {
    /// Inicializa logs portáteis em `./data/logs/`, rotacionando `ugawindow-latest.log`
    /// e mantendo os últimos 5 arquivos rotacionados.
    pub fn init(logs_dir: &Path) -> Result<Arc<Self>> {
        std::fs::create_dir_all(logs_dir)
            .with_context(|| format!("Falha ao criar diretório de logs {}", logs_dir.display()))?;

        let latest_log_path = logs_dir.join("ugawindow-latest.log");
        let acp_jsonl_path = logs_dir.join("acp-rpc-latest.jsonl");

        rotate_latest_log(logs_dir, &latest_log_path);

        let text_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&latest_log_path)
            .with_context(|| format!("Falha ao abrir {}", latest_log_path.display()))?;

        let rpc_file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&acp_jsonl_path)
            .with_context(|| format!("Falha ao abrir {}", acp_jsonl_path.display()))?;

        Ok(Arc::new(Self {
            logs_dir: logs_dir.to_path_buf(),
            latest_log_path,
            acp_jsonl_path,
            copilot_version: RwLock::new(None),
            entries: Mutex::new(VecDeque::with_capacity(MAX_MEMORY_ENTRIES)),
            text_writer: Mutex::new(Some(text_file)),
            rpc_writer: Mutex::new(Some(rpc_file)),
        }))
    }

    /// Instância em memória para testes que não precisam de diretório prévio.
    pub fn in_memory() -> Arc<Self> {
        let tmp = std::env::temp_dir().join(format!("ugawindow-mem-{}", Uuid::new_v4()));
        Self::init(&tmp).unwrap_or_else(|_| {
            Arc::new(Self {
                logs_dir: tmp.clone(),
                latest_log_path: tmp.join("ugawindow-latest.log"),
                acp_jsonl_path: tmp.join("acp-rpc-latest.jsonl"),
                copilot_version: RwLock::new(None),
                entries: Mutex::new(VecDeque::new()),
                text_writer: Mutex::new(None),
                rpc_writer: Mutex::new(None),
            })
        })
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn latest_log_path(&self) -> &Path {
        &self.latest_log_path
    }

    pub fn acp_jsonl_path(&self) -> &Path {
        &self.acp_jsonl_path
    }

    pub fn set_copilot_version(&self, version: impl Into<String>) {
        if let Ok(mut guard) = self.copilot_version.write() {
            *guard = Some(version.into());
        }
    }

    pub fn copilot_version(&self) -> Option<String> {
        self.copilot_version.read().ok().and_then(|g| g.clone())
    }

    pub fn log_state(&self, session_id: Option<Uuid>, msg: impl Into<String>) {
        self.push_entry(LogCategory::State, "STATE", session_id, msg.into());
    }

    pub fn log_warn(&self, session_id: Option<Uuid>, msg: impl Into<String>) {
        self.push_entry(LogCategory::Warn, "WARN", session_id, msg.into());
    }

    pub fn log_error(&self, session_id: Option<Uuid>, msg: impl Into<String>) {
        self.push_entry(LogCategory::Error, "ERROR", session_id, msg.into());
    }

    pub fn log_general(&self, session_id: Option<Uuid>, msg: impl Into<String>) {
        self.push_entry(LogCategory::General, "INFO", session_id, msg.into());
    }

    pub fn log_rpc(&self, dir: RpcDirection, session_id: Option<Uuid>, raw_line: &str) {
        let now = Local::now();
        let ts_ms = now.timestamp_millis();
        let time_label = now.format("%H:%M:%S%.3f").to_string();
        let payload = build_rpc_payload_value(raw_line);
        let summary = summarize_rpc_payload(dir, &payload, raw_line);

        let record = json!({
            "ts_ms": ts_ms,
            "dir": dir.as_str(),
            "session_id": session_id.map(|id| id.to_string()),
            "payload": payload,
        });

        if let Ok(line) = serde_json::to_string(&record) {
            if let Ok(mut guard) = self.rpc_writer.lock() {
                if let Some(file) = guard.as_mut() {
                    let _ = writeln!(file, "{line}");
                    let _ = file.flush();
                }
            }
        }

        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() >= MAX_MEMORY_ENTRIES {
                guard.pop_front();
            }
            guard.push_back(LogEntry {
                ts_ms,
                time_label,
                category: LogCategory::AcpRpc,
                level: dir.as_str().to_string(),
                session_id,
                message: summary,
            });
        }
    }

    pub fn snapshot_entries(&self, filter: LogFilter, session_id: Option<Uuid>) -> Vec<LogEntry> {
        let Ok(guard) = self.entries.lock() else {
            return Vec::new();
        };
        guard
            .iter()
            .filter(|e| match session_id {
                Some(sid) => e.session_id.is_none() || e.session_id == Some(sid),
                None => true,
            })
            .filter(|e| match filter {
                LogFilter::All => true,
                LogFilter::State => e.category == LogCategory::State,
                LogFilter::AcpRpc => e.category == LogCategory::AcpRpc,
                LogFilter::Errors => {
                    matches!(e.category, LogCategory::Error | LogCategory::Warn)
                }
            })
            .cloned()
            .collect()
    }

    pub fn build_diagnostic_report(
        &self,
        session_id: Option<Uuid>,
        session_status: &str,
    ) -> String {
        let version = self
            .copilot_version()
            .unwrap_or_else(|| String::from("desconhecida"));
        let sess_str = session_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| String::from("nenhuma"));

        let log_tail = read_last_lines(&self.latest_log_path, 80);
        let rpc_tail = read_last_lines(&self.acp_jsonl_path, 40);
        let crash_path = self.logs_dir.join("crash-latest.log");
        let crash_section = if crash_path.is_file() {
            let crash_tail = read_last_lines(&crash_path, 60);
            format!("\n--- Último crash registrado: crash-latest.log ---\n{crash_tail}\n")
        } else {
            String::new()
        };

        format!(
            "=== UgaWindow Diagnóstico ===\n\
            Copilot CLI: {version}\n\
            Sessão ativa: {sess_str}\n\
            Estado atual: {session_status}\n\n\
            --- Últimas 80 linhas: ugawindow-latest.log ---\n\
            {log_tail}\n\n\
            --- Últimos 40 frames: acp-rpc-latest.jsonl ---\n\
            {rpc_tail}{crash_section}\n"
        )
    }

    fn push_entry(
        &self,
        category: LogCategory,
        level: &str,
        session_id: Option<Uuid>,
        message: String,
    ) {
        let now = Local::now();
        let ts_ms = now.timestamp_millis();
        let time_label = now.format("%H:%M:%S%.3f").to_string();
        let sess_tag = session_id
            .map(|id| format!(" [{}]", &id.to_string()[..8]))
            .unwrap_or_default();
        let formatted = format!("{time_label} [{level}]{sess_tag} {message}");

        if let Ok(mut guard) = self.text_writer.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = writeln!(file, "{formatted}");
                let _ = file.flush();
            }
        }

        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() >= MAX_MEMORY_ENTRIES {
                guard.pop_front();
            }
            guard.push_back(LogEntry {
                ts_ms,
                time_label,
                category,
                level: level.to_string(),
                session_id,
                message,
            });
        }
    }
}

/// Abre a pasta `./data/logs/` no gerenciador de arquivos do SO.
pub fn open_logs_folder(logs_dir: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(logs_dir)
            .spawn()
            .context("Falha ao abrir Explorer em ./data/logs/")?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(logs_dir)
            .spawn()
            .context("Falha ao abrir pasta de logs")?;
    }
    Ok(())
}

fn rotate_latest_log(logs_dir: &Path, latest_path: &Path) {
    if let Ok(meta) = std::fs::metadata(latest_path) {
        if meta.len() > 0 {
            let stamp = Local::now().format("%Y%m%d-%H%M%S");
            let archived = logs_dir.join(format!("ugawindow-{stamp}.log"));
            let _ = std::fs::rename(latest_path, archived);
        }
    }

    if let Ok(read_dir) = std::fs::read_dir(logs_dir) {
        let mut rotated: Vec<(std::time::SystemTime, PathBuf)> = read_dir
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name()?.to_str()?;
                if name.starts_with("ugawindow-")
                    && name.ends_with(".log")
                    && name != "ugawindow-latest.log"
                {
                    let mtime = entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    Some((mtime, path))
                } else {
                    None
                }
            })
            .collect();

        rotated.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, old_path) in rotated.into_iter().skip(MAX_ROTATED_LOGS) {
            let _ = std::fs::remove_file(old_path);
        }
    }
}

fn build_rpc_payload_value(raw_line: &str) -> Value {
    if raw_line.len() <= MAX_RPC_PAYLOAD_BYTES {
        return serde_json::from_str::<Value>(raw_line)
            .unwrap_or_else(|_| Value::String(raw_line.to_string()));
    }

    let parsed = serde_json::from_str::<Value>(raw_line).ok();
    let method = parsed
        .as_ref()
        .and_then(|v| v.get("method"))
        .cloned()
        .unwrap_or(Value::Null);
    let id = parsed
        .as_ref()
        .and_then(|v| v.get("id"))
        .cloned()
        .unwrap_or(Value::Null);
    let stop_reason = parsed
        .as_ref()
        .and_then(|v| v.get("result"))
        .and_then(|r| r.get("stopReason"))
        .cloned()
        .unwrap_or(Value::Null);
    let error = parsed
        .as_ref()
        .and_then(|v| v.get("error"))
        .cloned()
        .unwrap_or(Value::Null);
    let preview: String = raw_line.chars().take(2048).collect();

    json!({
        "truncated": true,
        "original_bytes": raw_line.len(),
        "id": id,
        "method": method,
        "stopReason": stop_reason,
        "error": error,
        "preview": preview,
    })
}

fn summarize_rpc_payload(dir: RpcDirection, payload: &Value, raw_line: &str) -> String {
    if dir == RpcDirection::Stderr {
        let preview: String = raw_line.chars().take(240).collect();
        return format!("STDERR: {preview}");
    }
    let method = payload
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("-");
    let id = payload
        .get("id")
        .map(|v| v.to_string())
        .unwrap_or_else(|| String::from("-"));
    let update_kind = payload
        .get("params")
        .and_then(|p| p.get("update"))
        .and_then(|u| u.get("sessionUpdate"))
        .and_then(Value::as_str);
    let stop_reason = payload
        .get("result")
        .and_then(|r| r.get("stopReason"))
        .or_else(|| payload.get("stopReason"))
        .and_then(Value::as_str);
    let event_type = payload
        .get("params")
        .and_then(|p| p.get("type"))
        .and_then(Value::as_str);

    if let Some(uk) = update_kind {
        format!("{} id={id} method={method} update={uk}", dir.as_str())
    } else if let Some(et) = event_type {
        format!("{} id={id} method={method} type={et}", dir.as_str())
    } else if let Some(sr) = stop_reason {
        format!("{} id={id} stopReason={sr}", dir.as_str())
    } else {
        format!("{} id={id} method={method}", dir.as_str())
    }
}

fn read_last_lines(path: &Path, max_lines: usize) -> String {
    let Ok(content) = std::fs::read_to_string(path) else {
        return String::from("(arquivo ainda vazio)");
    };
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return String::from("(vazio)");
    }
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn rotates_logs_keeping_last_five_and_truncates_large_rpc_payload() {
        let tmp = TempDir::new().expect("temp");
        let logs_dir = tmp.path();

        for i in 0..7 {
            let latest = logs_dir.join("ugawindow-latest.log");
            std::fs::write(&latest, format!("old run {i}\n")).expect("write");
            let archived = logs_dir.join(format!("ugawindow-20260101-00000{i}.log"));
            std::fs::write(&archived, format!("archived {i}\n")).expect("write arch");
        }

        let hub = DiagnosticsHub::init(logs_dir).expect("init");
        let rotated_count = std::fs::read_dir(logs_dir)
            .expect("readdir")
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with("ugawindow-") && n.ends_with(".log") && n != "ugawindow-latest.log"
            })
            .count();
        assert!(rotated_count <= MAX_ROTATED_LOGS);

        let huge_text = "x".repeat(20_000);
        let raw_rpc = serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "id": 42,
            "method": "session/prompt",
            "result": { "stopReason": "end_turn" },
            "blob": huge_text
        }))
        .expect("json");
        hub.log_rpc(RpcDirection::Rx, None, &raw_rpc);

        let jsonl = std::fs::read_to_string(hub.acp_jsonl_path()).expect("read jsonl");
        assert!(jsonl.contains("\"truncated\":true"));
        assert!(jsonl.contains("\"stopReason\":\"end_turn\""));
        assert!(jsonl.contains("\"id\":42"));
    }
}
