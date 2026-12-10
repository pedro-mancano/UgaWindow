use std::path::Path;

use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use uga_window::copilot::mock_backend::MockBackend;
use uga_window::copilot::{AgentEvent, CopilotBackend, PromptRequest};
use uga_window::core::models::{
    ChangeKind, ContextTier, EffortLevel, PermissionDecision, PermissionMode, Project, Session,
};
use uga_window::core::paths::{AppPaths, BinarySource};
use uga_window::core::state::{load_all, save_root_state, save_session, PersistedAppState};
use uga_window::runner::{detect_quick_commands, run_command_stream, RunnerEvent};
use uga_window::workspace::changes::{
    compute_changes_sync, revert_file_sync, WorkspaceSnapshot,
};
use uga_window::workspace::indexer::WorkspaceIndex;

#[tokio::test]
async fn integration_portable_paths_and_persistence() {
    let tmp = TempDir::new().expect("temp");
    let paths = AppPaths::from_root(tmp.path().to_path_buf());
    paths.ensure_dirs().expect("ensure dirs");

    std::fs::create_dir_all(&paths.bin_dir).expect("bin dir");
    let sidecar = paths.sidecar_copilot_path();
    std::fs::write(&sidecar, b"sidecar").expect("write sidecar");
    let resolved = paths.resolve_copilot_binary(None).expect("resolve");
    assert_eq!(resolved.source, BinarySource::PortableSidecar);

    let project = Project {
        name: String::from("Portatil"),
        root_path: tmp.path().to_path_buf(),
        ..Project::default()
    };
    let session = Session {
        project_id: project.id,
        title: String::from("Teste Portátil"),
        working_dir: tmp.path().to_path_buf(),
        ..Session::default()
    };
    let root = PersistedAppState {
        projects: vec![project],
        session_ids: vec![session.id],
        active_session_id: Some(session.id),
        ..PersistedAppState::default()
    };
    save_root_state(&paths, &root).await.expect("save root");
    save_session(&paths, &session).await.expect("save session");

    let (loaded_root, loaded_sessions) = load_all(&paths).await.expect("load all");
    assert_eq!(loaded_root.projects.len(), 1);
    assert_eq!(loaded_sessions.len(), 1);
}

#[test]
fn integration_pure_rust_diff_and_fuzzy_index_without_git() {
    let tmp = TempDir::new().expect("temp");
    let root = tmp.path();
    std::fs::write(root.join(".gitignore"), "target/\n*.tmp\n").expect("gitignore");
    std::fs::create_dir_all(root.join("src")).expect("src");
    std::fs::create_dir_all(root.join("target")).expect("target");
    std::fs::write(root.join("src/lib.rs"), "pub fn v1() {}\n").expect("lib");
    std::fs::write(root.join("target/out.bin"), "ignored").expect("target file");

    let index = WorkspaceIndex::build_sync(root).expect("index");
    let hits = index.fuzzy_search("lib", 5);
    assert_eq!(hits.first().map(|h| h.rel_display.as_str()), Some("src/lib.rs"));
    assert!(!index.files.iter().any(|f| f.rel_display.starts_with("target/")));

    let baseline = WorkspaceSnapshot::capture_sync(root).expect("snap");
    std::fs::write(root.join("src/lib.rs"), "pub fn v2() {}\n").expect("modify");
    std::fs::write(root.join("src/extra.rs"), "pub fn extra() {}\n").expect("add");

    let (changes, summary) = compute_changes_sync(root, &baseline).expect("diff");
    assert_eq!(summary.files_changed, 2);
    assert!(changes
        .iter()
        .any(|c| c.kind == ChangeKind::Modified && c.rel_path == Path::new("src/lib.rs")));
    assert!(changes
        .iter()
        .any(|c| c.kind == ChangeKind::Added && c.rel_path == Path::new("src/extra.rs")));

    revert_file_sync(root, Path::new("src/lib.rs"), &baseline).expect("revert lib");
    revert_file_sync(root, Path::new("src/extra.rs"), &baseline).expect("revert extra");
    let (_, after) = compute_changes_sync(root, &baseline).expect("diff after");
    assert_eq!(after.files_changed, 0);
}

