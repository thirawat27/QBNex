// QBNex in a browser: loads qb_web.wasm and runs QIR programs.
//
// Works in a Web Worker (worker.js, used by index.html: sleeps really wait,
// frames, console text and sound stream to the page while the program runs)
// and in Node (tests/run.mjs). Each run gets a fresh instance of the compiled
// module, so no runtime state leaks from one program into the next. On a
// page's main thread, use the worker: a run blocks its thread until the
// program ends.
//
//   const qb = await QBNex.load(wasmSource, hooks);
//   const r = qb.run(qirText, stdinText, { files: [{ path, data }] });
//   r.status        0 finished, 1 runtime error, 2 did not load, 3 trapped
//   r.exitCode      SYSTEM n
//   r.error, r.line QBasic error number and source line
//   r.message       error text
//   r.stdout        console output ($CONSOLE / _DEST _CONSOLE)
//   r.screenText    characters of the final text screen
//   r.frame         { width, height, rgba: Uint8ClampedArray } of the final screen
//
// wasmSource: a WebAssembly.Module (compiled once per page, see compileWasm), a fetch
// Response or a promise of one (compiled while it downloads), or the bytes.
//
// Files: each run has its own in-memory file system. `files` are put into it before the
// program starts (path relative to the start folder, data a Uint8Array; a path ending
// with / is an empty folder). During the run (from a hook) and after it, qb.fsChanged()
// lists what the program wrote, made, renamed or removed since the last call, and
// qb.fsGet(path) reads a file (null when it is gone).
//
// hooks (all optional):
//   onFrame(frame)        a new frame is ready (_DISPLAY, _LIMIT, _DELAY, input polling);
//                         a frame that shows the same as the last one is not sent again
//   onPresent()           every time the program presents a frame, new or not
//   onTick()              very often while the program runs (keep it cheap)
//   onSleep(ms)           wait; default: Atomics.wait where the platform has it (Node,
//                         cross-origin isolated workers), else a busy wait; never on a page
//   wake                  Int32Array on a SharedArrayBuffer: a sleep ends early when
//                         wake[0] changes (the page's input ring)
//   pollEvent()           next input event as [kind, a, b, c, d, mods] or null (see EVENT_*)
//   interactive           true when pollEvent delivers live keys: INPUT then waits for typing
//                         once the stdin text is used up
//   suspend               true: a sleep and an event poll suspend the program instead of
//                         blocking the thread, which so gets its messages while the program
//                         runs. Needs CAN_SUSPEND and runAsync instead of run
//   onAudio(pcm, rate, tail)  interleaved stereo Float32Array of the program's sound;
//                         tail: what still sounds after the program ended (see SoundOut)

// Program text is bytes. As the native console does (crates/runtime/core/src/console/utf8.rs):
// valid UTF-8 is shown as such (a program saved as UTF-8 prints Thai), and a byte that is not
// part of a valid sequence is a code page 437 character (CHR$(201) is a box corner).
const utf8 = new TextDecoder('utf-8', { fatal: true });
const CP437_HIGH = '\u00c7\u00fc\u00e9\u00e2\u00e4\u00e0\u00e5\u00e7\u00ea\u00eb\u00e8\u00ef\u00ee\u00ec\u00c4\u00c5\u00c9\u00e6\u00c6\u00f4\u00f6\u00f2\u00fb\u00f9\u00ff\u00d6\u00dc\u00a2\u00a3\u00a5\u20a7\u0192\u00e1\u00ed\u00f3\u00fa\u00f1\u00d1\u00aa\u00ba\u00bf\u2310\u00ac\u00bd\u00bc\u00a1\u00ab\u00bb\u2591\u2592\u2593\u2502\u2524\u2561\u2562\u2556\u2555\u2563\u2551\u2557\u255d\u255c\u255b\u2510\u2514\u2534\u252c\u251c\u2500\u253c\u255e\u255f\u255a\u2554\u2569\u2566\u2560\u2550\u256c\u2567\u2568\u2564\u2565\u2559\u2558\u2552\u2553\u256b\u256a\u2518\u250c\u2588\u2584\u258c\u2590\u2580\u03b1\u00df\u0393\u03c0\u03a3\u03c3\u00b5\u03c4\u03a6\u0398\u03a9\u03b4\u221e\u03c6\u03b5\u2229\u2261\u00b1\u2265\u2264\u2320\u2321\u00f7\u2248\u00b0\u2219\u00b7\u221a\u207f\u00b2\u25a0\u0020';

