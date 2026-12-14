// Storage: what fills a drive. Pick a drive or folder, see the folder list and the disk map
// (optimize/treemap.js) side by side, drill down and open a folder in File Explorer. The
// Largest files tab lists the biggest files from the same scan.
// Uses cleanup_folder_sizes. Delete moves one item to the Recycle Bin; every guard is in
// Rust (cleanup/recycle.rs), so this file only asks and shows the answer.
import { call, onEvent } from '../api.js';
import { escapeHtml, bytes, time } from '../format.js';
import { store } from '../store.js';
import { toast, restartAsAdmin, confirmDialog } from '../app.js';
import { mountMap } from './optimize/treemap.js';

let root = null;
const els = {};
const big = { drives: [], path: '', data: null, scanning: false, progress: null, error: null, seen: new Map(), map: null, sel: null, tab: 'folders', deleting: false };
const TABS = [{ id: 'folders', label: 'Folders' }, { id: 'files', label: 'Largest files' }];

const icon = (id) => `<svg class="icon" aria-hidden="true"><use href="#${id}"/></svg>`;
const text = (s) => escapeHtml(String(s ?? ''));
const count = (n) => Number(n || 0).toLocaleString();
const plural = (n, one, many = `${one}s`) => `${count(n)} ${n === 1 ? one : many}`;

function errMsg(err) {
  if (typeof err === 'string') return err;
  if (err && typeof err.message === 'string') return err.message;
  return 'Something went wrong.';
}

function progressHtml(p, verb, job) {
  const what = p ? [p.label, p.files ? plural(p.files, 'file') : '', p.bytes ? bytes(p.bytes) : ''].filter(Boolean).join(' · ') : 'Starting';
  const pct = p && p.steps ? Math.min(100, ((p.step - (p.done ? 0 : 0.5)) / p.steps) * 100) : 0;
  return `<div class="cl-progress" role="status">
      <div class="cl-progress-text"><span class="signal" aria-hidden="true"></span><span>${text(verb)} <span class="cl-progress-what">${text(what)}</span></span></div>
      <div class="cl-progress-bar${p && p.steps ? '' : ' is-loose'}"><span style="width:${pct.toFixed(1)}%"></span></div>
      <button type="button" class="btn btn--ghost btn--sm" data-cl-cancel="${job}">Cancel</button>
    </div>`;
}

/* ---------- folders ---------- */

async function loadDrives() {
  try {
    big.drives = await call('cleanup_drives');
  } catch {
    big.drives = [];
  }
  render();
}

async function openFolder(path, { fresh = false } = {}) {
  if (big.scanning) return;
  const key = path.toLowerCase();
  if (!fresh && big.seen.has(key)) {
    big.path = path;
    big.data = big.seen.get(key);
    big.error = null;
    render();
    return;
  }
  big.scanning = true;
  big.progress = null;
  big.error = null;
  big.path = path;
  render();
  try {
    const d = await call('cleanup_folder_sizes', { path, fresh });
    if (d.cancelled) {
      big.error = 'Scan cancelled.';
    } else {
      big.data = d;
      big.path = d.path;
      big.seen.set(d.path.toLowerCase(), d);
    }
  } catch (err) {
    big.error = errMsg(err);
  } finally {
    big.scanning = false;
  }
  render();
}

function parentOf(path) {
  const p = path.replace(/\\+$/, '');
  const i = p.lastIndexOf('\\');
  if (i < 0) return null;
  const up = p.slice(0, i);
  return /^[a-z]:$/i.test(up) ? `${up}\\` : up || null;
}

function crumbsHtml(path) {
  const parts = path.replace(/\\+$/, '').split('\\').filter(Boolean);
  let acc = '';
  return parts.map((name, i) => {
    acc = i === 0 ? `${name}\\` : `${acc.replace(/\\$/, '')}\\${name}`;
    const last = i === parts.length - 1;
    return last
      ? `<span class="cl-crumb is-here" aria-current="location">${text(name)}</span>`
      : `<button type="button" class="cl-crumb" data-cl-go="${text(acc)}">${text(name)}</button><span class="cl-crumb-sep" aria-hidden="true">${icon('i-chevron')}</span>`;
  }).join('');
}

