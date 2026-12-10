use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Origem onde o binário do GitHub Copilot CLI foi localizado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinarySource {
    /// Sidecar portátil em `./bin/copilot.exe` (ou `./bin/copilot`).
    PortableSidecar,
    /// Caminho configurado pelo usuário em `settings.custom_copilot_path`.
    UserConfigured,
    /// Encontrado no `PATH` do sistema operacional.
    SystemPath,
}

/// Resultado da resolução portátil do binário do Copilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBinary {
    pub path: PathBuf,
    pub source: BinarySource,
}

/// Diretórios portáteis da aplicação relativos ao executável (`./data/`, `./bin/`).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub exe_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub state_file: PathBuf,
    pub settings_file: PathBuf,
    pub automations_file: PathBuf,
    pub sessions_dir: PathBuf,
    pub snapshots_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub copilot_home_dir: PathBuf,
    pub copilot_cache_dir: PathBuf,
    pub copilot_logs_dir: PathBuf,
    pub webview2_dir: PathBuf,
}

impl AppPaths {
    /// Resolve os diretórios a partir da pasta do executável atual (`std::env::current_exe()`).
    pub fn detect(data_dir_override: Option<PathBuf>) -> Result<Self> {
        let exe_path =
            std::env::current_exe().context("Não foi possível localizar o executável atual")?;
        let exe_dir = exe_path
            .parent()
            .map(Path::to_path_buf)
            .context("Executável sem diretório pai")?;
        Ok(Self::from_root_with_data_dir(exe_dir, data_dir_override))
    }

    /// Constrói `AppPaths` a partir de uma raiz arbitrária (útil para testes portáteis).
    pub fn from_root(root: PathBuf) -> Self {
        Self::from_root_with_data_dir(root, None)
    }

    /// Constrói `AppPaths` permitindo sobrescrever o diretório `./data/`.
    pub fn from_root_with_data_dir(root: PathBuf, data_dir_override: Option<PathBuf>) -> Self {
        let bin_dir = root.join("bin");
        let data_dir = data_dir_override.unwrap_or_else(|| root.join("data"));
        let copilot_dir = data_dir.join("copilot");

        Self {
            exe_dir: root,
            bin_dir,
            state_file: data_dir.join("state.json"),
            settings_file: data_dir.join("settings.json"),
            automations_file: data_dir.join("automations.json"),
            sessions_dir: data_dir.join("sessions"),
            snapshots_dir: data_dir.join("snapshots"),
            logs_dir: data_dir.join("logs"),
            copilot_home_dir: copilot_dir.join("home"),
            copilot_cache_dir: copilot_dir.join("cache"),
            copilot_logs_dir: copilot_dir.join("logs"),
            webview2_dir: data_dir.join("webview2"),
            data_dir,
        }
    }

    /// Cria todos os diretórios portáteis necessários em `./data/`.
    pub fn ensure_dirs(&self) -> Result<()> {
        let dirs = [
            &self.data_dir,
            &self.sessions_dir,
            &self.snapshots_dir,
            &self.logs_dir,
            &self.copilot_home_dir,
            &self.copilot_cache_dir,
            &self.copilot_logs_dir,
            &self.webview2_dir,
        ];
        for dir in dirs {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Falha ao criar diretório portátil: {}", dir.display()))?;
        }
        Ok(())
    }

    /// Nome esperado do executável do Copilot no sistema operacional atual.
    pub fn copilot_executable_name() -> &'static str {
        if cfg!(windows) {
            "copilot.exe"
        } else {
            "copilot"
        }
    }

    /// Caminho padrão do sidecar portátil (`<exe_dir>/bin/copilot.exe`).
    pub fn sidecar_copilot_path(&self) -> PathBuf {
        self.bin_dir.join(Self::copilot_executable_name())
    }

    /// Resolve o binário oficial do Copilot na ordem:
    /// 1. `./bin/copilot(.exe)` ao lado do executável
    /// 2. Caminho configurado pelo usuário
    /// 3. `PATH` do sistema
    pub fn resolve_copilot_binary(
        &self,
        custom_path: Option<&Path>,
    ) -> std::result::Result<ResolvedBinary, Vec<PathBuf>> {
        let mut searched = Vec::new();

        let sidecar = self.sidecar_copilot_path();
        searched.push(sidecar.clone());
        if sidecar.is_file() {
            return Ok(ResolvedBinary {
                path: sidecar,
                source: BinarySource::PortableSidecar,
            });
        }

        if let Some(custom) = custom_path {
            if !custom.as_os_str().is_empty() {
                searched.push(custom.to_path_buf());
                if custom.is_file() {
                    return Ok(ResolvedBinary {
                        path: custom.to_path_buf(),
                        source: BinarySource::UserConfigured,
                    });
                }
            }
        }

        if let Some(from_path) = find_in_system_path(Self::copilot_executable_name()) {
            return Ok(ResolvedBinary {
                path: from_path,
                source: BinarySource::SystemPath,
            });
        }

        searched.push(PathBuf::from(format!(
            "PATH/{}",
            Self::copilot_executable_name()
        )));
        Err(searched)
    }
}

/// Procura um executável pelo nome no `PATH` do sistema sem depender de crates externos.
pub fn find_in_system_path(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        if !binary_name.to_ascii_lowercase().ends_with(".exe")
            && !binary_name.to_ascii_lowercase().ends_with(".cmd")
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{binary_name}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn portable_paths_stay_under_root_data() {
        let tmp = TempDir::new().expect("temp dir");
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().expect("ensure dirs");

        assert!(paths.data_dir.starts_with(tmp.path()));
        assert!(paths.state_file.starts_with(&paths.data_dir));
        assert!(paths.sessions_dir.is_dir());
        assert!(paths.snapshots_dir.is_dir());
        assert!(paths.logs_dir.is_dir());
        assert!(paths.copilot_home_dir.is_dir());
        assert!(paths.copilot_cache_dir.is_dir());
        assert!(paths.copilot_logs_dir.is_dir());
    }

    #[test]
    fn sidecar_takes_precedence_over_custom_path() {
        let tmp = TempDir::new().expect("temp dir");
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        std::fs::create_dir_all(&paths.bin_dir).expect("bin dir");

        let sidecar = paths.sidecar_copilot_path();
        std::fs::write(&sidecar, b"mock-sidecar").expect("write sidecar");

        let custom = tmp.path().join("custom_copilot.exe");
        std::fs::write(&custom, b"mock-custom").expect("write custom");

        let resolved = paths
            .resolve_copilot_binary(Some(&custom))
            .expect("should resolve sidecar");
        assert_eq!(resolved.source, BinarySource::PortableSidecar);
        assert_eq!(resolved.path, sidecar);
    }

    #[test]
    fn custom_path_used_when_sidecar_missing() {
        let tmp = TempDir::new().expect("temp dir");
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        let custom = tmp.path().join("custom_copilot.exe");
        std::fs::write(&custom, b"mock-custom").expect("write custom");

        let resolved = paths
            .resolve_copilot_binary(Some(&custom))
            .expect("should resolve custom");
        assert_eq!(resolved.source, BinarySource::UserConfigured);
        assert_eq!(resolved.path, custom);
    }
}