/** Length of the valid UTF-8 sequence at `i`, 0 if there is none. */
function utf8Len(b, i) {
  const c = b[i];
  let n = 0;
  if (c >= 0xc2 && c <= 0xdf) n = 2;
  else if (c >= 0xe0 && c <= 0xef) n = 3;
  else if (c >= 0xf0 && c <= 0xf4) n = 4;
  if (n === 0 || i + n > b.length) return 0;
  try {
    utf8.decode(b.subarray(i, i + n));
    return n;
  } catch {
    return 0;
  }
}

/** @param {Uint8Array} bytes @returns {string} */
export function decodeText(bytes) {
  try {
    return utf8.decode(bytes);
  } catch {
    let out = '';
    let i = 0;
    while (i < bytes.length) {
      let j = i;
      while (j < bytes.length && bytes[j] < 0x80) j++;
      if (j > i) out += utf8.decode(bytes.subarray(i, j));
      if (j >= bytes.length) break;
      const n = utf8Len(bytes, j);
      out += n ? utf8.decode(bytes.subarray(j, j + n)) : CP437_HIGH[bytes[j] - 0x80];
      i = j + (n || 1);
    }
    return out;
  }
}

/** Input event kinds (`[kind, a, b, c, d, mods]`, read by crates/engine/exec/src/rt/input.rs). */
export const EVENT_KEY = 1; // a pressed, b repeat, c key id (KEY_IDS), d character code; mods 1 shift 2 ctrl 4 alt
export const EVENT_BUTTON = 2; // a button (0 left, 1 right, 2 middle), b down, c x, d y (screen pixels)
export const EVENT_MOVE = 3; // a x, b y
export const EVENT_WHEEL = 4; // a direction (1 up, -1 down), b x, c y

/**
 * Turns wheel events into notches, as the window of a desktop program does: a mouse wheel
 * gives one per step, a touchpad one for each stretch of its many small movements, and
 * sideways scrolling none.
 */
export class WheelNotches {
  static UNITS = 120; // of `wheelDeltaY`, for a step of a mouse wheel
  /** The same units in a pixel, a line and a page of `deltaY`, where there is no `wheelDeltaY`. */
  static PER_DELTA = [1.2, 40, 120];
  sum = 0;

  /** The notches a wheel event completes: above 0 up, below 0 down. */
  take(e) {
    const up = e.wheelDeltaY ?? -e.deltaY * WheelNotches.PER_DELTA[e.deltaMode ?? 0];
    if (up * this.sum < 0) this.sum = 0; // turned round: what was left of the other way goes
    this.sum += up;
    const notches = Math.trunc(this.sum / WheelNotches.UNITS);
    this.sum -= notches * WheelNotches.UNITS;
    return notches;
  }
}

/** Event ring the page shares with worker.js (Int32Array): [0] events written, [1] events read, then RING slots of 6 ints. */
export const RING = 256;

/**
 * True when a running program can be suspended (WebAssembly JavaScript Promise Integration):
 * the worker then hears of keys by messages, which any page may send, from any host.
 */
export const CAN_SUSPEND = typeof WebAssembly.Suspending === 'function' && typeof WebAssembly.promising === 'function';

/**
 * The page's end of a program's live keyboard and mouse. The events reach the worker
 * through a SharedArrayBuffer ring where the page may have one (it is cross-origin
 * isolated), else as messages, which the worker gets when it can suspend the program.
 */
export class InputLink {
  ring = null;
  #worker;

  /** @param {Worker} worker a worker.js that has no program yet */
  constructor(worker) {
    this.#worker = worker;
    if (globalThis.crossOriginIsolated && typeof SharedArrayBuffer !== 'undefined') {
      const sab = new SharedArrayBuffer(4 * (2 + RING * 6));
      this.ring = new Int32Array(sab);
      worker.postMessage({ type: 'events', sab });
    } else if (CAN_SUSPEND) {
      worker.postMessage({ type: 'events' });
    } else {
      this.#worker = null;
    }
  }

  /** False when the browser has neither way: INPUT then reads the prepared answers only. */
  get live() {
    return this.#worker !== null;
  }

