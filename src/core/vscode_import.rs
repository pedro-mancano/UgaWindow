use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::core::models::{
    ActivityKind, ActivityStatus, AgentActivity, AssistantBlock, ChatMessage, ContextTier,
    DiffSummary, EffortLevel, MessageRole, PermissionMode, PlanChecklist, Project, Session,
    SessionStatus, SessionUsage,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportSource {
    VsCode,
    VsCodeInsiders,
    CopilotCli,
}

impl ImportSource {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::VsCode => "vscode",
            Self::VsCodeInsiders => "vscode-insiders",
            Self::CopilotCli => "copilot-cli",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::VsCode => "VS Code",
            Self::VsCodeInsiders => "VS Code Insiders",
            Self::CopilotCli => "Copilot CLI",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportableSessionPreview {
    pub external_id: String,
    pub source: ImportSource,
    pub title: String,
    pub workspace_path: Option<String>,
    pub workspace_label: String,
    pub message_count: usize,
    pub updated_at: DateTime<Utc>,
    pub already_imported: bool,
}

#[derive(Debug, Clone)]
pub struct ScanRoot {
    pub source: ImportSource,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
struct ParsedCandidate {
    preview: ImportableSessionPreview,
    raw_session_id: String,
    created_at: DateTime<Utc>,
    messages: Vec<ChatMessage>,
    model_id: Option<String>,
}

pub fn default_scan_roots() -> Vec<ScanRoot> {
    let mut roots = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let base = PathBuf::from(appdata);
            roots.push(ScanRoot {
                source: ImportSource::VsCode,
                path: base.join("Code").join("User"),
            });
            roots.push(ScanRoot {
                source: ImportSource::VsCodeInsiders,
                path: base.join("Code - Insiders").join("User"),
            });
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            roots.push(ScanRoot {
                source: ImportSource::CopilotCli,
                path: PathBuf::from(profile).join(".copilot").join("session-state"),
            });
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let home = std::env::var("HOME").ok().map(PathBuf::from);
        let config_dir = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".config")));

        if let Some(cfg) = config_dir {
            roots.push(ScanRoot {
                source: ImportSource::VsCode,
                path: cfg.join("Code").join("User"),
            });
            roots.push(ScanRoot {
                source: ImportSource::VsCodeInsiders,
                path: cfg.join("Code - Insiders").join("User"),
            });
        }
        if let Some(h) = home {
            roots.push(ScanRoot {
                source: ImportSource::CopilotCli,
                path: h.join(".copilot").join("session-state"),
            });
        }
    }

    roots
}

/// Escaneia sessões existentes do VS Code / VS Code Insiders / Copilot CLI nos locais padrão.
pub fn scan_importable_sessions(existing: &[Session]) -> Vec<ImportableSessionPreview> {
    let roots = default_scan_roots();
    scan_importable_from_roots(&roots, existing)
}

pub fn scan_importable_from_roots(
    roots: &[ScanRoot],
    existing: &[Session],
) -> Vec<ImportableSessionPreview> {
    let candidates = collect_candidates_from_roots(roots, existing);
    candidates.into_iter().map(|c| c.preview).collect()
}

/// Importa as sessões escolhidas por `external_ids`, criando projetos locais ausentes quando aplicável.
/// Retorna `(novos_projetos, sessoes_importadas, quantidade_ignorada)`.
pub fn import_sessions_by_ids(
    external_ids: &[String],
    existing_sessions: &[Session],
    existing_projects: &[Project],
) -> (Vec<Project>, Vec<Session>, usize) {
    let roots = default_scan_roots();
    import_from_roots(&roots, external_ids, existing_sessions, existing_projects)
}

pub fn import_from_roots(
    roots: &[ScanRoot],
    external_ids: &[String],
    existing_sessions: &[Session],
    existing_projects: &[Project],
) -> (Vec<Project>, Vec<Session>, usize) {
    let wanted: HashSet<&str> = external_ids.iter().map(String::as_str).collect();
    if wanted.is_empty() {
        return (Vec::new(), Vec::new(), 0);
    }

    let candidates = collect_candidates_from_roots(roots, existing_sessions);
    let mut created_projects: Vec<Project> = Vec::new();
    let mut imported_sessions: Vec<Session> = Vec::new();
    let mut skipped_count = 0usize;

    for candidate in candidates {
        if !wanted.contains(candidate.preview.external_id.as_str()) {
            continue;
        }
        if candidate.preview.already_imported {
            skipped_count += 1;
            continue;
        }

        let (project_id, working_dir) = resolve_project_for_workspace(
            candidate.preview.workspace_path.as_deref(),
            existing_projects,
            &mut created_projects,
        );

        let selected_model_id = candidate
            .model_id
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| String::from("auto"));

        let session = Session {
            id: Uuid::new_v4(),
            project_id,
            title: candidate.preview.title,
            working_dir,
            is_worktree: false,
            worktree_branch: None,
            status: SessionStatus::Idle,
            permission_mode: PermissionMode::Manual,
            agent_mode: String::from("Agent"),
            selected_model_id,
            selected_effort: EffortLevel::Standard,
            selected_context: ContextTier::Default,
            created_at: candidate.created_at,
            updated_at: candidate.preview.updated_at,
            messages: candidate.messages,
            diff_summary: DiffSummary::default(),
            archived: false,
            remote_session_id: None,
            session_allowed_tools: Vec::new(),
            usage: SessionUsage::default(),
            plan: PlanChecklist::default(),
            source_external_id: Some(candidate.preview.external_id),
        };
        let _ = &candidate.raw_session_id;
        imported_sessions.push(session);
    }

    (created_projects, imported_sessions, skipped_count)
}

