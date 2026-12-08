use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::models::{AppSettings, Project, Session};
use super::paths::AppPaths;

/// Estado raiz persistido em `./data/state.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedAppState {
    pub projects: Vec<Project>,
    pub session_ids: Vec<Uuid>,
    pub active_session_id: Option<Uuid>,
    pub settings: AppSettings,
}

/// Carrega o estado raiz e todas as sessões de `./data/`.
pub async fn load_all(paths: &AppPaths) -> Result<(PersistedAppState, Vec<Session>)> {
    if !paths.state_file.exists() {
        return Ok((PersistedAppState::default(), Vec::new()));
    }

    let raw = tokio::fs::read_to_string(&paths.state_file)
        .await
        .with_context(|| format!("Falha ao ler {}", paths.state_file.display()))?;
    let mut state: PersistedAppState = serde_json::from_str(&raw)
        .with_context(|| format!("Falha ao decodificar {}", paths.state_file.display()))?;

    if paths.settings_file.exists() {
        if let Ok(settings) = load_settings(paths).await {
            state.settings = settings;
        }
    }

    let mut sessions = Vec::with_capacity(state.session_ids.len());
    for session_id in &state.session_ids {
        let session_path = session_file_path(paths, *session_id);
        if session_path.exists() {
            match tokio::fs::read_to_string(&session_path).await {
                Ok(text) => match serde_json::from_str::<Session>(&text) {
                    Ok(mut session) => {
                        if session.status.is_working() || session.status.is_awaiting_permission() {
                            session.status = super::models::SessionStatus::Idle;
                        }
                        for msg in &mut session.messages {
                            msg.streaming = false;
                        }
                        sessions.push(session);
                    }
                    Err(err) => {
                        tracing::warn!("Sessão corrompida ignorada ({}): {err}", session_id);
                    }
                },
                Err(err) => {
                    tracing::warn!("Falha ao ler sessão ({}): {err}", session_id);
                }
            }
        }
    }

    Ok((state, sessions))
}

/// Carrega as configurações portáteis de `./data/settings.json`.
pub async fn load_settings(paths: &AppPaths) -> Result<AppSettings> {
    if !paths.settings_file.exists() {
        return Ok(AppSettings::default());
    }
    let raw = tokio::fs::read_to_string(&paths.settings_file)
        .await
        .with_context(|| format!("Falha ao ler {}", paths.settings_file.display()))?;
    let settings: AppSettings = serde_json::from_str(&raw)
        .with_context(|| format!("Falha ao decodificar {}", paths.settings_file.display()))?;
    Ok(settings)
}

/// Salva as configurações portáteis atomicamente em `./data/settings.json`.
pub async fn save_settings(paths: &AppPaths, settings: &AppSettings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings)
        .context("Falha ao serializar settings.json")?;
    atomic_write(&paths.settings_file, json.as_bytes()).await
}

/// Salva o estado raiz de forma atômica em `./data/state.json`.
pub async fn save_root_state(paths: &AppPaths, state: &PersistedAppState) -> Result<()> {
    let json = serde_json::to_string_pretty(state).context("Falha ao serializar state.json")?;
    atomic_write(&paths.state_file, json.as_bytes()).await
}

/// Salva uma sessão individual de forma atômica em `./data/sessions/<id>.json`.
pub async fn save_session(paths: &AppPaths, session: &Session) -> Result<()> {
    let path = session_file_path(paths, session.id);
    let json = serde_json::to_string_pretty(session)
        .with_context(|| format!("Falha ao serializar sessão {}", session.id))?;
    atomic_write(&path, json.as_bytes()).await
}

/// Remove o arquivo persistido de uma sessão excluída.
pub async fn delete_session_file(paths: &AppPaths, session_id: Uuid) -> Result<()> {
    let path = session_file_path(paths, session_id);
    if path.exists() {
        tokio::fs::remove_file(&path)
            .await
            .with_context(|| format!("Falha ao remover {}", path.display()))?;
    }
    Ok(())
}

pub fn session_file_path(paths: &AppPaths, session_id: Uuid) -> PathBuf {
    paths.sessions_dir.join(format!("{session_id}.json"))
}

async fn atomic_write(target: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("Falha ao criar diretório {}", parent.display()))?;
    }
    let tmp = target.with_extension(format!("tmp.{}", Uuid::new_v4()));
    tokio::fs::write(&tmp, data)
        .await
        .with_context(|| format!("Falha ao gravar arquivo temporário {}", tmp.display()))?;
    if target.exists() {
        let _ = tokio::fs::remove_file(target).await;
    }
    tokio::fs::rename(&tmp, target)
        .await
        .with_context(|| format!("Falha ao mover {} para {}", tmp.display(), target.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn atomic_save_and_load_portable_state() {
        let tmp = TempDir::new().expect("temp dir");
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().expect("ensure dirs");

        let project = Project {
            name: String::from("Demo"),
            root_path: tmp.path().to_path_buf(),
            ..Project::default()
        };
        let session = Session {
            project_id: project.id,
            title: String::from("Sessão 1"),
            working_dir: tmp.path().to_path_buf(),
            ..Session::default()
        };

        let root_state = PersistedAppState {
            projects: vec![project.clone()],
            session_ids: vec![session.id],
            active_session_id: Some(session.id),
            settings: AppSettings::default(),
        };

        save_root_state(&paths, &root_state)
            .await
            .expect("save root");
        save_session(&paths, &session).await.expect("save session");

        let (loaded_root, loaded_sessions) = load_all(&paths).await.expect("load all");
        assert_eq!(loaded_root.projects.len(), 1);
        assert_eq!(loaded_root.projects[0].name, "Demo");
        assert_eq!(loaded_sessions.len(), 1);
        assert_eq!(loaded_sessions[0].title, "Sessão 1");
    }

    #[tokio::test]
    async fn atomic_save_and_load_portable_settings_json() {
        let tmp = TempDir::new().expect("temp dir");
        let paths = AppPaths::from_root(tmp.path().to_path_buf());
        paths.ensure_dirs().expect("ensure dirs");

        let mut settings = AppSettings::default();
        settings.ui_scale = 1.1;
        settings.send_on_enter = true;
        settings.external_editor_command = String::from("code -g \"{file}:{line}\"");
        settings.blocked_command_patterns.push(String::from("mkfs."));

        save_settings(&paths, &settings)
            .await
            .expect("save settings");
        assert!(paths.settings_file.exists());

        let loaded = load_settings(&paths).await.expect("load settings");
        assert!((loaded.ui_scale - 1.1).abs() < 1e-6);
        assert!(loaded.send_on_enter);
        assert_eq!(loaded.external_editor_command, "code -g \"{file}:{line}\"");
        assert!(loaded.blocked_command_patterns.iter().any(|p| p == "mkfs."));
    }
}