  /** @param {number[]} e an event (EVENT_*) */
  send(e) {
    if (!this.live) return;
    const ring = this.ring;
    if (!ring) {
      this.#worker.postMessage({ type: 'event', event: e });
      return;
    }
    const written = Atomics.load(ring, 0);
    if (written - Atomics.load(ring, 1) >= RING) return; // full: drop
    ring.set(e, 2 + (written % RING) * 6);
    Atomics.store(ring, 0, written + 1);
    Atomics.notify(ring, 0); // ends the worker's sleep
  }
}

const NAMED = {
  PageUp: 20, PageDown: 21, Home: 22, End: 23, ArrowLeft: 24, ArrowUp: 25, ArrowRight: 26, ArrowDown: 27,
  Insert: 28, Delete: 29, Pause: 36, Cancel: 37, Enter: 38, Escape: 39, Tab: 40, Backspace: 41,
};
const MODIFIER = { ControlLeft: 30, ControlRight: 31, ShiftLeft: 32, ShiftRight: 33, AltLeft: 34, AltRight: 35 };
const OTHER_VK = { CapsLock: 0x14, NumLock: 0x90, ScrollLock: 0x91, Meta: 0x5b, ContextMenu: 0x5d, PrintScreen: 0x2c };

/**
 * A KeyboardEvent as an EVENT_KEY event, or null for keys QBasic does not see.
 * @param {{key:string, code:string, repeat?:boolean, shiftKey?:boolean, ctrlKey?:boolean, altKey?:boolean}} e
 * @param {boolean} pressed
 */
export function keyEvent(e, pressed) {
  const mods = (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0);
  let id = -1;
  let ch = 0;
  if (e.code in MODIFIER) id = MODIFIER[e.code];
  else if (e.key in NAMED) id = NAMED[e.key];
  else if (/^F([1-9]|1[0-2])$/.test(e.key)) id = Number(e.key.slice(1));
  else if (e.key in OTHER_VK) { id = 50; ch = OTHER_VK[e.key]; }
  else if ([...e.key].length === 1) { id = 0; ch = e.key.codePointAt(0); }
  if (id < 0) return null;
  return [EVENT_KEY, pressed ? 1 : 0, e.repeat ? 1 : 0, id, ch, mods];
}

function nowMs() {
  return Date.now();
}

function monoMs() {
  return typeof performance !== 'undefined' ? performance.now() : Date.now();
}

const IS_WINDOW = typeof window !== 'undefined' && typeof document !== 'undefined';
/** A cell to Atomics.wait on, when this thread may block on one (null: busy wait). */
const SLEEP_CELL = (() => {
  if (IS_WINDOW || typeof SharedArrayBuffer === 'undefined' || typeof Atomics === 'undefined') return null;
  try {
    const cell = new Int32Array(new SharedArrayBuffer(4));
    Atomics.wait(cell, 0, 1, 0); // throws where blocking is not allowed
    return cell;
  } catch {
    return null;
  }
})();

// Blocks for `ms` where the platform allows it (workers, Node); returns at
// once on a page's main thread, which must never block. `wake`: a shared
// Int32Array whose cell 0 changing ends the wait early.
function defaultSleep(ms, wake) {
  if (IS_WINDOW || !(ms > 0)) return; // not `ms <= 0`: NaN would wait forever
  ms = Math.min(ms, 60000);
  if (wake && SLEEP_CELL) {
    Atomics.wait(wake, 0, Atomics.load(wake, 0), ms);
  } else if (SLEEP_CELL) {
    Atomics.wait(SLEEP_CELL, 0, 0, ms);
  } else {
    // no SharedArrayBuffer (a page that is not cross-origin isolated): busy wait
    const until = monoMs() + ms;
    while (monoMs() < until) { /* wait */ }
  }
}

/** Lets the messages that wait for this thread be handled, without the 4 ms a timer costs. */
function yieldTask() {
  return new Promise((resolve) => {
    const c = new MessageChannel();
    c.port1.onmessage = () => {
      c.port1.close();
      resolve();
    };
    c.port2.postMessage(0);
  });
}

/** A timer may be this late (ms): the rest of a wait is spent in yields. */
const TIMER_SLACK = 5;
/** A program that polls for input all the time hears of new events this often (ms). */
const POLL_YIELD = 4;

/** Waits up to `ms` (at most 20) with the thread free. */
function pause(ms) {
  if (ms <= TIMER_SLACK) return yieldTask();
  return new Promise((resolve) => { setTimeout(resolve, Math.min(ms - TIMER_SLACK, 20)); });
}

