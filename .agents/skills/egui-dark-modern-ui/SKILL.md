---
name: egui-dark-modern-ui
description: >-
  Visual design system and egui::Visuals/Style customization guide modeled after
  VS Code Dark Modern and Zed's clean density. Use when styling panels, borders,
  permission cards, session status badges, and inline diff views so the app never
  looks like default gray egui.
---

# `egui` Dark Modern UI Guide

Never ship default `egui::Visuals::dark()` gray chrome. Configure custom `Visuals` and `Style` once at startup (via `cc.egui_ctx.set_visuals(...)` and `set_style(...)`).

## 1. Color Palette (VS Code Dark Modern + Zed Clarity)
- **Window / Main Canvas:** `#181818` (`Color32::from_rgb(24, 24, 24)`)
- **Editor / Content Surface:** `#1E1E1E` (`Color32::from_rgb(30, 30, 30)`)
- **Elevated Card / Panel:** `#252526` (`Color32::from_rgb(37, 37, 38)`)
- **Hover / Active Row:** `#2A2D2E` (`Color32::from_rgb(42, 45, 46)`)
- **1px Hairline Borders:** `#2B2B2B` (subtle) and `#3C3C3C` (interactive/focused)
- **Primary Text:** `#E1E4E8` / `#CCCCCC`
- **Muted / Secondary Text:** `#8B949E`
- **Accent (Primary Action / Focus):** `#0078D4` (fill), `#3794FF` (highlight/link)
- **Semantic Status:**
  - `Running`: `#3794FF`
  - `Permission / Warning`: `#E5A93C`
  - `Done / Success`: `#3FB950`
  - `Error / Denied`: `#F85149`
  - `Idle`: `#6E7681`

## 2. Geometry, Spacing & Typography
- Use crisp 1px borders: `Stroke::new(1.0, border_color)` on frames, inputs, and cards.
- Keep `CornerRadius` tight and consistent (`4.0`–`6.0` px for cards/buttons/inputs; `99.0` for status pills).
- Set `window_shadow: Shadow::NONE` and `popup_shadow` subtle so panels stay flat and sharp.
- Typography scale: `Body` `13.5` px, `Small` `11.5` px, `Monospace` `12.5`–`13.0` px, `Heading` `15.5` px.

## 3. Core Component Patterns
- **Permission Cards:** Elevated `#252526` frame with 1px `#3C3C3C` border plus a 3px amber (`#E5A93C`) left accent bar. Display tool name + target path/command, monospace preview block, and clear action buttons (`Approve`, `Approve Session`, `Deny`) with keyboard hint badges.
- **Session Status Badges:** Compact pill with a 6px colored dot matching semantic status + short label (`Running`, `Needs Approval`, `Done`, `Error`) in `Small` text.
- **Readable Diffs:** Render inside a monospace container (`#181818`). Use translucent tints for changed lines (`+` `#2EA043` at ~15% alpha, `-` `#F85149` at ~15% alpha), muted line-number gutter (`#6E7681`), and soft blue hunk headers (`@@ ... @@` in `#3794FF`).

## Verification Checklist
- Verify contrast, 1px borders, and absence of default egui gray widgets across all panels.
- Run `cargo check`, `cargo clippy --all-targets`, and `cargo test` after UI changes.
