//! "Delete" in Storage: moves one file or folder to the Recycle Bin, or
//! refuses. It never deletes permanently.
//!
//! - Every guard is here, and `storage_recycle` runs all of them again (the
//!   UI's earlier `storage_delete_check` is only for the confirm dialog).
//! - The path must be a plain `C:\...` path that is already the item's real
//!   on-disk name (no `..`, short names, streams, trailing dots or spaces,
//!   links anywhere in it). Protected folders are compared component by
//!   component, ignoring case.
//! - While it works, the folders above the item are held open and one of them
//!   holds a guard file, so none can be swapped for a link.
//! - "Never permanent" has three layers: checks before the shell is asked
//!   (fixed drive, a Recycle Bin that is on and big enough, paths short
//!   enough for it); a progress sink that aborts any delete Windows has not
//!   marked as going to the Recycle Bin; and Windows' own "delete for good?"
//!   warning.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::core::{implement, HRESULT, PCWSTR};use windows::Win32::Foundation::{E_ABORT, WIN32_ERROR};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, CREATE_NEW, DELETE,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE,
    FILE_GENERIC_WRITE, FILE_SHARE_MODE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_READ, REG_ROUTINE_FLAGS, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
    FOLDERID_LocalAppDataLow, FOLDERID_Profile, FOLDERID_ProgramData, FOLDERID_ProgramFiles,
    FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData, FOLDERID_UserProfiles, FileOperation, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, SHQueryRecycleBinW, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE,
    FOFX_RECYCLEONDELETE, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHQUERYRBINFO,
};

use super::{final_path, folder_cache, handle_info, known_folder, open_no_follow, path_parts, system_windows_dir, wide, Owned};

const NOT_A_PATH: &str = "Orbit can only delete items with a full path on a drive, like C:\\Users\\you\\file.zip.";
const PROTECTED: &str = "Windows or your apps need this, so Orbit won't delete it.";
const ORBIT_OWN: &str = "This holds Orbit's own files, so Orbit won't delete it.";
const LINKED: &str = "This is a link, or sits behind one, so Orbit won't delete it. Open the real folder instead.";
const NOT_REAL_NAME: &str = "This path isn't the item's real name on disk. Measure the drive again and pick it from the list.";
const SYSTEM_FILE: &str = "Windows marks this as a system item, so Orbit won't delete it.";
const NO_BIN: &str = "This drive has no Recycle Bin that Orbit can use, so nothing was deleted. Delete it in File Explorer if you are sure.";
const BIN_OFF: &str = "The Recycle Bin is turned off for this drive, so nothing was deleted. Turn it on in the Recycle Bin's properties.";
const TOO_BIG: &str = "This is too big for the Recycle Bin, so nothing was deleted. Delete something smaller inside it, or make the bin bigger in its properties.";
const TOO_LONG: &str = "Some paths in this are too long for the Recycle Bin, so nothing was deleted.";
const UNREADABLE: &str = "Orbit could not read everything inside this, so nothing was deleted. Restart as administrator and try again.";
const GONE: &str = "That item is no longer there. Measure again.";
const WOULD_BE_PERMANENT: &str = "Windows could not put this in the Recycle Bin, so Orbit stopped it. Nothing was deleted for good.";

/// DRIVE_FIXED from GetDriveTypeW.
const DRIVE_FIXED: u32 = 3;
/// TSF_DELETE_RECYCLE_IF_POSSIBLE: set by the shell when an item will go to the bin.
const TO_BIN: u32 = 0x80;
const MAX_PATH: usize = 260;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeleteTarget {
    /// The real on-disk path.
    pub path: String,
    pub is_dir: bool,
    pub bytes: u64,
    pub files: u64,
}

// ---------------------------------------------------------------------------
// Path text
// ---------------------------------------------------------------------------

