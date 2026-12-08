#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;
use uga_window::copilot::acp_client::RealCopilotBackend;
use uga_window::copilot::mock_backend::MockBackend;
use uga_window::copilot::CopilotBackend;
use uga_window::core::diagnostics::DiagnosticsHub;
use uga_window::core::paths::AppPaths;
use uga_window::ui::app::UgaWindowApp;

#[derive(Debug, Parser)]
#[command(name = "UgaWindow", version, about = "Mission Control portátil para GitHub Copilot")]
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

fn main() -> Result<()> {
    let args = CliArgs::parse();
    let paths = AppPaths::detect(args.data_dir)?;
    paths.ensure_dirs()?;

    let diagnostics = DiagnosticsHub::init(&paths.logs_dir)?;

    let log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(diagnostics.latest_log_path())?;
    let filter = if args.debug_rpc {
        EnvFilter::new("debug")
    } else {
        EnvFilter::new("info")
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(log_file)
        .try_init();

    diagnostics.log_general(
        None,
        format!(
            "UgaWindow inicializado (mock={}, data_dir={})",
            args.mock,
            paths.data_dir.display()
        ),
    );
    tracing::info!(
        mock = args.mock,
        data_dir = %paths.data_dir.display(),
        "UgaWindow inicializado"
    );

    if args.smoke_test {
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let rt_handle = rt.handle().clone();

    let backend: Arc<dyn CopilotBackend> = if args.mock {
        Arc::new(MockBackend)
    } else {
        Arc::new(RealCopilotBackend::new(
            paths.clone(),
            None,
            args.debug_rpc,
            Arc::clone(&diagnostics),
        ))
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_resizable(true)
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 620.0])
            .with_title("UgaWindow — GitHub Copilot Mission Control"),
        ..Default::default()
    };

    eframe::run_native(
        "UgaWindow",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(UgaWindowApp::new(
                cc,
                paths,
                rt_handle,
                backend,
                diagnostics,
            )))
        }),
    )
    .map_err(|err| anyhow::anyhow!("Falha ao iniciar janela nativa: {err}"))?;

    Ok(())
}
