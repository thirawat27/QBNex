// Headless tests of the browser build: node crates/web/tests/run.mjs [qb_web.wasm]
// (default: target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm, else .../release/).
// Exit code 1 on failure.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { SoundOut, QBNex, compileWasm, EVENT_KEY, EVENT_BUTTON, EVENT_MOVE, EVENT_WHEEL } from '../www/qbnex.js';
import { normalizeBundle, loadBundle, mergeSaved, applyChanges, pathKey, decodeBase64, MemoryStore, IdbStore, wasmModule, QBNexPlayer, QBNexPlayerElement } from '../www/player.js';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../../..');
const builds = ['wasm-release', 'release'].map((p) => join(root, `target/wasm/wasm32-unknown-unknown/${p}/qb_web.wasm`));
const wasmPath = process.argv[2] || builds.find((p) => existsSync(p)) || builds[0];
const fixture = (n) => readFileSync(join(here, 'fixtures', n + '.qir'), 'utf8');

let frames = 0;
const qb = await QBNex.load(readFileSync(wasmPath), { onFrame: () => frames++ });

let failed = 0;
let passed = 0;
function check(name, cond, detail) {
  if (cond) {
    passed++;
  } else {
    failed++;
    console.log(`FAIL ${name}${detail === undefined ? '' : ': ' + JSON.stringify(detail)}`);
  }
}

/** RGB at pixel (x, y) of a frame. */
function px(f, x, y) {
  const i = 4 * (y * f.width + x);
  return [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]];
}
const same = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);
const lines = (r) => r.screenText.split('\n');

// PRINT draws on the SCREEN 0 page (80x25 text, 8x16 font).
{
  const r = qb.run(fixture('hello'));
  check('hello status', r.status === 0, r);
  check('hello text', r.screenText === 'Hello, QBNex\n 1  2  3\ndone\n', r.screenText);
  check('hello frame size', r.frame && r.frame.width === 640 && r.frame.height === 400, r.frame && [r.frame.width, r.frame.height]);
  check('hello white on black', same(px(r.frame, 0, 0), [0, 0, 0]));
}

// CLS / COLOR / LOCATE / CSRLIN / POS
{
  const r = qb.run(fixture('console'));
  const l = lines(r);
  check('console status', r.status === 0, r);
  check('console locate', l[4] === '         Yellow on blue', l[4]);
  check('console csrlin', l[6] === 'row 6', l[6]);
  check('console pos', l[7] === ' 1', l[7]);
  // cell (row 5, column 10) has a blue background, and some yellow glyph pixels
  const f = r.frame;
  check('console background', same(px(f, 9 * 8, 4 * 16), [0, 0, 170]), px(f, 9 * 8, 4 * 16));
  let yellow = false;
  for (let y = 0; y < 16; y++) for (let x = 0; x < 8; x++) if (same(px(f, 9 * 8 + x, 4 * 16 + y), [255, 255, 85])) yellow = true;
  check('console foreground', yellow);
  check('console row 7 default colors', same(px(f, 0, 6 * 16), [0, 0, 0]));
}

// INPUT / LINE INPUT read the stdin text and echo it on the screen
{
  const r = qb.run(fixture('input'), 'Ann\n3,4\nhello world\n');
  const l = lines(r);
  check('input status', r.status === 0, r);
  check('input prompt+echo', l[0] === 'Name? Ann', l[0]);
  check('input greeting', l[1] === 'Hi Ann', l[1]);
  check('input numbers', l[2] === '? 3,4' && l[3] === ' 7', l.slice(2, 4));
  check('input line', l[4] === 'hello world' && l[5] === '[hello world]', l.slice(4, 6));
}

// INPUT past the end of the given text: QBasic error 62 (input past end)
{
  const r = qb.run(fixture('input'), 'Bob\n');
  check('input eof status', r.status === 1 && r.error === 62, r);
}

// SCREEN 13 framebuffer: 320x200, VGA palette
{
  const r = qb.run(fixture('screen13'));
  const f = r.frame;
  check('screen13 status', r.status === 0, r);
  check('screen13 size', f && f.width === 320 && f.height === 200, f && [f.width, f.height]);
  check('screen13 pset', same(px(f, 10, 10), [170, 0, 0]), px(f, 10, 10));
  check('screen13 box', same(px(f, 30, 25), [85, 85, 255]), px(f, 30, 25));
  check('screen13 line', same(px(f, 0, 199), [255, 255, 255]) && same(px(f, 319, 199), [255, 255, 255]), px(f, 0, 199));
  check('screen13 circle', same(px(f, 210, 100), [0, 170, 0]), px(f, 210, 100));
  check('screen13 background', same(px(f, 300, 5), [0, 0, 0]), px(f, 300, 5));
  check('screen13 no text', r.screenText === '');
}

