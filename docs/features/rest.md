# Feature: resting while unseen (1.9.0)

Orbit rests its window's page while nothing of the window can be seen: minimised, on another
virtual desktop, or fully covered by other windows. It wakes when any part is seen again.
No commands, events or settings.

File: `src-tauri/src/rest.rs` (started from `lib.rs`).

## How it works

- Every window is looked at every 200 ms; the main window also at once on resize and focus.
- A resting page's WebView2 controller is set invisible, so the page reports `document.hidden`,
  stops drawing and throttles its timers.
- Events still arrive, so watchlist warnings go on. Sampling, rules and history run in Rust.
- Hiding to the tray is handled by `shell.rs`, not here.

## What counts as covering

One or more windows above that together cover all of Orbit's. See-through, click-through,
shaped and overlay windows never count. When unsure, the page stays awake.

## Checks

The unit tests in `rest.rs` cover the covering geometry.
