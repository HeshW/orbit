//! Installed programs from the three `Uninstall` registry keys (HKLM 64-bit,
//! HKLM 32-bit, HKCU), filtered like Windows' Installed apps page, and
//! uninstall through each program's own `UninstallString`.
//!
//! The UI only ever sends an entry id: the command that runs is read from the
//! registry here. `QuietUninstallString` is never used (Windows' own page runs
//! the normal one), so every uninstaller shows its own window.

use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_DWORD, REG_EXPAND_SZ, REG_SAM_FLAGS, REG_SZ,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::startup::{expand_env, reg_string, resolve_exe_path, wide, RegKey};

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const POLL: Duration = Duration::from_millis(250);
/// Stop waiting for an uninstaller after this long; the list can be refreshed by hand.
const WAIT_LIMIT: Duration = Duration::from_secs(30 * 60);

const GONE: &str = "That app is no longer in the list. Refresh and try again.";
const NOT_REMOVABLE: &str = "Windows doesn't allow this app to be uninstalled.";
const BUSY: &str = "This app's uninstaller is already open.";
const ELEVATED_USER_APP: &str =
    "This app was installed for your account only. Open Orbit normally (not as administrator) to uninstall it.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hive {
    Machine64,
    Machine32,
    User,
}

const HIVES: [Hive; 3] = [Hive::Machine64, Hive::Machine32, Hive::User];

