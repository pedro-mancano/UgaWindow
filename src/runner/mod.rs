use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Cor ANSI simplificada para renderização no terminal do Runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnsiColor {
    #[default]
    Default,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    Muted,
}

/// Segmento estilizado de uma linha de saída do Runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnsiSpan {
    pub text: String,
    pub color: AnsiColor,
    pub bold: bool,
}

/// Eventos emitidos pelo Runner em streaming.
#[derive(Debug, Clone)]
pub enum RunnerEvent {
    OutputLine {
        session_id: Uuid,
        tab_id: Uuid,
        is_stderr: bool,
        spans: Vec<AnsiSpan>,
        raw_text: String,
    },
    Finished {
        session_id: Uuid,
        tab_id: Uuid,
        exit_code: Option<i32>,
        cancelled: bool,
    },
    Error {
        session_id: Uuid,
        tab_id: Uuid,
        message: String,
    },
}

/// Estado de uma aba individual de Background Task no Runner.
#[derive(Debug, Clone, Serialize)]
pub struct RunnerTabState {
    pub id: Uuid,
    pub title: String,
    pub command_input: String,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    pub running: bool,
    pub last_command: String,
    pub last_exit_code: Option<i32>,
    pub lines: Vec<(Vec<AnsiSpan>, String)>,
}

impl RunnerTabState {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            command_input: String::new(),
            history: Vec::new(),
            history_idx: None,
            running: false,
            last_command: String::new(),
            last_exit_code: None,
            lines: Vec::new(),
        }
    }
}

/// Comando rápido auto-detectado para o projeto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuickCommand {
    pub label: String,
    pub command: String,
}

/// Auto-detecta comandos úteis com base nos arquivos presentes no diretório da sessão.
pub fn detect_quick_commands(working_dir: &Path) -> Vec<QuickCommand> {
    let mut cmds = Vec::new();
    if working_dir.join("Cargo.toml").exists() {
        cmds.push(QuickCommand {
            label: String::from("cargo check"),
            command: String::from("cargo check"),
        });
        cmds.push(QuickCommand {
            label: String::from("cargo test"),
            command: String::from("cargo test"),
        });
        cmds.push(QuickCommand {
            label: String::from("cargo clippy"),
            command: String::from("cargo clippy --all-targets"),
        });
    }
    if working_dir.join("package.json").exists() {
        cmds.push(QuickCommand {
            label: String::from("npm test"),
            command: String::from("npm test"),
        });
        cmds.push(QuickCommand {
            label: String::from("npm run build"),
            command: String::from("npm run build"),
        });
    }
    if working_dir.join("pyproject.toml").exists() || working_dir.join("requirements.txt").exists() {
        cmds.push(QuickCommand {
            label: String::from("pytest"),
            command: String::from("pytest"),
        });
    }
    if working_dir.join("go.mod").exists() {
        cmds.push(QuickCommand {
            label: String::from("go test ./..."),
            command: String::from("go test ./..."),
        });
    }
    cmds
}

/// Executa um comando usando o shell nativo do SO com streaming de stdout/stderr e cancelamento limpo.
pub async fn run_command_stream(
    session_id: Uuid,
    tab_id: Uuid,
    working_dir: PathBuf,
    command: String,
    tx: mpsc::UnboundedSender<RunnerEvent>,
    cancel: CancellationToken,
) -> Result<()> {
    let mut cmd = build_shell_command(&command, &working_dir);
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Falha ao iniciar comando: {command}"))?;
    let pid = child.id();

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_out = tx.clone();
    let out_task = tokio::spawn(async move {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let (spans, raw_text) = parse_ansi_line(&line);
                let _ = tx_out.send(RunnerEvent::OutputLine {
                    session_id,
                    tab_id,
                    is_stderr: false,
                    spans,
                    raw_text,
                });
            }
        }
    });

    let tx_err = tx.clone();
    let err_task = tokio::spawn(async move {
        if let Some(err) = stderr {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let (spans, raw_text) = parse_ansi_line(&line);
                let _ = tx_err.send(RunnerEvent::OutputLine {
                    session_id,
                    tab_id,
                    is_stderr: true,
                    spans,
                    raw_text,
                });
            }
        }
    });

    let mut cancelled = false;
    let exit_code = tokio::select! {
        _ = cancel.cancelled() => {
            cancelled = true;
            kill_process_tree(pid, &mut child).await;
            None
        }
        status = child.wait() => {
            match status {
                Ok(s) => s.code(),
                Err(err) => {
                    let _ = tx.send(RunnerEvent::Error {
                        session_id,
                        tab_id,
                        message: format!("Erro aguardando comando: {err}"),
                    });
                    None
                }
            }
        }
    };

    let _ = tokio::join!(out_task, err_task);
    let _ = tx.send(RunnerEvent::Finished {
        session_id,
        tab_id,
        exit_code,
        cancelled,
    });
    Ok(())
}

