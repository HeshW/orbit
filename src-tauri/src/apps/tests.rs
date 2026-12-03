use windows::Win32::System::Registry::{RegDeleteKeyW, KEY_SET_VALUE};

use super::*;

fn entry() -> Raw {
    Raw {
        key: "Example".into(),
        name: "Example".into(),
        uninstall: r"C:\Program Files\Example\uninstall.exe".into(),
        ..Default::default()
    }
}

const CODE: &str = "{0A1B2C3D-1111-2222-3333-444455556666}";

#[test]
fn hides_what_windows_hides() {
    assert!(listed(&entry()));
    assert!(!listed(&Raw { name: String::new(), ..entry() }));
    assert!(!listed(&Raw { system_component: true, ..entry() }));
    assert!(!listed(&Raw { parent_key: "Office".into(), ..entry() }));
    assert!(!listed(&Raw { release_type: "Security Update".into(), ..entry() }));
    assert!(!listed(&Raw { release_type: "Hotfix".into(), ..entry() }));
    assert!(!listed(&Raw { uninstall: String::new(), ..entry() }));
    // An MSI entry needs no UninstallString.
    assert!(listed(&Raw { key: CODE.into(), uninstall: String::new(), windows_installer: true, ..entry() }));
}

#[test]
fn dates_sizes_and_codes() {
    assert_eq!(iso_date("20260131").as_deref(), Some("2026-01-31"));
    assert_eq!(iso_date("1/31/2026"), None);
    assert_eq!(iso_date("20261301"), None);
    assert_eq!(iso_date(""), None);
    assert!(is_product_code(CODE));
    assert!(!is_product_code("Example_is1"));
    let app = to_app(Hive::User, &Raw { size_kb: Some(2), no_remove: true, ..entry() });
    assert_eq!(app.id, r"HKCU\Example");
    assert_eq!(app.size, Some(2048));
    assert!(app.per_user && !app.can_uninstall);
}

#[test]
fn msi_entries_are_removed_not_repaired() {
    let raw = Raw {
        key: CODE.into(),
        uninstall: format!("MsiExec.exe /I{CODE}"),
        windows_installer: true,
        ..entry()
    };
    let (file, params) = command_for(&raw).unwrap();
    assert!(file.to_ascii_lowercase().ends_with(r"system32\msiexec.exe"), "{file}");
    assert_eq!(params, format!("/X{CODE}"));
}

#[test]
fn splits_the_uninstall_string() {
    // A real file in a path with spaces (this test binary's own copy).
    let dir = std::env::temp_dir().join(format!("orbit apps test {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("un.exe");
    std::fs::write(&exe, b"x").unwrap();
    let path = exe.to_string_lossy().into_owned();
    for line in [format!("\"{path}\" /remove all"), format!("{path} /remove all")] {
        let raw = Raw { uninstall: line, ..entry() };
        assert_eq!(command_for(&raw).unwrap(), (path.clone(), "/remove all".into()));
    }
    std::fs::remove_dir_all(&dir).unwrap();
    // A missing unquoted path with spaces says so instead of running "C:\Program".
    let raw = Raw { uninstall: r"C:\Program Files\No Such App\un.exe /x".into(), ..entry() };
    assert!(command_for(&raw).unwrap_err().contains("was not found"));
    let raw = Raw { uninstall: "rundll32.exe dfshim.dll,ShArpMaintain x".into(), ..entry() };
    let (file, params) = command_for(&raw).unwrap();
    assert!(file.to_ascii_lowercase().ends_with(r"\rundll32.exe"));
    assert_eq!(params, "dfshim.dll,ShArpMaintain x");
    let raw = Raw { uninstall: "orbit-no-such-tool /x".into(), ..entry() };
    assert!(command_for(&raw).is_err());
}

#[test]
fn refuses_ids_outside_the_uninstall_keys() {
    assert!(find(r"HKCU\..\Run").is_none());
    assert!(find(r"HKCU\").is_none());
    assert!(find(r"HKU\Example").is_none());
}

/// A throwaway HKCU entry, deleted again when the test ends.
struct Dummy(String);

impl Dummy {
    fn create(uninstall: &str) -> Dummy {
        let name = format!("OrbitTestDummy-{}", std::process::id());
        let sub = format!("{UNINSTALL_KEY}\\{name}");
        let key = RegKey::create(HKEY_CURRENT_USER, &sub, KEY_SET_VALUE).unwrap();
        let dummy = Dummy(name);
        key.set_string("DisplayName", "Orbit test dummy").unwrap();
        key.set_string("UninstallString", uninstall).unwrap();
        key.set_string("QuietUninstallString", "cmd.exe /c exit 1").unwrap();
        dummy
    }

    fn id(&self) -> String {
        format!("HKCU\\{}", self.0)
    }
}

impl Drop for Dummy {
    fn drop(&mut self) {
        let sub = wide(&format!("{UNINSTALL_KEY}\\{}", self.0));
        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()));
        }
    }
}

/// End to end on a real registry entry whose "uninstaller" deletes that entry
/// from a child process that outlives its parent, the way NSIS does.
#[test]
fn uninstalls_a_dummy_entry() {
    let name = format!("OrbitTestDummy-{}", std::process::id());
    let command = format!(
        r#"cmd.exe /c start "" /min cmd.exe /c "ping -n 3 127.0.0.1 >nul & reg delete HKCU\{UNINSTALL_KEY}\{name} /f""#
    );
    let dummy = Dummy::create(&command);
    assert!(collect().iter().any(|a| a.id == dummy.id() && a.per_user));
    assert_eq!(uninstall_blocking(&dummy.id(), true).unwrap_err(), ELEVATED_USER_APP);

    let result = uninstall_blocking(&dummy.id(), false).unwrap();
    assert!(result.removed);
    assert!(!collect().iter().any(|a| a.id == dummy.id()));
    assert_eq!(uninstall_blocking(&dummy.id(), false).unwrap_err(), GONE);
}

/// `cargo test print_installed -- --ignored --nocapture`: this PC's list (read only).
#[test]
#[ignore]
fn print_installed() {
    let apps = collect();
    for a in &apps {
        println!(
            "{} | {} | {} | {:?} | {:?} | per_user={} icon={}",
            a.name, a.publisher, a.version, a.size, a.install_date, a.per_user, a.icon_path.is_some()
        );
    }
    println!("{} apps", apps.len());
}