// _DRAW3D: a lit cube, drawn by the processor, over the 32-bit screen
{
  const r = qb.run(fixture('scene3d'));
  const f = r.frame;
  check('scene3d status', r.status === 0, r);
  check('scene3d cube', f && same(px(f, 32, 32), [255, 0, 0]), f && px(f, 32, 32));
  check('scene3d edges', f && same(px(f, 17, 32), [255, 0, 0]) && same(px(f, 14, 32), [0, 0, 255]), f && [px(f, 17, 32), px(f, 14, 32)]);
}

// TIMER and _DELAY use the page's clock
{
  const r = qb.run(fixture('timer'));
  const l = lines(r);
  check('timer status', r.status === 0, r);
  check('timer delay', l[0] === 'timer ok', l[0]);
  check('timer range', l[1] === 'range ok', l[1]);
}

// a file written with no error handler needed (this program trapped error 75 before the
// browser build had a file system)
{
  const r = qb.run(fixture('unsupported'));
  const l = lines(r).filter((s) => s);
  check('file write status', r.status === 0, r);
  check('file write no error', l.length === 1 && l[0] === 'end', l);
  check('file write content', new TextDecoder().decode(qb.fsGet('web_test.txt')) === 'x\r\n', qb.fsGet('web_test.txt'));
}

// keyboard and mouse events from the page: INKEY$, _MOUSEINPUT/_MOUSEX/_MOUSEY/_MOUSEBUTTON,
// and LINE INPUT typed live once the stdin text is used up
{
  const key = (ch) => [[EVENT_KEY, 1, 0, 0, ch.codePointAt(0), 0], [EVENT_KEY, 0, 0, 0, ch.codePointAt(0), 0]];
  const enter = [[EVENT_KEY, 1, 0, 38, 0, 0], [EVENT_KEY, 0, 0, 38, 0, 0]];
  const events = [
    ...key('x'), ...key('y'), ...key('z'),
    [EVENT_MOVE, 100, 50, 0, 0, 0], [EVENT_BUTTON, 0, 1, 100, 50, 0],
    ...key('B'), ...key('o'), ...key('x'),
    [EVENT_KEY, 1, 0, 41, 0, 0], [EVENT_KEY, 0, 0, 41, 0, 0], // Backspace
    ...key('b'), ...enter,
  ];
  const q = await QBNex.load(readFileSync(wasmPath), { interactive: true, pollEvent: () => events.shift() || null });
  const r = q.run(fixture('keys'));
  const l = lines(r);
  check('keys status', r.status === 0, r);
  check('keys inkey', l[1] === 'keys:xyz', l[1]);
  check('keys mouse', /^mouse +\d+ +\d+ -1$/.test(l[2]), l[2]);
  check('keys typed line', l[3] === 'name? Bob' && l[4] === '[Bob]', l.slice(3, 5));
  check('keys all events used', events.length === 0, events.length);
}

// a program with a console only shows what is typed there: Backspace takes a character
// back (the player shows `\b \b` as a terminal does), Enter ends the line
{
  const press = (scan, u = 0) => [[EVENT_KEY, 1, 0, scan, u, 0], [EVENT_KEY, 0, 0, scan, u, 0]];
  const type = (s) => [...s].flatMap((c) => press(0, c.charCodeAt(0)));
  const events = [...type('Box'), ...press(41), ...type('b'), ...press(38), ...type('hi'), ...press(38)];
  const q = await QBNex.load(readFileSync(wasmPath), { interactive: true, pollEvent: () => events.shift() || null });
  const r = q.run(fixture('typed'));
  check('console typed', r.status === 0 && r.stdout === 'name? Box\b \bb\nword: hi\n[Bob|hi]\n', r.stdout);
}

// SOUND and PLAY reach the page as PCM (WebAudio plays it in index.html)
{
  let frames = 0;
  let peak = 0;
  let rate = 0;
  const q = await QBNex.load(readFileSync(wasmPath), {
    onAudio(pcm, r) {
      rate = r;
      frames += pcm.length / 2;
      for (const v of pcm) peak = Math.max(peak, Math.abs(v));
    },
  });
  const r = q.run(fixture('sound'));
  check('sound status', r.status === 0 && r.screenText.startsWith('sound queued'), r);
  check('sound rate', rate === 44100, rate);
  check('sound length', frames >= 0.5 * 44100, frames);
  check('sound not silent', peak > 0.05, peak);
}