fn resolve_project_for_workspace(
    workspace_path: Option<&str>,
    existing_projects: &[Project],
    created_projects: &mut Vec<Project>,
) -> (Uuid, PathBuf) {
    let Some(raw_path) = workspace_path else {
        return (Uuid::nil(), PathBuf::new());
    };
    let candidate_path = PathBuf::from(raw_path);
    if !candidate_path.exists() || !candidate_path.is_dir() {
        return (Uuid::nil(), PathBuf::new());
    }

    if let Some(found) = existing_projects
        .iter()
        .chain(created_projects.iter())
        .find(|p| paths_equal(&p.root_path, &candidate_path))
    {
        return (found.id, found.root_path.clone());
    }

    let name = candidate_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| String::from("Projeto importado"));

    let proj = Project {
        id: Uuid::new_v4(),
        name,
        root_path: candidate_path.clone(),
        created_at: Utc::now(),
        expanded: false,
    };
    let proj_id = proj.id;
    created_projects.push(proj);
    (proj_id, candidate_path)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        a.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
    }
    #[cfg(not(target_os = "windows"))]
    {
        a == b
    }
}

fn build_existing_external_sets(existing: &[Session]) -> (HashSet<String>, HashSet<String>) {
    let mut ext_ids = HashSet::new();
    let mut remote_ids = HashSet::new();
    for s in existing {
        if let Some(ext) = &s.source_external_id {
            if !ext.is_empty() {
                ext_ids.insert(ext.clone());
            }
        }
        if let Some(rem) = &s.remote_session_id {
            if !rem.is_empty() {
                remote_ids.insert(rem.clone());
            }
        }
    }
    (ext_ids, remote_ids)
}

fn collect_candidates_from_roots(
    roots: &[ScanRoot],
    existing: &[Session],
) -> Vec<ParsedCandidate> {
    let (existing_ext_ids, existing_remote_ids) = build_existing_external_sets(existing);
    let mut by_external_id: HashMap<String, ParsedCandidate> = HashMap::new();

    for root in roots {
        if !root.path.exists() {
            continue;
        }
        match root.source {
            ImportSource::VsCode | ImportSource::VsCodeInsiders => {
                collect_vscode_root(
                    root.source,
                    &root.path,
                    &existing_ext_ids,
                    &mut by_external_id,
                );
            }
            ImportSource::CopilotCli => {
                collect_copilot_cli_root(
                    &root.path,
                    &existing_ext_ids,
                    &existing_remote_ids,
                    &mut by_external_id,
                );
            }
        }
    }

    let mut list: Vec<ParsedCandidate> = by_external_id.into_values().collect();
    list.sort_by_key(|a| std::cmp::Reverse(a.preview.updated_at));
    list
}

fn collect_vscode_root(
    source: ImportSource,
    user_dir: &Path,
    existing_ext_ids: &HashSet<String>,
    out: &mut HashMap<String, ParsedCandidate>,
) {
    let ws_storage = user_dir.join("workspaceStorage");
    if let Ok(entries) = std::fs::read_dir(&ws_storage) {
        for entry in entries.flatten() {
            let ws_dir = entry.path();
            if !ws_dir.is_dir() {
                continue;
            }
            let chat_dir = ws_dir.join("chatSessions");
            if !chat_dir.is_dir() {
                continue;
            }
            let (ws_path, ws_label) = read_vscode_workspace_info(&ws_dir.join("workspace.json"));
            scan_vscode_chat_dir(
                source,
                &chat_dir,
                ws_path.as_deref(),
                &ws_label,
                existing_ext_ids,
                out,
            );
        }
    }

    let empty_dir = user_dir
        .join("globalStorage")
        .join("emptyWindowChatSessions");
    if empty_dir.is_dir() {
        scan_vscode_chat_dir(
            source,
            &empty_dir,
            None,
            "Chat livre (sem pasta)",
            existing_ext_ids,
            out,
        );
    }
}

