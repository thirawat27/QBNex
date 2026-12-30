import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { posix, win32 } from 'node:path';
import { test } from 'node:test';

const require = createRequire(import.meta.url);
const {
    compilerVersion, completeDebugConfig, expandArgs, expandHome, expandVariables, exeExtension, findOnPath, outputPath, parseDiagnostics,
    projectFolder, qbitInstallRequest, resolveCompiler, resolveTool, serialQueue, startProgram, statusView, stopPrograms, writtenSince,
} = require('../out/util.js');

/** An `exists` that knows only these files (Windows names ignore case). */
const files = (list, platform = 'linux') => {
    const norm = (p) => (platform === 'win32' ? p.toLowerCase() : p);
    const set = new Set(list.map(norm));
    return (p) => set.has(norm(p));
};

test('expandArgs replaces known variables only', () => {
    const v = { file: 'C:/p/a.bas', fileBasenameNoExtension: 'a', exeExtension: '.exe' };
    assert.deepEqual(expandArgs(['${file}', '-o', '${fileBasenameNoExtension}${exeExtension}', '${nope}'], v), ['C:/p/a.bas', '-o', 'a.exe', '${nope}']);
});

test('expandVariables reads env and names the unknown ones', () => {
    const unknown = [];
    const env = { QB_OUT: '/tmp/out' };
    assert.equal(expandVariables('${env:QB_OUT}/${fileBasename}', { fileBasename: 'a.bas' }, env, unknown, 'linux'), '/tmp/out/a.bas');
    assert.equal(expandVariables('${env:MISSING}x', {}, env, unknown, 'linux'), 'x');
    assert.equal(expandVariables('${config:x}${nope}', {}, env, unknown, 'linux'), '${config:x}${nope}');
    assert.deepEqual(unknown, ['config:x', 'nope']);
    assert.equal(expandVariables('${env:path}', {}, { Path: 'C:\\bin' }, [], 'win32'), 'C:\\bin');
});

test('expandHome', () => {
    assert.equal(expandHome('~/bin/qb-lsp', '/home/u'), '/home/u/bin/qb-lsp');
    assert.equal(expandHome('~', '/home/u'), '/home/u');
    assert.equal(expandHome('~\\qb\\qb-lsp.exe', 'C:\\Users\\u'), 'C:\\Users\\u\\qb\\qb-lsp.exe');
    assert.equal(expandHome('/opt/~x', '/home/u'), '/opt/~x');
});

test('findOnPath: PATH on Linux, PATH and PATHEXT on Windows', () => {
    const env = { PATH: '/usr/bin:/home/u/.local/bin' };
    assert.equal(findOnPath('qb', 'linux', env, files(['/home/u/.local/bin/qb'])), '/home/u/.local/bin/qb');
    assert.equal(findOnPath('qb-lsp', 'linux', env, files(['/home/u/.local/bin/qb'])), undefined);
    assert.equal(findOnPath('./x/qb', 'linux', env, files(['./x/qb'])), './x/qb');
    const wenv = { Path: 'C:\\Windows;"C:\\QBNex"', PATHEXT: '.COM;.EXE;.BAT;.CMD' };
    const wfiles = files(['C:\\QBNex\\qbnex.cmd', 'C:\\QBNex\\qb.exe', 'C:\\QBNex\\qb.cmd'], 'win32');
    assert.equal(findOnPath('qbnex', 'win32', wenv, wfiles), win32.join('C:\\QBNex', 'qbnex.cmd'));
    assert.equal(findOnPath('qb', 'win32', wenv, wfiles), win32.join('C:\\QBNex', 'qb.exe'));
    assert.equal(findOnPath('qb.cmd', 'win32', wenv, wfiles), win32.join('C:\\QBNex', 'qb.cmd'));
    assert.equal(findOnPath('C:\\QBNex\\qb', 'win32', wenv, wfiles), 'C:\\QBNex\\qb.exe');
});

