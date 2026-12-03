# Orbit roadmap — future features

## Status (through 1.7.0)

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

Also still open: code signing (needs the owner's country, see `RELEASE-PLAN.md`), and the
real-PC checks 0.4.0 couldn't do here (per-app network as admin, Run as admin end to end,
a real Ctrl+Shift+O press, Start with Windows, backup import, Users actions, battery).

---

The sections below were written before 0.4.0. Sections 1-6 are kept for the reasoning;
section 7 is new.

Planning only. No code yet. This file describes six things the owner wants to add,
how each would fit Orbit's real architecture (see `CONTRACT.md`), what admin rights
each needs, the risks, and a rough size (S / M / L). A recommended order is at the end.

Technical claims are checked against Microsoft's docs where noted. Anything I could
not verify is marked **(unverified)**.

Quick orientation on the current build, so the plan lands in the right place:

- The backend is split into modules owned separately: **core** (`sampler.rs`, `pdh.rs`,
  `winenum.rs`, `model.rs`, `lib.rs`), **actions** (`actions.rs`, `icons.rs`),
  **system-lists** (`startup.rs`, `services.rs`). Every Tauri command is registered in
  `lib.rs` `generate_handler![...]`.
- One background thread in `sampler.rs` (`run_loop`) samples once per tick and emits
  `orbit://snapshot`. That is the only live data pump; a new per-app counter that has to
  update every second belongs here, not in a command.
- The UI is plain HTML/CSS/JS. A new tab = a new `nav-item`, a `section#view-*` in
  `index.html`, a `js/views/*.js` module with `mount()`, and a CSS file. Commands are
  called through `api.js` `call(cmd, args)`.
- Orbit already carries the pieces several of these features need: `isAdmin` in
  `StaticInfo`, a working **Restart as administrator** (`actions::restart_as_admin`,
  ShellExecute "runas"), the `Win32_System_RemoteDesktop` feature is already in
  `Cargo.toml`, and the registry read/write plumbing lives in `startup.rs`.

A general note the owner already knows: Orbit ships unelevated by default. Four of these
six features need admin for at least part of what they do. The pattern to reuse is the
one Startup and Services already use — show the data we can read unelevated, and put a
clear "Try Restart as administrator" on the actions that need it, rather than demanding
elevation up front.

---

## 1. App history (30-day per-app usage)

**What it does for the user.** A tab like Task Manager's "App history": per app, totals
over ~30 days for CPU time, network data, metered network, and tile updates. Good for
"what's been eating my data cap this month".