fn scan_vscode_chat_dir(
    source: ImportSource,
    chat_dir: &Path,
    workspace_path: Option<&str>,
    workspace_label: &str,
    existing_ext_ids: &HashSet<String>,
    out: &mut HashMap<String, ParsedCandidate>,
) {
    let Ok(entries) = std::fs::read_dir(chat_dir) else {
        return;
    };

    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    // Processa `.jsonl` antes de `.json` caso ambos existam para o mesmo sessionId;
    // mantém o que tiver mais mensagens ou timestamp mais recente.
    files.sort_by(|a, b| {
        let a_jsonl = a.extension().and_then(|e| e.to_str()) == Some("jsonl");
        let b_jsonl = b.extension().and_then(|e| e.to_str()) == Some("jsonl");
        b_jsonl.cmp(&a_jsonl).then_with(|| a.cmp(b))
    });

    for path in files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let parsed = match ext.as_deref() {
            Some("jsonl") => parse_vscode_jsonl_file(&path),
            Some("json") => parse_vscode_json_file(&path),
            _ => None,
        };
        let Some(root_val) = parsed else {
            continue;
        };

        let Some(mut candidate) = build_vscode_candidate(
            source,
            &path,
            &root_val,
            workspace_path,
            workspace_label,
            existing_ext_ids,
        ) else {
            continue;
        };

        let key = candidate.preview.external_id.clone();
        match out.get(&key) {
            Some(prev)
                if prev.preview.message_count > candidate.preview.message_count
                    || (prev.preview.message_count == candidate.preview.message_count
                        && prev.preview.updated_at >= candidate.preview.updated_at) => {}
            _ => {
                // Se já existia versão com workspace_path e a nova não tem, preserva.
                if let Some(prev) = out.get(&key) {
                    if candidate.preview.workspace_path.is_none()
                        && prev.preview.workspace_path.is_some()
                    {
                        candidate.preview.workspace_path = prev.preview.workspace_path.clone();
                        candidate.preview.workspace_label = prev.preview.workspace_label.clone();
                    }
                }
                out.insert(key, candidate);
            }
        }
    }
}

fn read_vscode_workspace_info(ws_json: &Path) -> (Option<String>, String) {
    let Ok(raw) = std::fs::read_to_string(ws_json) else {
        return (None, String::from("Workspace desconhecido"));
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return (None, String::from("Workspace desconhecido"));
    };

    if let Some(folder_uri) = val.get("folder").and_then(|v| v.as_str()) {
        return decode_vscode_uri_to_path(folder_uri);
    }
    if let Some(ws_uri) = val.get("workspace").and_then(|v| v.as_str()) {
        let (path_opt, label) = decode_vscode_uri_to_path(ws_uri);
        if let Some(p) = path_opt {
            let pb = PathBuf::from(&p);
            if pb.extension().and_then(|e| e.to_str()) == Some("code-workspace") {
                if let Some(parent) = pb.parent() {
                    let parent_str = parent.to_string_lossy().to_string();
                    let folder_name = parent
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&label)
                        .to_string();
                    return (Some(parent_str), folder_name);
                }
            }
            return (Some(p), label);
        }
        return (None, label);
    }
    (None, String::from("Chat livre"))
}

pub fn decode_vscode_uri_to_path(uri: &str) -> (Option<String>, String) {
    let trimmed = uri.trim();
    if let Some(rest) = trimmed.strip_prefix("file:///") {
        let decoded = percent_decode_lossy(rest);
        #[cfg(target_os = "windows")]
        let native = decoded.replace('/', "\\");
        #[cfg(not(target_os = "windows"))]
        let native = format!("/{}", decoded);

        let label = Path::new(&native)
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| native.clone());
        return (Some(native), label);
    }

    if trimmed.starts_with("vscode-remote://") {
        let last_seg = trimmed
            .rsplit('/')
            .next()
            .map(percent_decode_lossy)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| String::from("Remoto"));
        return (None, format!("Remoto: {last_seg}"));
    }

    (None, trimmed.to_string())
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_vscode_json_file(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<Value>(&raw).ok()
}

/// Reconstrói o objeto de sessão do formato incremental JSONL usado nas versões recentes do VS Code.
/// - `kind: 0`: estado inicial `v`
/// - `kind: 1`: set em path `k` com valor `v`
/// - `kind: 2`: splice/append em array no path `k` (com índice opcional `i`)
/// - `kind: 3`: delete em path `k`
pub fn parse_vscode_jsonl_str(content: &str) -> Option<Value> {
    let mut root = Value::Null;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(patch) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let kind = patch.get("kind").and_then(|v| v.as_u64()).unwrap_or(99);
        match kind {
            0 => {
                if let Some(v) = patch.get("v") {
                    root = v.clone();
                }
            }
            1 => {
                if let (Some(k), Some(v)) =
                    (patch.get("k").and_then(|x| x.as_array()), patch.get("v"))
                {
                    apply_jsonl_set(&mut root, k, v.clone());
                }
            }
            2 => {
                if let (Some(k), Some(v)) =
                    (patch.get("k").and_then(|x| x.as_array()), patch.get("v"))
                {
                    let idx = patch.get("i").and_then(|x| x.as_u64()).map(|n| n as usize);
                    apply_jsonl_splice(&mut root, k, v, idx);
                }
            }
            3 => {
                if let Some(k) = patch.get("k").and_then(|x| x.as_array()) {
                    apply_jsonl_delete(&mut root, k);
                }
            }
            _ => {}
        }
    }
    if root.is_object() {
        Some(root)
    } else {
        None
    }
}