/**
 * Compiles qb_web.wasm once: streaming from a Response (or a promise of one) when the
 * platform can, else from the bytes. Pass the result to QBNex.load (or post it to a
 * worker) instead of compiling again.
 * @param {BufferSource|Response|Promise<Response>|WebAssembly.Module} source
 * @returns {Promise<WebAssembly.Module>}
 */
export async function compileWasm(source) {
  let s = await source;
  if (s instanceof WebAssembly.Module) return s;
  if (typeof Response !== 'undefined' && s instanceof Response) {
    if (!s.ok) throw new Error(`qb_web.wasm: HTTP ${s.status}`);
    if (typeof WebAssembly.compileStreaming === 'function') {
      try {
        return await WebAssembly.compileStreaming(s.clone());
      } catch {
        // a server that does not send application/wasm: compile the bytes instead
      }
    }
    s = await s.arrayBuffer();
  }
  return WebAssembly.compile(s);
}

/** Seconds of sound mixed ahead of the clock. */
const AUDIO_AHEAD = 0.25;
/** Longest tail of sound mixed after the program ends. */
const AUDIO_TAIL = 30;

/** Seconds of sound waiting in the page: over MAX the program's sound is left out until MIN. */
const SOUND_WAITING_MAX = 0.6;
const SOUND_WAITING_MIN = 0.1;

/**
 * Plays the chunks of onAudio one after the other on an AudioContext.
 *
 * The program's sound comes as fast as its clock runs. While the context is suspended (no
 * click on the page yet) and after a computation that let no sound out, more waits than was
 * mixed ahead, and played in full, every later sound would come that much too late. So what
 * is too late is left out. The tail comes at once, all of it still to be heard.
 */
export class SoundOut {
  constructor(context) {
    this.context = context;
    this.playing = new Set(); // started and not at its end yet
    this.restart();
  }

  /** For a new run: what waits of the last one is not played. */
  restart() {
    for (const src of this.playing) src.stop();
    this.playing.clear();
    this.at = 0;
    this.late = false;
  }

  play(pcm, rate, tail) {
    const waiting = this.at - this.context.currentTime;
    if (waiting > SOUND_WAITING_MAX) this.late = true;
    else if (waiting < SOUND_WAITING_MIN) this.late = false;
    if (this.late && !tail) return;
    const n = pcm.length / 2;
    const buf = this.context.createBuffer(2, n, rate);
    const l = buf.getChannelData(0);
    const r = buf.getChannelData(1);
    for (let i = 0; i < n; i++) {
      l[i] = pcm[2 * i];
      r[i] = pcm[2 * i + 1];
    }
    const src = this.context.createBufferSource();
    src.buffer = buf;
    src.connect(this.context.destination);
    this.at = Math.max(this.at, this.context.currentTime + 0.05);
    src.onended = () => this.playing.delete(src);
    this.playing.add(src);
    src.start(this.at);
    this.at += n / rate;
  }
}

export class QBNex {
  constructor(module, hooks) {
    this.module = module;
    this.hooks = hooks;
    this.x = null;
    this.stdoutPos = 0; // console bytes stdoutNew has handed out in this run
  }

  /**
   * @param {BufferSource|Response|Promise<Response>|WebAssembly.Module} source the .wasm
   * @param {object} hooks see the top of this file
   */
  static async load(source, hooks = {}) {
    const module = await compileWasm(source);
    const qb = new QBNex(module, hooks);
    qb.instantiate();
    return qb;
  }

  /** New instance with the page's imports (fresh runtime state). */
  instantiate() {
    const { module, hooks } = this;
    const self = this;
    const tick = hooks.onTick
      ? () => { self.pumpAudio(false); hooks.onTick(); }
      : () => self.pumpAudio(false);
    const qbnex = {
      qb_web_now_ms: () => { tick(); return nowMs(); },
      qb_web_monotonic_ms: () => { tick(); return monoMs(); },
      qb_web_sleep_ms: (ms) => {
        // long waits in slices, so sound keeps flowing
        const until = monoMs() + ms;
        for (;;) {
          tick();
          const left = until - monoMs();
          if (left <= 0) break;
          if (hooks.onSleep) {
            hooks.onSleep(left); // a custom sleep decides itself
            break;
          }
          defaultSleep(Math.min(left, 20), hooks.wake);
        }
      },
      qb_web_present: () => {
        tick();
        if (hooks.onFrame) {
          const f = self.frame(0);
          if (f) hooks.onFrame(f);
        }
        if (hooks.onPresent) hooks.onPresent();
      },
      qb_web_poll_event: (ptr) => {
        tick();
        return self.takeEvent(ptr);
      },
      qb_web_interactive: () => (hooks.interactive ? 1 : 0),
    };
    if (hooks.suspend) Object.assign(qbnex, this.suspending(tick));
    // Every other import is a host service the browser build does not have:
    // calling one stops the program with a clear message instead of a link error.
    const imports = { qbnex };
    for (const imp of WebAssembly.Module.imports(module)) {
      if (imp.module === 'qbnex' && imp.name in qbnex) continue;
      if (imp.kind !== 'function') throw new Error(`qb_web.wasm needs ${imp.module}.${imp.name} (${imp.kind})`);
      imports[imp.module] ||= {};
      imports[imp.module][imp.name] = () => {
        throw new Error(`unsupported in the browser build: ${imp.module}.${imp.name}`);
      };
    }
    this.x = new WebAssembly.Instance(module, imports).exports;
    this.audio = null;
  }

