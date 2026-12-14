// Optimize > Cleanup (0.5, feature 7c): junk files.
// Junk files: cleanup_scan sizes a fixed list of categories (temp folders, the Windows Update
// cache, crash dumps, thumbnails, browser caches, the Recycle Bin); the user ticks some and
// cleanup_clean deletes them after a confirm. Only category ids go to Rust, never paths.
// Developer leftovers (1.2): its own panel, see devleft.js.
// Folder sizes live in the Storage view (views/storage.js).
// Progress for both jobs arrives as orbit://cleanup-progress; each can be cancelled.
import { call, onEvent } from '../../api.js';
import { escapeHtml, bytes, time } from '../../format.js';
import { toast, confirmDialog, restartAsAdmin, navigate } from '../../app.js';
import { mountDevLeft, showDevLeft } from './devleft.js';

const ON_BY_DEFAULT = new Set(['user-temp', 'windows-temp', 'update-cache', 'crash-dumps', 'system-dumps', 'thumbnails']);

let root = null;
let ctx = null;
const els = {};
const junk = { scan: null, scanning: false, progress: null, error: null, picks: null, olderOn: true, cleaning: false, result: null };

const icon = (id) => `<svg class="icon" aria-hidden="true"><use href="#${id}"/></svg>`;
const text = (s) => escapeHtml(String(s ?? ''));
const count = (n) => Number(n || 0).toLocaleString();
const plural = (n, one, many = `${one}s`) => `${count(n)} ${n === 1 ? one : many}`;

function errMsg(err) {
  if (typeof err === 'string') return err;
  if (err && typeof err.message === 'string') return err.message;
  return 'Something went wrong.';
}

/* ---------- junk files: data ---------- */

function sizeOf(c) {
  return c.ageFilter && junk.olderOn ? { bytes: c.oldBytes, files: c.oldFiles } : { bytes: c.bytes, files: c.files };
}

/** Why this category can't be ticked, or '' when it can. */
function lockReason(c) {
  if (c.needsAdmin && !junk.scan?.isAdmin) return 'admin';
  if (c.blocked) return 'blocked';
  if (!c.found) return 'missing';
  if (sizeOf(c).files === 0) return 'empty';
  return '';
}

function picked() {
  return (junk.scan?.categories || []).filter((c) => junk.picks?.has(c.id) && !lockReason(c));
}

async function scan() {
  if (junk.scanning) return;
  junk.scanning = true;
  junk.progress = null;
  junk.error = null;
  renderJunk();
  try {
    const s = await call('cleanup_scan');
    if (!s.cancelled || !junk.scan) junk.scan = s;
    if (!junk.picks) junk.picks = new Set(s.categories.filter((c) => ON_BY_DEFAULT.has(c.id)).map((c) => c.id));
  } catch (err) {
    junk.error = errMsg(err);
  } finally {
    junk.scanning = false;
  }
  renderJunk();
}

async function clean() {
  const list = picked();
  if (!list.length || junk.cleaning) return;
  const total = list.reduce((a, c) => a + sizeOf(c).bytes, 0);
  const names = list.map((c) => c.label).join(', ');
  const ok = await confirmDialog({
    title: `Delete ${bytes(total)} of junk?`,
    body: `${names}. These files are deleted for good, not moved to the Recycle Bin. Files that are in use are skipped.`,
    confirmLabel: 'Clean',
    danger: true,
  });
  if (!ok) return;
  junk.cleaning = true;
  junk.progress = null;
  junk.result = null;
  renderJunk();
  try {
    junk.result = await call('cleanup_clean', { ids: list.map((c) => c.id), olderThanDay: junk.olderOn });
    toast(junk.result.freedBytes ? `Freed ${bytes(junk.result.freedBytes)}.` : 'Nothing was deleted.', junk.result.freedBytes ? 'success' : 'info');
  } catch (err) {
    toast(errMsg(err), 'error');
  } finally {
    junk.cleaning = false;
  }
  renderJunk();
  scan();
}

/* ---------- junk files: render ---------- */

function progressHtml(p, verb, job) {
  const what = p ? [p.label, p.files ? plural(p.files, 'file') : '', p.bytes ? bytes(p.bytes) : ''].filter(Boolean).join(' · ') : 'Starting';
  const pct = p && p.steps ? Math.min(100, ((p.step - (p.done ? 0 : 0.5)) / p.steps) * 100) : 0;
  return `<div class="cl-progress" role="status">
      <div class="cl-progress-text"><span class="signal" aria-hidden="true"></span><span>${text(verb)} <span class="cl-progress-what">${text(what)}</span></span></div>
      <div class="cl-progress-bar${p && p.steps ? '' : ' is-loose'}"><span style="width:${pct.toFixed(1)}%"></span></div>
      <button type="button" class="btn btn--ghost btn--sm" data-cl-cancel="${job}">Cancel</button>
    </div>`;
}