// _SNDOPEN reads the program's files, also with "STREAM", which has no thread here
{
  let peak = 0;
  const q = await QBNex.load(readFileSync(wasmPath), {
    onAudio(pcm) { for (const v of pcm) peak = Math.max(peak, Math.abs(v)); },
  });
  const r = q.run(fixture('soundfile'));
  check('sound file', r.status === 0 && lines(r)[0] === 'open-1 -1  .5  .5' && lines(r)[1] === 'missing-1', lines(r).slice(0, 2));
  check('sound file not silent', peak > 0.2, peak);
}

// sound that waited while the page could not play it does not make every later one late
{
  const context = {
    currentTime: 0,
    destination: null,
    starts: [],
    stops: 0,
    createBuffer: (channels, n) => ({ getChannelData: () => new Float32Array(n) }),
    createBufferSource: () => ({ connect() {}, start: (at) => context.starts.push(at), stop: () => context.stops++ }),
  };
  const sound = new SoundOut(context);
  const chunk = new Float32Array(2 * 2205); // 0.05 seconds
  const live = (seconds, clock) => {
    for (let i = 0; i < Math.round(seconds / 0.05); i++) {
      sound.play(chunk, 44100, false);
      if (clock) context.currentTime += 0.05;
    }
  };
  const waiting = () => sound.at - context.currentTime;
  live(0.25, false); // what is mixed ahead
  live(5, true);
  check('sound live', context.starts.length === 105 && waiting() < 0.35, [context.starts.length, waiting()]);
  live(20, false); // suspended: the program's clock runs, the page's does not
  check('sound suspended', waiting() < 0.7, waiting());
  live(5, true);
  check('sound goes on', waiting() < 0.35 && context.starts.length > 180, [waiting(), context.starts.length]);
  const played = context.starts.length;
  for (let i = 0; i < 100; i++) sound.play(chunk, 44100, true); // the end of a melody, all at once
  check('sound tail complete', context.starts.length === played + 100 && waiting() > 5, waiting());
  sound.playing.values().next().value.onended(); // one is at its end
  const left = sound.playing.size;
  sound.restart(); // the rest of the melody is not mixed with the next run
  check('sound restart stops the last run', left > 100 && context.stops === left && sound.playing.size === 0, [left, context.stops]);
  live(0.1, true);
  check('sound restart', waiting() < 0.2, waiting());
}

// the demo page's examples
{
  const ex = (n) => readFileSync(join(here, '../www/examples', n + '.qir'), 'utf8');
  const h = qb.run(ex('hello'));
  check('example hello', h.status === 0 && h.screenText.startsWith('Hello from QBNex in your browser!'), h);
  let shown = 0;
  let sent = false;
  const g = await QBNex.load(readFileSync(wasmPath), {
    onFrame: () => shown++,
    pollEvent: () => (shown >= 3 && !sent ? ((sent = true), [EVENT_KEY, 1, 0, 0, 32, 0]) : null),
  });
  const gr = g.run(ex('graphics'));
  const f = gr.frame;
  let lit = 0;
  for (let i = 0; f && i < f.rgba.length; i += 4) if (f.rgba[i] | f.rgba[i + 1] | f.rgba[i + 2]) lit++;
  check('example graphics', gr.status === 0 && f && f.width === 320 && f.height === 200 && lit > 500 && shown >= 3, [gr.status, shown, lit]);
  const answers = Array.from({ length: 100 }, (_, i) => `${i + 1}\n`).join('');
  const gu = qb.run(ex('guess'), answers);
  check('example guess', gu.status === 0 && /Got it in +\d+ +tries!/.test(gu.screenText), gu.screenText.slice(-200));
}

// a broken program reports a load error
{
  const r = qb.run('QIR 1\nfunc main\nbogus\nendfunc\n');
  check('load error', r.status === 2 && r.message.length > 0, r);
}

// files that cannot be put into the instance end the run, not the worker
{
  const r = qb.run(fixture('hello'), '', { files: [undefined] });
  check('files that do not load', r.status === 3 && r.message.length > 0, r.message);
}

// a fresh instance per run: the screen of the previous program is gone
{
  const r = qb.run(fixture('hello'));
  check('fresh instance', r.screenText.startsWith('Hello, QBNex'), r.screenText);
}

