//! Rests a window's page while nothing of the window can be seen: minimised, on another
//! virtual desktop, or fully covered by other windows. WebView2 does not notice any of these by
//! itself, so the controller is told it is hidden: the page reports `document.hidden`, stops
//! drawing and throttles its timers. Events still arrive, so watchlist warnings go on, and
//! sampling, rules and history run in Rust regardless.
//!
//! When unsure it leaves the page awake: a see-through, shaped or overlay window never counts
//! as covering.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::{
    GetLayeredWindowAttributes, GetWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible, GWL_EXSTYLE,
    GW_HWNDPREV, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};

/// How often the windows are looked at. Bounds how long an uncovered window stays blank.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// Windows walked upwards before giving up (and staying awake).
const MOST_WINDOWS: usize = 2000;

/// Labels of the windows whose page is resting now.
type Resting = Arc<Mutex<HashSet<String>>>;

/// Watches every window for as long as the app runs.
pub fn start(app: AppHandle) {
    let resting: Resting = Arc::default();
    if let Some(main) = app.get_webview_window("main") {
        // Minimising and coming back to the front are acted on at once.
        let (w, r) = (main.clone(), resting.clone());
        main.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(_)) {
                look(&w, &r);
            }
        });
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(LOOK_EVERY);
        for w in app.webview_windows().values() {
            look(w, &resting);
        }
    });
}

fn look(window: &WebviewWindow, resting: &Resting) {
    let label = window.label().to_string();
    // Hidden to the tray: shell.rs owns that, and shows the page again itself.
    if !window.is_visible().unwrap_or(false) {
        resting.lock().unwrap_or_else(|e| e.into_inner()).remove(&label);
        return;
    }
    let Ok(handle) = window.hwnd() else { return };
    let unseen = unseen(HWND(handle.0 as _));
    let changed = {
        let mut set = resting.lock().unwrap_or_else(|e| e.into_inner());
        if unseen {
            set.insert(label.clone())
        } else {
            set.remove(&label)
        }
    };
    if changed {
        let (resting, raw) = (resting.clone(), handle.0 as isize);
        let _ = window.with_webview(move |pw| {
            // Both threads queue these, so one may run late: go by what is true now, not by
            // what was measured. A window hidden to the tray meanwhile is left to shell.rs.
            // SAFETY: runs on the main thread with the live controller.
            unsafe {
                if !IsWindowVisible(HWND(raw as _)).as_bool() {
                    return;
                }
                let rest = resting.lock().unwrap_or_else(|e| e.into_inner()).contains(&label);
                let _ = pw.controller().SetIsVisible(!rest);
            }
        });
    }
}

/// Is nothing of this window on screen?
fn unseen(hwnd: HWND) -> bool {
    // SAFETY: plain queries on window handles; a closed one only makes them fail.
    unsafe {
        if IsIconic(hwnd).as_bool() || cloaked(hwnd) {
            return true;
        }
        let Some(own) = bounds(hwnd) else { return false };
        let mut above = Vec::new();
        let mut next = hwnd;
        for _ in 0..MOST_WINDOWS {
            match GetWindow(next, GW_HWNDPREV) {
                Ok(w) if !w.is_invalid() => next = w,
                _ => return covered(own, &above),
            }
            if hides(next) {
                if let Some(r) = bounds(next) {
                    above.push(r);
                }
            }
        }
        false
    }
}

/// On another virtual desktop, or otherwise not composed.
unsafe fn cloaked(hwnd: HWND) -> bool {
    let mut how = 0u32;
    DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut how as *mut u32).cast(), std::mem::size_of::<u32>() as u32).is_ok() && how != 0
}

/// What the window draws, without the invisible resize border around it.
unsafe fn bounds(hwnd: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), std::mem::size_of::<RECT>() as u32).ok()?;
    Some(Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
}

/// Can a window above be trusted to hide what is under it?
unsafe fn hides(hwnd: HWND) -> bool {
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || cloaked(hwnd) {
        return false;
    }
    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let has = |bit: u32| style & bit != 0;
    if has(WS_EX_TRANSPARENT.0) || (has(WS_EX_NOREDIRECTIONBITMAP.0) && has(WS_EX_TOPMOST.0)) {
        return false; // click-through, or an overlay drawn over everything
    }
    if has(WS_EX_LAYERED.0) {
        let (mut alpha, mut flags, mut key) = (0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0), COLORREF(0));
        let solid = GetLayeredWindowAttributes(hwnd, Some(&mut key), Some(&mut alpha), Some(&mut flags)).is_ok()
            && flags == LWA_ALPHA
            && alpha == 255;
        if !solid {
            return false;
        }
    }
    // A window with its own shape may leave holes.
    let region = CreateRectRgn(0, 0, 0, 0);
    let shaped = GetWindowRgn(hwnd, region).0 != 0;
    let _ = DeleteObject(region);
    !shaped
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// What is left of `self` once `other` is taken out: up to four strips.
    fn minus(&self, o: Rect) -> Vec<Rect> {
        if o.left >= self.right || o.right <= self.left || o.top >= self.bottom || o.bottom <= self.top {
            return vec![*self];
        }
        let (top, bottom) = (self.top.max(o.top), self.bottom.min(o.bottom));
        [
            Rect { bottom: o.top, ..*self },
            Rect { top: o.bottom, ..*self },
            Rect { left: self.left, top, right: o.left, bottom },
            Rect { left: o.right, top, right: self.right, bottom },
        ]
        .into_iter()
        .filter(|r| !r.is_empty())
        .collect()
    }
}

/// Do `above` together cover all of `window`?
fn covered(window: Rect, above: &[Rect]) -> bool {
    if window.is_empty() {
        return false;
    }
    let mut left = vec![window];
    for &o in above {
        left = left.iter().flat_map(|r| r.minus(o)).collect();
        if left.is_empty() {
            return true;
        }
        if left.len() > 256 {
            return false; // too many pieces to be worth following: stay awake
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    #[test]
    fn one_window_over_it_covers_it() {
        let w = r(100, 100, 500, 400);
        assert!(covered(w, &[r(0, 0, 1920, 1080)]));
        assert!(covered(w, &[w]));
    }

    #[test]
    fn windows_side_by_side_cover_it_together() {
        let w = r(0, 0, 100, 100);
        assert!(covered(w, &[r(0, 0, 60, 100), r(50, 0, 100, 100)]));
        assert!(covered(w, &[r(0, 0, 100, 40), r(0, 40, 50, 100), r(50, 40, 100, 100)]));
    }

    #[test]
    fn any_strip_showing_keeps_it_awake() {
        let w = r(0, 0, 100, 100);
        assert!(!covered(w, &[]));
        assert!(!covered(w, &[r(200, 200, 300, 300)]));
        assert!(!covered(w, &[r(0, 0, 99, 100)]));
        assert!(!covered(w, &[r(0, 0, 100, 40), r(0, 41, 100, 100)]));
        // a window in the middle leaves a ring
        assert!(!covered(w, &[r(10, 10, 90, 90)]));
    }
}
