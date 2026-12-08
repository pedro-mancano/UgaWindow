---
name: rust-egui-tokio
description: >-
  Architecture and implementation patterns for native Rust desktop apps built with
  eframe/egui and tokio. Use when designing or modifying UI-to-async bridges,
  task cancellation, keyboard-driven autocomplete popups, streaming output scroll,
  or egui_extras layouts.
---

# Rust `eframe`/`egui` + `tokio` Patterns

## 1. Async Bridge Without Blocking FPS
- Spawn a dedicated multi-threaded `tokio::runtime::Runtime` outside the UI thread; store only `tokio::runtime::Handle` and channel endpoints inside the `eframe::App` state.
- **Never** call `block_on`, `std::fs`, `std::process::Command`, or blocking network I/O inside `eframe::App::update`.
- UI -> Worker: send commands via `mpsc::UnboundedSender<UiCommand>` (or bounded `try_send`).
- Worker -> UI: send events via `mpsc::UnboundedSender<AppEvent>` and **always** call `ctx.request_repaint()` right after sending so the UI wakes immediately even when idle.
- In `update()`, drain incoming events with a bounded loop (`while let Ok(ev) = self.rx.try_recv()`) capped per frame (e.g., 128–256 events) to keep frame times predictable.

## 2. Clean Task Cancellation & Shutdown
- Associate each session or active turn with a `CancellationToken` (from `tokio_util::sync::CancellationToken`) or `AbortHandle`.
- Child processes (`copilot`, `git`) must use `tokio::process::Command::kill_on_drop(true)`.
- On `eframe::App::on_exit`, cancel the root `CancellationToken` and drop senders so background workers exit cleanly without orphaned processes.

## 3. Keyboard-Driven Autocomplete Popup (`/` commands, `@` files)
- Detect trigger prefix (`/`, `@`) from the `TextEdit` buffer and cursor state.
- **Before** rendering `egui::TextEdit`, intercept navigation keys (`ArrowUp`, `ArrowDown`, `Tab`, `Enter`, `Escape`) when the popup is open via `ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))` so the `TextEdit` does not move the caret or insert a newline.
- Render the popup inside `egui::Area::new(...).order(egui::Order::Foreground)` anchored to `text_edit_response.rect` (above or below depending on available viewport space).

## 4. Streaming Text Without Stealing Scroll
- Track a `stick_to_bottom: bool` flag per session view.
- Before appending streamed chunks, check whether the `ScrollArea` is currently at (or within a few pixels of) the bottom (`state.offset.y + rect.height() >= content_height - threshold`).
- Only call `ui.scroll_to_cursor(Some(egui::Align::BOTTOM))` or set `scroll_offset` when `stick_to_bottom` is `true`. If the user scrolls up, disable `stick_to_bottom` and show a compact "Jump to bottom" button.

## 5. `egui_extras` Usage
- Use `egui_extras::StripBuilder` for deterministic split panes (sidebar, chat, inspector) and `egui_extras::TableBuilder` for dense lists/diff tables instead of manual `Grid` allocations.
- Avoid per-frame heap allocations (`String::from`, `Vec::collect`) inside tight `TableBuilder` row closures.

## Verification Checklist
- Run `cargo check`, `cargo clippy --all-targets`, and `cargo test` before finishing any task.
