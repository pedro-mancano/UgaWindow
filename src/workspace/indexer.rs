use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ignore::WalkBuilder;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::Serialize;

use super::changes::should_skip_dir_name;

/// Arquivo indexado para `@arquivo`, Quick Open (`Ctrl+P`) e Explorer.
#[derive(Debug, Clone, Serialize)]
pub struct IndexedFile {
    pub rel_path: PathBuf,
    pub rel_display: String,
    pub abs_path: PathBuf,
    pub size: u64,
}

/// Índice em memória do workspace.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceIndex {
    pub root: PathBuf,
    pub files: Vec<IndexedFile>,
}

impl WorkspaceIndex {
    /// Indexa o diretório em background respeitando `.gitignore` e pulando pastas pesadas.
    pub async fn build(root: PathBuf) -> Result<Self> {
        tokio::task::spawn_blocking(move || Self::build_sync(&root))
            .await
            .context("Task de indexação falhou")?
    }

    pub fn build_sync(root: &Path) -> Result<Self> {
        let mut files = Vec::new();
        if !root.is_dir() {
            return Ok(Self {
                root: root.to_path_buf(),
                files,
            });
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
            let abs_path = entry.path().to_path_buf();
            let Ok(rel_path) = abs_path.strip_prefix(root) else {
                continue;
            };
            let rel_display = rel_path.to_string_lossy().replace('\\', "/");
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            files.push(IndexedFile {
                rel_path: rel_path.to_path_buf(),
                rel_display,
                abs_path,
                size,
            });
        }

        files.sort_by(|a, b| a.rel_display.cmp(&b.rel_display));
        Ok(Self {
            root: root.to_path_buf(),
            files,
        })
    }

    /// Busca fuzzy instantânea com `nucleo-matcher` retornando até `limit` resultados ordenados.
    pub fn fuzzy_search(&self, query: &str, limit: usize) -> Vec<IndexedFile> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.files.iter().take(limit).cloned().collect();
        }

        let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
        let pattern = Pattern::parse(trimmed, CaseMatching::Smart, Normalization::Smart);
        let mut buf = Vec::new();
        let mut scored: Vec<(u32, &IndexedFile)> = Vec::new();

        for file in &self.files {
            buf.clear();
            let haystack = Utf32Str::new(&file.rel_display, &mut buf);
            if let Some(score) = pattern.score(haystack, &mut matcher) {
                scored.push((score, file));
            }
        }

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.rel_display.len().cmp(&b.1.rel_display.len()))
        });

        scored
            .into_iter()
            .take(limit)
            .map(|(_, f)| f.clone())
            .collect()
    }
}

/// Lê um arquivo texto para o visualizador/editor interno (com limite seguro de 1 MB).
pub async fn read_file_content(path: PathBuf) -> Result<String> {
    let meta = tokio::fs::metadata(&path)
        .await
        .with_context(|| format!("Arquivo não encontrado: {}", path.display()))?;
    if meta.len() > 1024 * 1024 {
        anyhow::bail!(
            "Arquivo muito grande ({:.1} MB) para o visualizador interno",
            meta.len() as f64 / (1024.0 * 1024.0)
        );
    }
    let bytes = tokio::fs::read(&path)
        .await
        .with_context(|| format!("Falha ao ler {}", path.display()))?;
    if bytes.contains(&0) {
        anyhow::bail!("Arquivo binário não pode ser aberto como texto");
    }
    String::from_utf8(bytes).context("Arquivo não está em UTF-8 válido")
}

/// Salva edições feitas no editor interno do UgaWindow.
pub async fn write_file_content(path: PathBuf, content: String) -> Result<()> {
    tokio::fs::write(&path, content.as_bytes())
        .await
        .with_context(|| format!("Falha ao salvar {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn indexer_respects_gitignore_and_fuzzy_searches() {
        let tmp = TempDir::new().expect("temp dir");
        let root = tmp.path();
        std::fs::write(root.join(".gitignore"), "ignored.log\nsecret_dir/\n").expect("gitignore");
        std::fs::create_dir_all(root.join("src/ui")).expect("mkdir");
        std::fs::create_dir_all(root.join("target/debug")).expect("mkdir target");
        std::fs::create_dir_all(root.join("secret_dir")).expect("mkdir secret");

        std::fs::write(root.join("src/main.rs"), "fn main() {}").expect("main");
        std::fs::write(root.join("src/ui/sidebar.rs"), "// sidebar").expect("sidebar");
        std::fs::write(root.join("ignored.log"), "noise").expect("ignored");
        std::fs::write(root.join("secret_dir/key.txt"), "secret").expect("secret");
        std::fs::write(root.join("target/debug/app.exe"), "bin").expect("target");

        let index = WorkspaceIndex::build_sync(root).expect("index");
        assert!(index.files.iter().any(|f| f.rel_display == "src/ui/sidebar.rs"));
        assert!(!index.files.iter().any(|f| f.rel_display == "ignored.log"));
        assert!(!index.files.iter().any(|f| f.rel_display.starts_with("target/")));
        assert!(!index.files.iter().any(|f| f.rel_display.starts_with("secret_dir/")));

        let hits = index.fuzzy_search("side", 5);
        assert_eq!(hits.first().map(|h| h.rel_display.as_str()), Some("src/ui/sidebar.rs"));
    }
}