fn parse_vscode_jsonl_file(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_vscode_jsonl_str(&raw)
}

fn navigate_mut<'a>(mut cur: &'a mut Value, path: &[Value], create_missing: bool) -> Option<&'a mut Value> {
    for key in path {
        if let Some(s) = key.as_str() {
            match cur {
                Value::Object(map) => {
                    if !map.contains_key(s) {
                        if !create_missing {
                            return None;
                        }
                        map.insert(s.to_string(), Value::Object(serde_json::Map::new()));
                    }
                    cur = map.get_mut(s)?;
                }
                Value::Array(arr) => {
                    let idx = s.parse::<usize>().ok()?;
                    if idx >= arr.len() {
                        return None;
                    }
                    cur = arr.get_mut(idx)?;
                }
                _ => return None,
            }
        } else {
            let idx_u64 = key.as_u64()?;
            let idx = idx_u64 as usize;
            if let Value::Array(arr) = cur {
                if idx >= arr.len() {
                    return None;
                }
                cur = arr.get_mut(idx)?;
            } else {
                return None;
            }
        }
    }
    Some(cur)
}

fn apply_jsonl_set(root: &mut Value, path: &[Value], value: Value) {
    if path.is_empty() {
        *root = value;
        return;
    }
    let Some((last, prefix)) = path.split_last() else {
        return;
    };
    let Some(parent) = navigate_mut(root, prefix, true) else {
        return;
    };
    if let Some(s) = last.as_str() {
        match parent {
            Value::Object(map) => {
                map.insert(s.to_string(), value);
            }
            Value::Array(arr) => {
                if let Ok(idx) = s.parse::<usize>() {
                    if idx < arr.len() {
                        arr[idx] = value;
                    } else if idx == arr.len() {
                        arr.push(value);
                    }
                }
            }
            _ => {}
        }
    } else if let Some(idx_u64) = last.as_u64() {
        let idx = idx_u64 as usize;
        if let Value::Array(arr) = parent {
            if idx < arr.len() {
                arr[idx] = value;
            } else if idx == arr.len() {
                arr.push(value);
            }
        }
    }
}

fn apply_jsonl_splice(root: &mut Value, path: &[Value], value: &Value, index: Option<usize>) {
    let Some(target) = navigate_mut(root, path, true) else {
        return;
    };
    if !target.is_array() {
        *target = Value::Array(Vec::new());
    }
    let Some(arr) = target.as_array_mut() else {
        return;
    };
    let items: Vec<Value> = match value {
        Value::Array(v) => v.clone(),
        other => vec![other.clone()],
    };
    match index {
        Some(idx) if idx <= arr.len() => {
            arr.truncate(idx);
            arr.extend(items);
        }
        _ => {
            arr.extend(items);
        }
    }
}

fn apply_jsonl_delete(root: &mut Value, path: &[Value]) {
    let Some((last, prefix)) = path.split_last() else {
        return;
    };
    let Some(parent) = navigate_mut(root, prefix, false) else {
        return;
    };
    if let Some(s) = last.as_str() {
        if let Value::Object(map) = parent {
            map.remove(s);
        }
    } else if let Some(idx_u64) = last.as_u64() {
        let idx = idx_u64 as usize;
        if let Value::Array(arr) = parent {
            if idx < arr.len() {
                arr.remove(idx);
            }
        }
    }
}