#[tokio::test]
async fn integration_mock_backend_fusion_permission_and_runner() {
    let tmp = TempDir::new().expect("temp");
    std::fs::write(tmp.path().join("Cargo.toml"), "[package]\nname=\"demo\"\n").expect("cargo");
    assert!(detect_quick_commands(tmp.path())
        .iter()
        .any(|q| q.command == "cargo check"));

    let backend = MockBackend;
    let (_, catalog) = backend.check_auth_and_discover().await;
    assert!(catalog.models.iter().any(|m| m.is_fusion));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let cancel = CancellationToken::new();
    let req = PromptRequest {
        session_id: Uuid::new_v4(),
        remote_session_id: None,
        working_dir: tmp.path().to_path_buf(),
        prompt: String::from("Executar validação"),
        attachments: vec![],
        model_id: String::from("auto"),
        effort: EffortLevel::Max,
        context_tier: ContextTier::Default,
        permission_mode: PermissionMode::Manual,
        agent_mode: String::from("agent"),
        session_allowed_tools: vec![],
        blocked_patterns: vec![],
    };

    let task = tokio::spawn(async move { backend.send_prompt(req, tx, cancel).await });
    let mut saw_perm = false;
    let mut saw_done = false;
    while let Some(ev) = rx.recv().await {
        match ev {
            AgentEvent::PermissionRequested { responder, .. } => {
                saw_perm = true;
                let _ = responder.send(PermissionDecision::AllowOnce);
            }
            AgentEvent::Completed { .. } => {
                saw_done = true;
                break;
            }
            _ => {}
        }
    }
    task.await.expect("join").expect("ok");
    assert!(saw_perm && saw_done);

    let (rtx, mut rrx) = mpsc::unbounded_channel();
    let rcancel = CancellationToken::new();
    run_command_stream(
        Uuid::new_v4(),
        Uuid::new_v4(),
        tmp.path().to_path_buf(),
        String::from("echo integration-runner-ok"),
        rtx,
        rcancel,
    )
    .await
    .expect("runner");
    let mut saw_runner = false;
    while let Some(rev) = rrx.recv().await {
        match rev {
            RunnerEvent::OutputLine { raw_text, .. }
                if raw_text.contains("integration-runner-ok") =>
            {
                saw_runner = true;
            }
            RunnerEvent::Finished { exit_code, .. } => {
                assert_eq!(exit_code, Some(0));
                break;
            }
            _ => {}
        }
    }
    assert!(saw_runner);
}

#[tokio::test]
async fn integration_archive_session_to_done_and_reopen_portable() {
    let tmp = TempDir::new().expect("temp");
    let paths = AppPaths::from_root(tmp.path().to_path_buf());
    paths.ensure_dirs().expect("ensure dirs");

    let project = Project {
        name: String::from("ProjDone"),
        root_path: tmp.path().to_path_buf(),
        ..Project::default()
    };
    let mut session = Session {
        project_id: project.id,
        title: String::from("Tarefa Finalizada"),
        working_dir: tmp.path().to_path_buf(),
        archived: true,
        ..Session::default()
    };
    let root = PersistedAppState {
        projects: vec![project],
        session_ids: vec![session.id],
        active_session_id: None,
        ..PersistedAppState::default()
    };
    save_root_state(&paths, &root).await.expect("save root");
    save_session(&paths, &session).await.expect("save session");

    let (_, loaded) = load_all(&paths).await.expect("load all");
    assert_eq!(loaded.len(), 1);
    assert!(loaded[0].archived);

    session.archived = false;
    save_session(&paths, &session).await.expect("reopen session");
    let (_, reopened) = load_all(&paths).await.expect("load reopened");
    assert!(!reopened[0].archived);
}
