// Headless tests of the browser build: node crates/web/tests/run.mjs [qb_web.wasm]
// (default: target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm, else .../release/).
// Exit code 1 on failure.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { QBNex, compileWasm, EVENT_KEY, EVENT_BUTTON, EVENT_MOVE } from '../www/qbnex.js';
import { normalizeBundle, loadBundle, mergeSaved, applyChanges, pathKey, decodeBase64, MemoryStore, IdbStore, wasmModule } from '../www/player.js';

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

console.log(`qb-web: ${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