/// Formata saída/erro do Runner para envio direto ao composer do Copilot.
pub fn format_output_for_copilot(
    command: &str,
    exit_code: Option<i32>,
    lines: &[String],
) -> String {
    let tail_start = lines.len().saturating_sub(120);
    let body = lines[tail_start..].join("\n");
    let code_str = exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| String::from("interrompido"));
    format!(
        "Comando executado: `{command}` (exit code: {code_str})\n\n```text\n{body}\n```"
    )
}

fn build_shell_command(command: &str, working_dir: &Path) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let mut cmd = tokio::process::Command::new("powershell.exe");
        cmd.current_dir(working_dir)
            .args(["-NoLogo", "-NoProfile", "-Command", command])
            .creation_flags(0x0800_0000);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.current_dir(working_dir).args(["-c", command]);
        cmd
    }
}

async fn kill_process_tree(pid: Option<u32>, child: &mut tokio::process::Child) {
    #[cfg(windows)]
    if let Some(pid) = pid {
        let mut killer = tokio::process::Command::new("taskkill");
        killer
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000);
        let _ = killer.status().await;
    }
    let _ = child.kill().await;
}

/// Parser leve de códigos ANSI SGR básicos (`\x1b[...m`).
pub fn parse_ansi_line(input: &str) -> (Vec<AnsiSpan>, String) {
    let mut spans = Vec::new();
    let mut raw = String::new();
    let mut current_color = AnsiColor::Default;
    let mut bold = false;

    let mut rest = input;
    while let Some(esc_idx) = rest.find('\x1b') {
        let prefix = &rest[..esc_idx];
        if !prefix.is_empty() {
            raw.push_str(prefix);
            spans.push(AnsiSpan {
                text: prefix.to_string(),
                color: current_color,
                bold,
            });
        }
        let after_esc = &rest[esc_idx + 1..];
        if let Some(stripped) = after_esc.strip_prefix('[') {
            if let Some(m_idx) = stripped.find('m') {
                let codes = &stripped[..m_idx];
                apply_sgr_codes(codes, &mut current_color, &mut bold);
                rest = &stripped[m_idx + 1..];
                continue;
            }
        }
        rest = after_esc;
    }

    if !rest.is_empty() {
        raw.push_str(rest);
        spans.push(AnsiSpan {
            text: rest.to_string(),
            color: current_color,
            bold,
        });
    }

    if spans.is_empty() {
        spans.push(AnsiSpan {
            text: String::new(),
            color: AnsiColor::Default,
            bold: false,
        });
    }

    (spans, raw)
}