  /** Writes the next input event to `ptr`; 0 when there is none. */
  takeEvent(ptr) {
    const e = this.hooks.pollEvent ? this.hooks.pollEvent() : null;
    if (!e) return 0;
    new Int32Array(this.x.memory.buffer, ptr, 6).set(e.slice(0, 6));
    return 1;
  }

  /** The imports a program waits in, for hooks.suspend: they give the thread back meanwhile. */
  suspending(tick) {
    let yielded = monoMs();
    const sleep = async (ms) => {
      const until = monoMs() + ms;
      for (;;) {
        tick();
        const left = until - monoMs();
        if (!(left > 0)) break; // not `left <= 0`: NaN would wait forever
        await pause(left);
        yielded = monoMs();
      }
    };
    const poll = async (ptr) => {
      tick();
      if (monoMs() - yielded >= POLL_YIELD) {
        await yieldTask();
        yielded = monoMs();
      }
      return this.takeEvent(ptr);
    };
    return {
      qb_web_sleep_ms: new WebAssembly.Suspending(sleep),
      qb_web_poll_event: new WebAssembly.Suspending(poll),
    };
  }

  /**
   * Mixes the program's sound up to the clock (plus AUDIO_AHEAD) and hands
   * it to hooks.onAudio. `tail`: after the run, mix until the sound ends.
   */
  pumpAudio(tail) {
    if (!this.hooks.onAudio || !this.x || !this.x.qb_web_audio) return;
    const chunk = 2048;
    const take = (frames) => {
      const rate = this.x.qb_web_audio(frames);
      if (!rate) return null;
      const pcm = new Float32Array(this.buf(frames * 8).buffer);
      return { rate, pcm };
    };
    if (!this.audio) {
      const first = take(chunk);
      if (!first) return;
      this.audio = { rate: first.rate, start: monoMs(), done: chunk };
      this.hooks.onAudio(first.pcm, first.rate, tail);
    }
    const a = this.audio;
    const limit = tail ? a.done + AUDIO_TAIL * a.rate : ((monoMs() - a.start) / 1000 + AUDIO_AHEAD) * a.rate;
    while (a.done < limit) {
      const c = take(chunk);
      if (!c) return;
      a.done += chunk;
      if (tail && c.pcm.every((v) => v === 0)) return;
      this.hooks.onAudio(c.pcm, c.rate, tail);
    }
  }

  /** Bytes of the result buffer (copy). */
  buf(len) {
    return new Uint8Array(this.x.memory.buffer, this.x.qb_web_buf(), len).slice();
  }

  text(kind) {
    return decodeText(this.buf(this.x.qb_web_text(kind)));
  }

  /** @param {0|1} which 0 = frame of the last _DISPLAY, 1 = final screen */
  frame(which) {
    // 0 no screen, 2 the same as the frame sent last
    if (this.x.qb_web_frame(which) !== 1) return null;
    const width = this.x.qb_web_frame_width();
    const height = this.x.qb_web_frame_height();
    const rgba = new Uint8ClampedArray(this.buf(width * height * 4).buffer);
    return { width, height, rgba };
  }

  /**
   * Console output written since the last call in this run (call from onFrame or onPresent
   * for a live console; append it). Only the new bytes cross over, so a long run that polls
   * often does not copy and decode its whole output again each time.
   */
  stdoutNew() {
    const n = this.x.qb_web_poll_stdout(this.stdoutPos);
    this.stdoutPos += n;
    return n ? decodeText(this.buf(n)) : '';
  }