function catHtml(c) {
  const lock = lockReason(c);
  const s = sizeOf(c);
  const on = !lock && junk.picks?.has(c.id);
  const chips = [];
  if (c.needsAdmin) chips.push(`<span class="chip chip--sm ${junk.scan.isAdmin ? '' : 'chip--warn'}" title="Windows only lets administrators clean this">${icon('i-shield')}Admin</span>`);
  if (c.ageFilter && junk.olderOn && c.files > c.oldFiles) chips.push(`<span class="chip chip--sm" title="Files from the last 24 hours stay">${plural(c.files - c.oldFiles, 'new file')} kept</span>`);
  let line = c.description;
  let sub = '';
  if (lock === 'admin') sub = c.readable ? 'Restart as administrator to clean this.' : 'Restart as administrator to see and clean this.';
  else if (lock === 'blocked') sub = c.blocked;
  else if (lock === 'missing') sub = 'Not on this PC.';
  else if (!c.readable) sub = 'Some of it could not be read.';
  if (c.note) sub = [sub, c.note].filter(Boolean).join(' ');
  const size = lock === 'missing' ? '' : lock === 'admin' && !c.readable ? '<span class="cl-size-unknown">Unknown</span>'
    : `${text(bytes(s.bytes))}<small>${text(plural(s.files, 'file'))}</small>`;
  return `<li class="cl-cat${lock ? ' is-locked' : ''}${on ? ' is-on' : ''}" title="${text(c.paths.join('\n'))}">
      <label class="cl-cat-main">
        <input type="checkbox" class="cl-check" data-cl-pick="${text(c.id)}"${on ? ' checked' : ''}${lock || junk.cleaning ? ' disabled' : ''}>
        <span class="cl-cat-text">
          <span class="cl-cat-title">${text(c.label)}${chips.join('')}</span>
          <span class="cl-cat-line">${text(line)}</span>
          ${sub ? `<span class="cl-cat-sub${lock === 'blocked' || lock === 'admin' ? ' cl-cat-sub--warn' : ''}">${text(sub)}</span>` : ''}
        </span>
      </label>
      <span class="cl-size">${size}</span>
    </li>`;
}

function resultHtml(r) {
  const skipped = r.skippedInUse + r.skippedDenied + r.skippedOther;
  const parts = [];
  if (r.skippedInUse) parts.push(`${count(r.skippedInUse)} in use`);
  if (r.skippedDenied) parts.push(`${count(r.skippedDenied)} access denied or read-only`);
  if (r.skippedOther) parts.push(`${count(r.skippedOther)} links or other`);
  const whole = r.categories.filter((c) => c.skipped);
  const lines = [];
  if (skipped) lines.push(`${plural(skipped, 'item')} skipped: ${parts.join(', ')}. Orbit never forces files that are open.`);
  if (r.keptNew) lines.push(`${plural(r.keptNew, 'file')} from the last 24 hours kept.`);
  for (const c of whole) lines.push(`${c.label}: ${c.skipped}`);
  if (r.cancelled) lines.push('Stopped early. What was already deleted stays deleted.');
  return `<div class="cl-result" role="status">
      <span class="cl-result-icon">${icon(r.freedBytes ? 'i-check' : 'i-clock')}</span>
      <div class="cl-result-text">
        <p class="cl-result-title">${r.freedBytes ? `Freed ${text(bytes(r.freedBytes))}` : 'Nothing was deleted'}<span class="cl-result-sub">${text(plural(r.deletedFiles, 'file'))} deleted</span></p>
        ${lines.map((l) => `<p class="cl-result-line">${text(l)}</p>`).join('')}
      </div>
      <button type="button" class="icon-btn" data-cl-dismiss aria-label="Dismiss" title="Dismiss">${icon('i-close')}</button>
    </div>`;
}

function renderJunk() {
  if (!root) return;
  const s = junk.scan;
  els.junkWhen.textContent = s && !junk.scanning ? `Scanned ${time(s.scannedAt)}` : '';
  els.rescan.disabled = junk.scanning || junk.cleaning;
  els.rescan.classList.toggle('is-busy', junk.scanning);
  let body = '';
  if (s?.testRoot) body += `<p class="cl-test">Test mode: every folder is inside ${text(s.testRoot)}.</p>`;
  if (junk.result) body += resultHtml(junk.result);
  if (junk.scanning) body += progressHtml(junk.progress, 'Scanning', 'scan');
  else if (junk.cleaning) body += progressHtml(junk.progress, 'Cleaning', 'clean');
  if (!s) {
    body += junk.error
      ? `<div class="empty">${icon('i-x')}<strong>Could not scan</strong><p>${text(junk.error)}</p><button type="button" class="btn btn--ghost btn--sm" data-cl-rescan>Try again</button></div>`
      : '';
    els.junk.innerHTML = body;
    els.foot.hidden = true;
    ctx.setBadge('');
    return;
  }
  body += `<ul class="cl-cats" aria-label="Junk categories">${s.categories.map(catHtml).join('')}</ul>`;
  els.junk.innerHTML = body;

  const list = picked();
  const total = list.reduce((a, c) => a + sizeOf(c).bytes, 0);
  const adminCats = s.categories.filter((c) => c.needsAdmin && c.found).length;
  els.foot.hidden = false;
  els.total.innerHTML = list.length
    ? `<strong>${text(bytes(total))}</strong> in ${plural(list.length, 'category', 'categories')}`
    : 'Tick what to clean';
  els.clean.disabled = !list.length || junk.cleaning || junk.scanning;
  els.older.checked = junk.olderOn;
  els.older.disabled = junk.cleaning;
  els.admin.hidden = s.isAdmin || !adminCats;
  els.admin.title = `${plural(adminCats, 'category', 'categories')} need administrator rights`;
  const all = s.categories.filter((c) => !lockReason(c)).reduce((a, c) => a + sizeOf(c).bytes, 0);
  ctx.setBadge(all >= 1024 ** 3 ? bytes(all, 0) : '');
}

