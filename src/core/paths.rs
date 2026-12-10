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
    /// Resolve os diretórios a partir da pasta do executável atual (`std::env::current_exe()`),
    /// usando `%APPDATA%\UgaWindow\` como diretório persistente padrão para histórico e configs.
    pub fn detect(data_dir_override: Option<PathBuf>) -> Result<Self> {
        let exe_path =
            std::env::current_exe().context("Não foi possível localizar o executável atual")?;
        let exe_dir = exe_path
            .parent()
            .map(Path::to_path_buf)
            .context("Executável sem diretório pai")?;
        let using_default_appdata = data_dir_override.is_none();
        let resolved_data_dir = data_dir_override.or_else(Self::default_user_data_dir);
        let paths = Self::from_root_with_data_dir(exe_dir.clone(), resolved_data_dir);
        if using_default_appdata {
            let _ = Self::migrate_legacy_data_if_needed(&exe_dir.join("data"), &paths.data_dir);
        }
        Ok(paths)
    }

    /// Diretório persistente padrão por usuário (`%APPDATA%\UgaWindow` no Windows)
    /// para preservar sessões, histórico e configurações entre atualizações.
    pub fn default_user_data_dir() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            std::env::var_os("APPDATA")
                .or_else(|| std::env::var_os("LOCALAPPDATA"))
                .filter(|v| !v.is_empty())
                .map(|v| PathBuf::from(v).join("UgaWindow"))
        }
        #[cfg(not(windows))]
        {
            std::env::var_os("XDG_DATA_HOME")
                .filter(|v| !v.is_empty())
                .map(|v| PathBuf::from(v).join("UgaWindow"))
                .or_else(|| {
                    std::env::var_os("HOME")
                        .filter(|v| !v.is_empty())
                        .map(|v| PathBuf::from(v).join(".local").join("share").join("UgaWindow"))
                })
        }
    }

    /// Migra dados legados de `<exe_dir>/data/` para `%APPDATA%\UgaWindow\` na primeira execução
    /// caso o destino ainda não possua estado ou configurações persistidos.
    pub fn migrate_legacy_data_if_needed(legacy_dir: &Path, target_dir: &Path) -> Result<bool> {
        if legacy_dir == target_dir || !legacy_dir.exists() {
            return Ok(false);
        }
        let has_legacy_data = legacy_dir.join("state.json").exists()
            || legacy_dir.join("settings.json").exists()
            || legacy_dir.join("automations.json").exists()
            || legacy_dir.join("sessions").exists();
        if !has_legacy_data {
            return Ok(false);
        }
        let target_initialized = target_dir.join("state.json").exists()
            || target_dir.join("settings.json").exists()
            || target_dir.join("automations.json").exists();
        if target_initialized {
            return Ok(false);
        }

        copy_dir_skip_webview2(legacy_dir, target_dir)?;
        Ok(true)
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

fn copy_dir_skip_webview2(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)
        .with_context(|| format!("Falha ao criar diretório de migração: {}", dst.display()))?;
    for entry in std::fs::read_dir(src)
        .with_context(|| format!("Falha ao ler diretório legado: {}", src.display()))?
    {
        let entry = entry?;
        let file_name = entry.file_name();
        if file_name.to_string_lossy().eq_ignore_ascii_case("webview2") {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&file_name);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_skip_webview2(&src_path, &dst_path)?;
        } else if file_type.is_file() && !dst_path.exists() {
            std::fs::copy(&src_path, &dst_path).with_context(|| {
                format!(
                    "Falha ao copiar arquivo legado {} -> {}",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }
    Ok(())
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

    #[test]
    fn migrates_legacy_portable_data_once_without_copying_webview2() {
        let tmp = TempDir::new().expect("temp dir");
        let legacy = tmp.path().join("exe_dir").join("data");
        let target = tmp.path().join("appdata").join("UgaWindow");

        std::fs::create_dir_all(legacy.join("sessions")).expect("legacy sessions");
        std::fs::create_dir_all(legacy.join("webview2")).expect("legacy webview2");
        std::fs::write(legacy.join("state.json"), r#"{"projects":[]}"#).expect("state");
        std::fs::write(legacy.join("settings.json"), r#"{"theme_mode":"dark"}"#).expect("settings");
        std::fs::write(legacy.join("sessions").join("s1.json"), r#"{"id":"s1"}"#).expect("s1");
        std::fs::write(legacy.join("webview2").join("cache.bin"), b"ignored").expect("wv");

        let migrated =
            AppPaths::migrate_legacy_data_if_needed(&legacy, &target).expect("migrate first run");
        assert!(migrated);
        assert!(target.join("state.json").is_file());
        assert!(target.join("settings.json").is_file());
        assert!(target.join("sessions").join("s1.json").is_file());
        assert!(!target.join("webview2").exists());

        // Segunda execução não deve sobrescrever alterações já existentes em AppData.
        std::fs::write(target.join("settings.json"), r#"{"theme_mode":"light"}"#).expect("update");
        let migrated_again =
            AppPaths::migrate_legacy_data_if_needed(&legacy, &target).expect("second run");
        assert!(!migrated_again);
        assert_eq!(
            std::fs::read_to_string(target.join("settings.json")).expect("read settings"),
            r#"{"theme_mode":"light"}"#
        );
    }

    #[test]
    fn default_user_data_dir_points_to_ugawindow() {
        if let Some(dir) = AppPaths::default_user_data_dir() {
            assert_eq!(
                dir.file_name().and_then(|n| n.to_str()),
                Some("UgaWindow")
            );
        }
    }
}
