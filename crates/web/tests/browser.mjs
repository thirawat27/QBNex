#!/usr/bin/env node
// Runs a program in a real browser as a visitor would: starts the page `qb web` writes, types
// and clicks, and looks at the file the program wrote. Three ways to open the page:
//
//   isolated  served with COOP/COEP headers (qb web -r): events through a SharedArrayBuffer
//   plain     served without them (any static host): the program is suspended while it waits
//   file      the single file of qb web -s, opened from the disk
//
//   node crates/web/tests/browser.mjs <qb_web.wasm> <qb-web-pack>
//
// Needs Chrome or Chromium 137 or newer: $CHROME, or one of the usual names. Nothing is
// installed: the browser is driven over its DevTools pipe.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const [wasm, packer] = process.argv.slice(2).map((p) => path.resolve(p));
if (!packer) {
  console.error('usage: node browser.mjs <qb_web.wasm> <qb-web-pack>');
  process.exit(2);
}

// what fixtures/live.bas saves: the keys and the click, the INPUT, 5000 calls deep, and
// 60 rounds of _LIMIT 60 in tenths of a second
const KEYS = 'abC';
const NAME = 'Som';
const WANT = /^abC\[(\d+),(\d+)\]q\|Som\| 5000 \| (\d+)\s*$/;

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'qbnex-browser-'));

function findChrome() {
  const names = ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser', '/opt/pw-browsers/chromium'];
  for (const c of [process.env.CHROME, ...names].filter(Boolean)) {
    try {
      console.log(`${c}: ${execFileSync(c, ['--version'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()}`);
      return c;
    } catch { /* not this one */ }
  }
  console.error('no Chrome or Chromium found; set CHROME');
  process.exit(2);
}

/** The pages `qb web` and `qb web -s` make of the fixture (its QIR is ready: no qb is needed). */
function makePages() {
  const runtime = path.join(work, 'web');
  fs.cpSync(path.join(here, '..', 'www'), runtime, { recursive: true });
  fs.copyFileSync(wasm, path.join(runtime, 'qb_web.wasm'));
  const qb = path.join(work, 'qb');
  const qir = path.join(here, 'fixtures', 'live.qir');
  fs.writeFileSync(qb, `#!/bin/sh\nwhile [ "$1" != -o ]; do shift; done\ncp '${qir}' "$2"\n`, { mode: 0o755 });
  const make = (out) => execFileSync(packer, [path.join(here, 'fixtures', 'live.bas'), '--qb', qb, '--runtime', runtime, '-o', out], { stdio: ['ignore', 'ignore', 'inherit'] });
  const folder = path.join(work, 'site');
  const single = path.join(work, 'live.html');
  make(folder);
  make(single);
  return { folder, single };
}

const TYPES = { '.js': 'text/javascript', '.wasm': 'application/wasm', '.html': 'text/html', '.json': 'application/json' };

async function serve(folder, isolated) {
  const server = http.createServer((req, res) => {
    const name = path.basename(req.url.split('?')[0]) || 'index.html';
    const headers = { 'content-type': TYPES[path.extname(name)] || 'text/plain' };
    if (isolated) Object.assign(headers, { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' });
    try {
      const data = fs.readFileSync(path.join(folder, name));
      res.writeHead(200, headers).end(data);
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((resolve) => { server.listen(0, '127.0.0.1', resolve); });
  return { server, url: `http://127.0.0.1:${server.address().port}/` };
}

/** A browser and its DevTools protocol: JSON messages that end in \0 on two pipes. */
class Browser {
  #next = 1;
  #waiting = new Map();

  constructor(exe) {
    this.process = spawn(exe, ['--headless=new', '--no-sandbox', '--disable-gpu', '--mute-audio', '--no-first-run',
      '--remote-debugging-pipe', `--user-data-dir=${path.join(work, 'profile')}`, 'about:blank'],
    { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] });
    let rest = '';
    this.process.stdio[4].setEncoding('utf8').on('data', (text) => {
      const parts = (rest + text).split('\0');
      rest = parts.pop();
      for (const p of parts) this.#message(JSON.parse(p));
    });
    this.process.on('exit', () => {
      for (const { reject } of this.#waiting.values()) reject(new Error('the browser ended'));
      this.#waiting.clear();
    });
  }

  #message(m) {
    const call = this.#waiting.get(m.id);
    if (!call) return;
    this.#waiting.delete(m.id);
    if (m.error) call.reject(new Error(m.error.message));
    else call.resolve(m.result);
  }

  send(method, params = {}, sessionId = undefined) {
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      this.process.stdio[3].write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
    });
  }

  async open(url) {
    const { targetId } = await this.send('Target.createTarget', { url });
    const { sessionId } = await this.send('Target.attachToTarget', { targetId, flatten: true });
    return new Page(this, sessionId);
  }

  async close() {
    const gone = new Promise((resolve) => { this.process.on('exit', resolve); });
    await this.send('Browser.close').catch(() => {});
    await gone;
  }
}

class Page {
  constructor(browser, session) {
    this.send = (method, params) => browser.send(method, params, session);
  }

  async eval(expression) {
    const r = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  }

  /** Waits until `expression` is true, or says `what` did not happen. */
  async until(expression, what) {
    for (let i = 0; i < 300; i++) {
      // (a page that is still being made has nothing to ask yet)
      if (await this.eval(expression).catch(() => false)) return;
      await new Promise((r) => { setTimeout(r, 100); });
    }
    throw new Error(`${what}: not within 30 s`);
  }

  async type(text) {
    for (const key of text) {
      await new Promise((r) => { setTimeout(r, 40); }); // the program reads a key a frame
      const code = key === '\r' ? 'Enter' : `Key${key.toUpperCase()}`;
      const name = key === '\r' ? 'Enter' : key;
      await this.send('Input.dispatchKeyEvent', { type: 'keyDown', key: name, code, text: key, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) });
      await this.send('Input.dispatchKeyEvent', { type: 'keyUp', key: name, code, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) });
    }
  }

  async click({ x, y }) {
    const at = { x, y, button: 'left', clickCount: 1 };
    await this.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    await this.send('Input.dispatchMouseEvent', { type: 'mousePressed', ...at });
    await new Promise((r) => { setTimeout(r, 100); }); // held as long as a finger does
    await this.send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at });
  }
}

