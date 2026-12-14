use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use uuid::Uuid;

use crate::core::models::{ChangeKind, DiffHunk, DiffLine, DiffLineKind, DiffSummary, FileChange};
use crate::core::paths::find_in_system_path;

const MAX_SNAPSHOT_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Baseline portátil de arquivos texto para cálculo de diffs sem exigir `git`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WorkspaceSnapshot {
    pub files: BTreeMap<String, String>,
}

impl WorkspaceSnapshot {
    /// Captura o estado inicial dos arquivos texto do diretório respeitando `.gitignore`.
    pub async fn capture(root: PathBuf) -> Result<Self> {
        tokio::task::spawn_blocking(move || Self::capture_sync(&root))
            .await
            .context("Task de snapshot falhou")?
    }

    pub fn capture_sync(root: &Path) -> Result<Self> {
        let mut files = BTreeMap::new();
        if !root.is_dir() {
            return Ok(Self { files });
        }

        let mut builder = WalkBuilder::new(root);
        builder
            .hidden(false)
            .require_git(false)
            .git_ignore(true)
            .git_global(true)
            .git_exclude(true)
            .filter_entry(|entry| !should_skip_dir_name(entry.file_name().to_str()));

        for entry in builder.build().flatten() {
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let path = entry.path();
            if let Ok(meta) = std::fs::metadata(path) {
                if meta.len() > MAX_SNAPSHOT_FILE_BYTES {
                    continue;
                }
            }
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            if bytes.contains(&0) {
                continue;
            }
            let Ok(text) = String::from_utf8(bytes) else {
                continue;
            };
            if let Ok(rel) = path.strip_prefix(root) {
                files.insert(normalize_rel_key(rel), text);
            }
        }

        Ok(Self { files })
    }

    pub async fn save(&self, path: PathBuf) -> Result<()> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let json = serde_json::to_vec(self)?;
        tokio::fs::write(&path, json).await?;
        Ok(())
    }

    pub async fn load(path: &Path) -> Result<Self> {
        let raw = tokio::fs::read(path).await?;
        Ok(serde_json::from_slice(&raw)?)
    }
}

/// Calcula todas as alterações do workspace em Rust puro usando `similar` + `WorkspaceSnapshot`.
pub async fn compute_changes(
    root: PathBuf,
    baseline: WorkspaceSnapshot,
) -> Result<(Vec<FileChange>, DiffSummary)> {
    tokio::task::spawn_blocking(move || compute_changes_sync(&root, &baseline))
        .await
        .context("Task de compute_changes falhou")?
}

pub fn compute_changes_sync(
    root: &Path,
    baseline: &WorkspaceSnapshot,
) -> Result<(Vec<FileChange>, DiffSummary)> {
    let current = WorkspaceSnapshot::capture_sync(root)?;
    let mut all_keys = BTreeSet::new();
    for k in baseline.files.keys() {
        all_keys.insert(k.clone());
    }
    for k in current.files.keys() {
        all_keys.insert(k.clone());
    }

    let mut changes = Vec::new();
    let mut summary = DiffSummary::default();

    for key in all_keys {
        let old_opt = baseline.files.get(&key);
        let new_opt = current.files.get(&key);

        let (kind, old_text, new_text) = match (old_opt, new_opt) {
            (None, Some(new_s)) => (ChangeKind::Added, String::new(), new_s.clone()),
            (Some(old_s), None) => (ChangeKind::Deleted, old_s.clone(), String::new()),
            (Some(old_s), Some(new_s)) => {
                if old_s == new_s {
                    continue;
                }
                (ChangeKind::Modified, old_s.clone(), new_s.clone())
            }
            (None, None) => continue,
        };

        let (hunks, additions, deletions) = build_diff_hunks(&old_text, &new_text);
        let rel_path = PathBuf::from(&key);
        let abs_path = root.join(&rel_path);

        summary.files_changed += 1;
        summary.additions += additions;
        summary.deletions += deletions;

        changes.push(FileChange {
            rel_path,
            abs_path,
            kind,
            additions,
            deletions,
            hunks,
        });
    }

    Ok((changes, summary))
}