function rowHtml(f, max) {
  const pct = max ? Math.max(0.5, (f.bytes / max) * 100) : 0;
  return `<li class="cl-row">
      <button type="button" class="cl-row-main" data-cl-go="${text(f.path)}" title="Show what is inside ${text(f.name)}">
        <span class="cl-row-name">${icon('i-folder')}<span>${text(f.name)}</span></span>
        <span class="cl-row-bar" aria-hidden="true"><span style="width:${pct.toFixed(1)}%"></span></span>
        <span class="cl-row-size">${text(bytes(f.bytes))}</span>
        <span class="cl-row-files">${text(plural(f.files, 'file'))}</span>
      </button>
      <button type="button" class="btn btn--ghost btn--sm cl-row-open" data-cl-open="${text(f.path)}" title="Open in File Explorer">Open folder</button>
      ${deleteButton(f)}
    </li>`;
}

function deleteButton(f) {
  return `<button type="button" class="btn btn--ghost btn--sm st-del" data-st-del="${text(f.path)}" title="Move ${text(f.name)} to the Recycle Bin">Delete</button>`;
}

/* ---------- delete ---------- */

/** Takes a deleted item out of the sizes already on screen, so nothing is measured again. */
function forget(target) {
  const gone = target.path.toLowerCase();
  const under = (p, dir) => p.toLowerCase().startsWith(`${dir}\\`);
  const all = [...big.seen.values()];
  const listed = all.flatMap((d) => [...d.folders, ...(d.topFiles || [])]).find((e) => e.path.toLowerCase() === gone);
  const size = listed?.bytes ?? target.bytes;
  const files = target.isDir ? (listed?.files ?? target.files) : 1;
  const less = (n, by) => Math.max(0, n - by);
  for (const [key, d] of big.seen) {
    const dir = d.path.replace(/\\$/, '').toLowerCase();
    if (key === gone || under(key, gone)) {
      big.seen.delete(key);
      continue;
    }
    if (!under(gone, dir)) continue;
    const rest = gone.slice(dir.length + 1);
    const child = d.folders.find((f) => f.path.toLowerCase() === `${dir}\\${rest.split('\\')[0]}`);
    if (child && child.path.toLowerCase() === gone) d.folders = d.folders.filter((f) => f !== child);
    else if (child) {
      child.bytes = less(child.bytes, size);
      child.files = less(child.files, files);
    } else if (!rest.includes('\\') && !target.isDir) {
      d.filesHere = less(d.filesHere, 1);
      d.filesHereBytes = less(d.filesHereBytes, size);
    } else {
      d.otherBytes = less(d.otherBytes, size);
    }
    d.bytes = less(d.bytes, size);
    d.files = less(d.files, files);
    if (d.topFiles) d.topFiles = d.topFiles.filter((f) => f.path.toLowerCase() !== gone && !under(f.path, gone));
  }
}

async function remove(path) {
  if (big.deleting || big.scanning) return;
  big.deleting = true;
  try {
    const t = await call('storage_delete_check', { path });
    const what = t.isDir ? `Folder with ${plural(t.files, 'file')}` : 'File';
    const ok = await confirmDialog({
      title: 'Move to the Recycle Bin?',
      body: `${t.path}\n${what}, ${bytes(t.bytes)}`,
      confirmLabel: 'Delete',
      danger: true,
    });
    if (!ok) return;
    await call('storage_recycle', { path: t.path });
    forget(t);
    render();
    toast('Moved to the Recycle Bin. The space is free once you empty it.');
  } catch (err) {
    toast(errMsg(err), 'error');
  } finally {
    big.deleting = false;
  }
}

/** The nearest measured folder at or above `path` whose scan listed files. */
function filesFor(path) {
  for (let p = path; p; p = parentOf(p)) {
    const hit = big.seen.get(p.toLowerCase());
    if (hit?.topFiles) return hit;
  }
  return null;
}