fn build_vscode_candidate(
    source: ImportSource,
    file_path: &Path,
    root: &Value,
    workspace_path: Option<&str>,
    workspace_label: &str,
    existing_ext_ids: &HashSet<String>,
) -> Option<ParsedCandidate> {
    let raw_session_id = root
        .get("sessionId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            file_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(ToString::to_string)
        })?;

    let requests = root.get("requests").and_then(|v| v.as_array())?;
    let mut messages: Vec<ChatMessage> = Vec::new();
    let mut first_user_prompt: Option<String> = None;
    let mut detected_model: Option<String> = root
        .get("modelId")
        .and_then(|v| v.as_str())
        .map(normalize_vscode_model_id);
    let mut latest_ts: Option<DateTime<Utc>> = None;

    for req in requests {
        let user_text = extract_vscode_request_text(req);
        let req_ts = req
            .get("timestamp")
            .and_then(parse_timestamp_value)
            .unwrap_or_else(|| file_modified_utc(file_path));
        latest_ts = Some(latest_ts.map_or(req_ts, |prev| prev.max(req_ts)));

        let req_model = req
            .get("modelId")
            .and_then(|v| v.as_str())
            .map(normalize_vscode_model_id);
        if detected_model.is_none() {
            detected_model = req_model.clone();
        }

        if let Some(ref text) = user_text {
            if first_user_prompt.is_none() {
                first_user_prompt = Some(text.clone());
            }
            messages.push(ChatMessage {
                id: Uuid::new_v4(),
                role: MessageRole::User,
                content: text.clone(),
                attachments: Vec::new(),
                timestamp: req_ts,
                streaming: false,
                model_label: None,
                activities: Vec::new(),
                blocks: Vec::new(),
                telemetry: None,
                checkpoint_id: None,
            });
        }

        if let Some((assistant_content, activities, blocks)) = extract_vscode_response_parts(req) {
            if !assistant_content.trim().is_empty() || !activities.is_empty() {
                messages.push(ChatMessage {
                    id: Uuid::new_v4(),
                    role: MessageRole::Assistant,
                    content: assistant_content,
                    attachments: Vec::new(),
                    timestamp: req_ts,
                    streaming: false,
                    model_label: req_model.or_else(|| detected_model.clone()),
                    activities,
                    blocks,
                    telemetry: None,
                    checkpoint_id: None,
                });
            }
        }
    }

    if messages.is_empty() {
        return None;
    }

    let created_at = root
        .get("creationDate")
        .and_then(parse_timestamp_value)
        .unwrap_or_else(|| file_modified_utc(file_path));

    let updated_at = root
        .get("lastMessageDate")
        .and_then(parse_timestamp_value)
        .or(latest_ts)
        .unwrap_or_else(|| file_modified_utc(file_path));

    let title = root
        .get("customTitle")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, 72))
        .or_else(|| {
            first_user_prompt
                .as_deref()
                .map(|s| s.lines().next().unwrap_or(s).trim())
                .filter(|s| !s.is_empty())
                .map(|s| truncate_chars(s, 64))
        })
        .unwrap_or_else(|| String::from("Chat importado (VS Code)"));

    let external_id = format!("{}:{raw_session_id}", source.prefix());
    let already_imported = existing_ext_ids.contains(&external_id);

    Some(ParsedCandidate {
        preview: ImportableSessionPreview {
            external_id,
            source,
            title,
            workspace_path: workspace_path.map(ToString::to_string),
            workspace_label: workspace_label.to_string(),
            message_count: messages.len(),
            updated_at,
            already_imported,
        },
        raw_session_id,
        created_at,
        messages,
        model_id: detected_model,
    })
}

fn normalize_vscode_model_id(raw: &str) -> String {
    raw.strip_prefix("copilot/")
        .unwrap_or(raw)
        .trim()
        .to_string()
}

