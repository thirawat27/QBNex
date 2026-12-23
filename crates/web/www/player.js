// QBNex player: runs a compiled program (a qbnex.json bundle) on a web page.
//
//   <qbnex-player src="qbnex.json"></qbnex-player>
//   <script type="module" src="player.js"></script>
//
// `src` is the bundle's URL (template.html: `qbnex.json`, or a data: URL holding the
// bundle in single-file output); without it the element reads <script
// type="application/json" id="qbnex-bundle">: the bundle itself or a JSON string with
// its URL. Attributes: `src`, `wasm` (URL of qb_web.wasm; default `qb_web.wasm`),
// `autostart` (start without the "click to start" screen; sound and keys still need a
// click on most browsers).
//
// From script: `new QBNexPlayer(element, { bundle, wasm, autostart, store })`, then
// `await player.start()`. The player dispatches `ready`, `start`, `exit` (detail: the run
// result) and `error` (detail: { message }) on the element.
//
// What it does: compiles qb_web.wasm once per page (streaming), runs the program in a
// worker (worker.js), seeds the program's file system with the bundle's files and the
// files kept from earlier visits, keeps what the program writes in IndexedDB under the
// bundle's `persist` key (every few seconds and when it ends), scales the screen to the
// element, and passes keyboard, mouse and sound through.
//
// Single-file pages (`qb web -s`) inline player.js and qbnex.js and patch fetch and
// Worker for `qb_web.wasm` and `worker.js`: so the runtime files are loaded by exactly
// those relative names, and qbnex.js is imported as './qbnex.js'. A bundle may also
// carry the module as base64 under "wasm".
//
// The helpers below the element (bundle reading, file merging, the stores) work in
// Node too: crates/web/tests/run.mjs tests them.

import * as qbnexJs from './qbnex.js';

const { compileWasm } = qbnexJs;

/** Milliseconds between saves of the program's files while it runs. */
const SAVE_EVERY_MS = 3000;

// --- bundle and files (no DOM) ------------------------------------------------------