function filesHtml(d) {
  const scan = filesFor(d.path);
  if (!scan) return '<p class="lv-help cl-folder-help">Measure again to list the files here.</p>';
  const max = scan.topFiles[0]?.bytes || 1;
  const rows = scan.topFiles.map((f) => {
    const folder = parentOf(f.path) || '';
    return `<li class="cl-row">
      <span class="cl-row-main st-file" title="${text(f.path)}">
        <span class="cl-row-name">${icon('i-file')}<span>${text(f.name)}</span></span>
        <span class="st-file-folder">${text(folder)}</span>
        <span class="cl-row-bar" aria-hidden="true"><span style="width:${Math.max(0.5, (f.bytes / max) * 100).toFixed(1)}%"></span></span>
        <span class="cl-row-size">${text(bytes(f.bytes))}</span>
      </span>
      <button type="button" class="btn btn--ghost btn--sm cl-row-open" data-cl-open="${text(f.path)}" title="Show in File Explorer">Open folder</button>
      ${deleteButton(f)}
    </li>`;
  }).join('');
  return `<p class="lv-help st-files-of">The biggest files in ${text(scan.path)}</p>
    <ul class="cl-rows st-list st-files" aria-label="Largest files">${rows || '<li class="cl-row cl-row--empty">There are no files here.</li>'}</ul>`;
}

function setTab(id, focus = false) {
  big.tab = id;
  render();
  if (focus) els.big.querySelector(`[data-st-tab="${id}"]`)?.focus();
}