/* ---------- mount ---------- */

function onProgress(p) {
  if (!p || !root) return;
  if ((p.job === 'scan' && !junk.scanning) || (p.job === 'clean' && !junk.cleaning)) return;
  junk.progress = p;
  const box = els.junk.querySelector('.cl-progress');
  if (!box) return;
  box.outerHTML = progressHtml(p, p.job === 'scan' ? 'Scanning' : 'Cleaning', p.job);
}

export function mount(paneEl, context) {
  root = paneEl;
  ctx = context;
  root.innerHTML = `
    <div class="toolbar cl-toolbar">
      <p class="cl-lede">Clears only the folders listed here. Your documents, downloads, photos and browser history are never touched.</p>
    </div>
    <section class="panel cl-panel" aria-labelledby="cl-junk-title">
      <div class="cl-panel-head">
        <h2 class="micro cl-panel-title" id="cl-junk-title">Junk files</h2>
        <span class="micro lv-count" data-cl-when aria-live="polite"></span>
        <button type="button" class="icon-btn lv-refresh" data-cl-rescan aria-label="Scan again" title="Scan again">${icon('i-refresh')}</button>
      </div>
      <div data-cl-junk></div>
      <div class="cl-foot" data-cl-foot hidden>
        <label class="check"><input type="checkbox" data-cl-older checked><span>Only files older than 24 hours <span class="lv-faint">(temp folders and update downloads)</span></span></label>
        <span class="cl-foot-total" data-cl-total></span>
        <button type="button" class="btn btn--ghost btn--sm" data-cl-admin hidden>${icon('i-shield')}Restart as administrator</button>
        <button type="button" class="btn btn--primary" data-cl-clean disabled>Clean</button>
      </div>
    </section>
    <section class="panel cl-panel" aria-labelledby="cl-dev-title">
      <div class="cl-panel-head">
        <h2 class="micro cl-panel-title" id="cl-dev-title">Developer leftovers</h2>
        <button type="button" class="icon-btn lv-refresh" data-dl-rescan aria-label="Scan again" title="Scan again">${icon('i-refresh')}</button>
      </div>
      <p class="lv-help">Old build folders go to a hold for 7 days before Orbit deletes them, so you can restore one you still need.</p>
      <div data-dl></div>
    </section>
    <p class="lv-help">Looking for what takes the space?
      <button type="button" class="btn btn--ghost btn--sm" data-cl-storage>${icon('i-disk')}Open Storage</button></p>`;
  els.junk = root.querySelector('[data-cl-junk]');
  els.junkWhen = root.querySelector('[data-cl-when]');
  els.rescan = root.querySelector('.cl-panel-head [data-cl-rescan]');
  els.foot = root.querySelector('[data-cl-foot]');
  els.older = root.querySelector('[data-cl-older]');
  els.total = root.querySelector('[data-cl-total]');
  els.admin = root.querySelector('[data-cl-admin]');
  els.clean = root.querySelector('[data-cl-clean]');

  onEvent('orbit://cleanup-progress', onProgress);
  mountDevLeft(root.querySelector('[data-dl]'));
  root.querySelector('[data-dl-rescan]').addEventListener('click', showDevLeft);

  root.addEventListener('change', (ev) => {
    const pick = ev.target.closest('[data-cl-pick]');
    if (pick) {
      if (pick.checked) junk.picks.add(pick.dataset.clPick);
      else junk.picks.delete(pick.dataset.clPick);
      renderJunk();
    } else if (ev.target === els.older) {
      junk.olderOn = els.older.checked;
      renderJunk();
    }
  });
  root.addEventListener('click', (ev) => {
    const t = ev.target;
    const cancel = t.closest('[data-cl-cancel]');
    if (cancel) {
      cancel.disabled = true;
      call('cleanup_cancel', { job: cancel.dataset.clCancel }).catch(() => {});
      return;
    }
    if (t.closest('[data-cl-rescan]')) scan();
    else if (t.closest('[data-cl-clean]')) clean();
    else if (t.closest('[data-cl-admin]')) restartAsAdmin();
    else if (t.closest('[data-cl-storage]')) navigate('storage');
    else if (t.closest('[data-cl-dismiss]')) {
      junk.result = null;
      renderJunk();
    }
  });
  renderJunk();
}

export function onShow() {
  if (!junk.scan && !junk.scanning) scan();
  if (!devShown) {
    devShown = true;
    showDevLeft();
  }
}

let devShown = false;

export function onHide() {}