fn apply_sgr_codes(codes: &str, color: &mut AnsiColor, bold: &mut bool) {
    if codes.is_empty() {
        *color = AnsiColor::Default;
        *bold = false;
        return;
    }
    for part in codes.split(';') {
        match part {
            "0" => {
                *color = AnsiColor::Default;
                *bold = false;
            }
            "1" => *bold = true,
            "22" => *bold = false,
            "31" | "91" => *color = AnsiColor::Red,
            "32" | "92" => *color = AnsiColor::Green,
            "33" | "93" => *color = AnsiColor::Yellow,
            "34" | "94" => *color = AnsiColor::Blue,
            "35" | "95" => *color = AnsiColor::Magenta,
            "36" | "96" => *color = AnsiColor::Cyan,
            "90" => *color = AnsiColor::Muted,
            "39" => *color = AnsiColor::Default,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn ansi_parser_extracts_colors_and_plain_text() {
        let (spans, raw) = parse_ansi_line("\x1b[1;31merror\x1b[0m: failed");
        assert_eq!(raw, "error: failed");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].color, AnsiColor::Red);
        assert!(spans[0].bold);
        assert_eq!(spans[1].color, AnsiColor::Default);
    }

    #[test]
    fn quick_commands_detect_cargo() {
        let tmp = TempDir::new().expect("temp");
        std::fs::write(tmp.path().join("Cargo.toml"), "[package]\nname=\"x\"\n").expect("write");
        let cmds = detect_quick_commands(tmp.path());
        assert!(cmds.iter().any(|c| c.command == "cargo test"));
    }

    #[tokio::test]
    async fn runner_streams_output_and_exit_code() {
        let tmp = TempDir::new().expect("temp");
        let (tx, mut rx) = mpsc::unbounded_channel();
        let cancel = CancellationToken::new();
        let sid = Uuid::new_v4();
        let tid = Uuid::new_v4();

        run_command_stream(
            sid,
            tid,
            tmp.path().to_path_buf(),
            String::from("echo uga-runner-ok"),
            tx,
            cancel,
        )
        .await
        .expect("run");

        let mut saw_output = false;
        let mut exit_code = None;
        while let Some(ev) = rx.recv().await {
            match ev {
                RunnerEvent::OutputLine { raw_text, tab_id, .. }
                    if tab_id == tid && raw_text.contains("uga-runner-ok") =>
                {
                    saw_output = true;
                }
                RunnerEvent::Finished {
                    exit_code: c,
                    tab_id,
                    ..
                } if tab_id == tid => {
                    exit_code = c;
                    break;
                }
                _ => {}
            }
        }
        assert!(saw_output);
        assert_eq!(exit_code, Some(0));
    }

    #[tokio::test]
    async fn runner_supports_two_concurrent_tabs_with_independent_cancel() {
        let tmp = TempDir::new().expect("temp");
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sid = Uuid::new_v4();
        let tab1 = Uuid::new_v4();
        let tab2 = Uuid::new_v4();
        let cancel1 = CancellationToken::new();
        let cancel2 = CancellationToken::new();

        let c1_clone = cancel1.clone();
        let dir1 = tmp.path().to_path_buf();
        let tx1 = tx.clone();
        let h1 = tokio::spawn(async move {
            let cmd = if cfg!(windows) {
                "Start-Sleep -Seconds 15"
            } else {
                "sleep 15"
            };
            run_command_stream(sid, tab1, dir1, cmd.to_string(), tx1, c1_clone).await
        });

        let dir2 = tmp.path().to_path_buf();
        let tx2 = tx.clone();
        let h2 = tokio::spawn(async move {
            run_command_stream(
                sid,
                tab2,
                dir2,
                String::from("echo tab2-parallel-ok"),
                tx2,
                cancel2,
            )
            .await
        });

        // Cancela apenas a aba 1; aba 2 deve concluir normalmente
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        cancel1.cancel();

        h1.await.expect("join1").expect("run1");
        h2.await.expect("join2").expect("run2");
        drop(tx);

        let mut tab1_cancelled = false;
        let mut tab2_ok = false;
        let mut tab2_output = false;
        while let Some(ev) = rx.recv().await {
            match ev {
                RunnerEvent::OutputLine {
                    tab_id, raw_text, ..
                } if tab_id == tab2 && raw_text.contains("tab2-parallel-ok") => {
                    tab2_output = true;
                }
                RunnerEvent::Finished {
                    tab_id, cancelled, ..
                } if tab_id == tab1 => {
                    tab1_cancelled = cancelled;
                }
                RunnerEvent::Finished {
                    tab_id,
                    exit_code,
                    cancelled,
                    ..
                } if tab_id == tab2 => {
                    tab2_ok = !cancelled && exit_code == Some(0);
                }
                _ => {}
            }
        }

        assert!(tab1_cancelled);
        assert!(tab2_output);
        assert!(tab2_ok);
    }
}
