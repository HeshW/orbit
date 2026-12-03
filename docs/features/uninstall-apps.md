# Feature: Uninstall apps (v1.7)

A tab like Windows' Installed apps page for classic (non-Store) programs.
Shapes are in `docs/CONTRACT.md` ("v1.7").

Files: `src-tauri/src/apps.rs` (tests in `apps/tests.rs`), `ui/js/views/apps.js`,
`ui/js/mock/apps.js`, `ui/css/views/lists.css`, `tests/ui-smoke.mjs`.

## The list

- Subkeys of `Software\Microsoft\Windows\CurrentVersion\Uninstall` in HKLM (64-bit and 32-bit
  views) and HKCU.
- Hidden: no `DisplayName`, `SystemComponent=1`, a `ParentKeyName`, a `ReleaseType` naming an
  update or hotfix, or nothing to uninstall with. These are the filters other open-source
  uninstallers use.
- Size is `EstimatedSize`, date is `InstallDate`; many installers record neither.
- Store (MSIX) apps are not in these keys and are not listed.
- Search is the titlebar search (name, publisher, version). The list re-reads when the tab is
  shown, on Refresh and after an uninstall.

## Uninstalling

- Always confirmed first. Runs `UninstallString`, never `QuietUninstallString`; Windows
  Installer products run `msiexec /X{code}` (their string often only repairs).
- `NoRemove=1` entries have the button disabled.
- Orbit waits for the uninstaller and the processes it starts (NSIS copies itself and exits),
  or until the registry entry is gone, for at most 30 minutes.
- Guards in Rust: the command comes from the registry, not the UI; bare program names resolve
  only to the Windows folders; an elevated Orbit refuses per-user (HKCU) entries, which any
  program running as the user can write.

## Tests

- Rust (`cargo test apps::`): filters, dates, command parsing, and an end-to-end uninstall of a
  throwaway HKCU entry whose uninstaller deletes it from a child process.
  `cargo test print_installed -- --ignored --nocapture` prints this PC's list (read only).
- UI smoke: "uninstall apps".
