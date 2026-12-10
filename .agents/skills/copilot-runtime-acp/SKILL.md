---
name: copilot-runtime-acp
description: >-
  Integration patterns for the official GitHub Copilot CLI runtime (copilot --acp
  / JSON-RPC over stdio). Use when implementing CopilotBackend, dynamic model
  discovery, permission oneshot flows, authentication error handling, or
  defensive event parsing.
---

# GitHub Copilot Runtime & ACP Integration

## 1. Binary Inspection First
- Never assume CLI flags or JSON-RPC method names without verifying against `docs/ENV_AUDIT.md` and the installed binary (`copilot --version`, `copilot --help`, `copilot --acp --help`).
- Support resolving `copilot` from `PATH` with an optional configurable fallback (e.g., `gh copilot -- --acp`) only if explicitly verified.

## 2. JSON-RPC over `stdio`
- Spawn with `tokio::process::Command`, `stdin(Stdio::piped())`, `stdout(Stdio::piped())`, `stderr(Stdio::piped())`, and `kill_on_drop(true)`.
- Dedicate separate async tasks for:
  1. **Writer**: reads serialized outbound requests/responses from an `mpsc` channel and flushes `stdin`.
  2. **Stdout Reader**: parses framed JSON-RPC messages (supporting the exact framing confirmed by the binary, e.g., NDJSON or `Content-Length` headers).
  3. **Stderr Drainer**: continuously reads `stderr` lines into a ring buffer / log channel so the OS pipe buffer never deadlocks.

## 3. Dynamic Model & Capability Discovery
- Query available models, Copilot Fusion effort tiers (`Standard`, `High`, `Max`), and subscription-exclusive models dynamically during session/runtime initialization.
- Never hardcode model lists in UI or backend code; handle empty or partial capability responses gracefully.

## 4. Permission Requests via `oneshot`
- When the runtime requests tool/command approval, generate a `tokio::sync::oneshot::channel::<PermissionDecision>()`.
- Send the request payload + `oneshot::Sender` to the UI/state and emit the `session:event` Tauri event (`app.emit`).
- Await the `oneshot::Receiver` inside `tokio::select!` alongside the session `CancellationToken`. Fail closed (deny) if the receiver is dropped or cancelled.

## 5. Auth Errors & Defensive Parsing
- Map missing binary, unauthenticated/expired session, rate-limit, and child crash into typed `thiserror` variants with actionable UI remediation steps.
- Use `#[serde(default)]` on structs and fallback variants (`#[serde(other)]` or `Unknown(serde_json::Value)`) on event/model enums so newly added protocol fields or models never break deserialization.
- Keep all runtime code behind `CopilotBackend` with a deterministic `MockBackend` (`--mock`) for offline tests.
