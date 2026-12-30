// Runs QBNex programs off the page's thread: _DELAY/_LIMIT really wait here,
// and frames, console text, sound and written files are posted to the page
// while the program runs. Keyboard and mouse events come from the page's InputLink
// (qbnex.js): through a SharedArrayBuffer ring when the page is cross-origin isolated,
// else as messages, which a busy worker does not receive: the program is then suspended
// while it waits (CAN_SUSPEND).
//
// Messages from the page:
//   { type: 'init', module }      the compiled qb_web.wasm (WebAssembly.Module); without
//                                 it the worker fetches 'qb_web.wasm' (exactly that relative
//                                 name: qb web -s patches fetch for it)
//   { type: 'events', sab }       live input, before the first run: the ring (Int32Array
//                                 layout: qbnex.js RING); without sab, 'event' messages
//   { type: 'event', event }      an input event (EVENT_* of qbnex.js)
//   { type: 'run', qir, stdin, files, saveEvery }
//                                 files: [{ path, data: Uint8Array }] put into the file
//                                 system first; saveEvery: ms between 'files' messages
// Messages to the page:
//   ready, fatal { message }, frame { frame }, stdout { text } (console text written since
//   the last stdout message: append it), audio { pcm, rate },
//   files { changes: [{ path, data|null }] }, done { result, changes }
import { QBNex, RING } from './qbnex.js';

let qb = null;
let ring = null;
let queue = []; // events that came as messages
let lastStdout = 0;
let saveEvery = 0;
let lastSave = 0;

function pollEvent() {
  if (!ring) return queue.shift() ?? null;
  const written = Atomics.load(ring, 0);
  const read = Atomics.load(ring, 1);
  if (read >= written) return null;
  const at = 2 + (read % RING) * 6;
  const e = Array.from(ring.subarray(at, at + 6));
  Atomics.store(ring, 1, read + 1);
  return e;
}

function postStdout(force) {
  const now = performance.now();
  if (!force && now - lastStdout < 50) return;
  lastStdout = now;
  const text = qb.stdoutNew();
  if (text) postMessage({ type: 'stdout', text });
}

function postFiles() {
  const changes = qb.fsChanges();
  if (changes.length) postMessage({ type: 'files', changes }, transferable(changes));
}

function transferable(changes) {
  return changes.filter((c) => c.data && c.data.byteLength).map((c) => c.data.buffer);
}

const hooks = {
  interactive: false,
  suspend: false,
  wake: null,
  pollEvent,
  onFrame(f) {
    postMessage({ type: 'frame', frame: f }, [f.rgba.buffer]);
  },
  onPresent() {
    postStdout(false);
  },
  onTick() {
    if (saveEvery > 0) {
      const now = performance.now();
      if (now - lastSave >= saveEvery) {
        lastSave = now;
        postFiles();
      }
    }
  },
  onAudio(pcm, rate, tail) {
    postMessage({ type: 'audio', pcm, rate, tail }, [pcm.buffer]);
  },
};

let ready = null;
function start(source) {
  ready ||= QBNex.load(source(), hooks).then((q) => {
    qb = q;
    postMessage({ type: 'ready' });
  }).catch((e) => {
    ready = null; // a failure is not kept: the next run tries again
    postMessage({ type: 'fatal', message: String((e && e.message) || e) });
  });
  return ready;
}

onmessage = async (ev) => {
  const m = ev.data;
  if (m.type === 'init') {
    start(() => m.module || fetch('qb_web.wasm'));
    return;
  }
  if (m.type === 'events') {
    hooks.interactive = true;
    if (m.sab) {
      ring = new Int32Array(m.sab);
      hooks.wake = ring;
    } else {
      hooks.suspend = true;
      qb?.instantiate(); // made with the blocking imports, if it was quicker
    }
    return;
  }
  if (m.type === 'event') {
    queue.push(m.event);
    return;
  }
  if (m.type !== 'run') return;
  await start(() => fetch('qb_web.wasm'));
  if (!qb) return;
  // drop keys typed before the run
  if (ring) Atomics.store(ring, 1, Atomics.load(ring, 0));
  queue = [];
  saveEvery = m.saveEvery || 0;
  lastSave = performance.now();
  const t0 = performance.now();
  const files = { files: m.files || [] };
  const r = hooks.suspend ? await qb.runAsync(m.qir, m.stdin || '', files) : qb.run(m.qir, m.stdin || '', files);
  r.ms = performance.now() - t0;
  let changes = [];
  if (r.status !== 3) {
    try {
      changes = qb.fsChanges();
    } catch { /* the instance trapped */ }
  }
  const transfer = transferable(changes);
  if (r.frame) transfer.push(r.frame.rgba.buffer);
  postMessage({ type: 'done', result: r, changes }, transfer);
};