function render() {
  if (!root) return;
  const drives = big.drives.map((d) => {
    const on = big.path && big.path.toLowerCase().startsWith(d.mount.toLowerCase());
    const letter = d.mount.replace(/\\$/, '');
    return `<button type="button" class="chip cl-drive st-drive" data-cl-go="${text(d.mount)}" aria-pressed="${on ? 'true' : 'false'}"${big.scanning ? ' disabled' : ''}
      title="${text(`${bytes(d.available)} free of ${bytes(d.total)}`)}">${icon('i-disk')}<span class="st-drive-name">${text(letter)}${d.name ? ` <span class="lv-faint">${text(d.name)}</span>` : ''}</span>
      <span class="st-drive-space">${text(bytes(d.total - d.available))} used · ${text(bytes(d.available))} free</span></button>`;
  }).join('');
  els.drives.innerHTML = drives;
  els.slow.hidden = !!store.staticInfo?.isAdmin;
  els.pathBtn.disabled = big.scanning;

  let body = '';
  if (big.scanning) body += progressHtml(big.progress && { ...big.progress, steps: 0 }, `Measuring ${big.path}`, 'folders');
  if (big.error) body += `<p class="cl-folder-error">${text(big.error)}</p>`;
  const d = big.data;
  if (!d && !big.scanning) {
    body += `<p class="lv-help cl-folder-help">Pick a drive or type a folder to see what takes the most space. Delete moves an item to the Recycle Bin after you confirm.</p>`;
  }
  if (d) {
    const up = parentOf(d.path);
    const max = Math.max(d.filesHereBytes, ...d.folders.map((f) => f.bytes), 1);
    const notes = [];
    if (d.unreadable) notes.push(`${plural(d.unreadable, 'folder')} could not be read${d.isAdmin ? '' : ' (restart as administrator to include them)'}.`);
    if (d.links) notes.push(`${plural(d.links, 'link')} not followed.`);
    if (d.otherCount) notes.push(`${plural(d.otherCount, 'smaller folder')} (${bytes(d.otherBytes)}) not listed.`);
    body += `<div class="cl-folder-head">
        <button type="button" class="icon-btn" data-cl-go="${text(up || '')}" aria-label="Up one folder" title="Up one folder"${up && !big.scanning ? '' : ' disabled'}>${icon('i-arrow-up')}</button>
        <nav class="cl-crumbs" aria-label="Folder">${crumbsHtml(d.path)}</nav>
        <span class="cl-folder-total">${text(bytes(d.bytes))} <span class="lv-faint">${text(plural(d.files, 'file'))}</span></span>
        <button type="button" class="btn btn--ghost btn--sm" data-cl-open="${text(d.path)}" title="Open in File Explorer">Open in Explorer</button>
        <button type="button" class="icon-btn" data-cl-refresh-folder aria-label="Measure again" title="Measure again${d.cached ? ' (these sizes came from the scan of a parent folder)' : ''}"${big.scanning ? ' disabled' : ''}>${icon('i-refresh')}</button>
      </div>
      <div class="ar-tabs" role="tablist" aria-label="Storage">
        ${TABS.map((t) => `<button type="button" class="ar-tab" role="tab" data-st-tab="${t.id}" aria-selected="${big.tab === t.id}" tabindex="${big.tab === t.id ? 0 : -1}">${t.label}</button>`).join('')}
      </div>
      ${big.tab === 'files' ? filesHtml(d) : `<div class="st-split">
      <ul class="cl-rows st-list" aria-label="Folders by size">
        ${d.folders.map((f) => rowHtml(f, max)).join('')}
        ${d.filesHere ? `<li class="cl-row cl-row--files"><span class="cl-row-main"><span class="cl-row-name">${icon('i-file')}<span>Files in this folder</span></span>
          <span class="cl-row-bar" aria-hidden="true"><span style="width:${Math.max(0.5, (d.filesHereBytes / max) * 100).toFixed(1)}%"></span></span>
          <span class="cl-row-size">${text(bytes(d.filesHereBytes))}</span><span class="cl-row-files">${text(plural(d.filesHere, 'file'))}</span></span><span class="cl-row-gap" aria-hidden="true"></span><span class="st-del-gap" aria-hidden="true"></span></li>` : ''}
        ${!d.folders.length && !d.filesHere ? '<li class="cl-row cl-row--empty">This folder is empty.</li>' : ''}
      </ul>
      <div class="st-map">${mapHtml(d)}</div>
      </div>`}
      ${notes.length ? `<p class="lv-help cl-folder-note">${text(notes.join(' '))}</p>` : ''}
      <p class="micro cl-folder-when">Measured ${text(time(d.scannedAt))}. ${d.method === 'mft' ? 'Sizes are space used on disk.' : 'Sizes are file sizes.'}</p>`;
  }
  big.map?.destroy();
  big.map = null;
  els.big.innerHTML = body;
  const tm = els.big.querySelector('[data-cl-tm]');
  if (tm && d) {
    const up = parentOf(d.path);
    big.sel = null;
    big.map = mountMap(tm, {
      drill: (p) => openFolder(p),
      up: () => { if (up && !big.scanning) openFolder(up); },
      open: openInExplorer,
      selected: (b) => {
        big.sel = b && b.kind === 'folder' ? b : null;
        const line = els.big.querySelector('[data-cl-tm-sel]');
        if (line) line.textContent = b ? b.title.replace(/\. Click to look inside\.$/, '') : 'Point at a box to see its name and size.';
        for (const btn of els.big.querySelectorAll('[data-cl-tm-open], [data-st-tm-del]')) btn.disabled = !big.sel;
      },
    });
    big.map.render(d);
  }
}

function mapHtml(d) {
  if (!d.folders.length && !d.filesHere) return '<p class="cl-row--empty cl-tm-empty">This folder is empty.</p>';
  return `<div class="cl-tm" data-cl-tm role="group" aria-label="Disk map of ${text(d.path)}. Arrow keys move between boxes, Enter goes in, Backspace goes up, O opens in File Explorer."></div>
      <div class="cl-tm-bar">
        <span class="cl-tm-sel" data-cl-tm-sel aria-live="polite">Point at a box to see its name and size.</span>
        <span class="lv-faint cl-tm-hint">Click to go in. Backspace or right-click goes up.</span>
        <button type="button" class="btn btn--ghost btn--sm" data-cl-tm-open disabled>Open in File Explorer</button>
        <button type="button" class="btn btn--ghost btn--sm" data-st-tm-del disabled>Delete</button>
      </div>`;
}

