# Orbit roadmap — future features

## Status (through 1.8.0)

| # | Item | Status |
|---|------|--------|
| 1 | App history | Shipped in 0.4.0 (Orbit records its own). SRUM back-fill not done. |
| 2 | Users tab | Shipped in 0.4.0. |
| 3 | Per-app network (ETW) | Shipped in 0.4.0, admin only. The elevated path is not tested on a real PC yet. |
| 4 | Ctrl+Shift+Esc takeover | Dropped. Replaced by the Ctrl+Shift+O hotkey in 0.4.0. |
| 5 | Auto-start elevated | Not planned: Orbit installs to a user-writable folder, so a silent elevated task would be a privilege-escalation hole. |
| 6 | v1 gaps | Per-process network done (#3). The rest are Windows limits, unchanged. |
| 7 | **Optimize** | Shipped in 0.5.0: health report, startup suggestions, cleanup, boost, driver check. See section 7 and `docs/features/`. |
| 8 | **0.6 list** | Shipped in 0.6.0: GPU name, History right-click, My Rig, motion, Defender scan, guided debloat. See section 8 and `docs/features/`. |
| 9 | **0.7 list** | Shipped in 0.7.0: animated logo in the sidebar, CPU and GPU temperatures. See section 9 and `docs/features/`. |
| 10 | **0.8 list** | Shipped in 0.8.0: Start in tray fix, dismissable startup suggestions, Startup list that stays in sync (with Store app startup tasks). See section 10. |
| 11 | **0.9 list** | Shipped in 0.9.0: per-app rules (priority, processors, efficiency mode on Windows 11, only while in front, only while Boost is on, reset, master switch, backup), see `docs/features/rules.md`. 11c is declined. See section 11. |
| 12 | **1.0 list** | Shipped in 1.0.0: a UI polish pass (no glows, gradient text, uppercase labels or grid background) and Set priority on grouped app rows. See section 12. |
| 13 | **1.1 list** | Shipped in 1.1.0: watchlist pins that survive a restart. See section 13. |
| 14 | **1.2 list** | Shipped in 1.2.0: services shown on svchost rows, a Developer leftovers cleanup category, and a 7-day hold before those leftovers are deleted. See section 14, `docs/features/svchost-services.md` and `docs/features/dev-leftovers.md`. |
| 15 | **1.3 list** | Shipped in 1.3.0: fast folder sizes from the NTFS file table (admin), and a disk map in Biggest folders. See section 15, `docs/features/fast-folder-sizes.md` and `docs/features/disk-map.md`. |
| 16 | **1.4 list** | Shipped in 1.4.0: file search in the Ctrl+K palette (fast index as admin, Windows Search otherwise) and wrong-keyboard-layout matching. See section 16 and `docs/features/file-search.md`. 1.4.1 (after a live test on the owner's PC): opening a result from an elevated Orbit works (it failed with E_NOINTERFACE), and index searches skip names without the query's letters in order, about 6x faster (0.16-0.5 s over 3.4M files). |
| 17 | **1.5 list** | Shipped in 1.5.0: a Usage tab in Network with download and upload for the last hour, 24 hours, 7 or 30 days, and a per-app breakdown (admin). See section 17 and `docs/features/network-usage.md`. 1.5.1: 7 and 30 day totals match the app list. |
| 18 | **1.6 list** | Shipped in 1.6.0: 7 and 30 days read Windows' own per-app data usage (no admin, covers time Orbit was closed). See section 18 and `docs/features/network-usage.md`. |
| 19 | **1.7 list** | Shipped in 1.7.0: an Uninstall apps tab. See section 19 and `docs/features/uninstall-apps.md`. |
| 20 | **1.8 list** | Shipped in 1.8.0: a Storage view (key 5) with the folder list and disk map side by side and a Largest files tab, replacing Biggest folders under Cleanup. It can move one item at a time to the Recycle Bin (never a permanent delete) and refuses system and account folders. See `docs/features/storage.md`. |

Next version: add safety notes to the roughly 300 low-level (`unsafe`) lines that lack one, file by file, each checked against what the code really guarantees.

Next version: use almost no CPU while another window covers Orbit (measured with a game in front: about 1.5 cores in all, 0.8 to 0.9 of them the WebView2 GPU process). Only minimising pauses it today (`src-tauri` `lib.rs`, where the WebView is hidden; `document.hidden` in `motion.js`, `app.js`, `logo.js`). Pause the endless logo pulse (`lt-pulse` in `ui/css/app.css`), the title-bar beat and the Processes and Performance redraws while the window is covered or unfocused. Proof: with Orbit covered, its GPU process stays under 0.1 core over 5 seconds.

Also still open: code signing (needs the owner's country, see `archive/RELEASE-PLAN.md`), and the
real-PC checks 0.4.0 couldn't do here (per-app network as admin, Run as admin end to end,
a real Ctrl+Shift+O press, Start with Windows, backup import, Users actions, battery).

The section numbers in the table refer to `archive/ROADMAP-history.md`, which holds the plans as written.