/// Accepts only a plain drive path ("C:\a\b"), and returns it with `\`.
pub fn plain_path(input: &str) -> Result<String, &'static str> {
    let mut p = input.replace('/', "\\");
    let b = p.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return Err(NOT_A_PATH); // relative, UNC, \\?\, \\.\, "C:x"
    }
    if p.len() > 3 && p.ends_with('\\') {
        p.pop();
    }
    if p.len() == 3 {
        return Err("Orbit never deletes a whole drive.");
    }
    for part in p[3..].split('\\') {
        let bad = part.is_empty()
            || part.ends_with('.') // also "." and ".."
            || part.ends_with(' ')
            || part.chars().any(|c| c < ' ' || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'));
        if bad {
            return Err(NOT_A_PATH);
        }
    }
    Ok(p)
}

// ---------------------------------------------------------------------------
// Protected places
// ---------------------------------------------------------------------------

/// What a delete may never touch. All entries are `path_parts`.
#[derive(Default, Debug)]
pub struct Protected {
    /// Refused: the folder, anything inside it, anything containing it.
    pub trees: Vec<(Vec<String>, &'static str)>,
    /// Refused: the folder itself and anything containing it.
    pub exact: Vec<(Vec<String>, &'static str)>,
    /// The folders profiles live in (C:\Users).
    pub users: Vec<Vec<String>>,
    /// Each profile folder, wherever it is.
    pub profiles: Vec<Vec<String>>,
}

/// The folders in a profile that Windows and other apps expect to exist. Their
/// contents may be deleted; the folder itself may not.
const PROFILE_FOLDERS: [&str; 17] = [
    "desktop", "documents", "downloads", "pictures", "music", "videos", "onedrive",
    "appdata", r"appdata\local", r"appdata\roaming", r"appdata\locallow",
    r"appdata\local\microsoft", r"appdata\local\microsoft\windows", r"appdata\local\packages",
    r"appdata\roaming\microsoft", r"appdata\roaming\microsoft\windows",
    r"appdata\roaming\microsoft\windows\start menu",
];

/// Saved passwords, certificates and encryption keys: nothing in them goes.
const PROFILE_SECRETS: [&str; 7] = [
    r"appdata\roaming\microsoft\protect", r"appdata\roaming\microsoft\crypto",
    r"appdata\roaming\microsoft\credentials", r"appdata\roaming\microsoft\systemcertificates",
    r"appdata\roaming\microsoft\vault", r"appdata\local\microsoft\credentials",
    r"appdata\local\microsoft\vault",
];

/// The account's registry, seen from its profile folder. Losing it signs the
/// account in to an empty temporary profile.
fn is_registry_file(rest: &[String]) -> bool {
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    match rest.as_slice() {
        [n] => n.starts_with("ntuser"),
        ["appdata", "local", "microsoft", "windows", n] => n.starts_with("usrclass"),
        _ => false,
    }
}

/// Whether `rest` (lower-case parts below a profile folder) has to stay.
fn kept_in_profile(rest: &[String]) -> bool {
    let joined = rest.join("\\");
    let secret = PROFILE_SECRETS.iter().any(|s| joined.strip_prefix(s).is_some_and(|r| r.is_empty() || r.starts_with('\\')));
    // OneDrive can hold the main folders, one level down.
    let onedrive = rest.first().is_some_and(|n| n == "onedrive" || n.starts_with("onedrive - "))
        && (rest.len() == 1 || (rest.len() == 2 && ["desktop", "documents", "pictures", "music", "videos"].contains(&rest[1].as_str())));
    rest.is_empty() || PROFILE_FOLDERS.contains(&joined.as_str()) || secret || onedrive || is_registry_file(rest)
}

/// `a` equals `b` or contains it.
fn holds(a: &[String], b: &[String]) -> bool {
    b.len() >= a.len() && b[..a.len()] == a[..]
}

/// The path as written, plus its real location when that differs.
fn forms(p: &Path) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = path_parts(&p.to_string_lossy()).into_iter().collect();
    if let Some(real) = fs::canonicalize(p).ok().and_then(|c| path_parts(&c.to_string_lossy())) {
        if !out.contains(&real) {
            out.push(real);
        }
    }
    out
}

impl Protected {
    pub fn tree(&mut self, p: &Path, why: &'static str) {
        self.trees.extend(forms(p).into_iter().map(|f| (f, why)));
    }