/** @param {string} s base64 @returns {Uint8Array} */
export function decodeBase64(s) {
  const bin = atob(s.replace(/\s+/g, ''));
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/**
 * The key a path is kept under: `/` separators, no leading `./` or `/`, lower case
 * (the program's file system compares names without case, as Windows does). A folder
 * keeps its trailing `/`.
 */
export function pathKey(path) {
  let p = String(path).replace(/\\/g, '/').replace(/\/{2,}/g, '/');
  while (p.startsWith('./')) p = p.slice(2);
  p = p.replace(/^\/+/, '');
  return p.toLowerCase();
}

/**
 * Checks a bundle (qbnex.json) and fills in the defaults.
 * @param {any} raw the parsed JSON
 * @param {string} base URL the bundle's relative URLs are relative to
 */
export function normalizeBundle(raw, base) {
  if (!raw || typeof raw !== 'object') throw new Error('qbnex.json: not a bundle');
  if (raw.format !== undefined && raw.format !== 1) throw new Error(`qbnex.json: format ${raw.format} is newer than this player`);
  const program = raw.program;
  // the QIR text inline (single-file output): "qir" next to "program", or "program": { "qir" }
  let qir = null;
  if (typeof raw.qir === 'string') qir = raw.qir;
  else if (program && typeof program === 'object' && typeof program.qir === 'string') qir = program.qir;
  if (qir === null && typeof program !== 'string') throw new Error('qbnex.json: no program');
  const url = (u) => (base ? new URL(u, base).href : u);
  const files = (Array.isArray(raw.files) ? raw.files : []).map((f) => {
    if (!f || typeof f.path !== 'string') throw new Error('qbnex.json: a file has no path');
    if (typeof f.data === 'string') return { path: f.path, data: f.data };
    if (typeof f.url === 'string') return { path: f.path, url: url(f.url), size: f.size };
    if (f.path.endsWith('/')) return { path: f.path, data: '' };
    throw new Error(`qbnex.json: ${f.path} has neither data nor url`);
  });
  const screen = raw.screen && typeof raw.screen === 'object' ? raw.screen : {};
  const input = raw.input && typeof raw.input === 'object' ? raw.input : {};
  return {
    title: typeof raw.title === 'string' ? raw.title : '',
    qir,
    programUrl: qir === null ? url(program) : null,
    files,
    persist: typeof raw.persist === 'string' && raw.persist ? raw.persist : null,
    screen: { scale: screen.scale ?? 'auto', smooth: !!screen.smooth },
    input: { stdin: typeof input.stdin === 'string' ? input.stdin : '' },
    wasm: typeof raw.wasm === 'string' ? raw.wasm : null,
  };
}

/**
 * The program text and the bundle's files as bytes.
 * @param {ReturnType<typeof normalizeBundle>} b
 * @param {typeof fetch} fetchFn
 */
export async function loadBundle(b, fetchFn = fetch) {
  const get = async (u) => {
    const r = await fetchFn(u);
    if (!r.ok) throw new Error(`${u}: HTTP ${r.status}`);
    return r;
  };
  const qirPromise = b.qir !== null ? Promise.resolve(b.qir) : get(b.programUrl).then((r) => r.text());
  const files = await Promise.all(
    b.files.map(async (f) =>
      'data' in f ? { path: f.path, data: decodeBase64(f.data) } : { path: f.path, data: new Uint8Array(await (await get(f.url)).arrayBuffer()) },
    ),
  );
  return { qir: await qirPromise, files };
}

/**
 * The files to seed: the bundle's, then the kept ones over them (a kept `null` is a
 * file the program removed).
 * @param {{path: string, data: Uint8Array}[]} bundleFiles
 * @param {Map<string, {path: string, data: Uint8Array|null}>} saved by pathKey
 */
export function mergeSaved(bundleFiles, saved) {
  const out = new Map();
  for (const f of bundleFiles) out.set(pathKey(f.path), f);
  for (const [k, f] of saved) {
    if (f.data === null) {
      out.delete(k);
      // a removed folder takes what was in it
      if (k.endsWith('/')) for (const k2 of [...out.keys()]) if (k2.startsWith(k)) out.delete(k2);
    } else {
      out.set(k, f);
    }
  }
  return [...out.values()];
}

/** Records changes ([{ path, data|null }], from the worker) in a saved map. */
export function applyChanges(saved, changes) {
  for (const c of changes) saved.set(pathKey(c.path), { path: c.path, data: c.data });
  return saved;
}

/** Keeps files in memory (tests, and pages without IndexedDB). */
export class MemoryStore {
  constructor() {
    this.data = new Map();
  }
  async load(persist) {
    return new Map(this.data.get(persist) || []);
  }
  async save(persist, changes) {
    const m = this.data.get(persist) || new Map();
    applyChanges(m, changes);
    this.data.set(persist, m);
  }
}

/**
 * Keeps files in IndexedDB: database "qbnex", store "files", one record per file
 * under [persist, pathKey] = { path, data: Uint8Array|null }.
 */
export class IdbStore {
  constructor(name = 'qbnex', idb = globalThis.indexedDB) {
    this.idb = idb;
    this.name = name;
    this.db = null;
  }
  open() {
    this.db ||= new Promise((resolve, reject) => {
      const rq = this.idb.open(this.name, 1);
      rq.onupgradeneeded = () => rq.result.createObjectStore('files');
      rq.onsuccess = () => resolve(rq.result);
      rq.onerror = () => {
        this.db = null; // a failure is not kept: the next call tries again
        reject(rq.error);
      };
    });
    return this.db;
  }
  /** A transaction; a connection the browser has closed meanwhile is opened again. */
  async begin(mode, use) {
    const db = await this.open();
    let tx;
    try {
      tx = db.transaction('files', mode);
    } catch {
      this.db = null;
      tx = (await this.open()).transaction('files', mode);
    }
    return new Promise((resolve, reject) => use(tx, resolve, reject));
  }
  async load(persist) {
    return this.begin('readonly', (tx, resolve, reject) => {
      const out = new Map();
      const range = IDBKeyRange.bound([persist, ''], [persist, '￿']);
      const rq = tx.objectStore('files').openCursor(range);
      rq.onsuccess = () => {
        const c = rq.result;
        if (!c) return resolve(out);
        out.set(c.key[1], c.value);
        c.continue();
      };
      rq.onerror = () => reject(rq.error);
    });
  }
  async save(persist, changes) {
    if (!changes.length) return;
    return this.begin('readwrite', (tx, resolve, reject) => {
      const st = tx.objectStore('files');
      for (const c of changes) st.put({ path: c.path, data: c.data }, [persist, pathKey(c.path)]);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      // over the quota the transaction ends with `abort` alone
      tx.onabort = () => reject(tx.error);
    });
  }
}

// --- runtime files --------------------------------------------------------------------

// `qb web --single` inlines this file and qbnex.js and patches fetch and Worker for
// the names `qb_web.wasm` and `worker.js`: the runtime files are named exactly so here,
// relative to the page (no URLs computed from import.meta.url).
const modules = new Map();
/** qb_web.wasm compiled once per page and source; a failed load is tried again next time. */
export function wasmModule(source) {
  const key = typeof source === 'string' ? source : 'inline';
  if (!modules.has(key)) {
    modules.set(key, compileWasm(typeof source === 'string' ? fetch(source) : source).catch((e) => {
      modules.delete(key);
      throw e;
    }));
  }
  return modules.get(key);
}

// --- the player -------------------------------------------------------------------------

const CSS = `
:host { display: block; position: relative; aspect-ratio: 8 / 5; min-height: 120px; background: #000; color: #ddd; font: 14px/1.4 system-ui, sans-serif; overflow: hidden; }
.stage { position: absolute; inset: 0 0 var(--bar, 0px) 0; display: flex; align-items: center; justify-content: center; }
canvas { display: block; background: #000; outline: none; }
canvas[hidden] { display: none; }
.console { box-sizing: border-box; width: 100%; height: 100%; margin: 0; padding: 10px 14px; overflow: auto; color-scheme: dark; background: #000; color: #ccc;
  font: 14px/1.35 ui-monospace, Consolas, Menlo, monospace; white-space: pre-wrap; overflow-wrap: anywhere; outline: none; }
.console[hidden] { display: none; }
canvas.pixel { image-rendering: pixelated; image-rendering: crisp-edges; }
.bar { position: absolute; left: 0; right: 0; bottom: 0; height: var(--bar, 0px); display: flex; gap: 10px; align-items: center;
  padding: 0 10px; background: #111; color: #aaa; font-size: 12px; box-sizing: border-box; overflow: hidden; white-space: nowrap; }
.bar:empty { display: none; }
.overlay { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; background: rgba(0,0,0,.72); }
.overlay[hidden] { display: none; }
.card { max-width: min(560px, 90%); padding: 18px 22px; border-radius: 10px; background: #1c1c1c; border: 1px solid #333; text-align: center; }
.card h2 { margin: 0 0 6px; font-size: 18px; color: #fff; font-weight: 600; }
.card p { margin: 6px 0; white-space: pre-wrap; }
.card.error { border-color: #a33; text-align: left; }
.card.error h2 { color: #ff8c8c; }
button { font: inherit; margin-top: 10px; padding: 7px 18px; border-radius: 6px; border: 1px solid #4b7fd6; background: #2f63c0; color: #fff; cursor: pointer; }
button:focus-visible { outline: 2px solid #9cc2ff; outline-offset: 2px; }
`;

/** Characters of console text kept on the page; a program that prints for hours loses the first lines. */
const CONSOLE_KEPT = 200_000;

const BUTTON = { 0: 0, 2: 1, 1: 2 }; // DOM left/middle/right -> QBasic buttons 1/3/2

export class QBNexPlayer {
  /**
   * @param {HTMLElement} host
   * @param {{bundle?: string|object, wasm?: string, autostart?: boolean, store?: object}} options
   */
  constructor(host, options = {}) {
    this.host = host;
    this.options = options;
    this.store = options.store || (typeof indexedDB !== 'undefined' ? new IdbStore() : new MemoryStore());
    this.worker = null;
    this.ring = null;
    this.busy = false;
    this.audio = null;
    this.audioAt = 0;
    this.saved = new Map();
    this.unsaved = new Map(); // changes the store does not have yet, by pathKey
    this.saveFailed = false;
    this.down = new Map(); // key code or mouse button that is down -> its release event
    this.bundle = null;
    this.size = [640, 400];
    this.saving = Promise.resolve();
    this.build();
  }

  build() {
    const root = this.host.shadowRoot || this.host.attachShadow({ mode: 'open' });
    root.innerHTML = `<style>${CSS}</style>
      <div class="stage"><canvas tabindex="0" width="640" height="400" aria-label="Program screen"></canvas><pre class="console" tabindex="0" role="log" aria-label="Program console" hidden></pre></div>
      <div class="bar" part="bar" aria-live="polite"></div>
      <div class="overlay" role="dialog"><div class="card"><h2>Loading…</h2></div></div>`;
    this.canvas = root.querySelector('canvas');
    this.ctx = this.canvas.getContext('2d');
    this.console = root.querySelector('.console');
    this.bar = root.querySelector('.bar');
    this.overlay = root.querySelector('.overlay');
    if (typeof ResizeObserver !== 'undefined') {
      this.resizes = new ResizeObserver(() => this.fit());
      this.resizes.observe(this.host);
    }
    this.bindInput();
  }

  show(title, text, { error = false, button = null, onClick = null } = {}) {
    const card = document.createElement('div');
    card.className = error ? 'card error' : 'card';
    const h = document.createElement('h2');
    h.textContent = title;
    card.append(h);
    if (text) {
      const p = document.createElement('p');
      p.textContent = text;
      card.append(p);
    }
    if (button) {
      const b = document.createElement('button');
      b.textContent = button;
      b.onclick = (e) => {
        e.stopPropagation();
        onClick();
      };
      card.append(b);
      queueMicrotask(() => b.focus());
    }
    this.overlay.replaceChildren(card);
    this.overlay.hidden = false;
  }

  status(text) {
    this.bar.textContent = text;
    this.host.style.setProperty('--bar', text ? '24px' : '0px');
    this.fit();
  }

  emit(type, detail) {
    this.host.dispatchEvent(new CustomEvent(type, { detail }));
  }

  fail(message) {
    this.busy = false;
    this.show('The program could not run', message, { error: true, button: 'Try again', onClick: () => this.start() });
    this.emit('error', { message });
  }

  /** Reads the bundle and the kept files, compiles the module and starts the worker. */
  async load() {
    try {
      let src = this.options.bundle ?? this.host.getAttribute?.('src');
      let base = document.baseURI;
      if (!src) {
        const el = document.getElementById('qbnex-bundle');
        if (!el) throw new Error('no bundle: give <qbnex-player src="qbnex.json">');
        src = JSON.parse(el.textContent);
      }
      if (typeof src === 'string') {
        const r = await fetch(src);
        if (!r.ok) throw new Error(`${src}: HTTP ${r.status}`);
        // a data: URL (single-file output) has no folder: its files are inline
        if (r.url && !r.url.startsWith('data:')) base = r.url;
        else if (!src.startsWith('data:')) base = new URL(src, base).href;
        src = await r.json();
      }
      const b = normalizeBundle(src, base);
      this.bundle = b;
      if (b.title && !document.title) document.title = b.title;
      const wasm = b.wasm ? decodeBase64(b.wasm) : this.options.wasm || this.host.getAttribute?.('wasm') || 'qb_web.wasm';
      const [module, program, saved] = await Promise.all([
        wasmModule(wasm),
        loadBundle(b),
        b.persist ? this.store.load(b.persist).catch(() => new Map()) : new Map(),
      ]);
      this.program = program;
      this.saved = saved;
      this.module = module;
      this.emit('ready', { title: b.title });
      return true;
    } catch (e) {
      this.fail(String((e && e.message) || e));
      return false;
    }
  }

  /** Shows the start screen (or starts at once with `autostart`). */
  async init() {
    if (!(await this.load()) || this.closed) return;
    const auto = this.options.autostart ?? this.host.hasAttribute?.('autostart');
    if (auto) this.start();
    else this.show(this.bundle.title || 'QBNex program', 'Click to start. Sound and the keyboard work once the program has your click.', { button: 'Start', onClick: () => this.start() });
  }

  newWorker() {
    this.worker?.terminate();
    const w = new Worker('worker.js', { type: 'module' });
    w.onmessage = (ev) => this.message(ev.data);
    w.onerror = (e) => this.fail(`worker: ${e.message || 'could not start'}`);
    w.postMessage({ type: 'init', module: this.module });
    this.ring = null;
    if (globalThis.crossOriginIsolated && typeof SharedArrayBuffer !== 'undefined') {
      const sab = new SharedArrayBuffer(4 * (2 + qbnexJs.RING * 6));
      this.ring = new Int32Array(sab);
      w.postMessage({ type: 'events', sab });
    }
    this.worker = w;
  }

  /** Starts (or restarts) the program. */
  async start() {
    if (!this.program && !(await this.load())) return;
    if (!this.audio && typeof AudioContext !== 'undefined') {
      try {
        this.audio = new AudioContext();
      } catch {
        this.audio = null;
      }
    }
    this.audio?.resume?.();
    this.audioAt = 0;
    this.overlay.hidden = true;
    // a $CONSOLE:ONLY program has no screen: its console output is shown in place of one
    this.consoleOnly = /^meta console only\r?$/m.test(this.program.qir);
    this.console.hidden = !this.consoleOnly;
    this.canvas.hidden = this.consoleOnly;
    this.print('');
    // a fresh worker per run: a program that never ends is stopped by the next start
    this.newWorker();
    const files = mergeSaved(this.program.files, this.saved);
    this.busy = true;
    this.status(this.ring ? '' : 'Live keyboard and mouse need a cross-origin isolated page (qb web -r sends the headers).');
    this.view.focus();
    this.worker.postMessage({
      type: 'run',
      qir: this.program.qir,
      stdin: this.bundle.input.stdin,
      files: files.map((f) => ({ path: f.path, data: f.data })),
      saveEvery: this.bundle.persist ? SAVE_EVERY_MS : 0,
    });
    this.emit('start');
  }

  /** Stops the program (its files written so far are kept). */
  stop() {
    this.worker?.terminate();
    this.worker = null;
    this.busy = false;
  }

  /** Stops the program and gives back what the player holds; it is not used after that. */
  close() {
    this.closed = true;
    this.stop();
    this.resizes?.disconnect();
    this.audio?.close();
    this.audio = null;
    this.host.removeEventListener('click', this.onClick);
  }

  keep(changes) {
    if (!changes?.length) return;
    applyChanges(this.saved, changes);
    if (this.bundle.persist) {
      applyChanges(this.unsaved, changes);
      this.saving = this.saving.then(() => this.saveFiles());
    }
  }

  /** Hands the store what it does not have yet; what it could not take waits for the next save. */
  async saveFiles() {
    const files = this.unsaved;
    this.unsaved = new Map();
    try {
      await this.store.save(this.bundle.persist, [...files.values()]);
      if (this.saveFailed && this.busy) this.status('');
      this.saveFailed = false;
    } catch (e) {
      this.unsaved = new Map([...files, ...this.unsaved]);
      this.saveFailed = true;
      console.warn('qbnex: could not keep files', e);
      const text = `The program's files could not be kept: ${(e && e.message) || e}`;
      if (this.busy || !this.bar.textContent) this.status(text);
      else this.bar.append(` ${text}`);
    }
  }

  message(m) {
    if (m.type === 'fatal') this.fail(`could not load qb_web.wasm: ${m.message}`);
    else if (m.type === 'frame') this.draw(m.frame);
    else if (m.type === 'stdout') this.print(this.console.textContent + m.text);
    else if (m.type === 'audio') this.play(m.pcm, m.rate);
    else if (m.type === 'files') this.keep(m.changes);
    else if (m.type === 'done') this.done(m.result, m.changes);
  }

  done(r, changes) {
    this.busy = false;
    this.keep(changes);
    if (r.frame) this.draw(r.frame);
    this.emit('exit', r);
    if (r.status === 0) {
      const code = r.exitCode ? ` (exit code ${r.exitCode})` : '';
      this.status(`Program ended${code}.`);
      const b = document.createElement('button');
      b.textContent = 'Run again';
      b.style.margin = '0';
      b.style.padding = '1px 10px';
      b.onclick = () => this.start();
      this.bar.append(' ', b);
    } else if (r.status === 1) {
      const where = r.line ? `\non line ${r.line}` : '';
      this.show(`Runtime error ${r.error}`, r.message + where, { error: true, button: 'Run again', onClick: () => this.start() });
    } else if (r.status === 2) {
      this.fail(`The program did not load: ${r.message}`);
    } else {
      this.fail(`The program stopped: ${r.message}`);
    }
    // after the bar has taken its place, so the last line is in view
    this.print(r.stdout);
  }

  /** Shows what a program without a screen wrote to its console. */
  print(text) {
    if (!this.consoleOnly) return;
    text = (text || '').slice(-CONSOLE_KEPT);
    // Backspace takes back the last character of the line, as on a terminal
    const back = /[^\n\x08]\x08/gu;
    for (let before = ''; before !== text; ) text = (before = text).replace(back, '');
    this.console.textContent = text.replaceAll('\b', '');
    this.console.scrollTop = this.console.scrollHeight;
  }

  draw(f) {
    // (the runtime has an empty screen for a program without one too)
    if (!f || this.consoleOnly) return;
    if (this.canvas.width !== f.width || this.canvas.height !== f.height) {
      this.canvas.width = f.width;
      this.canvas.height = f.height;
      this.size = [f.width, f.height];
      this.fit();
    }
    this.ctx.putImageData(new ImageData(f.rgba, f.width, f.height), 0, 0);
  }

  /** Scales the canvas to the element: whole steps for sharp pixels unless `smooth`. */
  fit() {
    const [w, h] = this.size;
    const stage = this.canvas.parentElement;
    const aw = stage.clientWidth;
    const ah = stage.clientHeight;
    const smooth = !!this.bundle?.screen.smooth;
    const want = this.bundle?.screen.scale ?? 'auto';
    let s = typeof want === 'number' && want > 0 ? want : Math.min(aw / w, ah / h);
    if (!Number.isFinite(s) || s <= 0) s = 1;
    if (!smooth && want === 'auto' && s >= 1) s = Math.floor(s);
    this.canvas.classList.toggle('pixel', !smooth);
    this.canvas.style.width = `${Math.round(w * s)}px`;
    this.canvas.style.height = `${Math.round(h * s)}px`;
  }

  play(pcm, rate) {
    const a = this.audio;
    if (!a) return;
    const n = pcm.length / 2;
    const buf = a.createBuffer(2, n, rate);
    const l = buf.getChannelData(0);
    const r = buf.getChannelData(1);
    for (let i = 0; i < n; i++) {
      l[i] = pcm[2 * i];
      r[i] = pcm[2 * i + 1];
    }
    const src = a.createBufferSource();
    src.buffer = buf;
    src.connect(a.destination);
    this.audioAt = Math.max(this.audioAt, a.currentTime + 0.05);
    src.start(this.audioAt);
    this.audioAt += n / rate;
  }

  send(e) {
    const ring = this.ring;
    if (!ring || !this.busy || !e) return;
    const RING = qbnexJs.RING;
    const written = Atomics.load(ring, 0);
    if (written - Atomics.load(ring, 1) >= RING) return; // full: drop
    ring.set(e, 2 + (written % RING) * 6);
    Atomics.store(ring, 0, written + 1);
    Atomics.notify(ring, 0); // ends the worker's sleep
  }

  /** What shows the program: its screen, or the console of a program without one. */
  get view() {
    return this.consoleOnly ? this.console : this.canvas;
  }

  /** Lets go of the keys and buttons that are down: their release goes elsewhere. */
  release() {
    for (const e of this.down.values()) this.send(e);
    this.down.clear();
  }

  bindInput() {
    const c = this.canvas;
    const q = () => qbnexJs;
    // (a drag goes on outside the canvas: the place stays on the screen)
    const at = (e) => {
      const r = c.getBoundingClientRect();
      const on = (v, n) => Math.min(Math.max(Math.floor(v), 0), n - 1);
      return [on(((e.clientX - r.left) * c.width) / r.width, c.width), on(((e.clientY - r.top) * c.height) / r.height, c.height)];
    };
    const key = (pressed) => (e) => {
      if (!this.busy || !q()) return;
      // leave the browser's own shortcuts alone (reload, devtools, tab switching)
      if ((e.ctrlKey || e.metaKey) && /^(r|R|t|T|w|W|Tab)$/.test(e.key)) return;
      // and copying the text of a console
      if (this.consoleOnly && (e.ctrlKey || e.metaKey) && /^(c|C|a|A)$/.test(e.key)) return;
      e.preventDefault();
      const ev = q().keyEvent(e, pressed);
      if (ev && pressed) this.down.set(e.code, [q().EVENT_KEY, 0, 0, ...ev.slice(3)]);
      else this.down.delete(e.code);
      this.send(ev);
    };
    for (const el of [c, this.console]) {
      el.addEventListener('keydown', key(true));
      el.addEventListener('keyup', key(false));
      el.addEventListener('blur', () => this.release());
    }
    c.addEventListener('mousemove', (e) => q() && this.send([q().EVENT_MOVE, ...at(e), 0, 0, 0]));
    // the canvas gets the button's release wherever the pointer is by then
    c.addEventListener('pointerdown', (e) => c.setPointerCapture(e.pointerId));
    c.addEventListener('mousedown', (e) => {
      c.focus();
      this.audio?.resume?.();
      if (q() && e.button in BUTTON) {
        this.down.set(e.button, [q().EVENT_BUTTON, BUTTON[e.button], 0, ...at(e), 0]);
        this.send([q().EVENT_BUTTON, BUTTON[e.button], 1, ...at(e), 0]);
      }
    });
    c.addEventListener('mouseup', (e) => {
      if (!q() || !(e.button in BUTTON)) return;
      this.down.delete(e.button);
      this.send([q().EVENT_BUTTON, BUTTON[e.button], 0, ...at(e), 0]);
    });
    c.addEventListener('wheel', (e) => {
      if (!this.busy || !q()) return;
      e.preventDefault();
      this.send([q().EVENT_WHEEL, e.deltaY < 0 ? 1 : -1, ...at(e), 0, 0]);
    }, { passive: false });
    c.addEventListener('contextmenu', (e) => e.preventDefault());
    // keys typed while the screen has no focus would scroll the page or go nowhere
    this.onClick = () => this.view.focus();
    this.host.addEventListener('click', this.onClick);
  }
}

const Base = globalThis.HTMLElement ?? class {};

/** `<qbnex-player src="qbnex.json" wasm="qb_web.wasm" autostart>` */
export class QBNexPlayerElement extends Base {
  connectedCallback() {
    if (this.player) return;
    this.player = new QBNexPlayer(this);
    this.player.init();
  }
  disconnectedCallback() {
    this.player?.close();
    this.player = null; // put back into a page, the element starts anew
  }
  start() {
    return this.player?.start();
  }
  stop() {
    this.player?.stop();
  }
}

if (globalThis.customElements && !customElements.get('qbnex-player')) customElements.define('qbnex-player', QBNexPlayerElement);

export default QBNexPlayer;