// UTF-8 in and out; a byte that is not UTF-8 is a code page 437 character
{
  const r = qb.run(fixture('utf8'), 'กขค\n');
  check('utf8 text', r.status === 0 && r.stdout === 'สวัสดี กขค ╔═ 9 \n', r.stdout);
}

// --- file system ----------------------------------------------------------------------

const text = (b) => (b === null ? null : new TextDecoder().decode(b));
const bytesOf = (s) => new TextEncoder().encode(s);

// OPEN/PRINT #/WRITE #/APPEND/INPUT #/LINE INPUT #/EOF/LOF, BINARY and RANDOM GET/PUT/SEEK,
// MKDIR/CHDIR/RMDIR/_CWD$, _FILEEXISTS/_DIREXISTS, NAME, KILL, FILES, and the error numbers:
// the same output as the program gives on Windows (files.exe run in a folder holding data\seed.txt)
{
  const desktop = [
    'seed: hello seed 12 ', 'line: one', 'line: "two",3', 'line: four', 'input: one two 3 ',
    'binary: CD 8  5 ', 'random:  20 r2   18 ', 'cwd ends: saves', 'exists: -1 -1  0  0 ',
    'renamed:  0 -1 ', 'killed:  0 ', 'open missing 53 ', 'open no folder 76 ', 'kill missing 53 ',
    'mkdir twice 75 ', 'rmdir full 75 ', 'chdir missing 76 ', 'name taken 58 ', 'name missing 53 ',
    'open folder 70 ', 'bad number 52 ', 'already open 55 ', 'past end 62 ', 'cleaned:  0 ', 'files:',
  ];
  const r = qb.run(fixture('files'), '', { files: [{ path: 'data/seed.txt', data: bytesOf('hello seed\r\n') }] });
  const out = r.stdout.replace(/\r\n/g, '\n').split('\n');
  check('fs status', r.status === 0, r);
  for (let i = 0; i < desktop.length; i++) check(`fs line ${i + 1}`, out[i] === desktop[i], [out[i], desktop[i]]);
  // FILES: the current folder, the matches in 8.3 columns, the free bytes
  const files = out.slice(desktop.length);
  check('fs FILES', files[0] === '/' && files[1] === 'OUT     .TXT      ' && /^ \d+ Bytes free$/.test(files[2]) && files[4] === 'done', files);
  // what the program left behind, and what it changed
  check('fs written file', text(qb.fsGet('out.txt')) === 'one\r\n"two",3\r\nfour\r\n', text(qb.fsGet('out.txt')));
  check('fs record file', qb.fsGet('R.DAT')?.length === 18, qb.fsGet('R.DAT'));
  const changed = qb.fsChanged();
  check('fs changed', JSON.stringify(changed) === JSON.stringify(['b.bin', 'c.bin', 'out.txt', 'r.dat', 'saves/', 'saves/game.sav']), changed);
  check('fs removed are gone', qb.fsGet('c.bin') === null && qb.fsGet('saves/') === null && qb.fsGet('data/') !== null, null);
  check('fs changed once', qb.fsChanged().length === 0);
  check('fs seeded file unchanged', text(qb.fsGet('Data/Seed.txt')) === 'hello seed\r\n');
}

// a name the file system does not take; an empty folder
{
  qb.run(fixture('hello'), '', { files: [{ path: 'empty/', data: new Uint8Array(0) }] });
  check('fsPut bad name', qb.fsPut('a*b.txt', bytesOf('x')) === false);
  check('fsPut folder', qb.fsGet('empty/') !== null && qb.fsGet('empty') === null);
}

// files are saved while the program runs (the worker does it from onTick)
{
  let early = null;
  let q = null;
  q = await QBNex.load(readFileSync(wasmPath), {
    onTick() {
      if (!early) {
        const c = q.fsChanges();
        if (c.length) early = c;
      }
    },
  });
  const r = q.run(fixture('midsave'));
  check('midsave status', r.status === 0, r);
  check('midsave saved during the run', early && early.length === 1 && early[0].path === 'early.txt' && text(early[0].data) === 'written before the end\r\n', early);
  check('midsave nothing left at the end', q.fsChanged().length === 0);
}