fn extract_vscode_request_text(req: &Value) -> Option<String> {
    let msg = req.get("message")?;
    let text = msg
        .get("text")
        .and_then(|v| v.as_str())
        .or_else(|| msg.as_str())?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn extract_vscode_response_parts(
    req: &Value,
) -> Option<(String, Vec<AgentActivity>, Vec<AssistantBlock>)> {
    let parts = req.get("response").and_then(|v| v.as_array())?;
    let mut full_content = String::new();
    let mut all_activities: Vec<AgentActivity> = Vec::new();
    let mut blocks: Vec<AssistantBlock> = Vec::new();

    for part in parts {
        let kind = part.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "thinking" => {
                let thought = extract_markdown_str(part.get("value")).unwrap_or_default();
                let trimmed = thought.trim();
                if !trimmed.is_empty() {
                    let act = AgentActivity {
                        id: Uuid::new_v4().to_string(),
                        kind: ActivityKind::Thinking,
                        title: String::from("Raciocínio"),
                        detail: truncate_chars(trimmed, 120),
                        status: ActivityStatus::Completed,
                        approval_status: None,
                        file_path: None,
                        additions: 0,
                        deletions: 0,
                        output_preview: trimmed.to_string(),
                        collapsed: true,
                        started_at: Utc::now(),
                    };
                    push_activity_block(&mut blocks, &mut all_activities, act);
                }
            }
            "toolInvocationSerialized" => {
                let msg = part
                    .get("invocationMessage")
                    .and_then(|v| v.as_str().map(ToString::to_string).or_else(|| extract_markdown_str(Some(v))))
                    .or_else(|| part.get("pastTenseMessage").and_then(|v| v.as_str().map(ToString::to_string).or_else(|| extract_markdown_str(Some(v)))))
                    .unwrap_or_default();
                let tool_id = part
                    .get("toolId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tool");
                let title = if msg.trim().is_empty() {
                    tool_id.to_string()
                } else {
                    truncate_chars(msg.trim(), 100)
                };
                let act_kind = classify_vscode_tool(tool_id, &title);
                let act = AgentActivity {
                    id: Uuid::new_v4().to_string(),
                    kind: act_kind,
                    title,
                    detail: tool_id.to_string(),
                    status: ActivityStatus::Completed,
                    approval_status: None,
                    file_path: None,
                    additions: 0,
                    deletions: 0,
                    output_preview: String::new(),
                    collapsed: true,
                    started_at: Utc::now(),
                };
                push_activity_block(&mut blocks, &mut all_activities, act);
            }
            "textEditGroup" => {
                let uri_str = part
                    .get("uri")
                    .and_then(|u| {
                        u.get("fsPath")
                            .or_else(|| u.get("path"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("arquivo");
                let act = AgentActivity {
                    id: Uuid::new_v4().to_string(),
                    kind: ActivityKind::EditFile,
                    title: format!("Edição: {uri_str}"),
                    detail: uri_str.to_string(),
                    status: ActivityStatus::Completed,
                    approval_status: None,
                    file_path: Some(PathBuf::from(uri_str)),
                    additions: 0,
                    deletions: 0,
                    output_preview: String::new(),
                    collapsed: true,
                    started_at: Utc::now(),
                };
                push_activity_block(&mut blocks, &mut all_activities, act);
            }
            "" | "markdownContent" | "markdownVuln" => {
                let txt = extract_markdown_str(part.get("value"))
                    .or_else(|| extract_markdown_str(part.get("content")))
                    .unwrap_or_default();
                if !txt.is_empty() {
                    full_content.push_str(&txt);
                    push_text_block(&mut blocks, &txt);
                }
            }
            // Ignora `prepareToolInvocation`, `progressTask`, `confirmation`, etc. sem texto útil
            _ => {}
        }
    }

    Some((full_content, all_activities, blocks))
}

fn extract_markdown_str(val: Option<&Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(s) = v.get("value").and_then(|inner| inner.as_str()) {
        return Some(s.to_string());
    }
    None
}

fn classify_vscode_tool(tool_id: &str, title: &str) -> ActivityKind {
    let lower = format!("{} {}", tool_id, title).to_ascii_lowercase();
    if lower.contains("terminal") || lower.contains("run_in_terminal") || lower.contains("shell") {
        ActivityKind::RunCommand
    } else if lower.contains("read_file") || lower.contains("readfile") || lower.contains("lendo") {
        ActivityKind::ReadFile
    } else if lower.contains("search") || lower.contains("grep") || lower.contains("find") {
        ActivityKind::Search
    } else if lower.contains("edit") || lower.contains("replace") || lower.contains("create_file") {
        ActivityKind::EditFile
    } else {
        ActivityKind::McpCall
    }
}

fn push_activity_block(
    blocks: &mut Vec<AssistantBlock>,
    all_activities: &mut Vec<AgentActivity>,
    activity: AgentActivity,
) {
    all_activities.push(activity.clone());
    if let Some(AssistantBlock::Activities(list)) = blocks.last_mut() {
        list.push(activity);
    } else {
        blocks.push(AssistantBlock::Activities(vec![activity]));
    }
}

fn push_text_block(blocks: &mut Vec<AssistantBlock>, text: &str) {
    if let Some(AssistantBlock::Text(buf)) = blocks.last_mut() {
        buf.push_str(text);
    } else {
        blocks.push(AssistantBlock::Text(text.to_string()));
    }
}

fn collect_copilot_cli_root(
    session_state_dir: &Path,
    existing_ext_ids: &HashSet<String>,
    existing_remote_ids: &HashSet<String>,
    out: &mut HashMap<String, ParsedCandidate>,
) {
    let Ok(entries) = std::fs::read_dir(session_state_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let events_path = dir.join("events.jsonl");
        if !events_path.is_file() {
            continue;
        }
        let Some(candidate) = parse_copilot_cli_dir(
            &dir,
            &events_path,
            existing_ext_ids,
            existing_remote_ids,
        ) else {
            continue;
        };
        out.insert(candidate.preview.external_id.clone(), candidate);
    }
}

fn parse_copilot_cli_dir(
    dir: &Path,
    events_path: &Path,
    existing_ext_ids: &HashSet<String>,
    existing_remote_ids: &HashSet<String>,
) -> Option<ParsedCandidate> {
    let yaml_meta = read_simple_yaml_map(&dir.join("workspace.yaml"));
    let raw_id = yaml_meta
        .get("id")
        .cloned()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            dir.file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
        })?;

    let raw_events = std::fs::read_to_string(events_path).ok()?;
    let mut messages: Vec<ChatMessage> = Vec::new();
    let mut first_user_prompt: Option<String> = None;
    let mut latest_ts: Option<DateTime<Utc>> = None;

    for line in raw_events.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let ev_type = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let ts = ev
            .get("timestamp")
            .and_then(parse_timestamp_value)
            .unwrap_or_else(|| file_modified_utc(events_path));
        latest_ts = Some(latest_ts.map_or(ts, |prev| prev.max(ts)));

        match ev_type {
            "user.message" => {
                let text = ev
                    .get("data")
                    .and_then(|d| {
                        d.get("content")
                            .or_else(|| d.get("transformedContent"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    if first_user_prompt.is_none() {
                        first_user_prompt = Some(text.clone());
                    }
                    messages.push(ChatMessage {
                        id: Uuid::new_v4(),
                        role: MessageRole::User,
                        content: text,
                        attachments: Vec::new(),
                        timestamp: ts,
                        streaming: false,
                        model_label: None,
                        activities: Vec::new(),
                        blocks: Vec::new(),
                        telemetry: None,
                        checkpoint_id: None,
                    });
                }
            }
            "assistant.message" => {
                let data = ev.get("data");
                let text = data
                    .and_then(|d| d.get("content").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .to_string();
                let reasoning = data
                    .and_then(|d| d.get("reasoningText").and_then(|v| v.as_str()))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);

                let mut activities = Vec::new();
                let mut blocks = Vec::new();
                if let Some(thought) = reasoning {
                    let act = AgentActivity {
                        id: Uuid::new_v4().to_string(),
                        kind: ActivityKind::Thinking,
                        title: String::from("Raciocínio"),
                        detail: truncate_chars(&thought, 120),
                        status: ActivityStatus::Completed,
                        approval_status: None,
                        file_path: None,
                        additions: 0,
                        deletions: 0,
                        output_preview: thought,
                        collapsed: true,
                        started_at: ts,
                    };
                    push_activity_block(&mut blocks, &mut activities, act);
                }
                if !text.trim().is_empty() {
                    push_text_block(&mut blocks, &text);
                }
                if !text.trim().is_empty() || !activities.is_empty() {
                    messages.push(ChatMessage {
                        id: Uuid::new_v4(),
                        role: MessageRole::Assistant,
                        content: text,
                        attachments: Vec::new(),
                        timestamp: ts,
                        streaming: false,
                        model_label: None,
                        activities,
                        blocks,
                        telemetry: None,
                        checkpoint_id: None,
                    });
                }
            }
            _ => {}
        }
    }

    if messages.is_empty() {
        return None;
    }

    let cwd = yaml_meta
        .get("cwd")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let workspace_label = cwd
        .as_deref()
        .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
        .map(ToString::to_string)
        .or_else(|| cwd.clone())
        .unwrap_or_else(|| String::from("Copilot CLI"));

    let created_at = yaml_meta
        .get("created_at")
        .and_then(|s| parse_timestamp_str(s))
        .unwrap_or_else(|| file_modified_utc(events_path));
    let updated_at = yaml_meta
        .get("updated_at")
        .and_then(|s| parse_timestamp_str(s))
        .or(latest_ts)
        .unwrap_or_else(|| file_modified_utc(events_path));

    let title = yaml_meta
        .get("name")
        .or_else(|| yaml_meta.get("summary"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, 72))
        .or_else(|| {
            first_user_prompt
                .as_deref()
                .map(|s| s.lines().next().unwrap_or(s).trim())
                .filter(|s| !s.is_empty())
                .map(|s| truncate_chars(s, 64))
        })
        .unwrap_or_else(|| String::from("Sessão importada (Copilot CLI)"));

    let external_id = format!("{}:{raw_id}", ImportSource::CopilotCli.prefix());
    let already_imported =
        existing_ext_ids.contains(&external_id) || existing_remote_ids.contains(&raw_id);

    Some(ParsedCandidate {
        preview: ImportableSessionPreview {
            external_id,
            source: ImportSource::CopilotCli,
            title,
            workspace_path: cwd,
            workspace_label,
            message_count: messages.len(),
            updated_at,
            already_imported,
        },
        raw_session_id: raw_id,
        created_at,
        messages,
        model_id: None,
    })
}

fn read_simple_yaml_map(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k.trim().to_string();
        let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
        if !key.is_empty() && !val.is_empty() {
            map.insert(key, val);
        }
    }
    map
}

fn parse_timestamp_value(v: &Value) -> Option<DateTime<Utc>> {
    if let Some(ms) = v.as_i64() {
        return Utc.timestamp_millis_opt(ms).single();
    }
    if let Some(s) = v.as_str() {
        return parse_timestamp_str(s);
    }
    None
}

fn parse_timestamp_str(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s.trim())
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn file_modified_utc(path: &Path) -> DateTime<Utc> {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(|_| Utc::now())
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut iter = s.chars();
    let collected: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn decodes_file_uris_and_remote_uris() {
        let (path_opt, label) = decode_vscode_uri_to_path("file:///c%3A/Users/pedro/My%20Repo");
        assert!(path_opt.is_some());
        let path_str = path_opt.expect("path expected");
        assert!(path_str.contains("My Repo"));
        assert_eq!(label, "My Repo");

        let (remote_opt, remote_label) =
            decode_vscode_uri_to_path("vscode-remote://wsl%2Bubuntu/home/pedro/app");
        assert!(remote_opt.is_none());
        assert_eq!(remote_label, "Remoto: app");
    }

    #[test]
    fn replays_vscode_jsonl_patches() {
        let jsonl = r#"{"kind":0,"v":{"sessionId":"abc-123","creationDate":1760000000000,"requests":[]}}
{"kind":1,"k":["customTitle"],"v":"Refactor UI"}
{"kind":2,"k":["requests"],"v":[{"message":{"text":"Oi Copilot"},"timestamp":1760000001000,"response":[]}]}
{"kind":2,"k":["requests",0,"response"],"v":[{"kind":"thinking","value":"Analisando"},{"value":"Tudo certo!"}]}"#;

        let reconstructed = parse_vscode_jsonl_str(jsonl).expect("should parse jsonl");
        assert_eq!(reconstructed["sessionId"], "abc-123");
        assert_eq!(reconstructed["customTitle"], "Refactor UI");
        assert_eq!(reconstructed["requests"][0]["message"]["text"], "Oi Copilot");
        assert_eq!(
            reconstructed["requests"][0]["response"][1]["value"],
            "Tudo certo!"
        );
    }

    #[test]
    fn scans_and_imports_vscode_and_cli_with_dedup() {
        let tmp = TempDir::new().expect("tempdir");
        let repo_dir = tmp.path().join("SampleRepo");
        std::fs::create_dir_all(&repo_dir).expect("mkdir repo");

        // VS Code workspace storage
        let vscode_user = tmp.path().join("Code").join("User");
        let ws_dir = vscode_user.join("workspaceStorage").join("hash1");
        let chat_dir = ws_dir.join("chatSessions");
        std::fs::create_dir_all(&chat_dir).expect("mkdir chats");

        let repo_uri = format!(
            "file:///{}",
            repo_dir
                .to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
                .replace(':', "%3A")
        );
        std::fs::write(
            ws_dir.join("workspace.json"),
            serde_json::json!({ "folder": repo_uri }).to_string(),
        )
        .expect("write workspace.json");

        std::fs::write(
            chat_dir.join("sess-1.json"),
            serde_json::json!({
                "sessionId": "sess-1",
                "customTitle": "Bug do scroll",
                "creationDate": 1760000000000_i64,
                "lastMessageDate": 1760000050000_i64,
                "requests": [{
                    "message": { "text": "Corrija o scroll" },
                    "modelId": "copilot/gpt-5",
                    "response": [
                        { "kind": "thinking", "value": "Verificando ChatWorkspace" },
                        { "value": "Scroll corrigido com sucesso." }
                    ]
                }]
            })
            .to_string(),
        )
        .expect("write sess-1.json");

        // Copilot CLI session-state
        let cli_root = tmp.path().join(".copilot").join("session-state");
        let cli_sess = cli_root.join("cli-uuid-9");
        std::fs::create_dir_all(&cli_sess).expect("mkdir cli");
        std::fs::write(
            cli_sess.join("workspace.yaml"),
            format!(
                "id: cli-uuid-9\ncwd: {}\nname: Teste CLI\ncreated_at: 2026-12-01T10:00:00Z\nupdated_at: 2026-12-01T10:05:00Z\n",
                repo_dir.display()
            ),
        )
        .expect("write yaml");
        std::fs::write(
            cli_sess.join("events.jsonl"),
            r#"{"type":"user.message","data":{"content":"Listar arquivos"},"timestamp":"2026-12-01T10:01:00Z"}
{"type":"assistant.message","data":{"content":"Aqui estão os arquivos.","reasoningText":"Vou checar o diretório"},"timestamp":"2026-12-01T10:02:00Z"}"#,
        )
        .expect("write events");

        let roots = vec![
            ScanRoot {
                source: ImportSource::VsCode,
                path: vscode_user,
            },
            ScanRoot {
                source: ImportSource::CopilotCli,
                path: cli_root,
            },
        ];

        let previews = scan_importable_from_roots(&roots, &[]);
        assert_eq!(previews.len(), 2);
        assert!(previews.iter().any(|p| p.external_id == "vscode:sess-1" && p.title == "Bug do scroll"));
        assert!(previews.iter().any(|p| p.external_id == "copilot-cli:cli-uuid-9" && p.title == "Teste CLI"));

        let ids: Vec<String> = previews.iter().map(|p| p.external_id.clone()).collect();
        let (created_projects, imported, skipped) = import_from_roots(&roots, &ids, &[], &[]);
        assert_eq!(skipped, 0);
        assert_eq!(created_projects.len(), 1);
        assert_eq!(imported.len(), 2);
        assert!(imported.iter().all(|s| s.project_id == created_projects[0].id));

        // Re-scan and re-import should mark already_imported and skip duplicates
        let previews_after = scan_importable_from_roots(&roots, &imported);
        assert!(previews_after.iter().all(|p| p.already_imported));
        let (p2, i2, skipped2) = import_from_roots(&roots, &ids, &imported, &created_projects);
        assert_eq!(p2.len(), 0);
        assert_eq!(i2.len(), 0);
        assert_eq!(skipped2, 2);
    }
}