fn build_diff_hunks(old_text: &str, new_text: &str) -> (Vec<DiffHunk>, usize, usize) {
    let diff = TextDiff::from_lines(old_text, new_text);
    let mut additions = 0usize;
    let mut deletions = 0usize;
    let mut hunks = Vec::new();

    for group in diff.grouped_ops(3) {
        let mut lines = Vec::new();
        let mut old_start = usize::MAX;
        let mut new_start = usize::MAX;
        let mut old_count = 0usize;
        let mut new_count = 0usize;

        for op in &group {
            for change in diff.iter_changes(op) {
                let old_line = change.old_index().map(|i| i + 1);
                let new_line = change.new_index().map(|i| i + 1);

                if let Some(o) = old_line {
                    old_start = old_start.min(o);
                    old_count += 1;
                }
                if let Some(n) = new_line {
                    new_start = new_start.min(n);
                    new_count += 1;
                }

                let kind = match change.tag() {
                    ChangeTag::Equal => DiffLineKind::Context,
                    ChangeTag::Insert => {
                        additions += 1;
                        DiffLineKind::Add
                    }
                    ChangeTag::Delete => {
                        deletions += 1;
                        DiffLineKind::Delete
                    }
                };

                let mut content = change.value().to_string();
                if content.ends_with('\n') {
                    content.pop();
                    if content.ends_with('\r') {
                        content.pop();
                    }
                }

                lines.push(DiffLine {
                    kind,
                    old_line,
                    new_line,
                    content,
                });
            }
        }

        if old_start == usize::MAX {
            old_start = 0;
        }
        if new_start == usize::MAX {
            new_start = 0;
        }
        let header = format!("@@ -{},{} +{},{} @@", old_start, old_count, new_start, new_count);
        hunks.push(DiffHunk { header, lines });
    }

    (hunks, additions, deletions)
}

/// Reverte um arquivo individual usando o snapshot baseline (100% Rust puro, sem `git`).
pub async fn revert_file(
    root: PathBuf,
    rel_path: PathBuf,
    baseline: WorkspaceSnapshot,
) -> Result<()> {
    tokio::task::spawn_blocking(move || revert_file_sync(&root, &rel_path, &baseline))
        .await
        .context("Task de revert_file falhou")?
}

pub fn revert_file_sync(
    root: &Path,
    rel_path: &Path,
    baseline: &WorkspaceSnapshot,
) -> Result<()> {
    let key = normalize_rel_key(rel_path);
    let abs = root.join(rel_path);

    if let Some(original) = baseline.files.get(&key) {
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&abs, original.as_bytes())
            .with_context(|| format!("Falha ao restaurar {}", abs.display()))?;
    } else if abs.exists() {
        std::fs::remove_file(&abs)
            .with_context(|| format!("Falha ao remover arquivo criado {}", abs.display()))?;
    }

    Ok(())
}

/// Restaura todo o workspace para um `WorkspaceSnapshot` de checkpoint (100% Rust puro).
pub async fn restore_snapshot(root: PathBuf, target: WorkspaceSnapshot) -> Result<usize> {
    tokio::task::spawn_blocking(move || restore_snapshot_sync(&root, &target))
        .await
        .context("Task de restore_snapshot falhou")?
}

pub fn restore_snapshot_sync(root: &Path, target: &WorkspaceSnapshot) -> Result<usize> {
    let current = WorkspaceSnapshot::capture_sync(root)?;
    let mut restored = 0usize;

    for key in current.files.keys() {
        if !target.files.contains_key(key) {
            let abs = root.join(Path::new(key));
            if abs.exists() {
                std::fs::remove_file(&abs)
                    .with_context(|| format!("Falha ao remover {} no restore", abs.display()))?;
                restored += 1;
            }
        }
    }

    for (key, target_content) in &target.files {
        if current.files.get(key) != Some(target_content) {
            let abs = root.join(Path::new(key));
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&abs, target_content.as_bytes())
                .with_context(|| format!("Falha ao restaurar {}", abs.display()))?;
            restored += 1;
        }
    }

    Ok(restored)
}

/// Detecta opcionalmente o binário `git` no sistema (usado apenas para Worktrees).
pub fn detect_git_binary() -> Option<PathBuf> {
    find_in_system_path(if cfg!(windows) { "git.exe" } else { "git" })
}

