// Measures the browser build in Node: node crates/web/tests/bench.mjs [qb_web.wasm] [qbnex.js]
// (defaults: the wasm-release build and www/qbnex.js).
//
// - size of the module: raw, gzip -9 and brotli (what a server sends)
// - compile: WebAssembly.compile of the bytes
// - first frame: from compiling the bytes to the first frame of www/examples/graphics
// - frames/s of www/examples/graphics with sleeping turned off (_LIMIT does not wait),
//   which is the VM, the renderer and the frame hand-over without the clock
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { gzipSync, brotliCompressSync, constants } from 'node:zlib';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../../..');
const wasmPath = process.argv[2] || join(root, 'target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm');
const jsPath = process.argv[3] || join(here, '../www/qbnex.js');
const { QBNex } = await import(pathToFileURL(resolve(jsPath)).href);

const bytes = readFileSync(wasmPath);
const kb = (n) => (n / 1024).toFixed(0) + ' KiB';
const gz = gzipSync(bytes, { level: 9 }).length;
const br = brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
console.log(`size: ${kb(bytes.length)} raw, ${kb(gz)} gzip, ${kb(br)} brotli`);

const median = (a) => a.slice().sort((x, y) => x - y)[a.length >> 1];
const graphics = readFileSync(join(here, '../www/examples/graphics.qir'), 'utf8');

const compiles = [];
for (let i = 0; i < 5; i++) {
  const t = performance.now();
  await WebAssembly.compile(bytes);
  compiles.push(performance.now() - t);
}
console.log(`compile: ${median(compiles).toFixed(1)} ms`);

const firsts = [];
for (let i = 0; i < 5; i++) {
  let first = 0;
  const t = performance.now();
  const qb = await QBNex.load(bytes, {
    onSleep() {},
    onFrame() {
      if (!first) first = performance.now() - t;
    },
    // stop at the first frame: a key ends the example's loop
    pollEvent: () => (first ? [1, 1, 0, 0, 32, 0] : null),
  });
  qb.run(graphics);
  firsts.push(first);
}
console.log(`first frame: ${median(firsts).toFixed(1)} ms`);

const rates = [];
for (let i = 0; i < 3; i++) {
  let frames = 0;
  const qb = await QBNex.load(bytes, { onSleep() {}, onFrame: () => frames++ });
  const t = performance.now();
  const r = qb.run(graphics);
  const ms = performance.now() - t;
  if (r.status !== 0) throw new Error(JSON.stringify(r).slice(0, 300));
  rates.push((frames * 1000) / ms);
}
console.log(`graphics: ${median(rates).toFixed(0)} frames/s unthrottled`);

// the same example at its own pace (_LIMIT 60) for 120 frames: CPU time per second of
// running, which a busy wait keeps at about 100%
{
  let frames = 0;
  const qb = await QBNex.load(bytes, {
    onFrame: () => frames++,
    pollEvent: () => (frames >= 120 ? [1, 1, 0, 0, 32, 0] : null),
  });
  const cpu = process.cpuUsage();
  const t = performance.now();
  qb.run(graphics);
  const ms = performance.now() - t;
  const used = process.cpuUsage(cpu);
  console.log(`graphics at 60 fps: ${((frames * 1000) / ms).toFixed(0)} frames/s, CPU ${(((used.user + used.system) / 1000 / ms) * 100).toFixed(0)}%`);
}