    pub fn exact(&mut self, p: &Path, why: &'static str) {
        self.exact.extend(forms(p).into_iter().map(|f| (f, why)));
    }

    /// A profile folder: see `kept_in_profile`.
    fn profile(&mut self, p: &Path) {
        self.profiles.extend(forms(p));
    }

    /// Why `target` (path_parts) may not be deleted.
    pub fn refusal(&self, target: &[String]) -> Option<&'static str> {
        if target.len() < 2 {
            return Some("Orbit never deletes a whole drive.");
        }
        // On every drive.
        if matches!(target[1].as_str(), "$recycle.bin" | "system volume information" | "recovery") {
            return Some(PROTECTED);
        }
        for (p, why) in &self.trees {
            if holds(p, target) || holds(target, p) {
                return Some(why);
            }
        }
        for (p, why) in &self.exact {
            if holds(target, p) {
                return Some(why);
            }
        }
        for p in &self.profiles {
            if holds(target, p) || (holds(p, target) && kept_in_profile(&target[p.len()..])) {
                return Some(PROTECTED);
            }
        }
        for u in &self.users {
            if holds(target, u) {
                return Some(PROTECTED);
            }
            // The same rules for any name under <users>, listed or not.
            if holds(u, target) && kept_in_profile(&target[u.len() + 1..]) {
                return Some(PROTECTED);
            }
        }
        None
    }

    /// The real list for this PC. Fails (so nothing is deleted) when Windows
    /// won't say where the important folders are.
    pub fn system() -> Result<Protected, String> {
        let lost = || "Orbit could not find Windows' own folders, so it won't delete anything.".to_string();
        let mut out = Protected::default();
        out.tree(&system_windows_dir().ok_or_else(lost)?, PROTECTED);
        for id in [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86, &FOLDERID_ProgramData] {
            out.tree(&known_folder(id).ok_or_else(lost)?, PROTECTED);
        }
        if let Some(p) = std::env::var_os("ProgramW6432") {
            out.tree(Path::new(&p), PROTECTED);
        }
        let users = known_folder(&FOLDERID_UserProfiles).ok_or_else(lost)?;
        out.users = forms(&users);
        out.profile(&known_folder(&FOLDERID_Profile).ok_or_else(lost)?);
        for p in listed_profiles() {
            out.profile(&p);
        }
        // Where signed-in accounts keep their folders, if they were moved. Orbit
        // may run as another account than the person using it.
        for p in moved_folders() {
            out.exact(&p, PROTECTED);
        }
        // And the account Orbit runs as, asked directly.
        for id in [
            &FOLDERID_LocalAppData, &FOLDERID_RoamingAppData, &FOLDERID_LocalAppDataLow, &FOLDERID_Desktop,
            &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos,
        ] {
            if let Some(p) = known_folder(id) {
                out.exact(&p, PROTECTED);
            }
        }
        Ok(out)
    }