const centre = (selector) => `(() => {
  const r = document.querySelector('qbnex-player').shadowRoot.querySelector('${selector}').getBoundingClientRect();
  return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
})()`;

async function play(browser, url, isolated) {
  const page = await browser.open(url);
  const inPlayer = (test) => `!!document.querySelector('qbnex-player')?.player && (() => { const p = document.querySelector('qbnex-player').player; return ${test}; })()`;
  await page.until(`!!document.querySelector('qbnex-player')?.shadowRoot?.querySelector('button')`, 'the start screen');
  const was = await page.eval('crossOriginIsolated');
  if (was !== isolated) throw new Error(`crossOriginIsolated is ${was}`);
  await page.eval(`window.done = new Promise((r) => {
    const h = document.querySelector('qbnex-player');
    h.addEventListener('exit', (e) => r({ code: e.detail.exitCode, message: e.detail.message }));
    h.addEventListener('error', (e) => r({ message: e.detail.message }));
  }); 0`);
  await page.click(await page.eval(centre('button')));
  await page.until(inPlayer('p.busy'), 'the start of the program');
  await new Promise((r) => { setTimeout(r, 500); });
  await page.type(KEYS);
  await new Promise((r) => { setTimeout(r, 200); });
  await page.click(await page.eval(centre('canvas')));
  await page.type('q');
  await new Promise((r) => { setTimeout(r, 300); });
  await page.type(`${NAME}\r`);
  const end = await Promise.race([page.eval('window.done'), new Promise((r) => { setTimeout(() => r({ message: 'still running after 30 s' }), 30000).unref(); })]);
  const saved = await page.eval(inPlayer(`[...p.saved.values()].map((f) => new TextDecoder().decode(f.data)).join('')`));
  const got = WANT.exec(saved);
  if (end.code !== 7 || !got) throw new Error(`ended with ${JSON.stringify(end)}, saved ${JSON.stringify(saved)}`);
  const [x, y, tenths] = got.slice(1).map(Number);
  // the screen is 320x200; a second of _LIMIT may take longer on a busy machine, never less
  if (Math.abs(x - 160) > 4 || Math.abs(y - 100) > 4) throw new Error(`the click came at ${x},${y}`);
  if (tenths < 9 || tenths > 20) throw new Error(`60 rounds of _LIMIT 60 took ${tenths / 10} s`);
}

const { folder, single } = makePages();
const browser = new Browser(findChrome());
let failed = 0;
async function check(name, run) {
  try {
    await run();
    console.log(`ok   ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}: ${e.message}`);
  }
}
for (const isolated of [true, false]) {
  const { server, url } = await serve(folder, isolated);
  await check(isolated ? 'isolated' : 'plain', () => play(browser, url, isolated));
  server.closeAllConnections();
  server.close();
}
await check('file', () => play(browser, pathToFileURL(single).href, false));
await browser.close();
fs.rmSync(work, { recursive: true, force: true, maxRetries: 5 });
process.exitCode = failed ? 1 : 0;
