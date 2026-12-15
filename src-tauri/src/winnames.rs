//! The one list of core Windows process names Orbit protects. Each name says
//! which protections apply to it, so the lists cannot drift apart.
//!
//! The JS mock mirrors it in `ui/js/winnames.js`. `security.rs` keeps its own
//! list on purpose: it holds extra names (explorer, taskhostw, ...) for
//! spotting look-alikes, and it works on names without ".exe".

/// Ending the process bugchecks or logs off the PC (the end refusal).
pub const CRITICAL: u8 = 1;
/// Suspending it freezes the desktop, so Orbit could never resume it.
pub const DESKTOP: u8 = 2;
/// A per-app rule may never target it.
pub const RULE_PROTECTED: u8 = 4;
/// Counts as a Windows process even when its path is unreadable.
pub const CORE: u8 = 8;

const C: u8 = CRITICAL;
const D: u8 = DESKTOP;
const R: u8 = RULE_PROTECTED;
const K: u8 = CORE;

/// Lowercase names, as Toolhelp reports them. "system", "registry",
/// "secure system" and "memory compression" are kernel-made processes with
/// no image file.
const NAMES: &[(&str, u8)] = &[
    ("csrss.exe", C | D | R | K),
    ("wininit.exe", C | D | R | K),
    ("smss.exe", C | D | R | K),
    ("lsass.exe", C | D | R | K),
    ("services.exe", C | D | R | K),
    ("winlogon.exe", C | D | R | K),
    ("fontdrvhost.exe", D | R | K),
    ("dwm.exe", D | R | K),
    ("svchost.exe", R | K),
    ("lsaiso.exe", R),
    ("system idle process", R | K),
    ("system", C | R | K),
    ("registry", C | R | K),
    ("secure system", C | R | K),
    ("memory compression", C | R | K),
];

/// True when the lowercase `name` is in the list with any flag of `set`.
pub fn is_in(set: u8, name: &str) -> bool {
    NAMES.iter().any(|(n, flags)| *n == name && flags & set != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(set: u8) -> Vec<&'static str> {
        let mut v: Vec<_> = NAMES.iter().filter(|(_, f)| f & set != 0).map(|(n, _)| *n).collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn each_set_is_what_it_was_before_the_lists_were_merged() {
        assert_eq!(
            names(CRITICAL),
            ["csrss.exe", "lsass.exe", "memory compression", "registry", "secure system", "services.exe", "smss.exe", "system", "wininit.exe", "winlogon.exe"]
        );
        assert_eq!(
            names(DESKTOP),
            ["csrss.exe", "dwm.exe", "fontdrvhost.exe", "lsass.exe", "services.exe", "smss.exe", "wininit.exe", "winlogon.exe"]
        );
        assert_eq!(
            names(RULE_PROTECTED),
            ["csrss.exe", "dwm.exe", "fontdrvhost.exe", "lsaiso.exe", "lsass.exe", "memory compression", "registry", "secure system", "services.exe", "smss.exe", "svchost.exe", "system", "system idle process", "wininit.exe", "winlogon.exe"]
        );
        assert_eq!(
            names(CORE),
            ["csrss.exe", "dwm.exe", "fontdrvhost.exe", "lsass.exe", "memory compression", "registry", "secure system", "services.exe", "smss.exe", "svchost.exe", "system", "system idle process", "wininit.exe", "winlogon.exe"]
        );
    }

    #[test]
    fn a_name_outside_the_set_is_not_in_it() {
        assert!(is_in(CRITICAL, "csrss.exe"));
        assert!(!is_in(CRITICAL, "dwm.exe"));
        assert!(!is_in(DESKTOP, "registry"));
        assert!(!is_in(CORE, "lsaiso.exe"));
        assert!(!is_in(CRITICAL, "CSRSS.EXE"));
    }
}