/// Lê `.git/HEAD` em Rust puro (sem invocar `git`) para exibir a branch atual na Barra de Contexto.
pub fn detect_git_branch_sync(working_dir: &Path) -> Option<String> {
    let dot_git = working_dir.join(".git");
    let head_path = if dot_git.is_dir() {
        dot_git.join("HEAD")
    } else if dot_git.is_file() {
        let ptr = std::fs::read_to_string(&dot_git).ok()?;
        let rel = ptr.strip_prefix("gitdir:")?.trim();
        let git_dir = PathBuf::from(rel);
        let abs_git_dir = if git_dir.is_absolute() {
            git_dir
        } else {
            working_dir.join(git_dir)
        };
        abs_git_dir.join("HEAD")
    } else {
        return None;
    };

    let head = std::fs::read_to_string(head_path).ok()?;
    let trimmed = head.trim();
    if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(branch.to_string())
    } else if trimmed.chars().count() >= 7 {
        Some(trimmed.chars().take(7).collect())
    } else {
        None
    }
}

/// Detecta opcionalmente um editor externo (`code`, `cursor`, `zed`) no `PATH`.
pub fn detect_external_editor() -> Option<PathBuf> {
    if cfg!(windows) {
        find_in_system_path("code.cmd")
            .or_else(|| find_in_system_path("code"))
            .or_else(|| find_in_system_path("cursor.cmd"))
            .or_else(|| find_in_system_path("cursor"))
            .or_else(|| find_in_system_path("zed.exe"))
            .or_else(|| find_in_system_path("zed"))
    } else {
        find_in_system_path("code")
            .or_else(|| find_in_system_path("cursor"))
            .or_else(|| find_in_system_path("zed"))
    }
}

/// Cria um Git Worktree opcional quando `git` está disponível e a pasta é um repositório Git.
pub async fn create_optional_worktree(
    repo_root: &Path,
    session_id: Uuid,
    worktrees_base: &Path,
) -> Result<(PathBuf, String)> {
    let git = detect_git_binary().context(
        "Git não encontrado no sistema; criando sessão diretamente no diretório do projeto.",
    )?;

    if !repo_root.join(".git").exists() {
        anyhow::bail!("A pasta selecionada não é um repositório Git; usando diretório direto.");
    }

    let short_id = &session_id.to_string()[..8];
    let branch = format!("ugawindow/{short_id}");
    let target_dir = worktrees_base.join(format!("wt-{short_id}"));
    tokio::fs::create_dir_all(worktrees_base).await?;

    let mut cmd = tokio::process::Command::new(git);
    cmd.current_dir(repo_root)
        .args(["worktree", "add", "-b", &branch])
        .arg(&target_dir);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let output = cmd.output().await.context("Falha ao executar git worktree")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Não foi possível criar Git Worktree: {}", stderr.trim());
    }

    Ok((target_dir, branch))
}