test('resolveCompiler swaps a .cmd front end for qb.exe', () => {
    const wenv = { PATH: 'C:\\QBNex', PATHEXT: '.EXE;.CMD' };
    assert.deepEqual(resolveCompiler('qbnex', 'win32', wenv, files(['C:\\QBNex\\qbnex.cmd', 'C:\\QBNex\\qb.exe'], 'win32')), { path: win32.join('C:\\QBNex', 'qb.exe') });
    const lone = resolveCompiler('D:\\x\\qb.cmd', 'win32', wenv, files(['D:\\x\\qb.cmd'], 'win32'));
    assert.match(lone.error, /batch file.*qb\.exe/);
    assert.match(resolveCompiler('qb', 'linux', { PATH: '/bin' }, files([])).error, /not found/);
    assert.deepEqual(resolveCompiler('qb', 'linux', { PATH: '/bin' }, files(['/bin/qb'])), { path: '/bin/qb' });
});

test('resolveTool lookup order', () => {
    const base = {
        tool: 'qb-lsp', subcommand: 'lsp', configured: '', extensionPath: '/ext', compiler: '/opt/qbnex/qb',
        platform: 'linux', env: { PATH: '/usr/bin' }, home: '/home/u',
    };
    const all = ['/home/u/lsp', '/ext/server/qb-lsp', '/usr/bin/qb-lsp', '/opt/qbnex/qb-lsp'];
    assert.deepEqual(resolveTool({ ...base, configured: '~/lsp', exists: files(all) }), { command: { command: '/home/u/lsp', args: [] } });
    assert.deepEqual(resolveTool({ ...base, exists: files(all) }).command, { command: '/ext/server/qb-lsp', args: [] });
    assert.deepEqual(resolveTool({ ...base, exists: files(all.slice(2)) }).command, { command: '/usr/bin/qb-lsp', args: [] });
    assert.deepEqual(resolveTool({ ...base, exists: files(all.slice(3)) }).command, { command: '/opt/qbnex/qb-lsp', args: [] });
    assert.deepEqual(resolveTool({ ...base, tool: 'qb-dap', subcommand: 'dap', exists: files([]) }).command, { command: '/opt/qbnex/qb', args: ['dap'] });
    // nothing found: no bare name to spawn, which Windows would look for in the workspace first
    assert.equal(resolveTool({ ...base, compiler: undefined, exists: files([]) }).command, undefined);
    const missing = resolveTool({ ...base, configured: '/nope/qb-lsp', exists: files(all.slice(3)) });
    assert.equal(missing.missingConfigured, '/nope/qb-lsp');
    assert.deepEqual(missing.command, { command: '/opt/qbnex/qb-lsp', args: [] });
    const w = resolveTool({ ...base, platform: 'win32', extensionPath: 'C:\\ext', compiler: 'C:\\QBNex\\qb.exe', env: { PATH: '' }, exists: files(['C:\\QBNex\\qb-lsp.exe'], 'win32') });
    assert.deepEqual(w.command, { command: 'C:\\QBNex\\qb-lsp.exe', args: [] });
});

test('outputPath follows -o and the platform suffix', () => {
    assert.equal(outputPath(['/p/a.bas'], '/p/a.bas', 'linux'), '/p/a');
    assert.equal(outputPath(['C:\\p\\a.bas'], 'C:\\p\\a.bas', 'win32'), 'C:\\p\\a.exe');
    assert.equal(outputPath(['a.bas', '-o', 'bin/app'], '/p/a.bas', 'linux'), posix.join('/p', 'bin/app'));
    assert.equal(outputPath(['a.bas', '--output', 'bin/app'], 'C:\\p\\a.bas', 'win32'), 'C:\\p\\bin\\app.exe');
    assert.equal(outputPath(['a.bas', '-O', 'bin/app'], '/p/a.bas', 'linux'), '/p/bin/app');
    assert.equal(outputPath(['a.bas', '--Output', 'bin/app'], '/p/a.bas', 'linux'), '/p/bin/app');
    assert.equal(outputPath(['a.bas', '-o', 'C:/out/App.EXE'], 'C:\\p\\a.bas', 'win32'), 'C:\\out\\App.EXE');
    assert.equal(outputPath(['a.bas', '-o', '/tmp/x'], '/p/a.bas', 'linux'), '/tmp/x');
    // macOS app bundles: the program inside name.app
    assert.equal(outputPath(['a.bas', '-o', 'Game.app'], '/p/a.bas', 'darwin'), '/p/Game.app/Contents/MacOS/Game');
    assert.equal(outputPath(['a.bas', '-o', '/out/Game.APP/'], '/p/a.bas', 'darwin'), '/out/Game.APP/Contents/MacOS/Game');
    assert.equal(outputPath(['a.bas', '-o', '.app'], '/p/a.bas', 'darwin'), '/p/.app');
    assert.equal(outputPath(['a.bas', '-o', 'Game.app'], '/p/a.bas', 'linux'), '/p/Game.app');
});

