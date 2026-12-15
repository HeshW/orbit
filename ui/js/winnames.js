// The one list of core Windows process names the UI and its mock know. Mirrors
// src-tauri/src/winnames.rs (same names, same sets). Names are lowercase.
export const CRITICAL = 1; // ending it takes Windows down
export const DESKTOP = 2; // suspending it freezes the desktop
export const RULE_PROTECTED = 4; // a per-app rule may never target it
export const CORE = 8; // counts as a Windows process even when its path is unreadable

const C = CRITICAL, D = DESKTOP, R = RULE_PROTECTED, K = CORE;
const NAMES = new Map([
  ['csrss.exe', C | D | R | K],
  ['wininit.exe', C | D | R | K],
  ['smss.exe', C | D | R | K],
  ['lsass.exe', C | D | R | K],
  ['services.exe', C | D | R | K],
  ['winlogon.exe', C | D | R | K],
  ['fontdrvhost.exe', D | R | K],
  ['dwm.exe', D | R | K],
  ['svchost.exe', R | K],
  ['lsaiso.exe', R],
  ['system idle process', R | K],
  ['system', C | R | K],
  ['registry', C | R | K],
  ['secure system', C | R | K],
  ['memory compression', C | R | K],
]);

// True when the lowercase `name` has every flag of `set`.
export function isIn(set, name) {
  return ((NAMES.get(name) ?? 0) & set) === set;
}