// player.js: bundle, kept files, and a program that counts its runs in a file
{
  const bundle = normalizeBundle({
    format: 1, qbnex: '2.x.x', title: 'Counter', program: 'counter.qir',
    files: [{ path: 'DATA/SEED.TXT', data: btoa('hello') }], persist: 'counter', extra: 'ignored',
  }, 'https://example.test/games/counter/');
  check('bundle program url', bundle.programUrl === 'https://example.test/games/counter/counter.qir', bundle.programUrl);
  check('bundle defaults', bundle.screen.scale === 'auto' && bundle.screen.smooth === false && bundle.input.stdin === '', bundle);
  const fakeFetch = async (u) => ({ ok: u.endsWith('counter.qir'), status: 404, text: async () => fixture('counter'), arrayBuffer: async () => new ArrayBuffer(0) });
  const program = await loadBundle(bundle, fakeFetch);
  check('bundle loaded', program.files.length === 1 && text(program.files[0].data) === 'hello');
  const store = new MemoryStore();
  const results = [];
  for (let run = 1; run <= 3; run++) {
    const saved = await store.load(bundle.persist);
    const r = qb.run(program.qir, '', { files: mergeSaved(program.files, saved) });
    await store.save(bundle.persist, qb.fsChanges());
    results.push(r.stdout.replace(/\r\n/g, '\n').trim());
  }
  check('persist run 1', results[0] === 'seed here\ncount 1', results[0]);
  check('persist run 2', results[1] === 'seed here\ncount 2', results[1]);
  // run 2 killed the bundle's file: it stays killed
  check('persist run 3', results[2] === 'seed gone\ncount 3', results[2]);
  const kept = await store.load('counter');
  check('persist kept', text(kept.get('count.txt').data) === ' 3 \r\n' && kept.get('data/seed.txt').data === null, [...kept.keys()]);
  check('persist other key empty', (await store.load('other')).size === 0);
}

// bundle checks, inline (single-file) programs, path keys, merging
{
  const throws = (f) => { try { f(); return false; } catch { return true; } };
  check('bundle no program', throws(() => normalizeBundle({ format: 1, files: [] }, '')));
  check('bundle newer format', throws(() => normalizeBundle({ format: 2, program: 'p.qir' }, '')));
  check('bundle file without data', throws(() => normalizeBundle({ program: 'p.qir', files: [{ path: 'a' }] }, '')));
  const inline = normalizeBundle({ format: 1, program: 'p.qir', qir: 'QIR 1', files: [{ path: 'a.txt', data: btoa('A') }], persist: null }, '');
  check('bundle inline', inline.qir === 'QIR 1' && inline.programUrl === null && inline.persist === null);
  check('bundle inline object', normalizeBundle({ program: { qir: 'QIR 1' } }, '').qir === 'QIR 1');
  check('base64', text(decodeBase64('aGVs\nbG8=')) === 'hello');
  check('path keys', pathKey('.\\Data\\Level1.DAT') === 'data/level1.dat' && pathKey('/Saves//') === 'saves/');
  const saved = applyChanges(new Map(), [
    { path: 'LEVEL/', data: null }, { path: 'new.txt', data: bytesOf('n') }, { path: 'Readme.txt', data: bytesOf('R2') },
  ]);
  const merged = mergeSaved([
    { path: 'readme.txt', data: bytesOf('R1') }, { path: 'level/1.dat', data: bytesOf('1') }, { path: 'keep.txt', data: bytesOf('k') },
  ], saved);
  const m = Object.fromEntries(merged.map((f) => [f.path, text(f.data)]));
  check('merge', JSON.stringify(m) === JSON.stringify({ 'Readme.txt': 'R2', 'keep.txt': 'k', 'new.txt': 'n' }), m);
}

// a compiled module is used as it is (the page compiles qb_web.wasm once and hands it on)
{
  const mod = await compileWasm(readFileSync(wasmPath));
  check('compile once', (await compileWasm(mod)) === mod);
  const q = await QBNex.load(mod);
  check('load from module', q.run(fixture('hello')).status === 0);
}

// a failed load is not kept: "Try again" loads anew
{
  const rejects = (p) => p.then(() => false, () => true);
  check('wasm failure', await rejects(wasmModule(new Uint8Array([1, 2, 3]))));
  check('wasm retry', (await wasmModule(readFileSync(wasmPath))) instanceof WebAssembly.Module);
  let opens = 0;
  const idb = {
    open() {
      const rq = { error: new Error('blocked'), result: 'db' };
      const ok = ++opens > 1;
      queueMicrotask(() => (ok ? rq.onsuccess() : rq.onerror()));
      return rq;
    },
  };
  const store = new IdbStore('t', idb);
  check('idb failure', await rejects(store.open()));
  check('idb retry', (await store.open().catch(() => null)) === 'db' && opens === 2, opens);
}