  put(bytes) {
    const p = this.x.qb_web_alloc(bytes.length);
    new Uint8Array(this.x.memory.buffer, p, bytes.length).set(bytes);
    return p;
  }

  /** Calls `f(ptr, len)` with `bytes` in wasm memory, then frees them. */
  withBytes(bytes, f) {
    const p = this.put(bytes);
    try {
      return f(p, bytes.length);
    } finally {
      this.x.qb_web_free(p, bytes.length);
    }
  }

  /**
   * Puts a file into this run's file system (before the run: QBNex.run does it for
   * `files`). A path ending with / makes an empty folder. False when the file system
   * does not take the name.
   * @param {string} path @param {Uint8Array} data
   */
  fsPut(path, data = new Uint8Array(0)) {
    const p = new TextEncoder().encode(path);
    if (!(data instanceof Uint8Array)) data = new Uint8Array(data);
    return this.withBytes(p, (pp, pl) => this.withBytes(data, (dp, dl) => this.x.qb_web_fs_put(pp, pl, dp, dl))) === 0;
  }

  /** Paths written, made, renamed or removed since the last call (a folder ends with /). */
  fsChanged() {
    const n = this.x.qb_web_fs_changed();
    if (!n) return [];
    return new TextDecoder().decode(this.buf(n)).split('\n');
  }

  /** A file's bytes; an empty array for a folder path (ending with /) that exists; null when it is not there. */
  fsGet(path) {
    const n = this.withBytes(new TextEncoder().encode(path), (p, l) => this.x.qb_web_fs_get(p, l));
    return n < 0 ? null : this.buf(n);
  }

  /** What changed since the last call, as [{ path, data }] (data null: removed). */
  fsChanges() {
    return this.fsChanged().map((path) => ({ path, data: this.fsGet(path) }));
  }

  /**
   * Runs a program to its end; the thread is busy until then.
   * @param {string} qir program text (`qb --ir`)
   * @param {string} stdin text INPUT and LINE INPUT read (lines end with \n)
   * @param {{files?: {path: string, data: Uint8Array}[]}} options
   */
  run(qir, stdin = '', options = {}) {
    try {
      const args = this.prepare(qir, stdin, options);
      let status;
      try {
        status = this.x.qb_web_run(...args);
      } finally {
        this.release(args);
      }
      return this.outcome(status);
    } catch (e) {
      return trapped(e);
    }
  }

  /**
   * Like run, but the thread is free whenever the program waits (hooks.suspend).
   * @returns {Promise<object>} what run returns
   */
  async runAsync(qir, stdin = '', options = {}) {
    try {
      const args = this.prepare(qir, stdin, options);
      let status;
      try {
        status = await WebAssembly.promising(this.x.qb_web_run)(...args);
      } finally {
        this.release(args);
      }
      return this.outcome(status);
    } catch (e) {
      return trapped(e);
    }
  }

  /** A fresh instance with the files in place; returns the arguments of qb_web_run. */
  prepare(qir, stdin, options) {
    if (this.used) this.instantiate();
    this.used = true;
    this.stdoutPos = 0;
    for (const f of options.files || []) this.fsPut(f.path, f.data);
    const enc = new TextEncoder();
    const src = enc.encode(qir);
    // UTF-8, as a terminal sends it (the low byte of each UTF-16 unit turned Thai into control codes)
    const inp = enc.encode(stdin);
    return [this.put(src), src.length, this.put(inp), inp.length];
  }

  release([src, srcLen, inp, inpLen]) {
    try {
      this.x.qb_web_free(src, srcLen);
      this.x.qb_web_free(inp, inpLen);
    } catch { /* instance trapped */ }
  }

  outcome(status) {
    this.pumpAudio(true);
    return {
      status,
      exitCode: this.x.qb_web_exit_code(),
      error: this.x.qb_web_error(),
      line: this.x.qb_web_error_line(),
      message: this.text(1),
      stdout: this.text(0),
      screenText: this.text(2),
      frame: this.frame(1),
    };
  }
}

/**
 * A run that ended in a trap (e.g. an unsupported import, a VM abort, or files that do not
 * fit in its memory): the instance state
 * is gone, and with it the console text (null: what was streamed so far is all there is).
 */
function trapped(e) {
  return { status: 3, exitCode: 0, error: 0, line: 0, message: String(e && e.message || e), stdout: null, screenText: '', frame: null };
}

export default QBNex;
