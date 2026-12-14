#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc;
mod state;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use tauri::{WebviewUrl, WebviewWindowBuilder};
use tracing_subscriber::EnvFilter;

use state::AppState;
use uga_window::copilot::acp_client::RealCopilotBackend;
use uga_window::copilot::mock_backend::MockBackend;
use uga_window::copilot::CopilotBackend;
use uga_window::core::diagnostics::DiagnosticsHub;
use uga_window::core::paths::AppPaths;
use uga_window::core::state::load_all;
use uga_window::customizations::load_automations;
use uga_window::workspace::changes::{detect_external_editor, detect_git_binary};

#[derive(Debug, Parser)]
#[command(name = "UgaWindow", version, about = "Mission Control portátil para GitHub Copilot (Tauri v2)")]
struct CliArgs {
    /// Usa MockBackend determinístico para desenvolvimento e testes sem login.
    #[arg(long)]
    mock: bool,

    /// Habilita logs detalhados de JSON-RPC/ACP.
    #[arg(long)]
    debug_rpc: bool,

    /// Sobrescreve o diretório portátil `./data/`.
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Executa apenas bootstrap portátil e encerra imediatamente (validação de smoke).
    #[arg(long)]
    smoke_test: bool,
}

fn install_panic_hook(crash_log_path: PathBuf, diagnostics: Arc<DiagnosticsHub>) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            String::from("<non-string panic payload>")
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| String::from("<unknown location>"));
        let backtrace = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "=== PANIC [{now}] thread={thread_name} at {location} ===\n{payload}\n\nBacktrace:\n{backtrace}\n\n"
        );
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&crash_log_path)
        {
            use std::io::Write;
            let _ = f.write_all(entry.as_bytes());
            let _ = f.flush();
        }
        diagnostics.log_error(
            None,
            format!("PANIC em thread={thread_name} ({location}): {payload}"),
        );
        default_hook(info);
    }));
}

fn append_crash_line(crash_log_path: &std::path::Path, msg: &str) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(crash_log_path)
    {
        use std::io::Write;
        let _ = writeln!(f, "=== FATAL [{now}] ===\n{msg}\n");
        let _ = f.flush();
    }
}

fn main() {
    if let Err(err) = run_app() {
        eprintln!("Erro fatal ao iniciar UgaWindow: {err:#}");
        if let Ok(paths) = AppPaths::detect(None) {
            append_crash_line(&paths.logs_dir.join("crash-latest.log"), &format!("{err:#}"));
        }
        std::process::exit(1);
    }
}

fn run_app() -> Result<()> {
    let args = CliArgs::parse();
    let paths = AppPaths::detect(args.data_dir)?;
    paths.ensure_dirs()?;

    let diagnostics = DiagnosticsHub::init(&paths.logs_dir)?;
    let crash_log_path = paths.logs_dir.join("crash-latest.log");
    install_panic_hook(crash_log_path.clone(), Arc::clone(&diagnostics));

    let tracing_log_path = paths.logs_dir.join("tracing-latest.log");
    if let Ok(tracing_file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&tracing_log_path)
    {
        let filter = if args.debug_rpc {
            EnvFilter::new("debug")
        } else {
            EnvFilter::new("info")
        };
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(tracing_file)
            .try_init();
    }

    diagnostics.log_general(
        None,
        format!(
            "UgaWindow Tauri v2 inicializado (mock={}, data_dir={}, webview2_dir={})",
            args.mock,
            paths.data_dir.display(),
            paths.webview2_dir.display()
        ),
    );

    if args.smoke_test {
        return Ok(());
    }

    let (root_state, sessions, automations) = tauri::async_runtime::block_on(async {
        let automations = load_automations(&paths.automations_file).await;
        let (root, sessions) = load_all(&paths).await.unwrap_or_default();
        (root, sessions, automations)
    });

    let backend: Arc<dyn CopilotBackend> = if args.mock {
        Arc::new(MockBackend)
    } else {
        Arc::new(RealCopilotBackend::new(
            paths.clone(),
            root_state.settings.custom_copilot_path.clone(),
            args.debug_rpc,
            Arc::clone(&diagnostics),
        ))
    };

    let git_available = detect_git_binary().is_some();
    let external_editor = detect_external_editor();
    let webview2_dir = paths.webview2_dir.clone();

    let app_state = Arc::new(AppState::new(
        paths,
        backend,
        diagnostics,
        root_state,
        sessions,
        automations,
        git_available,
        external_editor,
    ));

    let state_for_exit = Arc::clone(&app_state);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(app_state)
        .setup(move |app| {
            let win = WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::App(PathBuf::from("index.html")),
            )
            .data_directory(webview2_dir)
            .title("UgaWindow — GitHub Copilot Mission Control")
            .decorations(false)
            .resizable(true)
            .inner_size(1380.0, 860.0)
            .min_inner_size(980.0, 640.0)
            .center()
            .build()?;

            let _ = win.set_focus();
            ipc::spawn_background_auth_and_quota(app.handle().clone());
            Ok(())
        })
        .on_window_event(move |_win, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                state_for_exit.root_cancel.cancel();
            }
        })
        .invoke_handler(tauri::generate_handler![
            ipc::bootstrap_state,
            ipc::recheck_auth,
            ipc::refresh_quota,
            ipc::start_login,
            ipc::open_project_folder,
            ipc::remove_project,
            ipc::create_session,
            ipc::create_chat_session,
            ipc::fork_session,
            ipc::restore_to_message,
            ipc::select_session,
            ipc::rename_session,
            ipc::archive_session,
            ipc::unarchive_session,
            ipc::delete_session,
            ipc::restart_session,
            ipc::send_prompt,
            ipc::edit_and_resend_message,
            ipc::enqueue_prompt,
            ipc::steer_prompt,
            ipc::steer_queued_prompt,
            ipc::remove_queued_prompt,
            ipc::take_queued_prompt,
            ipc::resume_queue,
            ipc::cancel_turn,
            ipc::respond_permission,
            ipc::update_session_config,
            ipc::fuzzy_search_files,
            ipc::list_workspace_files,
            ipc::read_workspace_file,
            ipc::save_workspace_file,
            ipc::refresh_changes,
            ipc::revert_changed_file,
            ipc::open_in_ide,
            ipc::runner_detect_quick_commands,
            ipc::runner_add_tab,
            ipc::runner_close_tab,
            ipc::runner_run_command,
            ipc::runner_stop_tab,
            ipc::refresh_customizations,
            ipc::read_doc_file,
            ipc::save_doc_file,
            ipc::create_skill,
            ipc::create_instruction,
            ipc::create_agent,
            ipc::create_hook,
            ipc::toggle_mcp,
            ipc::upsert_mcp,
            ipc::create_automation,
            ipc::delete_automation,
            ipc::run_automation,
            ipc::save_app_settings,
            ipc::get_logs,
            ipc::log_frontend_error,
            ipc::copy_diagnostic_report,
            ipc::open_path_in_explorer,
            ipc::scan_vscode_sessions,
            ipc::import_vscode_sessions,
        ])
        .run(tauri::generate_context!())
        .map_err(|err| anyhow::anyhow!("Falha ao executar Tauri: {err}"))?;

    Ok(())
}