// a frame that shows the same screen is not sent again
{
  let presents = 0;
  let shown = 0;
  let sent = 0;
  const q = await QBNex.load(readFileSync(wasmPath), {
    onFrame: () => shown++,
    onPresent: () => presents++,
    onSleep() {},
    // a key only after many presents: the program waits in its INKEY$ loop meanwhile
    pollEvent: () => (presents >= 50 && sent < 1 ? (sent++, [EVENT_KEY, 1, 0, 0, 32, 0]) : null),
  });
  const r = q.run(fixture('idle'));
  check('frames sent once', r.status === 0 && presents >= 50 && shown <= 2, [presents, shown]);
}

// console text polled during the run comes in pieces that add up to the output, each
// handed out once
{
  const pieces = [];
  let q = null;
  q = await QBNex.load(readFileSync(wasmPath), {
    onTick() {
      const t = q.stdoutNew();
      if (t) pieces.push(t);
    },
  });
  const r = q.run(fixture('stream'));
  const live = pieces.join('');
  check('stdout pieces', r.status === 0 && pieces.length >= 2, pieces);
  check('stdout pieces add up', live.length > 0 && r.stdout.startsWith(live) && live.includes('line 2'), [live, r.stdout]);
  check('stdout utf8 whole', r.stdout.includes('สวัสดี') && !live.includes('�'), r.stdout);
}

// --- the player on a page (a stand-in for the few DOM parts it uses) --------------------

class El extends EventTarget {
  constructor(tag = 'div') {
    super();
    Object.assign(this, { tag, hidden: false, text: '', kids: [], attrs: {}, captured: [], width: 640, height: 400 });
    this.style = { setProperty() {} };
    this.classList = { toggle() {} };
    this.found = new Map();
    this.parentElement = { clientWidth: 640, clientHeight: 400 };
  }
  get textContent() { return this.text + this.kids.map((k) => k.textContent ?? k).join(''); }
  set textContent(t) { this.text = String(t); this.kids = []; }
  set innerHTML(_) { this.found.clear(); }
  attachShadow() { return (this.shadowRoot = new El('root')); }
  querySelector(q) {
    if (!this.found.has(q)) this.found.set(q, new El(q));
    return this.found.get(q);
  }
  append(...k) { this.kids.push(...k); }
  replaceChildren(...k) { this.kids = k; }
  hasAttribute(n) { return n in this.attrs; }
  getAttribute(n) { return this.attrs[n] ?? null; }
  getContext() { return { putImageData() {} }; }
  getBoundingClientRect() { return { left: 0, top: 0, width: 640, height: 400 }; }
  setPointerCapture(id) { this.captured.push(id); }
  focus() { El.focused = this; }
}
const workers = [];
globalThis.Worker = class { constructor() { workers.push(this); } postMessage() {} terminate() { this.ended = true; } };
globalThis.crossOriginIsolated = true;
globalThis.document = { createElement: (t) => new El(t), baseURI: 'https://example.test/', title: '' };

/** A player whose program runs (in no worker), and what a page can do to it. */
async function onPage(qir, store = new MemoryStore()) {
  const host = new El('host');
  const p = new QBNexPlayer(host, { store });
  p.program = { qir, files: [] };
  p.bundle = normalizeBundle({ program: { qir }, persist: 'p' }, '');
  await p.start();
  const fire = (el, type, props = {}) => {
    const e = Object.assign(new Event(type, { cancelable: true }), props);
    el.dispatchEvent(e);
    return e;
  };
  /** The input events the program has got since the last call. */
  let read = 0;
  const got = () => {
    const out = [];
    for (; read < p.input.ring[0]; read++) out.push([...p.input.ring.subarray(2 + read * 6, 8 + read * 6)]);
    return out;
  };
  return { host, p, fire, got };
}
const consoleQir = 'QIR 1\nmeta console only\n';
const typed = (k, code = `Key${k.toUpperCase()}`) => ({ key: k, code, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, repeat: false });

// a program without a screen is typed into on its console
{
  const { host, p, fire, got } = await onPage(consoleQir);
  check('console focus at start', El.focused === p.console, El.focused?.tag);
  const e = fire(p.console, 'keydown', typed('h'));
  fire(p.console, 'keyup', typed('h'));
  const keys = got();
  check('console keys arrive', keys.length === 2 && keys[0][4] === 104 && keys[0][1] === 1 && keys[1][1] === 0, keys);
  check('console keys are the program\'s', e.defaultPrevented);
  // copying what the program printed stays the browser's
  const copy = [fire(p.console, 'keydown', { ...typed('c'), ctrlKey: true }), fire(p.console, 'keydown', { ...typed('a'), metaKey: true })];
  check('console copy and select all', copy.every((c) => !c.defaultPrevented) && got().length === 0);
  El.focused = null;
  fire(host, 'click');
  check('console focus on a click', El.focused === p.console, El.focused?.tag);
}