**Where Windows keeps this.** Task Manager reads **SRUM** (System Resource Usage
Monitor), an ESE/"Jet Blue" database at `C:\Windows\System32\sru\SRUDB.dat`. Confirmed:
the file path and ESE format, that Task Manager's App history and the battery-usage
screens are generated from it, and that it holds separate tables for application resource
usage and for per-app network bytes sent/received (verified via multiple forensic write-ups;
the exact table GUIDs are documented but I'd confirm them against a live system — **(unverified)** at the GUID level).

The catch: the file is **held open by the DPS service** (Diagnostic Policy Service) while
Windows runs, and reading the ESE database needs the ESE API plus admin. Three ways in:

1. **Read SRUM directly (ESE API).** Open the live DB read-only, or make a volume-shadow
   copy / plain copy first and read that. This gives true 30-day history on first run
   with no waiting. But: needs admin; needs an ESE reader (either the `windows`/ESENT
   bindings or a crate); SRUM only flushes to disk periodically (roughly hourly
   **(unverified)**), so recent activity may be missing; and the table schema is
   undocumented and has shifted between Windows builds, so parsing is fragile. This is
   also exactly the access pattern security tools watch for, so antivirus may look twice.
2. **Orbit collects its own history.** The sampler already has per-process CPU and
   per-interface network every tick. Roll those up per exe name into a small local
   store (e.g. a JSON or SQLite file in Orbit's app-data folder), aggregated by day,
   pruned at 30 days. No admin, no fragile parsing, no AV concern, and it matches what
   Orbit actually measured. Downside: history only starts the day the user installs
   Orbit and only covers time Orbit was running. CPU *time* and network bytes work well
   this way; **metered network** and **tile updates** are not things Orbit samples today
   and would need extra work (metered state via the WinRT/connection-cost APIs; tile
   updates are not practically observable outside SRUM).
3. **Hybrid.** Orbit collects its own from day one, and *optionally*, when run as admin,
   back-fills the first view from SRUM so the user isn't staring at an empty table.

**Recommended:** start with **option 2** (Orbit's own history). It is the honest,
low-risk version and fits the sampler we already have. Treat SRUM back-fill as a later
"nice to have" behind the admin badge, and don't promise metered/tile columns in the
first cut — label the columns we can actually fill (CPU time, network, metered if we add
the cost API).

**Module / UI.** New `history.rs` in core (owns the rollup store + a `get_app_history`
command), a hook in `sampler.rs::run_loop` to feed it each tick, a new `06 / History`
tab (`views/history.js`). No new Cargo features for option 2; option 1/3 later would add
ESENT.

**Admin:** none for option 2; **admin required** for any SRUM reading.
**Risks:** empty-until-populated expectation (set it in the UI copy); store growth (cap
it); SRUM parsing fragility and AV attention if we go that route.
**Effort:** **M** for option 2 (sampler rollup + store + tab). **L** if SRUM reading is included.

---

## 2. Users tab (sessions)

**What it does for the user.** Lists the logged-in users / sessions on this PC with their
session state (active, disconnected), and per-session CPU/memory totals. Actions:
**Disconnect**, **Sign out** (log off), **Send message**. This is Task Manager's Users tab.

**How it works.** The Remote Desktop Services (WTS) APIs, all in `wtsapi32`:

- `WTSEnumerateSessions` — list sessions (id, station name, state).
- `WTSQuerySessionInformation` — per session: user name, domain, client name, etc.
- `WTSDisconnectSession` — disconnect.
- `WTSLogoffSession` — sign out.
- `WTSSendMessageW` — pop a message box on that session's desktop (title, body, style,
  timeout; use `bWait = FALSE` for a fire-and-forget notice).

Per-session CPU/memory isn't a WTS call — Orbit already has every process with a user and
CPU/memory in the snapshot. Map each process to its session with
`ProcessIdToSessionId` and sum per session. That reuses data we already sample.

**Admin / permissions (verified against Microsoft docs).**

- Enumerating and querying sessions: fine for the current user; reading *other* users'
  details reliably wants elevation.
- `WTSLogoffSession` on **another user's** session needs the **Reset** permission;
  `WTSSendMessage` to another session needs the **Message** permission; disconnect needs
  **Disconnect**. In practice, acting on another user means running as admin. A user
  already has full rights over **their own** session (Microsoft: "After a user logs on to
  a session, the user is granted all other Remote Desktop Services permissions for his or
  her session").

So: without admin, Orbit can show the list and let you act on your *own* session; the
Disconnect/Sign-out/Message buttons on *other* users get the same "Try Restart as
administrator" treatment the rest of Orbit uses.

**Module / UI.** New `users.rs` (system-lists family) with `list_users`,
`disconnect_session`, `logoff_session`, `send_session_message`. A `07 / Users` tab.
`WTS_CURRENT_SERVER_HANDLE` means no need to open a server handle. `Win32_System_RemoteDesktop`
is **already** enabled in `Cargo.toml`, so no Cargo change.

**Risks:** destructive actions — sign-out/disconnect can lose the other user's unsaved
work (Microsoft warns of this explicitly). Reuse Orbit's `confirmDialog({ danger: true })`.
Don't offer to sign out session 0 / the current session in a way that locks the user out.
**Effort:** **M**. The WTS calls are straightforward; the care is in the confirmations and
the per-session rollup.

---

## 3. Per-app network usage (live, via ETW)

**What it does for the user.** Fills the gap the proposal already admits: a real
bytes/sec sent and received **per process**, not just the machine total. Would light up a
"Network" column in Processes and a "Top network" tile in Performance.

**How it works.** There is no cheap per-process network counter in Windows; you have to
trace it. Options:

- **ETW, `Microsoft-Windows-Kernel-Network` provider.** A real-time trace session that
  emits a send/receive event per TCP/UDP datagram, each carrying the PID and the byte
  size. Orbit aggregates those into per-PID rates between sampler ticks. This is how
  per-process network is actually done on Windows. Verified: the provider's events carry
  PID and size and are commonly used exactly this way (e.g. Velociraptor's KernelNetwork
  artifact); the precise event-ID → direction mapping should be taken from the provider
  manifest rather than memorised **(unverified at the event-ID level)**.
- **`GetPerTcpConnectionEStats` / `SetPerTcpConnectionEStats`.** Per-TCP-connection byte
  counters. Verified against Microsoft docs: enabling eStats **requires Administrators**
  (`SetPerTcpConnectionEStats` returns `ERROR_ACCESS_DENIED` otherwise) and the app must
  be manifested `requireAdministrator` or run elevated. It is TCP-only (no UDP), per
  connection (you still map connection→PID via the TCP table), and extended stats are off
  by default so you must enable them per connection. Workable but partial.
- **Rust ETW crates.** `ferrisetw` (a Rust port of KrabsETW; latest 1.2.0, depends on
  `windows` ^0.57) or the lower-level `krabsetw` route. `ferrisetw` on `windows` 0.57 vs
  Orbit's 0.58 is a near-miss — would need checking for compatibility, else hand-roll the
  consumer against the `windows` ETW bindings Orbit already pulls in.

**Admin (verified).** Starting an ETW trace session needs **administrator, or membership
of Performance Log Users, or a LocalSystem/LocalService/NetworkService service**
(`StartTrace` returns `ERROR_ACCESS_DENIED` otherwise). So an ordinary user running Orbit
normally needs **Restart as administrator** for this to work at all.

**Cost.** A real-time kernel-network trace is a steady stream of events — one per packet-ish
— which is real CPU and allocation overhead on a busy machine, and the opposite of the
light once-a-second sampler Orbit runs today. It must run on its **own** thread/consumer,
be **opt-in** (off by default), and stop cleanly. Microsoft is blunt that ETW sessions are
a limited system resource (max ~64 on a system; ~8 system loggers) and that a session left
running after the app exits **persists** — so Orbit must name its session descriptively and
tear it down on exit (reuse the `RunEvent::Exit` hook that already resumes suspended
processes).

**Module / UI.** New `etwnet.rs` in core: owns the trace session + a `Mutex<HashMap<pid,
counters>>` the sampler reads each tick to fill `netRxBps`/`netTxBps` on `ProcessRow` /
`DynRow` (contract change — note it in the report). A setting "Per-app network (needs
admin)" gates it. Cargo adds the ETW features (`Win32_System_Diagnostics_Etw`) and maybe
a crate.

**Risks:** admin requirement; measurable overhead; orphaned trace sessions if teardown is
sloppy; AV/EDR sometimes flags processes that spin up kernel traces; event schema drift
between Windows builds.
**Effort:** **L**. This is the biggest and riskiest of the six.

---

## 4. Ctrl+Shift+Esc takeover (opt-out-able)

**What it does for the user.** Makes Ctrl+Shift+Esc (and "Task Manager" from the taskbar)
open **Orbit** instead of the built-in Task Manager — the trick Process Explorer's
"Replace Task Manager" uses. One toggle in Settings, reversible.

**How it works.** Windows has an **Image File Execution Options (IFEO)** "Debugger"
hook: set a `Debugger` string value under
`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe`
pointing at Orbit's exe. Whenever something launches `taskmgr.exe`, Windows launches the
"debugger" (Orbit) with the taskmgr path appended instead. To undo, delete that value /
key. Verified: this is the documented mechanism Process Explorer uses, it lives under HKLM
(so **admin required** to write), and Windows provides no *official* permanent setting —
a feature update can reset it.

**Safe toggle design.**
- Settings toggle "Open Orbit with Ctrl+Shift+Esc". Off by default.
- Turning on: needs admin (writing HKLM). If not elevated, prompt Restart as admin first.
  Write the `Debugger` value = quoted full path to `orbit.exe`.
- Orbit's startup must **ignore the appended `taskmgr.exe` argument** so it doesn't try to
  treat it as a file — just launch normally. Without this the takeover breaks.
- Turning off: delete the value. Also offer this on first run after an update if we detect
  our value is gone, and never leave a dangling hook pointing at a moved/uninstalled exe.
- An **uninstall / "remove takeover"** path is mandatory — a stale Debugger value pointing
  at a deleted Orbit would break Task Manager entirely for the user.

**Admin:** yes (HKLM write). Reuse `startup.rs` registry helpers + `restart_as_admin`.
**Risks:** **antivirus / security tools flag IFEO Debugger hijacks** (it is a known malware
persistence technique) — the single biggest reason to make this explicit, opt-in, and
clearly labelled. Windows feature updates silently remove it. A broken/stale value can
leave the user unable to open any task manager — so the toggle must be bullet-proof about
cleanup and about tolerating the appended argument.
**Effort:** **S–M**. The registry write is small; the safety (argument handling, cleanup,
uninstall) is where the care goes.

---

## 5. Auto-start elevated without a UAC prompt

**What it does for the user.** Orbit launches at logon **already elevated**, with no UAC
prompt each time — so all the admin-only features above just work without "Restart as
administrator".

**How it works.** You cannot auto-elevate a normal Run-key entry without a prompt (that's
the whole point of UAC). The supported trick is a **Scheduled Task** set to
**"Run with highest privileges"**, triggered **At log on**. The task runs the exe elevated
under the user's own admin token, and Task Scheduler launching it does **not** raise a UAC
prompt. Create it via the Task Scheduler COM API (`ITaskService` / register a task with
`Principal.RunLevel = TASK_RUNLEVEL_HIGHEST`, logon trigger) or via `schtasks /create /sc
onlogon /rl HIGHEST`. Verified against Microsoft docs: `TASK_RUNLEVEL_HIGHEST` = "run with
the highest privileges", and when the task's principal is the Administrators group you must
set `RunLevel` to HIGHEST for it to run elevated; `schtasks` `/rl HIGHEST` is the CLI
equivalent and `/sc ONLOGON` is the logon trigger.

**Admin:** **creating** the task needs admin (only administrators can register tasks).
Removing it (the "disable auto-start" toggle) likewise. After that, each logon launch is
silent.

**Security considerations (worth stating plainly to the owner).** This is a real privilege
decision, not just a convenience:
- It means Orbit runs with full admin rights every session — a bigger attack surface. The
  exe path baked into the task must be fixed and in a location a standard user can't
  overwrite (don't point it at a user-writable folder, or a non-admin could swap the
  binary and get silent elevation — a classic privilege-escalation hole).
- Keep it strictly opt-in, off by default, clearly described ("Start Orbit elevated at
  logon"), and easy to remove.
- Prefer the user's own account with highest privileges over `/ru SYSTEM`; running as
  SYSTEM is more power than a task manager needs and changes how processes are owned.

**Module / UI.** New `autostart.rs` (or extend `startup.rs`): `set_auto_elevate(enabled)`
creating/deleting the task via Task Scheduler COM (`Win32_System_TaskScheduler` — new Cargo
feature) or shelling `schtasks`. Settings toggle next to the admin badge.
**Risks:** the writable-path escalation hole above; users forgetting it's on; interaction
with feature #4 (if both on, the takeover should launch the already-elevated instance).
**Effort:** **M** (COM task registration is fiddly; `schtasks` shelling is **S** but less tidy).

---

## 6. Known gaps left from v1 (from archive/PROPOSAL.md "Limits")

The owner already flagged these; listing so the roadmap is complete. None is a bug — they
are honest limits of what v1 measures:

- **Per-process network** is not in v1 (total network only). → This is feature **#3** above.
- **Protected system processes** can't be ended or inspected even as admin; Orbit shows
  "Access denied" rather than failing silently. (Windows limitation, not fixable.)
- **Memory per process** is the *working set*; Task Manager shows *private* working set, so
  numbers differ slightly. Could be tightened later if the owner wants parity, but it's a
  cosmetic mismatch, not a gap.
- **GPU** numbers come from Windows performance counters (same source as Task Manager) — fine.
- **Per-process I/O** counts all reads/writes (files, pipes, network), not just physical
  disk; hence labelled "I/O". The Disk tile is real disk. (Deliberate, documented.)
- **Unelevated owner lookup**: Windows hides the owner of some SYSTEM processes without
  admin, so their user shows blank. Restart-as-admin already fills these in.

No action needed on these beyond #3, unless the owner specifically wants private-working-set
parity (small) later.

---

## Recommended sequence

Ordered by value-for-effort and risk, lightest and safest first:

1. **Users tab (#2) — M.** High-value, verified API path, Cargo feature already present,
   reuses the snapshot for per-session totals. Best first win.
2. **App history, Orbit's own (#1, option 2) — M.** Builds straight on the existing
   sampler, no admin, no fragile parsing. Ships a real "History" tab honestly.
3. **Ctrl+Shift+Esc takeover (#4) — S–M.** Small registry change, big "feels like a real
   task manager" payoff. Do it after #1/#2 so the thing it opens is worth opening. Invest
   in the cleanup/uninstall safety.
4. **Auto-start elevated (#5) — M.** Natural partner to #4 and a quality-of-life win once
   people rely on Orbit. Needs the security care noted above.
5. **Per-app network via ETW (#3) — L.** Most powerful, most work, most risk (admin,
   overhead, AV, schema drift). Do it last, as an opt-in power feature, once the lighter
   wins are in.
6. **v1 gaps (#6)** — nothing to schedule beyond #3; revisit private-working-set parity
   only if asked.

A theme across all of them: keep the admin-only parts **opt-in and clearly labelled**, and
reuse Orbit's existing "show what we can read, offer Restart as administrator for the rest"
pattern rather than demanding elevation up front.

---

## 7. Optimize (shipped in 0.5)

The owner asked for something that helps optimize and speed up PCs, in the spirit of IObit
Driver Booster. The plan keeps the useful part and skips the risky part. Orbit stays local
and honest: it never downloads drivers or software itself, every clean-up shows what it will
remove before it removes it, and it makes no speed claims it can't measure.

Planning only, not yet checked against Microsoft's docs. API names below are the likely
route and are **(unverified)** until each feature is built.

### 7a. PC health report — M

**What it does.** One page that answers "is anything wrong with this PC?", with a plain
"Fix this" button per item where Orbit can act:
- Disk health (SMART / reliability) and free space per drive.
- Uptime, and whether a restart is pending (after updates or installs).
- Windows Update status: last check, pending updates.
- Startup load: the 0.4 startup impact numbers.
- Anything the Security scan flagged.

**Likely route.** Disk health from the Storage WMI classes (`MSFT_PhysicalDisk`; the
reliability counters probably need admin). Pending restart from the well-known registry
flags. Windows Update from the Windows Update Agent COM API (search only, no installs).
Reuses `impact.rs` and `security.rs`.

**Admin:** mostly no; disk reliability counters likely yes.

### 7b. Startup suggestions — S

**What it does.** Builds on the startup impact Orbit already measures: "These 3 apps add
the most to your sign-in. Turn them off?", with one click to disable each (the existing
startup toggle). It never suggests Microsoft or security software, and never disables
anything on its own. Shown in Startup and in the health report.

### 7c. Disk cleanup and "what's filling my disk" — M–L

**What it does.**
- Shows the size of each junk category: user and Windows temp files, the Windows Update
  download cache, crash dumps, browser caches, and the Recycle Bin.
- Clears only the categories the user ticks, and reports how much space it freed.
- A "biggest folders" view per drive, to find what's filling the disk, with "Open folder"
  instead of delete.

**Rules.** Browser caches only when that browser is closed. Never touch user documents,
Downloads, or anything outside the known junk folders. Files in use are skipped, not
forced.

**Admin:** user temp and the Recycle Bin, no. Windows temp, the update cache and crash
dumps, yes (Restart as administrator pattern).
**Risks:** deleting the wrong thing. Keep the folder list fixed and reviewed, add unit tests
for the path rules, and show a preview before every clean.

### 7d. Game / focus boost — S–M

**What it does.** One click, or automatically when a chosen game starts:
- lowers the priority of heavy background apps, or pauses them (optional);
- switches to the High performance power plan;
- shows a small "Boost on" badge.

When the game closes or the user turns it off, everything goes back exactly as it was.

**Likely route.** Reuses `actions.rs` priority and suspend, along with its critical-process
guard. Power plans via the Power API (`PowerGetActiveScheme` / `PowerSetActiveScheme`).
Game start detected from a user-picked list of exes (simple and predictable) rather than
guessing from full-screen windows.

**Admin:** none expected for your own apps. System processes are left alone.
**Risks:** an app left paused or low priority if Orbit crashes. Save the "before" state to
disk and restore it on the next start, the way `resume_all` works on exit.

### 7e. Driver check — M

**What it does.**
- Lists every device driver with its version, date, maker, and whether it is signed.
- Flags devices that report a problem (the yellow "!" in Device Manager, with the reason
  in plain words), very old drivers, and unsigned drivers.
- For updates, it offers only two safe routes:
  - drivers Windows Update itself offers for this PC, installed through Windows;
  - a link to the maker's official driver page (NVIDIA, AMD, Intel, Realtek and so on).

**Likely route.** Device list, problem codes, driver version and date through SetupAPI /
CfgMgr32. Windows Update driver search through the Windows Update Agent API.

**Admin:** listing, no. Installing a Windows Update driver, yes.
**Not doing:** downloading drivers from Orbit's own servers or third-party mirrors, or
installing drivers silently. That is where tools like this cause boot crashes.

### Not building (and why)

These are common in "optimizer" apps but don't help, so Orbit won't ship them:
- **RAM cleaners.** They push apps out of memory, and the PC gets slower as it pages them
  back in.
- **Registry cleaners.** No measurable speed gain, and a real chance of breaking apps or
  Windows.
- **"Internet booster" tweaks.** TCP tweaks with no measurable effect on modern Windows.

### Order

1. **Health report (7a) plus startup suggestions (7b):** safe, read-mostly, and shows
   value straight away.
2. **Disk cleanup (7c):** visible result (space freed), needs the most care on path rules.
3. **Game boost (7d):** builds on existing actions.
4. **Driver check (7e):** read-only listing first, Windows Update installs second.

---

## 8. Shipped in 0.6

The owner's list after 0.5.0. Planning only; API names are **(unverified)** until built.

### 8a. GPU name in Performance — S

- Show the card's model name (e.g. "NVIDIA GeForce RTX 4070"), its VRAM and driver version.
- One line per GPU when there are two (laptop iGPU + dGPU).
- Likely route: DXGI `EnumAdapters1` for name and VRAM, matched to the PDH adapter LUIDs
  `pdh.rs` already reads. No admin.

### 8b. Right-click menu in History — S

- The same menu as Processes, where it makes sense:
  - Search online, Open file location, Properties, Copy name / path.
  - Show in Processes and End task, only while the app is running.
  - Remove this app from history.
- Reuses the Processes menu code and `actions.rs`. No admin.

### 8c. My Rig tab — S–M

A one-page spec sheet, with a **Copy specs** button for sharing:
- CPU: model, cores / threads, base clock.
- Memory: total, speed, slots used.
- GPU: from 8a.
- Motherboard and BIOS version.
- Drives: model, size, SSD or HDD.
- Displays: resolution and refresh rate.
- Windows edition and build.

Likely route: WMI (`Win32_Processor`, `Win32_PhysicalMemory`, `Win32_BaseBoard`,
`MSFT_PhysicalDisk`) plus what `StaticInfo` already has. No admin.
**Decided:** My Rig is 10 on key 0; Settings becomes 11 with no number key (sidebar,
palette and Ctrl+,).

### 8d. Motion like the LegacyTech site — S–M

- Buttons lift with a light sweep; icons turn on hover.
- Cards lift and glow on hover.
- Views fade and rise in with a short stagger; numbers count up on first show.
- On by default. The existing **Reduce motion** setting (and the Windows setting) turns all
  of it off. **Done:** it now reads **Animations** (on/off) in Settings > Display.
- CSS first, matching the design system's easing and durations. Must not cost CPU when
  Orbit sits in the tray.

### 8e. Malware scan through Microsoft Defender — M

Orbit should not ship its own antivirus engine. One that works needs daily signature
updates and a research team, and a weak one gives false comfort and false alarms.
Instead Orbit drives what Windows already has:
- Shows protection status: real-time on or off, definition age, last scan.
- **Quick scan** and **Full scan** buttons, with progress and results in Orbit.
- **Scan with Defender** on a file, folder or process (right-click).
- If another antivirus is installed, Defender is off, so Orbit shows that product's name
  and status instead.

Likely route: the Defender WMI classes (`MSFT_MpComputerStatus`, `MSFT_MpScan`) or
`MpCmdRun.exe`, and `SecurityCenter2` for other products. Some scans may need admin.
**Not doing:** uploading files anywhere. A VirusTotal hash lookup could come later, opt-in only.
**Done (0.6):** a Malware scan panel at the top of Security (status from
`MSFT_MpComputerStatus` and `SecurityCenter2`; Quick, Full and file / folder scans through
`MpCmdRun.exe`, hidden, one at a time, cancellable) and **Scan with Defender** in the
Processes and History menus. Threats are shown by name with **Open Windows Security**;
Orbit never removes anything. See `docs/features/defender.md`.

### 8f. Guided debloat: startup apps, scheduled tasks, services, built-in apps — L

Most people can't tell what "MicrosoftEdgeUpdateTaskMachineUA" or "SysMain" is. Orbit
explains each item in plain words and gives a verdict:
- **Safe to turn off**: what you lose, in one line.
- **Keep**: needed by Windows or the hardware.
- **Unknown**: leave it, with a Search online button.

Scope:
- Startup apps and non-Microsoft scheduled tasks: turn off (never delete).
- Services: set to Manual, never Disabled; core Windows services are not offered.
- Built-in apps (Xbox, Clipchamp, News and so on): remove for this user; they can be
  reinstalled from the Store.

Rules:
- Verdicts come from a reviewed list shipped with Orbit, not guesses.
- Nothing changes without a preview. Every change is saved, with **Undo** per item and
  **Undo all**.
- Changes to services and tasks need admin (Restart as administrator pattern).

**Risks:** breaking a feature someone uses. Keep the list short, explain each item, and
make undo work before anything else.
**Done (0.6):** Optimize > **Debloat**. Analyze reads startup apps, scheduled tasks,
services and this user's built-in apps and explains each from a reviewed list of 82 entries
(`src-tauri/src/debloat/known.rs`): Safe to turn off (what you lose), Keep (why) or Unknown
(Search online). A never-offer guard is checked at analysis and before every change. Only
ticked Safe items change, after a preview: startup apps and tasks are turned off, services set
to Manual, apps removed for this user. Every change is logged with its previous state before
it is made; Changes has Undo per item and Undo all (removed apps: their Store page). Windows
tasks are offered only when on the reviewed list. See `docs/features/debloat.md`.

### Order

1. **GPU name (8a)** and **History right-click (8b):** small, quick wins.
2. **My Rig (8c):** reuses 8a.
3. **Motion (8d):** a UI pass across all views.
4. **Defender scan (8e).**
5. **Guided debloat (8f):** last, it needs the most care.

---

## 9. Shipped in 0.7

The owner's list after 0.6.0. Planning only; API names are **(unverified)** until built.

### 9a. Animated logo in the sidebar — S

- The pixel L from the logo kit, in the empty space under Settings.
- It assembles block by block when Orbit opens, then the cyan signal pixel pulses slowly.
- Optional: the pulse speeds up with CPU load, so it doubles as a live signal.
- Follows the **Animations** switch and the Windows setting. Stops while Orbit is hidden in the tray.
- CSS and SVG only, no image files.

**Done (0.7):** the mark sits in a thin ring between the nav and the Live / System card and is
left out when the window is too short for it. Blocks assemble in about a second; the cyan
pixel pulses every 3.2 s at idle, up to about once a second at 100% CPU. Clicking it opens
Settings at About. Details in `docs/features/logo.md`.

### 9b. CPU and GPU temperatures in Performance — M–L

**What it does.** Live temperatures on the CPU and GPU cards and panes, with a 60-second
graph, the peak in the window, and a warning colour when hot. A compact sensor panel in the
spirit of Quick CPU: per-core temps where available, package temp, GPU hot spot, fan speed
and power draw where the hardware reports them.

**GPU (the easy part).**
- NVIDIA: NVML (`nvml.dll`, installed with the driver): temperature, fan, power, clocks. No admin.
- AMD: ADLX. Intel: the Intel graphics control library.
- No supported library: show no temperature rather than a guess.

**CPU (the hard part).** Windows has no official API for CPU temperature. Apps like Quick CPU,
HWiNFO and LibreHardwareMonitor read it from the processor through their own kernel driver.
The options, safest first:
1. **Read it from a tool that's already running.** LibreHardwareMonitor and HWiNFO can share
   their sensors (WMI or shared memory). Orbit reads them if present. No driver, no admin.
2. **The ACPI thermal zone** (`MSAcpi_ThermalZoneTemperature`): needs admin, and on many
   desktops it's the motherboard's zone, not the CPU, or never changes. Shown as
   "approximate" only if it actually moves.
3. **A signed sensor driver** (for example PawnIO, which newer LibreHardwareMonitor uses):
   only an existing, signed, maintained one, installed by the user, never bundled silently.

**Not doing:** shipping WinRing0 or any unsigned or old driver. Windows Defender blocks
WinRing0 as a vulnerable driver, and a bad driver can crash the PC.

**Admin:** GPU, no. CPU depends on the route (1: no, 2: yes, 3: the driver install only).
**Risks:** wrong numbers. Show where each reading comes from, and hide a sensor rather than
show a made-up value.

**Done (0.7):** the CPU and GPU tiles show the temperature beside the load (normal / warm /
hot: CPU 80 / 90 °C, GPU 80 / 87 °C), and the CPU and GPU panes have a Sensors block (60-second
graph, peak, per-core temperatures and clocks, package power, fan, power and limit, clocks, and
the source). GPU: NVIDIA through NVML loaded at run time, matched to its DXGI adapter by PCI
address; AMD and Intel say "Temperature not available on this GPU" (no vendor library yet).
CPU: routes 1 (LibreHardwareMonitor / OpenHardwareMonitor WMI, HWiNFO shared memory) and 2
(ACPI, elevated, only once it moves, marked approximate); without them a one-line hint links to
HWiNFO and LibreHardwareMonitor. Route 3 not taken: no driver of any kind. Settings > Display
has °C / °F. Details in `docs/features/sensors.md`.

### Order

1. **Animated logo (9a):** small and self-contained.
2. **GPU temperatures (9b, GPU part).**
3. **CPU temperatures (9b, CPU part):** route 1 first, then decide on 2 and 3.

---

## 10. Shipped in 0.8

The owner's notes after 0.7.0.

### 10a. "Start in tray" opens the window anyway — S (bug)

**Seen:** with "Start minimized to tray" on, Orbit's window opens after Windows sign-in
(confirmed by the owner).

**What the code does today:** the setting only applies when Windows starts Orbit at sign-in
(the Run entry passes `--minimized`; checked on the owner's PC, it does). Orbit then stays in the
tray only if the tray icon exists at that moment (`shell.rs`, `tray_visible`). Opening Orbit
by hand always shows the window, by design.

**Likely causes, to confirm:**
- At sign-in Orbit can start before the taskbar is ready, so the tray icon isn't there yet and
  Orbit falls back to showing the window.
- An auto-update restarts Orbit without `--minimized`.

**Fix:** when started with `--minimized`, wait for the taskbar (retry the tray icon for up to
about 30 s, and re-add it when Explorer announces `TaskbarCreated`) instead of showing the
window. Restart after an update with the same flags it was started with.

**Done (0.8):** with `--minimized` and the tray pref on, Orbit now keeps the window hidden
and retries the tray icon every second (up to 60 s) until the taskbar (`Shell_TrayWnd`) exists
and the icon is registered (an overflow-area icon never reports a position, so it counts as placed 5 s after the taskbar appears); only then does it stay hidden, and only after the timeout does it
show the window. The decision is the pure `shell::start_action` (unit tested). Findings:
- The tray-icon crate (0.25.1) already re-adds the icon on `TaskbarCreated` (and allows the
  message through UIPI), so Explorer restarts were already covered. A failed first `NIM_ADD`
  leaves the `TrayIcon` object in place, so the old `tray_visible()` check was true even
  when no icon was on screen; the old code could not have shown the window for that reason.
  The cause on the owner's PC is therefore not proven here; likely candidates are a second
  launch at sign-in (the single-instance callback always showed the window; it now ignores
  launches that carry `--minimized`) and a tray build error that early. To be confirmed on
  the real sign-in.
- Updates: the updater runs the NSIS installer and exits Orbit; the installer relaunches
  with the old process's own arguments (`/ARGS`), so an Orbit that was started with
  `--minimized` comes back minimized. An Orbit started by hand comes back with the window,
  which is right because the update is started from the window. Not changed.
- Debug builds only: `ORBIT_FAKE_NO_TASKBAR_SECS=N` makes the taskbar look missing for the
  first N seconds.

### 10b. Dismiss the startup suggestions card — S

The "These N apps add the most to your sign-in" card in Startup has no way to close it.
- Add a close button ("Hide"). Remember it per set of apps: the card comes back only when
  the suggested apps change.
- Same for the compact card in Health.
**Done (0.8):** the card has a close button ("Hide these suggestions", an x in its corner). Hiding
stores a short hash of the suggested apps' ids in the UI setting `hiddenSuggestions`; the card
shows again as soon as the set of suggested apps differs (an app turned off, a new heavy app,
a new measurement). Startup and Health share the setting, so hiding in one hides in both.
The setting is part of Export / Import settings like the other remembered view choices.


### 10c. Startup list stays in sync with changes made elsewhere — S–M

**Question asked:** if an app's own setting (for example Claude's "open at login") is changed, does
Orbit see it?

**Today:**
- Orbit reads the same places Windows and Task Manager use: the Run keys, the Startup folders,
  and the StartupApproved on/off switches. Claude's setting writes its own Run entry, so Orbit
  does see it.
- But the Startup tab loads once and only re-reads on **Refresh**, so a change made while
  Orbit is open shows up late.
- Store apps that start through a packaged startup task (WhatsApp, Spotify from the Store,
  and so on) aren't listed at all.

**Fix:**
- Re-read the list each time the Startup tab opens, and watch the Run and StartupApproved keys
  (`RegNotifyChangeKeyValue`) so a change made elsewhere appears within a second.
- List packaged startup tasks (`Windows.ApplicationModel.StartupTask` per package) with their
  on/off state. Turning one on from Orbit isn't allowed by Windows for other apps, so Orbit can
  only show it and point to Settings > Apps > Startup.
**Done (0.8):** the Startup tab re-reads when it is shown and reloads on `orbit://startup-changed`,
which a background watcher sends (Run keys, StartupApproved, Startup folders, packaged task
state; one thread blocked in `WaitForMultipleObjects`, 500 ms debounce, no polling). Store app
startup tasks are listed read only with their state and an "Open Startup settings" button; the
state comes from the registry value Windows keeps per task and the task list from each package's
manifest (this PC: 12 tasks, see `docs/features/startup.md`). Debloat, suggestions and the impact
measurement do not see them. Details in `docs/features/startup.md`.


---

## 11. Shipped in 0.9: per-app rules

The owner's spec: set an app's CPU priority (and related settings) once, and Orbit applies it
every time the app starts. Example: "League of Legends.exe" sometimes starts at low priority
(a known bug); it should go to High automatically on every launch.

### 11a. Rules — M–L (done in 0.9.0)

- **Making a rule:** from the Processes right-click menu ("Always use this priority…"), or from
  a **Rules** list (a new Optimize sub-tab next to Boost).
- **Matching:** by full exe path, or by exe name (any folder).
- **What a rule sets:**
  - CPU priority: Low, Below normal, Normal, Above normal, High. **Never Realtime.**
  - CPU affinity: which cores the app may use.
  - Efficiency mode (Windows 11 only; hidden on Windows 10).
- **Applying:**
  - Within about a second of the app starting.
  - Re-applied if the app or something else changes it back, checking only processes that have
    a rule.
  - If it keeps getting changed back (say 3 times in a minute), Orbit stops for that process
    and says so, instead of fighting in a loop.
- **Showing it:** a small badge on the process row, and a log of when each rule was applied
  or failed.
- **When it's blocked:** say plainly why, once.
  - "Access denied" from an app running as administrator → "Run Orbit as administrator to
    change this app".
  - Anti-cheat (for example Riot Vanguard) refusing the change → say so.
  - No retry loop.

**Likely route.** New-process detection reuses what Orbit already does: the sampler lists
processes every tick, and Boost already spots new ones by PID + start time (`boost.rs`). Rules
hook into the same snapshot, so detecting new processes costs nothing extra (no WMI or ETW
watchers). Priority and affinity reuse `actions.rs` (`SetPriorityClass`,
`SetProcessAffinityMask`) with its critical-process guard. Efficiency mode:
`SetProcessInformation(ProcessPowerThrottling)` plus Idle priority, as Task Manager does
**(unverified)**.

**Never touched:** Windows and security processes (the existing guard, plus Orbit itself,
csrss, lsass, services, Defender, anti-cheat services).

**Done (0.9.0):** as planned, with these findings:
- Pause updates (and intervals over a second) stopped the sampler, so rules stopped too. While an
  enabled rule exists, the sampler now runs a light rules-only tick about once a second (one
  Toolhelp snapshot, only new pids opened).
- A name rule could have matched Windows' own copy of an app with a window (notepad.exe from
  System32 is grouped as an app). The engine now also checks the running process's path.
- `actions::set_priority` has no critical-process check (only affinity had one); rules now call
  `actions::refuse_critical_change` first.
- Access denied is told apart: the app runs as administrator (its token says so), an anti-cheat
  process is running ("Riot Vanguard (anti-cheat) blocked this change."), or something else.
- Efficiency mode: `SetProcessInformation(ProcessPowerThrottling)` with execution speed throttled,
  plus Idle priority, Windows 11 only (build 22000+). Checked in CI only where the runner is
  Windows 11 class; the leaf in Task Manager is for the real-PC check.

### 11b. Related, included where they fit — S each (done in 0.9.0)

- **"Only while in front":** the rule's priority applies while the app's window is in the
  foreground, and drops back to Normal (or Below normal) when it isn't. Foreground changes come
  from a Windows event hook (`SetWinEventHook`, `EVENT_SYSTEM_FOREGROUND`), so no polling.
- **Boost:** a game in Boost's list can carry its own rule, applied when Boost starts for it.
- **Backup:** rules go into Settings export and import.
- **Reset to default** per rule (puts the running app back to Normal and all cores), and a
  **master switch** to turn all rules off.

**Done (0.9.0):** "Only while in front" (Normal or Below normal behind; every process of the app
counts; Orbit's own switches are never counted as reverts), a rule button per game in Boost
("Add rule" ticks "Only while Boost is on"; the app goes back to Normal when Boost ends), rules in
Settings export and import (Rust merges and lists what it leaves out), Reset per rule (also
switches the rule off, so it doesn't apply again at once), and the master switch in the Rules tab.

### 11c. "Apply even without Orbit" — declined by the owner (not built; Orbit never writes IFEO keys)

Windows has its own per-exe setting: `Image File Execution Options\<exe>\PerfOptions`
(`CpuPriorityClass`) under HKLM. Windows applies it every time the exe starts, even if Orbit
isn't running.

Trade-offs:
- It needs admin to write.
- It covers priority only (and I/O priority), not affinity, efficiency mode or "only while in
  front".
- The same registry area (Image File Execution Options) is a well-known malware hook (its
  "Debugger" value hijacks programs). Security tools and anti-cheat watch it, and an app that
  writes there can look suspicious.
- Orbit's own safety rules so far say never to write IFEO keys.

**Recommendation:** skip it. Orbit starts with Windows, so rules already work almost all the
time. If it's built later: opt-in per rule, admin only, writes only `PerfOptions` values
(never `Debugger`), and removes them on Reset or when the rule is deleted.

### Order

1. Rules engine and the Rules list (11a), with priority first, then affinity.
2. Processes menu entry, badge and log.
3. "Only while in front", Boost link, backup, reset, master switch (11b).
4. Efficiency mode (Windows 11 only).

## 12. Shipped in 1.0

Started 2026-11-19 on branch `v1.0`. The scope is the two items below.

- **UI polish (unslop pass, app only).** Keep the LegacyTech colours, fonts and corner shapes;
  remove what makes the app look generated: gradient text in view titles (the taglines stay, in
  one colour), glows, hover lift, the button light sweep, the pixel-grid and colour-wash
  background, uppercase tracked labels, the 01-11 view numbers in the sidebar and eyebrows, and
  "A / B" slash labels. Icons take the text colour, the view entrance rises 8px instead of 22px,
  gaps sit on a 4px grid. The landing page is not part of this pass.

- **Set priority on grouped app rows.** Right-clicking a grouped app (like Chrome with 12
  processes) offers only "Always use this priority…"; "Set priority" is only on single process
  rows. Add "Set priority" to the group menu: it sets every process of that app, like "End all",
  and says how many changed when Windows blocks some (an elevated helper, for example).

## 13. Next release (1.1)

Built and released as 1.1.0 on 2026-11-19. Fix: Pin to watchlist on a single row now pins the
app by name, like a group, and Settings > Watchlist shows each pinned name as Running or Not
running. Pid pins saved by older versions become name pins the first time Orbit sees their
process running; a pid pin whose process already ended is dropped, so pin that app again.

- **Watchlist pins that survive a restart.** Pinning a single process row (explorer.exe, for
  example) pins that one running copy by process ID and start time, so when the app restarts the
  new copy has a new ID and drops off the watchlist. Grouped apps (Chrome) are pinned by name and
  already survive restarts. A pinned app should stay on the watchlist when it stops and show again
  when it starts, whether it was pinned from a single row or a group. Code: `togglePin` (pid pin)
  and `pinGroup` (name pin) in `ui/js/views/processes.js`, `settings.watchlist` and
  `settings.watchNames` in `ui/js/store.js`.

## Ideas from WinRust (shipped in 1.2 to 1.4)

Written 2026-11-20 after reading WinRust (github.com/Lemxy/WinRust), a set of small Rust
programs that replace parts of the Windows shell. Most of its task manager is already in Orbit
(per-app network, temperatures, suspicious-process hints, startup apps that stay in sync, app
history, debloat with undo). Sections 14 to 16 take the parts Orbit doesn't have yet. WinRust
has no license, so Orbit takes ideas only, never code.

The owner chose to keep all of this inside Orbit rather than ship separate apps. One theme per
release, so each can be live-tested on its own. Planning only: API names below are the likely
route and are **(unverified)** until each feature is built.

### Not taking (and why)

- **Taskbar and File Explorer replacements, or replacing Explorer as the shell.** Big, and a
  crash leaves the user with no taskbar or a black screen.
- **Photo viewer.** It opens every time a picture is clicked; starting Orbit's WebView2 window
  for that would be slower than the Photos app it is meant to beat, and it isn't PC management.
- **Ctrl+Shift+Esc takeover.** Already dropped (item 4); WinRust does it with an Image File
  Execution Options key, which Orbit never writes.
- **Removing built-in apps for good** (WinRust's `purge`). It can't be undone; Orbit's debloat
  only makes changes it can undo.
- **An always-running administrator search service.** Same reason as item 5 (no elevated
  auto-start): Orbit installs to a folder users can write to, so anything that starts its code
  elevated without asking is a privilege-escalation hole. Search (16) works without one.

## 14. Shipped in 1.2

### 14a. Services on svchost rows — S

**What it does.** A `svchost.exe` row in Processes says which services it runs ("Windows Audio,
Audio Endpoint Builder"), and the details drawer lists them, each with "Go to service". Today
the Services view can jump to a process, but not the other way round.

**Likely route.** `services.rs` already reads each running service's PID
(`ServiceStatusProcess.dwProcessId` from `EnumServicesStatusExW`). Build a PID to display-name
map from that list on the services cache's cadence, and attach it to `ProcessRow` as a new
optional field. Any process that hosts services gets it, not only svchost.

**Admin:** no. **Contract:** one new optional `ProcessRow` field, plus its mock.

### 14b. Developer leftovers in Cleanup — S–M

**What it does.** A new Cleanup category for build folders of old projects: `node_modules`
next to a `package.json`, and `target` next to a `Cargo.toml`, untouched for 30 days or more.
Each project is listed with its size, so the user sees exactly which ones go. Not ticked by
default.

**Rules.**
- Only the outermost match: never a `node_modules` inside another `node_modules`.
- Never inside Program Files, Windows or AppData: installed apps (VS Code, Discord, Node)
  ship their own `node_modules`, and deleting those breaks them.
- "Untouched" means nothing was created or modified in the last 30 days in the build folder's
  direct children, the project folder itself, or its `package.json` / `Cargo.toml` and lock
  file, so a project worked on last week stays even if its build folder is old. Last-access
  times are not used: Windows often doesn't update them.
- Where to look: the user adds project folders (E:\Work, for example) with the folder picker,
  opened from Rust and saved in Orbit's settings. Picked folders go through the same
  protected-folder checks as the category roots.
- The UI sends project ids from the last scan, never paths; Rust resolves each id to the folder
  it found and checks it again before deleting.
- Deleting reuses the existing handle-based delete and its reparse-point rules.
- Tests use the fake layout (`Layout::under`) and throwaway temp folders, never real projects.

**Admin:** no, for the user's own folders.

### 14c. Hold Developer leftovers for 7 days before deleting — S–M

**What it does.** Developer leftovers are moved to a hold folder instead of deleted. Cleanup
shows what is held, with **Restore** and **Delete now**. Items older than 7 days are deleted
when Orbit starts and once a day while it runs; if Orbit isn't opened for a while, they wait
until it is.

**Why only this category, and why 7 days.** Held files still take space, so a hold makes
cleaning slower to pay off. The existing categories are caches that rebuild themselves, so a
hold adds nothing there. A `node_modules` or `target` folder can be rebuilt too, but slowly,
and a wrong match could hit a project the user still needs. Seven days is long enough to
notice. WinRust holds for 30 days (per its code comments), a month before the space comes back.

**Likely route.** Move with a same-volume rename through the handle the delete checks already
use, into a hold folder on the same drive: Orbit's app-data folder on the system drive, a
hidden folder at the root of other drives **(unverified: root write access for users on every
drive)**. If a drive has no usable hold folder, or an item can't be moved, the item is left in
place and reported as kept: never deleted directly.

**Safety.** Orbit keeps a list of held items (original path, date) to show them, but Restore
and Delete now only act on folders that are really inside a hold folder, checked by handle like
any delete, so an edited list can't point them anywhere else. This matters when Orbit runs as
administrator. Restore puts a folder back only inside one of the picked project folders, and if
something already sits at the original path it says so and leaves both alone.

### Order

1. Services on svchost rows (14a): read-only, smallest.
2. Developer leftovers (14b) and the hold (14c) together: the category ships with the hold, never
   without it.

## 15. Shipped in 1.3

### 15a. Fast folder sizes from the NTFS file table — M–L

**What it does.** Biggest folders measures a whole drive much faster (seconds instead of
minutes **(unverified on this PC)**) by reading the drive's master file table (MFT) in one
pass, rather than opening every folder.
Only when Orbit runs as administrator; otherwise Biggest folders works as it does today, with
a line saying it is faster as administrator (the Restart as administrator pattern).

**Likely route.** New read-only module (`mft.rs`). Open the volume (`\\.\C:`) read-only, read
the `$MFT` file's own record to find where the table lives, read the table in large chunks,
and parse each record's file name, parent and size. Details the parser must get right: the
update-sequence fix-ups in every record, a `$MFT` that is itself split into several pieces on
disk, and compressed or sparse files (use the space they really take, not their full length).
Sizes are summed up the parent chain;
hard links counted once; junctions and symlinks not followed. NTFS only: ReFS, FAT, exFAT and
network drives use today's method.

**Admin:** yes (a raw volume handle).
**Risks:**
- Parsing raw disk structures. Every read is bounds-checked, a bad record is skipped and never
  crashes Orbit, and unit tests run on record bytes saved as fixtures, never on a live disk.
- Totals can differ a little from Explorer's, for example very fragmented files whose details
  spill into extra records. Handle those extra records rather than skipping them (WinRust's
  code comments say it skips them and under-counts), and say in the UI that sizes are space
  used on disk.
- The handle is opened for reading only; nothing in this module can write.

### 15b. Disk map in Biggest folders — M

**What it does.** A Map switch in Biggest folders shows the current folder as boxes sized by
space used. Click a box to go in, Backspace or right-click to go up, "Open in File Explorer"
on any box. Like Biggest folders today, it never deletes anything.

**Likely route.** Squarified treemap drawn in a canvas in the UI, from the data the scan
already returns. Works with both scan methods (15a and the folder walk). Colours from
`tokens.css`, so it follows all four themes.

**Admin:** no (it shows whatever the scan returned).

### Order

1. File table reader (15a) behind Biggest folders, with the folder walk as the fallback.
2. Disk map (15b) on top of either scan.

## 16. Shipped in 1.4: file search

**What it does.** File and folder names become searchable from the Ctrl+K palette: type part of
a name and matching files show under the views and actions. Enter opens the file, Ctrl+Enter
shows it in File Explorer. Both go through the user's own Explorer, never Orbit's process: when
Orbit runs as administrator (the fast route), a file Orbit opened itself would run as
administrator too. Route: ask the running desktop shell to open it (`IShellDispatch2::ShellExecute`
from the shell window) **(unverified)**; if that fails, show it in File Explorer instead. Fuzzy matching like the palette's ("vsc" finds Visual Studio Code).

**Wrong keyboard layout.** Text typed with the wrong layout still matches: typing "ؤاقخةث" on
an Arabic layout finds "chrome". The palette also tries the query re-typed on the PC's other
installed layouts (`GetKeyboardLayoutList`, then mapping each character to its key and back
with `VkKeyScanExW` / `ToUnicodeEx`) **(unverified)**. Applies to the whole palette (views,
actions, processes), not only files.

**Likely route.**
- **As administrator:** build a name index (names and parents only, no sizes) the first time
  the palette searches files, by listing each fixed NTFS drive with `FSCTL_ENUM_USN_DATA`
  (not the 15a file-table reader), then follow the NTFS change journal
  (`FSCTL_READ_USN_JOURNAL`) while Orbit runs, so new and renamed files show up. A drive of
  about a million files should index in a few seconds **(unverified on this PC)**. Keep the
  index compact: one 12-byte slot per file-table record (parent number and a pointer into one
  shared block of name bytes) instead of a string per file. If the change journal is off on a
  drive, was replaced, or has moved past the point Orbit last read (it wraps), Orbit lists the
  drive again. Orbit never turns the journal on itself: that would change the PC.
- **Not as administrator:** ask the Windows Search index with one OLE DB query against the
  `Search.CollatorDSO` provider (the shell's `search-ms:` folder returned nothing when listed
  from Rust). If the Windows Search service is off, the palette says search needs Windows
  Search or Restart as administrator.

**Rules.**
- The index lives in memory only and is dropped when Orbit closes. It is never written to disk:
  a file listing every path on the PC should not sit in a folder users can write to.
- Results never leave the PC.
- No background service; the index exists only while Orbit runs (see "Not taking").

**Admin:** for the fast route, yes; the Windows Search route, no.
**Risks:** memory (WinRust's README reports about 53 MB for its index; measure it here and show
it in Settings > About); the first search after Orbit starts waits for the index.
**Open question for the owner:** a global hotkey that opens Orbit straight into file search.

## 17. Next release (1.5): network usage over time

**What it does.** The Network view gets a Usage tab next to Connections. Pick a period (last
hour, 24 hours, 7 days, 30 days) to see how much this PC downloaded and uploaded in it, and a
ranked list of apps with download, upload, total and share.

**How.** The sampler adds each tick's bytes to 5-minute buckets: the whole machine from the
adapters (no admin needed) and each app from the per-app rates (admin only). Buckets are kept
24 hours; machine totals per day 30 days, in `network.json` next to App history's files. 7 and
30 days take per-app bytes from App history. It follows App history's recording switch and its
Delete history.

**Admin:** the totals, no; the per-app list, yes (it shows what was counted while Orbit ran as
administrator, and says so).

## 18. Next release (1.6): Windows' own data usage in 7 and 30 days

**Why.** Orbit only counts while it runs, and per app only as administrator, so 7 and 30 days
miss a lot (on the owner's PC: 27 GB downloaded in a week Windows recorded as 93 GB).

**What it does.** 7 days and 30 days in Network > Usage read Windows' own per-app record, the
one behind Settings > Network > Data usage. It covers every hour the PC was on, Orbit running
or not, and needs no admin. The last hour and 24 hours keep Orbit's live counting (Windows
updates its record only about once an hour). When Windows' record can't be read, 7 and 30 days
fall back to Orbit's own counts as before.

**How.** `ConnectionProfile.GetAttributedNetworkUsageAsync` (Windows.Networking.Connectivity)
over every connection profile, grouped by app: exe paths (NT device paths turned into drive
paths), Store apps by package name, and traffic Windows tied to no app. Read-only; nothing on
the PC changes. Cached for a few minutes since the record moves hourly.

**Admin:** no. Delete history can't clear Windows' record, and the tab says where the numbers
come from.

---

## 19. Shipped in 1.7: uninstall apps

**What it does.** An Uninstall apps tab lists the installed programs with publisher, size,
install date and version, searchable and sortable, and opens each one's own uninstaller. See
`docs/features/uninstall-apps.md`. Store apps are not listed.

**Admin:** no. An uninstaller that needs it asks Windows itself.