test('writtenSince', () => {
    assert.equal(writtenSince(10_500, 10_700), true);
    assert.equal(writtenSince(9_999, 10_700), false);
    assert.equal(writtenSince(12_000, 10_700), true);
});

test('parseDiagnostics reads headers, locations and -w warnings', () => {
    const text = [
        '[!!] QBNex :: Fatal [E1201]  \'x\' is not defined in the current scope',
        '  [@] D:\\work\\show/hello.bas(1,1)',
        '',
        '[x] QBNex :: Error [W2001]  Unused variable can be removed or used',
        '  [@] D:\\work\\show/warn.bas(1)',
        'warn.bas:1: warning: unused variable',
        '[x] QBNex :: Build Halted  1 blocking diagnostic(s)',
    ].join('\r\n');
    assert.deepEqual(parseDiagnostics(text, 'D:\\work\\show', 'win32'), [
        { file: 'D:\\work\\show\\hello.bas', line: 1, column: 1, severity: 'error', message: '\'x\' is not defined in the current scope', code: 'E1201' },
        { file: 'D:\\work\\show\\warn.bas', line: 1, column: undefined, severity: 'error', message: 'Unused variable can be removed or used', code: 'W2001' },
    ]);
    // the warning line for a place a header already reported is not added again
    const lin = parseDiagnostics('[~] QBNex :: Warning [W1]  hm\n  [@] /p/inc\\x.bi(7,3)\nsub/y.bas:4: warning: w\n', '/p', 'linux');
    assert.deepEqual(lin.map((d) => [d.file, d.line, d.severity]), [['/p/inc/x.bi', 7, 'warning'], ['/p/sub/y.bas', 4, 'warning']]);
    // terminal control sequences around a message (colours, cursor shown again) are dropped
    const esc = '\u001b';
    const coloured = parseDiagnostics(`${esc}[?25h${esc}[1;31m[!!] QBNex :: Fatal [E1]  bad${esc}[0m\n  [@] /p/a.bas(2,5)${esc}[K\n`, '/p', 'linux');
    assert.deepEqual(coloured, [{ file: '/p/a.bas', line: 2, column: 5, severity: 'error', message: 'bad', code: 'E1' }]);
});

test('debug configuration defaults', () => {
    assert.equal(exeExtension('win32'), '.exe');
    assert.equal(exeExtension('linux'), '');
    assert.deepEqual(completeDebugConfig({}, 'C:/p/a.bas', 'qb'), { type: 'qbnex', request: 'launch', name: 'Debug QBNex program', program: 'C:/p/a.bas', compiler: 'qb' });
    assert.equal(completeDebugConfig({}, undefined, 'qb'), undefined);
    const c = completeDebugConfig({ type: 'qbnex', request: 'launch', name: 'x', program: 'b.bas', compiler: 'qbnex' }, 'a.bas', 'qb');
    assert.equal(c.program, 'b.bas');
    assert.equal(c.compiler, 'qbnex');
});

test('server starts and stops do not overlap', async () => {
    const queue = serialQueue();
    const log = [];
    const task = (name, ms) => async () => {
        log.push(`${name} begins`);
        await new Promise((r) => setTimeout(r, ms));
        log.push(`${name} ends`);
    };
    const first = queue(task('start', 20));
    const failing = queue(async () => {
        throw new Error('no server');
    });
    const last = queue(task('restart', 0));
    await first;
    await assert.rejects(failing);
    await last;
    assert.deepEqual(log, ['start begins', 'start ends', 'restart begins', 'restart ends']);
});

// A workspace's own settings must not pick the programs run or their arguments: a
// repository someone clones could otherwise run anything on opening a file.
test('settings that choose what runs are set per machine only', () => {
    const pkg = require('../package.json');
    const props = pkg.contributes.configuration.properties;
    for (const key of ['qbnex.compilerPath', 'qbnex.compileArgs', 'qbnex.lsp.path', 'qbnex.dap.path']) {
        // (a workspace can override a 'machine-overridable' one)
        assert.equal(props[key].scope, 'machine', key);
        assert.ok(pkg.capabilities.untrustedWorkspaces.restrictedConfigurations.includes(key), key);
    }
});