// a program with a screen: the canvas has the keys, Ctrl+C too
{
  const { host, p, fire, got } = await onPage('QIR 1\n');
  El.focused = null;
  fire(host, 'click');
  check('screen focus on a click', El.focused === p.canvas, El.focused?.tag);
  const e = fire(p.canvas, 'keydown', { ...typed('c'), ctrlKey: true });
  check('screen Ctrl+C', e.defaultPrevented && got().length === 1);
}

// Backspace on the console takes back the last character (what a typed INPUT echoes)
{
  const { p } = await onPage(consoleQir);
  p.message({ type: 'stdout', text: 'name? Boc' });
  p.message({ type: 'stdout', text: '\b \bb\n\b\b' });
  check('console backspace', p.console.textContent === 'name? Bob\n', p.console.textContent);
  const long = performance.now();
  p.print('keep\n' + 'x'.repeat(90_000) + '\b'.repeat(90_001));
  check('console many backspaces', p.console.textContent === 'keep\n' && performance.now() - long < 1000, performance.now() - long);
}

// a key or button that is down when the page loses the focus is let go: its release
// goes elsewhere
{
  const { p, fire, got } = await onPage('QIR 1\n');
  fire(p.canvas, 'keydown', typed('a'));
  fire(p.canvas, 'keydown', typed('b'));
  fire(p.canvas, 'keyup', typed('b'));
  fire(p.canvas, 'mousedown', { button: 0, clientX: 20, clientY: 10 });
  got();
  fire(p.canvas, 'blur');
  const up = got();
  check('blur releases', up.length === 2 && up[0][0] === EVENT_KEY && up[0][1] === 0 && up[0][4] === 97 && same(up[1], [EVENT_BUTTON, 0, 0, 20, 10, 0]), up);
  fire(p.canvas, 'blur');
  check('blur releases once', got().length === 0);
}

// a button let go outside the canvas is still told, at a place on the screen
{
  const { p, fire, got } = await onPage('QIR 1\n');
  fire(p.canvas, 'pointerdown', { pointerId: 7 });
  check('pointer captured', same(p.canvas.captured, [7]), p.canvas.captured);
  fire(p.canvas, 'mousedown', { button: 0, clientX: 20, clientY: 10 });
  got();
  fire(p.canvas, 'mousemove', { clientX: 900, clientY: -30 });
  fire(p.canvas, 'mouseup', { button: 0, clientX: 900, clientY: -30 });
  const l = got();
  check('drag outside', l.length === 2 && same(l[0], [EVENT_MOVE, 639, 0, 0, 0, 0]) && same(l[1], [EVENT_BUTTON, 0, 0, 639, 0, 0]), l);
}

// the wheel: a step of a mouse is a notch, small movements add up, sideways is nothing
{
  const { p, fire, got } = await onPage('QIR 1\n');
  const wheel = (props) => {
    fire(p.canvas, 'wheel', { clientX: 5, clientY: 6, deltaMode: 0, ...props });
    return got().map((e) => (e[0] === EVENT_WHEEL && e[2] === 5 && e[3] === 6 ? e[1] : 'wrong'));
  };
  check('wheel up', same(wheel({ deltaY: -100, wheelDeltaY: 120 }), [1]));
  check('wheel down in lines', same(wheel({ deltaY: 3, deltaMode: 1 }), [-1]));
  check('wheel sideways', same(wheel({ deltaX: 50, deltaY: 0, wheelDeltaY: 0 }), []));
  const small = [];
  for (let i = 0; i < 40; i++) small.push(...wheel({ deltaY: -5, wheelDeltaY: 6 }));
  check('wheel of a touchpad', same(small, [1, 1]), small);
  check('wheel two notches', same(wheel({ deltaY: 200, wheelDeltaY: -240 }), [-1, -1]));
}

// a program that stopped without a result keeps the text it had written
{
  const { p } = await onPage(consoleQir);
  p.message({ type: 'stdout', text: 'line 1\n' });
  p.done({ status: 3, message: 'unreachable', stdout: null, frame: null }, []);
  check('console text after a trap', p.console.textContent === 'line 1\n', p.console.textContent);
}

// any click or key lets the sound start, on a console too
{
  const { host, p, fire } = await onPage(consoleQir);
  let resumed = 0;
  p.audio = { resume: () => resumed++, close() {} };
  fire(host, 'click');
  fire(p.console, 'keydown', typed('a'));
  check('sound after a click and a key', resumed === 2, resumed);
}