/// Abre um arquivo ou pasta usando o comando configurado em Settings ou o editor auto-detectado.
pub fn open_with_configured_editor(
    configured_cmd: &str,
    detected_editor: Option<&Path>,
    target: &Path,
    line: Option<usize>,
) -> Result<()> {
    let trimmed = configured_cmd.trim();
    if !trimmed.is_empty() {
        let parts = split_command_args(trimmed);
        let Some((prog, args)) = parts.split_first() else {
            anyhow::bail!("Comando de editor externo inválido");
        };
        let target_str = target.display().to_string();
        let line_str = line.unwrap_or(1).to_string();
        let mut has_file_placeholder = false;
        let mut final_args = Vec::with_capacity(args.len() + 1);
        for arg in args {
            if arg.contains("{file}") {
                has_file_placeholder = true;
            }
            final_args.push(
                arg.replace("{file}", &target_str)
                    .replace("{line}", &line_str),
            );
        }
        if !has_file_placeholder {
            final_args.push(target_str);
        }

        let mut cmd = std::process::Command::new(prog);
        cmd.args(&final_args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.spawn()
            .with_context(|| format!("Falha ao executar editor externo '{prog}'"))?;
        return Ok(());
    }

    if let Some(editor) = detected_editor {
        return open_in_external_editor(editor, target, line);
    }

    anyhow::bail!("Nenhum editor externo configurado ou detectado no PATH")
}

fn split_command_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in input.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Abre um arquivo no editor externo opcional (`code`) se detectado no sistema.
pub fn open_in_external_editor(editor: &Path, file_path: &Path, line: Option<usize>) -> Result<()> {
    let mut cmd = std::process::Command::new(editor);
    if let Some(line_num) = line {
        cmd.args(["-g", &format!("{}:{line_num}", file_path.display())]);
    } else {
        cmd.arg(file_path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().context("Falha ao abrir editor externo")?;
    Ok(())
}

pub(crate) fn should_skip_dir_name(name: Option<&str>) -> bool {
    matches!(
        name,
        Some(
            ".git"
                | ".hg"
                | ".svn"
                | "target"
                | "node_modules"
                | "dist"
                | ".next"
                | ".nuxt"
                | ".output"
                | ".vite"
                | ".turbo"
                | ".cache"
                | ".cargo"
                | ".venv"
                | "venv"
                | "__pycache__"
                | "build"
                | "out"
                | "coverage"
        )
    )
}

fn normalize_rel_key(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn pure_rust_diff_engine_works_without_git() {
        let tmp = TempDir::new().expect("temp dir");
        let root = tmp.path();
        std::fs::create_dir_all(root.join("src")).expect("mkdir");
        std::fs::write(root.join("src/main.rs"), "fn main() {\n    println!(\"old\");\n}\n")
            .expect("write");
        std::fs::write(root.join("obsolete.txt"), "remove me\n").expect("write");

        let baseline = WorkspaceSnapshot::capture_sync(root).expect("snapshot");
        assert!(!root.join(".git").exists());

        // Simula edições do agente sem git
        std::fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    println!(\"new\");\n    println!(\"extra\");\n}\n",
        )
        .expect("modify");
        std::fs::write(root.join("added.rs"), "pub fn hi() {}\n").expect("add");
        std::fs::remove_file(root.join("obsolete.txt")).expect("delete");

        let (changes, summary) = compute_changes_sync(root, &baseline).expect("diff");
        assert_eq!(summary.files_changed, 3);
        assert!(summary.additions >= 3);
        assert!(summary.deletions >= 2);

        assert!(changes
            .iter()
            .any(|c| c.kind == ChangeKind::Added && c.rel_path == Path::new("added.rs")));
        assert!(changes
            .iter()
            .any(|c| c.kind == ChangeKind::Modified && c.rel_path == Path::new("src/main.rs")));
        assert!(changes
            .iter()
            .any(|c| c.kind == ChangeKind::Deleted && c.rel_path == Path::new("obsolete.txt")));

        // Testa revert puro em Rust
        revert_file_sync(root, Path::new("src/main.rs"), &baseline).expect("revert modified");
        revert_file_sync(root, Path::new("added.rs"), &baseline).expect("revert added");
        revert_file_sync(root, Path::new("obsolete.txt"), &baseline).expect("revert deleted");

        let (_, after_revert) = compute_changes_sync(root, &baseline).expect("diff after revert");
        assert_eq!(after_revert.files_changed, 0);
    }

    #[test]
    fn restore_snapshot_reverts_entire_workspace_checkpoint() {
        let tmp = TempDir::new().expect("temp");
        let root = tmp.path();
        std::fs::write(root.join("keep.txt"), "v1\n").expect("write");
        std::fs::write(root.join("gone.txt"), "will be deleted\n").expect("write");

        let checkpoint = WorkspaceSnapshot::capture_sync(root).expect("capture");

        std::fs::write(root.join("keep.txt"), "v2\n").expect("modify");
        std::fs::write(root.join("extra.txt"), "new file\n").expect("create");
        std::fs::remove_file(root.join("gone.txt")).expect("delete");

        let count = restore_snapshot_sync(root, &checkpoint).expect("restore");
        assert_eq!(count, 3);
        assert_eq!(std::fs::read_to_string(root.join("keep.txt")).expect("r"), "v1\n");
        assert_eq!(
            std::fs::read_to_string(root.join("gone.txt")).expect("r"),
            "will be deleted\n"
        );
        assert!(!root.join("extra.txt").exists());
    }
}
