//! Only the ignored test reaches the shell; everything else is read only or
//! works on files the test made itself.

use super::*;
use std::process::Command;
use windows::Win32::Storage::FileSystem::GetShortPathNameW;

/// A fresh folder under the crate's target dir.
fn base(name: &str) -> PathBuf {
    let b = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("recycle-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&b);
    fs::create_dir_all(&b).unwrap();
    b
}

fn s(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\")
}

fn parts(p: &str) -> Vec<String> {
    path_parts(p).unwrap()
}

fn nothing() -> Protected {
    Protected::default()
}

fn run(args: &[&str]) {
    assert!(Command::new("cmd").arg("/C").args(args).output().unwrap().status.success(), "{args:?}");
}

#[test]
fn only_plain_drive_paths() {
    for bad in [
        "", "C:", "C:file", r"folder\file", r"\folder", r".\file", r"\\server\share\x", r"\\?\C:\x", r"\\.\C:\x", r"\\.\PhysicalDrive0",
        r"\??\C:\x", "//server/share/x", r"C:\a\..\Windows", r"C:\a\.\b", r"C:\a\\b", r"C:\Windows.", r"C:\Windows ",
        r"C:\a \b", r"C:\a...\b", r"C:\a\file.txt:stream", r"C:\Windows::$INDEX_ALLOCATION", r"C:\a*", r"C:\a?",
    ] {
        assert!(plain_path(bad).is_err(), "{bad:?}");
    }
    for root in ["C:\\", "c:/", "D:\\"] {
        assert!(plain_path(root).is_err(), "{root}");
    }
    assert_eq!(plain_path("C:/a/b/").unwrap(), r"C:\a\b");
    assert_eq!(plain_path(r"C:\Games\Old.backup\.cache").unwrap(), r"C:\Games\Old.backup\.cache");
}

#[test]
fn protected_places_are_refused() {
    let p = Protected::system().unwrap();
    let profile = s(&known_folder(&FOLDERID_Profile).unwrap());
    let users = s(&known_folder(&FOLDERID_UserProfiles).unwrap());
    let windows = s(&system_windows_dir().unwrap());
    let program_files = s(&known_folder(&FOLDERID_ProgramFiles).unwrap());
    let program_files_86 = s(&known_folder(&FOLDERID_ProgramFilesX86).unwrap());
    let program_data = s(&known_folder(&FOLDERID_ProgramData).unwrap());
    let mut refused = vec![
        "C:\\".to_string(),
        r"D:\$Recycle.Bin".to_string(),
        r"D:\System Volume Information\x".to_string(),
        r"C:\Recovery".to_string(),
        users.clone(),
        format!(r"{users}\Public"),
        format!(r"{users}\someone-else"),
        format!(r"{users}\someone-else\AppData"),
        format!(r"{users}\someone-else\AppData\Roaming"),
        profile.clone(),
        profile.to_uppercase(),
    ];
    for sub in ["AppData", r"AppData\Local", r"AppData\Roaming", r"AppData\LocalLow"] {
        refused.push(format!(r"{profile}\{sub}"));
    }
    for tree in [&windows, &program_files, &program_files_86, &program_data] {
        refused.push(tree.clone());
        refused.push(tree.to_lowercase());
        refused.push(format!(r"{tree}\some\thing.dll"));
    }
    for r in &refused {
        assert!(p.refusal(&parts(r)).is_some(), "{r}");
    }
    for ok in [
        format!(r"{profile}\Downloads\big.iso"),
        format!(r"{profile}\AppData\Local\SomeApp"),
        r"D:\Games\Old".to_string(),
        r"C:\WindowsBackup".to_string(),
        r"C:\Program Files Old".to_string(),
    ] {
        assert_eq!(p.refusal(&parts(&ok)), None, "{ok}");
    }
    // The known folders and the registry, for this account and any other.
    for who in [profile.clone(), format!(r"{users}\someone-else")] {
        for kept in [
            r"AppData\Roaming\Microsoft", r"AppData\Local\Packages", r"AppData\Roaming\Microsoft\Protect\S-1-5\key",
            r"AppData\Local\Microsoft\Credentials\abc", "OneDrive", r"OneDrive\Desktop", r"OneDrive - Contoso\Documents",
        ] {
            assert!(p.refusal(&parts(&format!(r"{who}\{kept}"))).is_some(), "{who} {kept}");
        }
        for fine in ["OneDrive.zip", r"OneDrive\Desktop\old.zip", r"AppData\Roaming\Microsoft\Teams", r"AppData\Local\Packages\Some.App"] {
            assert_eq!(p.refusal(&parts(&format!(r"{who}\{fine}"))), None, "{who} {fine}");
        }
        for kept in ["Documents", "downloads", r"AppData\Local\Microsoft", "NTUSER.DAT", "ntuser.dat.LOG1", r"AppData\Local\Microsoft\Windows\UsrClass.dat"] {
            assert!(p.refusal(&parts(&format!(r"{who}\{kept}"))).is_some(), "{who} {kept}");
        }
        assert_eq!(p.refusal(&parts(&format!(r"{who}\Documents\old.zip"))), None);
    }
    // The whole check, on the real folders: refused before anything is measured.
    for r in [&windows, &program_files, &program_data, &users, &profile] {
        assert!(check(r, &p).is_err(), "{r}");
    }
}

#[test]
fn a_folder_that_contains_a_protected_one_is_refused() {
    let mut p = nothing();
    p.tree(Path::new(r"D:\stuff\Orbit\data"), ORBIT_OWN);
    p.exact(Path::new(r"D:\me\AppData"), PROTECTED);
    for r in [r"D:\stuff", r"D:\stuff\ORBIT", r"D:\stuff\Orbit\data", r"D:\stuff\Orbit\data\x", r"D:\me", r"D:\me\AppData"] {
        assert!(p.refusal(&parts(r)).is_some(), "{r}");
    }
    for ok in [r"D:\stuff\other", r"D:\stuff\Orbit\logs", r"D:\me\AppData\Local\App", r"D:\stuffed"] {
        assert_eq!(p.refusal(&parts(ok)), None, "{ok}");
    }
}

#[test]
fn links_are_refused_as_target_and_on_the_way() {
    let b = base("links");
    fs::create_dir_all(b.join("real").join("sub")).unwrap();
    fs::write(b.join("real").join("sub").join("f.txt"), b"x").unwrap();
    let link = b.join("link");
    run(&["mklink", "/J", &s(&link), &s(&b.join("real"))]);
    for p in [s(&link), s(&link.join("sub")), s(&link.join("sub").join("f.txt"))] {
        assert_eq!(inspect(&p, &nothing()).unwrap_err(), LINKED, "{p}");
    }
    // A folder that only holds a link is fine, and the link is not followed.
    let (t, _) = inspect(&s(&b), &nothing()).unwrap();
    assert_eq!((t.bytes, t.files, t.is_dir), (1, 1, true));
    let _ = fs::remove_dir(&link);
}

#[test]
fn system_items_are_refused() {
    let b = base("system");
    let f = b.join("s.bin");
    fs::write(&f, b"x").unwrap();
    run(&["attrib", "+s", &s(&f)]);
    assert_eq!(inspect(&s(&f), &nothing()).unwrap_err(), SYSTEM_FILE);
    run(&["attrib", "-s", &s(&f)]);
    assert!(inspect(&s(&f), &nothing()).is_ok());
}

#[test]
fn short_names_and_case_do_not_slip_past() {
    let b = base("short");
    let long = b.join("A rather long folder name");
    fs::create_dir_all(&long).unwrap();
    let mut p = nothing();
    p.tree(&long, PROTECTED);
    assert!(inspect(&s(&long).to_uppercase(), &p).is_err());
    let w = wide(&s(&long));
    let mut buf = [0u16; 512];
    // SAFETY: NUL-terminated input and a sized buffer.
    let n = unsafe { GetShortPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    let short = String::from_utf16_lossy(&buf[..n]);
    // Drives can have 8.3 names turned off; then there is nothing to slip past.
    if short.contains('~') {
        assert_eq!(inspect(&short, &p).unwrap_err(), NOT_REAL_NAME);
        assert_eq!(inspect(&short, &nothing()).unwrap_err(), NOT_REAL_NAME);
    }
}

#[test]
fn missing_items_are_refused() {
    let b = base("gone");
    assert_eq!(inspect(&s(&b.join("nope")), &nothing()).unwrap_err(), GONE);
}

#[test]
fn the_folder_above_the_target_cannot_be_emptied() {
    let b = base("guard");
    let p = b.join("p");
    fs::create_dir_all(&p).unwrap();
    let f = p.join("t.txt");
    fs::write(&f, b"x").unwrap();
    let guard = guard_parent(&s(&f)).unwrap();
    fs::remove_file(&f).unwrap();
    let left: Vec<_> = fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(left.len(), 1);
    assert!(fs::remove_file(&left[0]).is_err());
    assert!(fs::rename(&left[0], b.join("away")).is_err());
    drop(guard);
    assert_eq!(fs::read_dir(&p).unwrap().count(), 0);
    assert!(guard_parent(r"C:\file.txt").unwrap().is_none());
}

#[test]
fn moved_folders_use_their_own_accounts_profile() {
    let bob = Path::new(r"D:\Users\bob");
    assert_eq!(in_profile(r"%UserProfile%\Docs", bob), Some(PathBuf::from(r"D:\Users\bob\Docs")));
    assert_eq!(in_profile(r"E:\bob\pictures", bob), Some(PathBuf::from(r"E:\bob\pictures")));
    assert_eq!(in_profile(r"%HOMESHARE%\x", bob), None);
    assert_eq!(in_profile("", bob), None);
    // This PC's own, so the registry reading is exercised.
    let mine = known_folder(&FOLDERID_Documents).unwrap();
    assert!(moved_folders().iter().any(|p| s(p).eq_ignore_ascii_case(&s(&mine))));
}

#[test]
fn bin_pre_checks() {
    let ok = Bin { drive_type: DRIVE_FIXED, exists: true, turned_off: false, limit: 1000 };
    assert!(bin_allows(&ok, 999, 200).is_ok());
    for drive_type in [0, 1, 2, 4, 5, 6] {
        assert_eq!(bin_allows(&Bin { drive_type, ..ok }, 1, 10), Err(NO_BIN));
    }
    assert_eq!(bin_allows(&Bin { exists: false, ..ok }, 1, 10), Err(NO_BIN));
    assert_eq!(bin_allows(&Bin { turned_off: true, ..ok }, 1, 10), Err(BIN_OFF));
    assert_eq!(bin_allows(&ok, 1000, 10), Err(TOO_BIG));
    assert_eq!(bin_allows(&Bin { limit: 0, ..ok }, 0, 10), Err(TOO_BIG));
    assert_eq!(bin_allows(&ok, 1, MAX_PATH), Err(TOO_LONG));
}

#[test]
fn the_sink_stops_a_permanent_delete() {
    let seen = Arc::new(Seen::default());
    let sink: IFileOperationProgressSink = Sink(seen.clone()).into();
    // SAFETY: calls our own COM object; no item is involved.
    unsafe {
        assert!(sink.PreDeleteItem(TO_BIN, None::<&IShellItem>).is_ok());
        assert!(!seen.refused.load(Ordering::SeqCst));
        assert!(sink.PreDeleteItem(0, None::<&IShellItem>).is_err());
        assert!(sink.PreDeleteItem(!TO_BIN, None::<&IShellItem>).is_err());
    }
    assert!(seen.refused.load(Ordering::SeqCst));
}

/// Puts two tiny items it made itself in the real Recycle Bin.
#[test]
#[ignore = "touches the real Recycle Bin"]
fn recycles_a_scratch_file_and_folder() {
    let b = base("real");
    let f = b.join("orbit-recycle-test.txt");
    fs::write(&f, b"orbit test").unwrap();
    let t = recycle(&s(&f), &nothing()).unwrap();
    assert_eq!((t.bytes, t.is_dir), (10, false));
    assert!(!f.exists());
    let d = b.join("orbit-recycle-test-folder");
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(d.join("sub").join("a.txt"), b"a").unwrap();
    assert!(recycle(&s(&d), &nothing()).unwrap().is_dir);
    assert!(!d.exists());
    // Nothing of the guard is left beside them.
    assert_eq!(fs::read_dir(&b).unwrap().count(), 0);
}