// a player taken off the page while its program loads does not start it
{
  const { p } = await onPage('QIR 1\n');
  const program = p.program;
  p.program = null;
  p.load = async () => { p.close(); p.program = program; return true; };
  const before = workers.length;
  await p.start();
  check('closed while loading', workers.length === before, workers.length - before);
}

// files that could not be kept (the browser's quota): the page says so, and the next
// save has them too
{
  const quota = Object.assign(new Error('over the quota'), { name: 'QuotaExceededError' });
  let full = true;
  let closed = false;
  let opens = 0;
  const stored = [];
  const db = {
    transaction() {
      if (closed) throw new Error('the connection is closing');
      const tx = { error: null, objectStore: () => ({ put: (v) => stored.push(v.path) }) };
      queueMicrotask(() => {
        if (full) {
          // a transaction over the quota fails as a whole: `abort`, no `error`
          tx.error = quota;
          stored.length = 0;
          tx.onabort?.();
        } else tx.oncomplete();
      });
      return tx;
    },
  };
  const idb = { open: () => { opens++; closed = false; const rq = { result: db }; queueMicrotask(() => rq.onsuccess()); return rq; } };
  const settled = (pr) => Promise.race([pr, new Promise((ok) => setTimeout(() => ok('hangs'), 500))]);
  const warn = console.warn;
  console.warn = () => {};
  const { p } = await onPage('QIR 1\n', new IdbStore('t', idb));
  p.message({ type: 'files', changes: [{ path: 'a.txt', data: bytesOf('1') }] });
  check('quota ends the save', (await settled(p.saving)) !== 'hangs');
  check('quota is told', p.bar.textContent.includes('over the quota'), p.bar.textContent);
  full = false;
  p.message({ type: 'files', changes: [{ path: 'b.txt', data: bytesOf('2') }] });
  await settled(p.saving);
  check('the next save has both', same([...stored].sort(), ['a.txt', 'b.txt']), stored);
  check('and takes the message away', p.bar.textContent === '', p.bar.textContent);
  // a connection the browser closed is opened again
  closed = true;
  stored.length = 0;
  p.message({ type: 'files', changes: [{ path: 'c.txt', data: bytesOf('3') }] });
  await settled(p.saving);
  check('closed database', same(stored, ['c.txt']) && opens === 2, [stored, opens]);
  // at the program's end the message stands beside "Run again"
  full = true;
  p.message({ type: 'done', result: { status: 0, exitCode: 0, stdout: '' }, changes: [{ path: 'd.txt', data: bytesOf('4') }] });
  await settled(p.saving);
  check('quota at the end', /Program ended.*Run again.*over the quota/s.test(p.bar.textContent), p.bar.textContent);
  console.warn = warn;
}

// an element taken out of the page ends its program; put back, it starts anew
{
  const el = Object.assign(Object.create(QBNexPlayerElement.prototype), {});
  const host = new El('host');
  for (const n of ['dispatchEvent', 'getAttribute', 'hasAttribute', 'attachShadow', 'addEventListener', 'removeEventListener']) el[n] = host[n].bind(host);
  el.style = host.style;
  host.attrs.autostart = '';
  const qir = 'QIR 1\n';
  document.getElementById = () => ({ textContent: JSON.stringify({ program: { qir }, wasm: readFileSync(wasmPath).toString('base64') }) });
  let closedAudio = 0;
  globalThis.AudioContext = class { resume() {} close() { closedAudio++; return Promise.resolve(); } };
  const started = () => new Promise((ok) => host.addEventListener('start', ok, { once: true }));
  let next = started();
  el.connectedCallback();
  await next;
  const first = workers.at(-1);
  el.disconnectedCallback();
  check('element removed', first.ended === true && closedAudio === 1, closedAudio);
  next = started();
  el.connectedCallback();
  await Promise.race([next, new Promise((ok) => setTimeout(ok, 5000))]);
  check('element put back', workers.at(-1) !== first && !workers.at(-1).ended && el.player.busy);
  // taken out while it still loads: it does not start any more
  el.disconnectedCallback();
  el.connectedCallback();
  const loading = el.player;
  el.disconnectedCallback();
  const n = workers.length;
  await new Promise((ok) => setTimeout(ok, 300));
  check('element removed while loading', workers.length === n && !loading.busy, [n, workers.length]);
  delete globalThis.AudioContext;
}

console.log(`qb-web: ${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