impl Hive {
    fn prefix(self) -> &'static str {
        match self {
            Hive::Machine64 => "HKLM64\\",
            Hive::Machine32 => "HKLM32\\",
            Hive::User => "HKCU\\",
        }
    }

    fn open(self, subkey: &str) -> Option<RegKey> {
        let (root, view): (HKEY, REG_SAM_FLAGS) = match self {
            Hive::Machine64 => (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
            Hive::Machine32 => (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
            Hive::User => (HKEY_CURRENT_USER, KEY_WOW64_64KEY),
        };
        RegKey::open(root, subkey, KEY_READ | view).ok()
    }
}

/// The values of one Uninstall subkey.
#[derive(Default, Clone)]
struct Raw {
    key: String,
    name: String,
    publisher: String,
    version: String,
    install_date: String,
    size_kb: Option<u32>,
    uninstall: String,
    icon: String,
    release_type: String,
    parent_key: String,
    system_component: bool,
    windows_installer: bool,
    no_remove: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    /// `YYYY-MM-DD`, when the installer recorded it.
    pub install_date: Option<String>,
    /// Bytes, from the installer's own estimate.
    pub size: Option<u64>,
    pub icon_path: Option<String>,
    /// Installed for this user only.
    pub per_user: bool,
    pub can_uninstall: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    /// The app's registry entry is gone.
    pub removed: bool,
}

fn read_raw(key: &RegKey, name: &str) -> Raw {
    let text = |value: &str| match key.query(value) {
        Ok((ty, data)) if ty == REG_SZ || ty == REG_EXPAND_SZ => reg_string(&data).trim().to_string(),
        _ => String::new(),
    };
    let dword = |value: &str| match key.query(value) {
        Ok((ty, data)) if ty == REG_DWORD && data.len() >= 4 => {
            Some(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
        }
        _ => None,
    };
    Raw {
        key: name.to_string(),
        name: text("DisplayName"),
        publisher: text("Publisher"),
        version: text("DisplayVersion"),
        install_date: text("InstallDate"),
        size_kb: dword("EstimatedSize"),
        uninstall: text("UninstallString"),
        icon: text("DisplayIcon"),
        release_type: text("ReleaseType"),
        parent_key: text("ParentKeyName"),
        system_component: dword("SystemComponent") == Some(1),
        windows_installer: dword("WindowsInstaller") == Some(1),
        no_remove: dword("NoRemove") == Some(1),
    }
}

/// `{8-4-4-4-12}`: an MSI product code.
fn is_product_code(s: &str) -> bool {
    s.len() == 38
        && s.char_indices().all(|(i, c)| match i {
            0 => c == '{',
            37 => c == '}',
            9 | 14 | 19 | 24 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Hidden from the list: nameless entries, system components, updates and
/// patches, and entries with nothing to uninstall them with.
fn listed(raw: &Raw) -> bool {
    let release = raw.release_type.to_ascii_lowercase();
    !raw.name.is_empty()
        && !raw.system_component
        && raw.parent_key.is_empty()
        && !release.contains("update")
        && !release.contains("hotfix")
        && (!raw.uninstall.is_empty() || (raw.windows_installer && is_product_code(&raw.key)))
}

/// `20260131` -> `2026-01-31`.
fn iso_date(s: &str) -> Option<String> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (&s[..4], &s[4..6], &s[6..]);
    let ok = y >= "1990" && ("01"..="12").contains(&m) && ("01"..="31").contains(&d);
    ok.then(|| format!("{y}-{m}-{d}"))
}

/// The file behind `DisplayIcon` (`"C:\x\app.exe",0`).
fn icon_file(display_icon: &str) -> Option<String> {
    let mut s = display_icon.trim();
    if let Some((head, tail)) = s.rsplit_once(',') {
        if tail.trim().parse::<i32>().is_ok() {
            s = head;
        }
    }
    let path = expand_env(s.trim().trim_matches('"').trim());
    // Local drives only: asking a network share for an icon can hang.
    (path.as_bytes().get(1) == Some(&b':') && Path::new(&path).is_file()).then_some(path)
}

fn to_app(hive: Hive, raw: &Raw) -> InstalledApp {
    InstalledApp {
        id: format!("{}{}", hive.prefix(), raw.key),
        name: raw.name.clone(),
        publisher: raw.publisher.clone(),
        version: raw.version.clone(),
        install_date: iso_date(&raw.install_date),
        size: raw.size_kb.filter(|&kb| kb > 0).map(|kb| u64::from(kb) * 1024),
        icon_path: icon_file(&raw.icon),
        per_user: hive == Hive::User,
        can_uninstall: !raw.no_remove,
    }
}

fn collect() -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    // On 32-bit Windows both HKLM views are the same key.
    let mut seen = HashSet::new();
    for hive in HIVES {
        let Some(root) = hive.open(UNINSTALL_KEY) else {
            continue;
        };
        for name in root.subkey_names() {
            let Some(key) = hive.open(&format!("{UNINSTALL_KEY}\\{name}")) else {
                continue;
            };
            let raw = read_raw(&key, &name);
            if !listed(&raw) {
                continue;
            }
            let same = (hive == Hive::User, name.to_lowercase(), raw.name.clone(), raw.version.clone());
            if seen.insert(same) {
                apps.push(to_app(hive, &raw));
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// The entry behind an id, if it is still one the list would show.
fn find(id: &str) -> Option<(Hive, Raw)> {
    let (hive, name) = HIVES
        .iter()
        .find_map(|&h| id.strip_prefix(h.prefix()).map(|n| (h, n)))?;
    if name.is_empty() || name.contains('\\') {
        return None;
    }
    let key = hive.open(&format!("{UNINSTALL_KEY}\\{name}"))?;
    let raw = read_raw(&key, name);
    listed(&raw).then_some((hive, raw))
}

/// The program and arguments that uninstall this entry, as Windows would.
fn command_for(raw: &Raw) -> Result<(String, String), String> {
    // MSI entries often store `MsiExec.exe /I{code}` (change or repair), so
    // ask Windows Installer to remove the product itself.
    if raw.windows_installer && is_product_code(&raw.key) {
        let msiexec = resolve_exe_path("msiexec.exe").ok_or("Windows Installer is missing.")?;
        return Ok((msiexec, format!("/X{}", raw.key)));
    }
    let line = expand_env(raw.uninstall.trim());
    let exists = |p: &str| Path::new(p).is_file() || Path::new(&format!("{p}.exe")).is_file();
    let missing = || format!("The uninstaller for {} was not found. It may already be removed.", raw.name);
    let (file, params) = crate::actions::parse_run_command(&line, exists).ok_or_else(missing)?;
    // Bare names (rundll32, msiexec) come from the Windows folders only.
    let file = resolve_exe_path(&file).filter(|f| exists(f)).ok_or_else(missing)?;
    Ok((file, params))
}

/// Starts the program (Windows asks for elevation if its manifest wants it) and
/// returns the process handle, when Windows gives one.
fn launch(file: &str, params: &str) -> Result<Option<HANDLE>, String> {
    let (file_w, params_w) = (wide(file), wide(params));
    let dir_w = Path::new(file).parent().map(|d| wide(&d.to_string_lossy()));
    // SAFETY: the strings outlive the call; COM is initialized and undone on this thread.
    unsafe {
        let init = CoInitializeEx(None, COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("open"),
            lpFile: PCWSTR(file_w.as_ptr()),
            lpParameters: PCWSTR(params_w.as_ptr()),
            lpDirectory: dir_w.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let result = ShellExecuteExW(&mut info);
        if init.is_ok() {
            CoUninitialize();
        }
        result.map_err(|e| crate::actions::run_error(&e, file))?;
        Ok((!info.hProcess.is_invalid()).then_some(info.hProcess))
    }
}

/// pid -> parent pid for everything running now.
fn parents() -> HashMap<u32, u32> {
    let mut map = HashMap::new();
    // SAFETY: the snapshot handle is closed below; the entry has its size set.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return map;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            map.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    map
}

/// Waits until the uninstaller and everything it started has ended, or `done`
/// says the entry is gone. NSIS and others copy themselves to Temp and exit at
/// once, so the first process ending is not the end of the uninstall.
fn wait_for(process: HANDLE, before_launch: &HashSet<u32>, done: impl Fn() -> bool) {
    // SAFETY: `process` is a live handle we own and close here. Holding it also
    // keeps Windows from giving its pid to another process.
    let root = unsafe { windows::Win32::System::Threading::GetProcessId(process) };
    // Descendants that are running now. Ended ones are dropped, so a reused pid
    // can't keep the wait going.
    let mut children: HashSet<u32> = HashSet::new();
    let started = Instant::now();
    while started.elapsed() < WAIT_LIMIT {
        let running = parents();
        children.retain(|pid| running.contains_key(pid));
        // Repeat until no new descendant turns up.
        loop {
            let new: Vec<u32> = running
                .iter()
                .filter(|(c, p)| {
                    !before_launch.contains(c) && !children.contains(c) && (**p == root || children.contains(p))
                })
                .map(|(&c, _)| c)
                .collect();
            if new.is_empty() {
                break;
            }
            children.extend(new);
        }
        let root_ended = unsafe { WaitForSingleObject(process, 0) } == WAIT_OBJECT_0;
        if done() || (root_ended && children.is_empty()) {
            break;
        }
        std::thread::sleep(POLL);
    }
    unsafe {
        let _ = CloseHandle(process);
    }
}

static RUNNING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// Marks an id as uninstalling until dropped.
struct Running(String);

impl Running {
    fn claim(id: &str) -> Result<Running, String> {
        let mut set = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
        if set.insert(id.to_string()) {
            Ok(Running(id.to_string()))
        } else {
            Err(BUSY.to_string())
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.lock().unwrap_or_else(|p| p.into_inner()).remove(&self.0);
    }
}

fn uninstall_blocking(id: &str, elevated: bool) -> Result<UninstallResult, String> {
    let (hive, raw) = find(id).ok_or(GONE)?;
    if raw.no_remove {
        return Err(NOT_REMOVABLE.to_string());
    }
    // Any program running as the user can write HKCU, so never run its command
    // with Orbit's administrator rights.
    if elevated && hive == Hive::User {
        return Err(ELEVATED_USER_APP.to_string());
    }
    let _running = Running::claim(id)?;
    let (file, params) = command_for(&raw)?;
    let gone = || find(id).is_none();
    let before_launch: HashSet<u32> = parents().into_keys().collect();
    if let Some(process) = launch(&file, &params)? {
        wait_for(process, &before_launch, gone);
    }
    Ok(UninstallResult { removed: gone() })
}

#[tauri::command]
pub async fn list_installed_apps() -> Result<Vec<InstalledApp>, String> {
    tauri::async_runtime::spawn_blocking(collect)
        .await
        .map_err(|e| format!("Could not read the installed apps: {e}."))
}

/// Opens the app's own uninstaller and returns when it has closed.
#[tauri::command]
pub async fn uninstall_app(id: String) -> Result<UninstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || uninstall_blocking(&id, crate::shell::is_elevated()))
        .await
        .map_err(|e| format!("Could not uninstall that app: {e}."))?
}

#[cfg(test)]
mod tests;