    /// Orbit's install folder, its running exe and its data.
    fn add_orbit(&mut self, app: &AppHandle) {
        if let Some(local) = known_folder(&FOLDERID_LocalAppData) {
            self.tree(&local.join("Orbit"), ORBIT_OWN);
        }
        let paths = app.path();
        for dir in [paths.app_data_dir(), paths.app_local_data_dir(), paths.app_config_dir(), paths.app_cache_dir()].into_iter().flatten() {
            self.tree(&dir, ORBIT_OWN);
        }
        for var in ["ORBIT_HISTORY_DIR", "ORBIT_SHELL_DIR", "ORBIT_BOOST_DIR", "ORBIT_RULES_DIR", "ORBIT_DEBLOAT_DIR", "WEBVIEW2_USER_DATA_FOLDER"] {
            if let Some(dir) = std::env::var_os(var) {
                self.tree(Path::new(&dir), ORBIT_OWN);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            self.exact(&exe, ORBIT_OWN);
            if let Some(dir) = exe.parent() {
                // A copy of orbit.exe run from Downloads must not lock all of Downloads.
                let shared = [&FOLDERID_Downloads, &FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Profile]
                    .iter()
                    .filter_map(|id| known_folder(id))
                    .any(|k| path_parts(&k.to_string_lossy()) == path_parts(&dir.to_string_lossy()));
                if !shared {
                    self.tree(dir, ORBIT_OWN);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

fn reg_dword(hive: HKEY, key: &str, name: &str) -> Option<u32> {
    let (k, n) = (wide(key), wide(name));
    let mut value = 0u32;
    let mut size = 4u32;
    // SAFETY: NUL-terminated strings; the out buffer is a u32 of `size` bytes.
    let res = unsafe {
        RegGetValueW(hive, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as *mut core::ffi::c_void), Some(&mut size))
    };
    (res == WIN32_ERROR(0)).then_some(value)
}

fn reg_text(hive: HKEY, key: &str, name: &str, flags: REG_ROUTINE_FLAGS) -> Option<String> {
    let (k, n) = (wide(key), wide(name));
    let mut buf = [0u16; 512];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: NUL-terminated strings; the buffer is `size` bytes.
    let res = unsafe {
        RegGetValueW(hive, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (res == WIN32_ERROR(0)).then(|| String::from_utf16_lossy(&buf[..len]))
}

fn reg_subkeys(hive: HKEY, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut root = HKEY::default();
    let k = wide(key);
    // SAFETY: NUL-terminated key; `root` is a valid out pointer.
    if unsafe { RegOpenKeyExW(hive, PCWSTR(k.as_ptr()), 0, KEY_READ, &mut root) } != WIN32_ERROR(0) {
        return out;
    }
    for i in 0..256 {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: the buffer is valid for `len` characters.
        let res = unsafe {
            RegEnumKeyExW(root, i, windows::core::PWSTR(name.as_mut_ptr()), &mut len, None, windows::core::PWSTR::null(), None, None)
        };
        if res != WIN32_ERROR(0) {
            break;
        }
        out.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    // SAFETY: opened above, closed once.
    let _ = unsafe { RegCloseKey(root) };
    out
}

const PROFILE_LIST: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";

fn profile_path(sid: &str) -> Option<PathBuf> {
    reg_text(HKEY_LOCAL_MACHINE, &format!(r"{PROFILE_LIST}\{sid}"), "ProfileImagePath", RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ).map(PathBuf::from)
}

/// Every profile folder Windows knows, wherever it is.
fn listed_profiles() -> Vec<PathBuf> {
    reg_subkeys(HKEY_LOCAL_MACHINE, PROFILE_LIST).iter().filter_map(|sid| profile_path(sid)).collect()
}

/// A shell folder's registry text, with %USERPROFILE% meaning that account's.
fn in_profile(raw: &str, profile: &Path) -> Option<PathBuf> {
    const VAR: &str = "%userprofile%";
    let out = match raw.get(..VAR.len()) {
        Some(head) if head.eq_ignore_ascii_case(VAR) => format!("{}{}", profile.to_string_lossy(), &raw[VAR.len()..]),
        _ => raw.to_string(),
    };
    (!out.is_empty() && !out.contains('%')).then(|| PathBuf::from(out))
}

/// The main folders of every account whose registry is loaded. Accounts that
/// are signed out can't be asked; their default folders are covered by name.
fn moved_folders() -> Vec<PathBuf> {
    const NAMES: [&str; 8] = [
        "Desktop", "Personal", "{374DE290-123F-4565-9164-39C4925E467B}", "My Pictures", "My Music", "My Video",
        "AppData", "Local AppData",
    ];
    let mut out = Vec::new();
    for sid in reg_subkeys(HKEY_USERS, "") {
        let Some(profile) = profile_path(&sid) else { continue };
        let key = format!(r"{sid}\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders");
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        out.extend(NAMES.iter().filter_map(|n| reg_text(HKEY_USERS, &key, n, flags)).filter_map(|raw| in_profile(&raw, &profile)));
    }
    out
}

// ---------------------------------------------------------------------------
// Recycle Bin pre-checks
// ---------------------------------------------------------------------------

/// What Windows says about one drive's Recycle Bin.
#[derive(Clone, Copy, Debug)]
pub struct Bin {
    pub drive_type: u32,
    /// The drive has a bin that answers.
    pub exists: bool,
    pub turned_off: bool,
    /// The bin's size limit in bytes.
    pub limit: u64,
}

/// Refuses anything the bin would not take.
pub fn bin_allows(bin: &Bin, bytes: u64, longest_path: usize) -> Result<(), &'static str> {
    if bin.drive_type != DRIVE_FIXED || !bin.exists {
        return Err(NO_BIN);
    }
    if bin.turned_off {
        return Err(BIN_OFF);
    }
    if bytes >= bin.limit {
        return Err(TOO_BIG);
    }
    if longest_path >= MAX_PATH {
        return Err(TOO_LONG);
    }
    Ok(())
}

fn read_bin(drive: &str) -> Bin {
    const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let root = wide(drive);
    let r = PCWSTR(root.as_ptr());
    // SAFETY: NUL-terminated drive root.
    let drive_type = unsafe { GetDriveTypeW(r) };
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    // SAFETY: NUL-terminated root and a sized out struct.
    let mut exists = unsafe { SHQueryRecycleBinW(r, &mut info) }.is_ok();

    let mut volume = [0u16; 64];
    // SAFETY: NUL-terminated root; the buffer is valid for its length.
    let guid = unsafe { GetVolumeNameForVolumeMountPointW(r, &mut volume) }.ok().and_then(|()| {
        let s = String::from_utf16_lossy(&volume);
        Some(s[s.find('{')?..=s.find('}')?].to_string())
    });
    let key = guid.map(|g| format!(r"{EXPLORER}\Volume\{g}"));
    exists &= key.is_some(); // without the volume's id its settings can't be read
    let key = key.unwrap_or_default();

    let hives = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
    let turned_off = hives.iter().any(|&h| reg_dword(h, POLICY, "NoRecycleFiles") == Some(1) || reg_dword(h, EXPLORER, "NukeOnDelete") == Some(1))
        || reg_dword(HKEY_CURRENT_USER, &key, "NukeOnDelete") == Some(1);

    let mut total = 0u64;
    // SAFETY: NUL-terminated root; `total` is a valid u64.
    let _ = unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(r, None, Some(&mut total), None) };
    // No saved size yet: stay under Windows' smallest default (5% of the drive).
    let mut limit = reg_dword(HKEY_CURRENT_USER, &key, "MaxCapacity").map_or(total / 20, |mb| u64::from(mb) << 20);
    for h in hives {
        if let Some(percent) = reg_dword(h, POLICY, "RecycleBinSize") {
            limit = limit.min(total / 100 * u64::from(percent.min(100)));
        }
    }
    Bin { drive_type, exists, turned_off, limit }
}

// ---------------------------------------------------------------------------
// Looking at the target
// ---------------------------------------------------------------------------

/// Opens each folder above the target so none can be renamed or swapped for
/// a link while the handles live.
fn pin_parents(path: &str) -> Result<Vec<Owned>, &'static str> {
    let mut held = Vec::new();
    let ends: Vec<usize> = path.match_indices('\\').map(|(i, _)| i).skip(1).collect();
    for end in ends {
        let w = wide(&super::to_verbatim(&path[..end]));
        // SAFETY: `w` is NUL-terminated and outlives the call.
        let h = unsafe {
            CreateFileW(
                PCWSTR(w.as_ptr()),
                FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE, // no delete sharing: that is the lock
                None,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .map(Owned)
        .map_err(|_| "A folder above this is in use or closed to you, so nothing was deleted.")?;
        let info = handle_info(&h).map_err(|_| GONE)?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(LINKED);
        }
        held.push(h);
    }
    Ok(held)
}

/// A hidden file of Orbit's own beside the target, held until the move is over.
/// A folder can only be turned into a link while it is empty, and this file
/// can't be moved or deleted while Orbit holds it, so the pinned folders stay
/// what they were checked to be. Windows removes it when the handle closes.
/// A drive's root can't become a link, so nothing is needed there.
fn guard_parent(path: &str) -> Result<Option<Owned>, &'static str> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let Some(end) = path.rfind('\\').filter(|&i| i > 2) else {
        return Ok(None);
    };
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let w = wide(&super::to_verbatim(&format!(r"{}\.orbit-guard-{}-{n}.tmp", &path[..end], std::process::id())));
    // SAFETY: `w` is NUL-terminated and outlives the call.
    let h = unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            FILE_GENERIC_WRITE.0 | DELETE.0,
            FILE_SHARE_MODE(0),
            None,
            CREATE_NEW,
            FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE,
            None,
        )
    };
    h.map(|h| Some(Owned(h))).map_err(|_| "Orbit could not lock the folder this is in, so nothing was deleted. Restart as administrator and try again.")
}

/// Size, file count and longest path under a folder. Links inside are counted
/// but not entered (the bin moves the link, not what it points at).
fn measure(dir: &str) -> Result<(u64, u64, usize), &'static str> {
    let (mut bytes, mut files, mut longest) = (0u64, 0u64, dir.encode_utf16().count());
    let mut todo = vec![PathBuf::from(super::to_verbatim(dir))];
    while let Some(d) = todo.pop() {
        for entry in fs::read_dir(&d).map_err(|_| UNREADABLE)? {
            let entry = entry.map_err(|_| UNREADABLE)?;
            let md = entry.metadata().map_err(|_| UNREADABLE)?;
            let path = entry.path();
            // Without the \\?\ the walk added.
            longest = longest.max(path.to_string_lossy().encode_utf16().count().saturating_sub(4));
            if md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && md.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                continue;
            }
            if md.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                todo.push(path);
            } else {
                bytes += md.file_size();
                files += 1;
            }
        }
    }
    Ok((bytes, files, longest))
}