async function openInExplorer(path) {
  try {
    await call('open_location', { path });
  } catch (err) {
    toast(errMsg(err), 'error');
  }
}

/* ---------- mount ---------- */

function onProgress(p) {
  if (!p || p.job !== 'folders' || !big.scanning) return;
  big.progress = p;
  const el = els.big.querySelector('.cl-progress-what');
  if (el) el.textContent = [p.label, p.files ? plural(p.files, 'file') : '', p.bytes ? bytes(p.bytes) : ''].filter(Boolean).join(' · ');
}

export function mount(paneEl) {
  root = paneEl;
  root.innerHTML = `
    <header class="view-head">
      <div>
        <p class="micro">Storage</p>
        <h1 class="view-title">Your drives. <em>What fills them.</em></h1>
      </div>
    </header>
    <section class="panel cl-panel" aria-label="Folder sizes">
      <p class="lv-help st-slow" data-st-slow hidden>Without administrator rights, measuring a drive is slower.
        <button type="button" class="btn btn--ghost btn--sm" data-st-admin>${icon('i-shield')}Restart as administrator</button></p>
      <div class="cl-pick">
        <div class="cl-drives" data-cl-drives></div>
        <form class="cl-path" data-cl-path>
          <input type="text" class="input cl-path-input" data-cl-path-input placeholder="Or type a folder, like C:\\Users" aria-label="Folder to measure" spellcheck="false" autocomplete="off">
          <button type="submit" class="btn btn--ghost btn--sm" data-cl-path-btn>Measure</button>
        </form>
      </div>
      <div data-cl-big></div>
    </section>`;
  els.big = root.querySelector('[data-cl-big]');
  els.drives = root.querySelector('[data-cl-drives]');
  els.pathInput = root.querySelector('[data-cl-path-input]');
  els.pathBtn = root.querySelector('[data-cl-path-btn]');
  els.slow = root.querySelector('[data-st-slow]');

  onEvent('orbit://cleanup-progress', onProgress);

  root.addEventListener('click', (ev) => {
    const t = ev.target;
    const cancel = t.closest('[data-cl-cancel]');
    if (cancel) {
      cancel.disabled = true;
      call('cleanup_cancel', { job: cancel.dataset.clCancel }).catch(() => {});
      return;
    }
    const tab = t.closest('[data-st-tab]');
    if (tab) {
      setTab(tab.dataset.stTab, true);
      return;
    }
    const go = t.closest('[data-cl-go]');
    if (go && go.dataset.clGo && !go.disabled) {
      openFolder(go.dataset.clGo);
      return;
    }
    if (t.closest('[data-cl-tm-open]')) {
      if (big.sel?.path) openInExplorer(big.sel.path);
      return;
    }
    const del = t.closest('[data-st-del]');
    if (del) {
      remove(del.dataset.stDel);
      return;
    }
    if (t.closest('[data-st-tm-del]')) {
      if (big.sel?.path) remove(big.sel.path);
      return;
    }
    const open = t.closest('[data-cl-open]');
    if (open) {
      openInExplorer(open.dataset.clOpen);
      return;
    }
    if (t.closest('[data-st-admin]')) restartAsAdmin().then(render);
    else if (t.closest('[data-cl-refresh-folder]') && big.data) openFolder(big.data.path, { fresh: true });
  });
  root.addEventListener('keydown', (ev) => {
    if (!ev.target.closest('[data-st-tab]') || (ev.key !== 'ArrowLeft' && ev.key !== 'ArrowRight')) return;
    ev.preventDefault();
    setTab(big.tab === 'folders' ? 'files' : 'folders', true);
  });
  root.querySelector('[data-cl-path]').addEventListener('submit', (ev) => {
    ev.preventDefault();
    const v = els.pathInput.value.trim();
    if (v) openFolder(v, { fresh: true });
  });

  render();
}

export function onShow() {
  if (!big.drives.length) loadDrives();
  else render();
}

export function onHide() {}
