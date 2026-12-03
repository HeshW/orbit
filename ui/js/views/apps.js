// Uninstall apps: the programs Windows' Installed apps page reads from the Uninstall keys,
// with each program's own uninstaller behind an Uninstall button.
import { call } from '../api.js';
import { store, on, setQuery } from '../store.js';
import { bytes, escapeHtml } from '../format.js';
import { toast, confirmDialog } from '../app.js';

const collator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });
const KEYS = {
  name: (a) => a.name,
  publisher: (a) => a.publisher || null,
  version: (a) => a.version || null,
  size: (a) => a.size,
  date: (a) => a.installDate,
};
// Size and date start with the largest and newest.
const FIRST_DIR = { name: 1, publisher: 1, version: 1, size: -1, date: -1 };

let root = null;
const els = {};
let apps = [];
let rows = [];
let loaded = false;
let loading = false;
let reload = false;
let loadError = null;
let visible = false;
let sort = { key: 'name', dir: 1 };
const busy = new Set(); // ids whose uninstaller is open
const icons = new Map(); // path -> data URL

const text = (s) => escapeHtml(String(s ?? ''));
const attr = (s) => text(s).replace(/"/g, '&quot;').replace(/'/g, '&#39;');
const icon = (id) => `<svg class="icon" aria-hidden="true"><use href="#${id}"/></svg>`;
const errMsg = (err) => (typeof err === 'string' ? err : err?.message || 'Something went wrong.');
const blank = '<span class="lv-faint">-</span>';

function dateText(iso) {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

// Entries with no value stay at the bottom in both directions.
function compare(a, b) {
  const x = KEYS[sort.key](a);
  const y = KEYS[sort.key](b);
  const missing = (v) => v === null || v === undefined;
  if (missing(x) || missing(y)) return missing(x) - missing(y) || collator.compare(a.name, b.name);
  const c = typeof x === 'number' ? x - y : collator.compare(x, y);
  return c * sort.dir || collator.compare(a.name, b.name);
}

async function load() {
  if (loading) {
    reload = true;
    return;
  }
  loading = true;
  els.refresh.classList.add('is-busy');
  els.refresh.setAttribute('aria-busy', 'true');
  try {
    const list = await call('list_installed_apps');
    apps = Array.isArray(list) ? list : [];
    loadError = null;
  } catch (err) {
    loadError = errMsg(err);
    if (loaded) toast(loadError, 'error');
  } finally {
    loaded = true;
    loading = false;
    els.refresh.classList.remove('is-busy');
    els.refresh.setAttribute('aria-busy', 'false');
    if (visible) render();
  }
  if (reload) {
    reload = false;
    return load();
  }
  loadIcons();
}

async function loadIcons() {
  const wanted = [...new Set(apps.map((a) => a.iconPath).filter((p) => p && !icons.has(p)))];
  if (!wanted.length) return;
  try {
    const result = await call('get_icons', { paths: wanted });
    let changed = false;
    for (const path of wanted) {
      const url = result?.[path];
      if (typeof url === 'string' && url.startsWith('data:image/')) {
        icons.set(path, url);
        changed = true;
      }
    }
    if (changed && visible) render();
  } catch {
    // Icons are decoration; the fallback glyph stays.
  }
}

async function uninstall(app) {
  if (!app || !app.canUninstall || busy.has(app.id)) return;
  const ok = await confirmDialog({
    title: `Uninstall ${app.name}?`,
    body: "Orbit opens the app's own uninstaller. Follow its steps to finish.",
    confirmLabel: 'Uninstall',
    danger: true,
  });
  if (!ok || busy.has(app.id)) return;
  busy.add(app.id);
  render();
  try {
    const result = await call('uninstall_app', { id: app.id });
    if (result?.removed) toast(`${app.name} was uninstalled.`, 'success');
    // Steam and other launchers hand the job on and exit, so this may not be the end.
    else toast(`${app.name} is still listed. If its uninstaller is still open, finish there, then Refresh.`, 'info');
  } catch (err) {
    toast(errMsg(err), 'error');
  } finally {
    busy.delete(app.id);
    if (visible) render();
    await load();
  }
}

function rowHtml(a, i) {
  const url = a.iconPath ? icons.get(a.iconPath) : null;
  const ico = url
    ? `<img class="lv-ico" src="${attr(url)}" alt="" width="18" height="18" decoding="async">`
    : `<span class="lv-ico lv-ico--blank" aria-hidden="true">${icon('i-package')}</span>`;
  const pending = busy.has(a.id);
  const why = a.canUninstall ? '' : ' title="Windows doesn\'t allow this app to be uninstalled." disabled';
  return `<tr class="row${pending ? ' is-pending' : ''}" data-i="${i}" aria-busy="${pending}">
    <td class="c-name"><div class="lv-namecell">${ico}<span class="lv-primary" title="${attr(a.name)}">${text(a.name)}</span></div></td>
    <td class="c-pub" title="${attr(a.publisher)}">${a.publisher ? text(a.publisher) : blank}</td>
    <td class="c-size cell-num">${a.size ? bytes(a.size) : blank}</td>
    <td class="c-date">${a.installDate ? text(dateText(a.installDate)) : blank}</td>
    <td class="c-ver" title="${attr(a.version)}">${a.version ? text(a.version) : blank}</td>
    <td class="c-act"><button type="button" class="btn btn--ghost btn--sm" data-act="uninstall" aria-label="Uninstall ${attr(a.name)}"${why}${pending ? ' aria-disabled="true"' : ''}><span>${pending ? 'Uninstalling' : 'Uninstall'}</span></button></td>
  </tr>`;
}

function showEmpty(title, body, action) {
  els.tbody.innerHTML = '';
  els.table.classList.add('is-empty');
  els.empty.hidden = false;
  els.empty.innerHTML = `${icon('i-package')}
    <p class="empty-title lv-empty-title">${text(title)}</p>
    ${body ? `<p class="lv-empty-body">${text(body)}</p>` : ''}
    ${action ? `<button type="button" class="btn btn--ghost btn--sm" data-empty-act="${action.id}">${text(action.label)}</button>` : ''}`;
}

function render() {
  if (!root) return;
  const q = (store.query || '').trim().toLowerCase();
  rows = apps
    .filter((a) => !q || `${a.name}\n${a.publisher}\n${a.version}`.toLowerCase().includes(q))
    .sort(compare);

  els.statApps.textContent = loaded ? String(apps.length) : '-';
  const total = apps.reduce((n, a) => n + (a.size || 0), 0);
  els.statSize.textContent = loaded && total ? bytes(total) : '-';
  els.count.textContent = loaded && !loadError ? `${rows.length} of ${apps.length}` : '';
  for (const btn of els.table.tHead.querySelectorAll('button[data-sort]')) {
    const th = btn.closest('th');
    const active = btn.dataset.sort === sort.key;
    th.classList.toggle('is-sorted-asc', active && sort.dir === 1);
    th.classList.toggle('is-sorted-desc', active && sort.dir === -1);
    th.setAttribute('aria-sort', active ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none');
  }

  if (!loaded) return showEmpty('Reading installed apps');
  if (loadError && !apps.length) return showEmpty('Could not read installed apps', loadError, { id: 'retry', label: 'Try again' });
  if (!apps.length) return showEmpty('No installed apps found');
  if (!rows.length) {
    return showEmpty(`Nothing matches "${(store.query || '').trim()}"`, 'Search looks at names, publishers and versions.', { id: 'clear', label: 'Clear search' });
  }
  els.empty.hidden = true;
  els.table.classList.remove('is-empty');

  // Keep keyboard focus on the same app's button across the rebuild.
  const focused = els.tbody.contains(document.activeElement) ? document.activeElement.closest('tr')?.dataset.id : null;
  els.tbody.innerHTML = rows.map(rowHtml).join('');
  [...els.tbody.children].forEach((tr, i) => {
    tr.dataset.id = rows[i].id;
    if (rows[i].id === focused) tr.querySelector('button')?.focus({ preventScroll: true });
  });
  return undefined;
}

function clearSearch() {
  const input = document.getElementById('search');
  if (input) {
    input.value = '';
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  setQuery('');
}

export function mount(rootEl) {
  root = rootEl;
  root.classList.add('view--fill');
  const head = (key, cls, label) => `<th class="${cls}" scope="col" aria-sort="none"><button type="button" class="lv-sort" data-sort="${key}">${label}</button></th>`;
  root.innerHTML = `
  <div class="lv lv--apps">
    <header class="view-head">
      <div class="lv-head-text">
        <p class="micro">Uninstall apps</p>
        <h1 class="view-title">Keep what you use. <em>Remove the rest.</em></h1>
      </div>
      <div class="lv-stats" aria-live="polite">
        <div class="stat lv-stat"><span class="micro stat-label">Apps</span><span class="stat-value lv-stat-value" data-stat="apps">-</span></div>
        <div class="stat lv-stat" title="Added up from the sizes installers report; some report none"><span class="micro stat-label">Reported size</span><span class="stat-value lv-stat-value" data-stat="size">-</span></div>
      </div>
    </header>
    <div class="toolbar lv-toolbar">
      <p class="lv-help">Store apps are removed in Windows Settings.</p>
      <span class="lv-toolbar-spacer"></span>
      <span class="micro lv-count" aria-live="polite"></span>
      <button type="button" class="icon-btn lv-refresh" data-refresh aria-label="Refresh installed apps" title="Refresh">${icon('i-refresh')}</button>
    </div>
    <div class="panel lv-table-panel">
      <div class="lv-scroll">
        <table class="table lv-table lv-table--apps">
          <thead><tr>
            ${head('name', 'c-name', 'Name')}
            ${head('publisher', 'c-pub', 'Publisher')}
            ${head('size', 'c-size cell-num', 'Size')}
            ${head('date', 'c-date', 'Installed')}
            ${head('version', 'c-ver', 'Version')}
            <th class="c-act" scope="col"><span class="lv-sr">Actions</span></th>
          </tr></thead>
          <tbody></tbody>
        </table>
        <div class="empty lv-empty" hidden></div>
      </div>
    </div>
  </div>`;

  els.statApps = root.querySelector('[data-stat="apps"]');
  els.statSize = root.querySelector('[data-stat="size"]');
  els.count = root.querySelector('.lv-count');
  els.refresh = root.querySelector('[data-refresh]');
  els.table = root.querySelector('table');
  els.tbody = els.table.tBodies[0];
  els.empty = root.querySelector('.lv-empty');

  els.refresh.addEventListener('click', () => load());
  els.table.tHead.addEventListener('click', (ev) => {
    const key = ev.target.closest('[data-sort]')?.dataset.sort;
    if (!key) return;
    sort = sort.key === key ? { key, dir: -sort.dir } : { key, dir: FIRST_DIR[key] };
    render();
  });
  els.tbody.addEventListener('click', (ev) => {
    const btn = ev.target.closest('[data-act="uninstall"]');
    if (btn) uninstall(rows[Number(btn.closest('tr').dataset.i)]);
  });
  els.empty.addEventListener('click', (ev) => {
    const act = ev.target.closest('[data-empty-act]')?.dataset.emptyAct;
    if (act === 'retry') load();
    if (act === 'clear') clearSearch();
  });
  on('query', () => { if (visible) render(); });
}

// The list re-reads every time the tab is shown, so changes made elsewhere appear.
export function onShow() {
  visible = true;
  render();
  load();
}

export function onHide() {
  visible = false;
}