test('qbitInstallRequest reads the package a compiler message asks for', () => {
    assert.deepEqual(qbitInstallRequest("Module 'tensor' is in the 'mlkit' package, which is not installed: run  qbit install mlkit"), { pkg: 'mlkit' });
    assert.deepEqual(qbitInstallRequest("Module 'dataframe' is in the 'dataframe' package, which qbnex.lock does not list: run  qbit install dataframe  in the project folder"), { pkg: 'dataframe' });
    assert.deepEqual(qbitInstallRequest("Module 'nn' is in the 'mlkit' package: qbnex.lock asks for version 0.1.0, which is not installed (run  qbit install  in the project folder)"), {});
    assert.deepEqual(qbitInstallRequest('Package geo 1.0.0 is missing bas/geo.bas: run  qbit install geo  again'), { pkg: 'geo' });
    assert.equal(qbitInstallRequest('Syntax error'), undefined);
});

test('projectFolder finds the nearest qbnex.toml upward', () => {
    const has = (...files) => (p) => files.includes(p);
    assert.equal(projectFolder('/w/game/src', 'linux', has('/w/game/qbnex.toml', '/w/qbnex.toml')), '/w/game');
    assert.equal(projectFolder('/w/game/src', 'linux', has()), undefined);
    assert.equal(projectFolder('C:\\w\\game\\src', 'win32', has('C:\\w\\qbnex.toml')), 'C:\\w');
});
test('startProgram gives the output and the exit code', async () => {
    let text = '';
    const p = startProgram(process.execPath, ['-e', 'console.log("ก่อน"); console.error("err"); process.exitCode = 3'], '.', (d) => { text += d; });
    assert.deepEqual(await p.done, { code: 3 });
    assert.match(text, /ก่อน/);
    assert.match(text, /err/);
    p.stop(); // it ended already: nothing happens
    const none = await startProgram('./no-such-program', [], '.', () => {}).done;
    assert.equal(none.code, -1);
    assert.match(none.error, /ENOENT/);
});

/** Whether a process still runs. */
const runs = (pid) => {
    try {
        process.kill(pid, 0);
        return true;
    } catch {
        return false;
    }
};

/** A program that would run for a minute; gives its process id once it runs. */
const lasting = async () => {
    let program;
    const pid = await new Promise((resolve) => {
        program = startProgram(process.execPath, ['-e', 'console.log(process.pid); setTimeout(() => {}, 60000)'], '.', (d) => resolve(Number(d)));
    });
    return { program, pid };
};

test('a program can be stopped, and all of them at once', { timeout: 20000 }, async () => {
    const one = await lasting();
    one.program.stop();
    assert.deepEqual(await one.program.done, { code: -1, stopped: true });
    assert.equal(runs(one.pid), false);
    const two = await Promise.all([lasting(), lasting()]);
    stopPrograms();
    for (const { program, pid } of two) {
        assert.equal((await program.done).stopped, true);
        assert.equal(runs(pid), false);
    }
});

test('compilerVersion reads qb --version', () => {
    assert.equal(compilerVersion('QBNex Compiler v2.6.2\r\n'), '2.6.2');
    assert.equal(compilerVersion('\u001b[1mQBNex Compiler v2.7.0-beta.1\u001b[0m\n'), '2.7.0-beta.1');
    assert.equal(compilerVersion('Usage: qb file'), undefined);
    assert.equal(compilerVersion(''), undefined);
});

test('statusView tells what needs the user', () => {
    const good = statusView({ version: '2.6.2', server: 'running' });
    assert.deepEqual(good, { text: '$(check) QBNex 2.6.2', tooltip: ['Compiler: 2.6.2', 'Language server: running'], problem: false });
    assert.equal(statusView({ server: 'off' }).problem, false);
    assert.match(statusView({ version: '2.6.2', server: 'starting' }).text, /loading~spin/);
    const missing = statusView({ compilerError: 'QBNex: the compiler "qb" was not found.', server: 'failed' });
    assert.equal(missing.text, '$(warning) QBNex');
    assert.equal(missing.tooltip[0], 'the compiler "qb" was not found.');
    assert.equal(missing.problem, true);
    const old = statusView({ version: '1.9.0', server: 'running' });
    assert.equal(old.problem, true);
    assert.match(old.tooltip[0], /needs QBNex 2/);
    assert.equal(statusView({ version: '10.0.0', server: 'running' }).problem, false);
});