/// Every guard that depends on the item itself. Read only.
pub fn inspect(input: &str, protected: &Protected) -> Result<(DeleteTarget, usize), &'static str> {
    let path = plain_path(input)?;
    let parts = path_parts(&path).ok_or(NOT_A_PATH)?;
    if let Some(why) = protected.refusal(&parts) {
        return Err(why);
    }
    drop(pin_parents(&path)?);
    let h = open_no_follow(Path::new(&path), FILE_READ_ATTRIBUTES.0).map_err(|_| GONE)?;
    let info = handle_info(&h).map_err(|_| GONE)?;
    let attrs = info.dwFileAttributes;
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(LINKED);
    }
    // Short names, substituted drives and the like come back different.
    let real = final_path(&h).map_err(|_| GONE)?;
    let real = real.strip_prefix(r"\\?\").unwrap_or(&real).to_string();
    if path_parts(&real).as_ref() != Some(&parts) || !real.as_bytes().get(1).is_some_and(|&c| c == b':') {
        return Err(NOT_REAL_NAME);
    }
    if attrs & FILE_ATTRIBUTE_SYSTEM.0 != 0 {
        return Err(SYSTEM_FILE);
    }
    drop(h);
    let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let (bytes, files, longest) = if is_dir {
        measure(&real)?
    } else {
        let size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
        (size, 1, real.encode_utf16().count())
    };
    Ok((DeleteTarget { path: real, is_dir, bytes, files }, longest))
}

