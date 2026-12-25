// The LegacyTech mark in the sidebar (roadmap 0.7, item 9a). Markup and look are in
// index.html (#sidebar-logo) and app.css (.sidebar-logo, .lt-*). The blocks assemble once
// from first paint (CSS .is-assembling), then the mark stays still: nothing pulses. init()
// drops that class afterwards, so showing the mark again (a taller window) does not replay it.

const ASSEMBLE_MS = 1500; // the CSS assembly ends by about 1.04 s

export function initLogo() {
  const logo = document.getElementById('sidebar-logo');
  if (logo) setTimeout(() => logo.classList.remove('is-assembling'), ASSEMBLE_MS);
}