/// `inspect` plus the Recycle Bin checks.
pub fn check(input: &str, protected: &Protected) -> Result<DeleteTarget, &'static str> {
    let (target, longest) = inspect(input, protected)?;
    bin_allows(&read_bin(&target.path[..3]), target.bytes, longest)?;
    Ok(target)
}

// ---------------------------------------------------------------------------
// The shell operation
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Seen {
    /// The sink stopped a delete that would have been permanent.
    pub refused: AtomicBool,
    /// Windows handed back the item it made in the bin.
    pub recycled: AtomicBool,
}

#[implement(IFileOperationProgressSink)]
pub struct Sink(pub Arc<Seen>);

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _item: Option<&IShellItem>) -> windows::core::Result<()> {
        if flags & TO_BIN == 0 {
            self.0.refused.store(true, Ordering::SeqCst);
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _flags: u32, _item: Option<&IShellItem>, hr: HRESULT, created: Option<&IShellItem>) -> windows::core::Result<()> {
        if hr.is_ok() && created.is_some() {
            self.0.recycled.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostRenameItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostCopyItem(&self, _: u32, _: Option<&IShellItem>, _: Option<&IShellItem>, _: &PCWSTR, _: HRESULT, _: Option<&IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Option<&IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Option<&IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Call only on a thread with COM initialised.
fn shell_recycle(path: &str, seen: Arc<Seen>) -> windows::core::Result<bool> {
    let w = wide(path);
    // SAFETY: COM is initialised on this thread; `w` is NUL-terminated.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // If any of this fails, nothing has been deleted yet.
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOFX_EARLYFAILURE | FOF_WANTNUKEWARNING | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
        let sink: IFileOperationProgressSink = Sink(seen).into();
        op.DeleteItem(&item, &sink)?;
        op.PerformOperations()?;
        Ok(op.GetAnyOperationsAborted()?.as_bool())
    }
}

/// Checks everything again, then moves the item to the Recycle Bin.
pub fn recycle(input: &str, protected: &Protected) -> Result<DeleteTarget, String> {
    // Refused paths are refused before anything is opened or written.
    let path = plain_path(input)?;
    if let Some(why) = protected.refusal(&path_parts(&path).ok_or(NOT_A_PATH)?) {
        return Err(why.to_string());
    }
    // Held from before the checks until after the move, so nothing on the way can be swapped.
    let _parents = pin_parents(&path)?;
    let _guard = guard_parent(&path)?;
    let target = check(input, protected)?;
    let seen = Arc::new(Seen::default());
    let (path, for_thread) = (target.path.clone(), seen.clone());
    // IFileOperation wants a single-threaded apartment of its own.
    let done = std::thread::spawn(move || {
        // SAFETY: a fresh thread; uninitialised again below.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        let res = shell_recycle(&path, for_thread);
        // SAFETY: pairs with the CoInitializeEx above; all COM objects are dropped.
        unsafe { CoUninitialize() };
        res
    })
    .join()
    .map_err(|_| "The delete stopped unexpectedly.".to_string())?;

    let still_there = fs::symlink_metadata(super::to_verbatim(&target.path)).is_ok();
    if seen.refused.load(Ordering::SeqCst) {
        return Err(WOULD_BE_PERMANENT.to_string());
    }
    match done {
        Ok(false) if !still_there && seen.recycled.load(Ordering::SeqCst) => Ok(target),
        Ok(_) if still_there => Err("Windows did not move this to the Recycle Bin. Close any app that is using it and try again.".to_string()),
        Err(_) if still_there => Err("Windows did not move this to the Recycle Bin. It may be in use or need administrator rights.".to_string()),
        _ => Err("Windows did not confirm the move. Check the Recycle Bin, then measure again.".to_string()),
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn protected_for(app: &AppHandle) -> Result<Protected, String> {
    let mut p = Protected::system()?;
    p.add_orbit(app);
    Ok(p)
}

/// What the confirm dialog names, or why this can't be deleted.
#[tauri::command]
pub async fn storage_delete_check(app: AppHandle, path: String) -> Result<DeleteTarget, String> {
    let protected = protected_for(&app)?;
    tauri::async_runtime::spawn_blocking(move || check(&path, &protected).map_err(String::from))
        .await
        .map_err(|e| format!("The check stopped: {e}."))?
}

/// Moves one item to the Recycle Bin. Never deletes permanently.
#[tauri::command]
pub async fn storage_recycle(app: AppHandle, path: String) -> Result<DeleteTarget, String> {
    let protected = protected_for(&app)?;
    let out = tauri::async_runtime::spawn_blocking(move || recycle(&path, &protected))
        .await
        .map_err(|e| format!("The delete stopped: {e}."))?;
    // Measured sizes are out of date, whether or not the move worked.
    folder_cache().lock().unwrap_or_else(|p| p.into_inner()).clear();
    out
}

#[cfg(test)]
#[path = "recycle_tests.rs"]
mod tests;
