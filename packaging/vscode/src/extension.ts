// QBNex BASIC extension: starts qb-lsp, registers the qb-dap debugger and
// provides Run/Compile commands.

import { ChildProcessWithoutNullStreams, spawn } from 'node:child_process';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import * as vscode from 'vscode';
import { LanguageClient, LanguageClientOptions, ServerOptions } from 'vscode-languageclient/node';
import {
    completeDebugConfig, expandArgs, expandHome, expandVariables, exeExtension, findOnPath, outputPath, parseDiagnostics,
    projectFolder, qbitInstallRequest, resolveCompiler, resolveTool, serialQueue, ToolCommand, writtenSince,
} from './util';

let client: LanguageClient | undefined;
let output: vscode.OutputChannel;
let serverLog: vscode.LogOutputChannel;
let diagnostics: vscode.DiagnosticCollection;
/** The terminal each source file's program runs in (keyed by the file's URI). */
const runTerminals = new Map<string, vscode.Terminal>();
/**
 * Files that compile now (for Compile or Run): a second Compile or Run of one does not
 * start, since both compilers would write the same executable.
 */
const compilesInFlight = new Set<string>();
/** The files whose problems each source file's last compile reported (keyed by its URI). */
const compileProblemFiles = new Map<string, vscode.Uri[]>();
/** The qbit terminal of each project folder, reused while its install still runs. */
const qbitTerminals = new Map<string, vscode.Terminal>();
/** The editor's severity of a compiler diagnostic. */
const severities = {
    error: vscode.DiagnosticSeverity.Error,
    warning: vscode.DiagnosticSeverity.Warning,
    information: vscode.DiagnosticSeverity.Information,
};

export async function activate(context: vscode.ExtensionContext): Promise<void> {
    output = vscode.window.createOutputChannel('QBNex');
    serverLog = vscode.window.createOutputChannel('QBNex Language Server', { log: true });
    // Not 'qbnex': the language client already owns a collection by that name, and two
    // collections with one name overwrite each other's problems on the same file.
    diagnostics = vscode.languages.createDiagnosticCollection('qbnex-compile');
    context.subscriptions.push(output, serverLog, diagnostics);
    context.subscriptions.push(
        vscode.commands.registerCommand('qbnex.compile', () => compileCommand()),
        vscode.commands.registerCommand('qbnex.run', () => runCommand()),
        vscode.commands.registerCommand('qbnex.restartServer', () => restartServer(context)),
        vscode.commands.registerCommand('qbnex.qbitInstall', (uri?: vscode.Uri, pkg?: string) => qbitInstall(uri, pkg)),
        // a message that asks for `qbit install` (a package that is not installed) gets a quick fix
        vscode.languages.registerCodeActionsProvider({ scheme: 'file', language: 'qbasic' }, {
            provideCodeActions: (doc, _range, ctx) => ctx.diagnostics.flatMap((d) => {
                const req = qbitInstallRequest(d.message);
                if (!req || doc.isUntitled) {
                    return [];
                }
                const title = req.pkg ? `Install the package ${req.pkg} with qbit` : 'Install the packages of qbnex.lock with qbit';
                const a = new vscode.CodeAction(title, vscode.CodeActionKind.QuickFix);
                a.diagnostics = [d];
                a.isPreferred = true;
                a.command = { command: 'qbnex.qbitInstall', title, arguments: [doc.uri, req.pkg] };
                return [a];
            }),
        }, { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }),
        vscode.window.onDidCloseTerminal((t) => {
            for (const terms of [runTerminals, qbitTerminals]) {
                for (const [key, term] of terms) {
                    if (term === t) {
                        terms.delete(key);
                    }
                }
            }
        }),
        vscode.debug.registerDebugAdapterDescriptorFactory('qbnex', {
            createDebugAdapterDescriptor: () => {
                const t = toolCommand(context, 'dap.path', 'qb-dap', 'dap');
                return new vscode.DebugAdapterExecutable(t.command, t.args);
            },
        }),
        vscode.debug.registerDebugConfigurationProvider('qbnex', {
            resolveDebugConfiguration: async (_folder, cfg) => {
                // launch.json is workspace content: its compiler, program and qir would
                // all run code the user has not trusted
                if (!requireTrust('debug')) {
                    return undefined;
                }
                const editor = vscode.window.activeTextEditor;
                const doc = editor?.document.languageId === 'qbasic' ? editor.document : undefined;
                const usesActive = !cfg.program || String(cfg.program).includes('${file}');
                if (doc && usesActive) {
                    if (doc.isUntitled) {
                        void vscode.window.showErrorMessage('QBNex: save the file first.');
                        return undefined;
                    }
                    if (doc.isDirty && !(await doc.save())) {
                        return undefined;
                    }
                }
                // qb-dap starts the compiler without a shell: give it the program file, not
                // a name to look up or a .cmd front end
                let compiler: string;
                if (typeof cfg.compiler === 'string' && cfg.compiler) {
                    const r = resolveCompiler(cfg.compiler, process.platform, process.env, isFile);
                    compiler = 'path' in r ? r.path : cfg.compiler;
                } else {
                    const r = findCompiler(doc);
                    if ('error' in r) {
                        if (!cfg.qir) {
                            void vscode.window.showErrorMessage(r.error);
                            return undefined;
                        }
                        compiler = compilerSetting(doc);
                    } else {
                        compiler = r.path;
                    }
                }
                const done = completeDebugConfig({ ...cfg, compiler }, doc?.uri.fsPath, compiler);
                if (!done) {
                    void vscode.window.showErrorMessage('QBNex: open a .bas file to debug.');
                }
                return done as vscode.DebugConfiguration | undefined;
            },
        }),
        vscode.workspace.onDidChangeConfiguration(async (e) => {
            if (e.affectsConfiguration('qbnex.lsp') || e.affectsConfiguration('qbnex.compilerPath')) {
                await restartServer(context);
            }
        }),
    );
    // in the queue too: a setting changed while it starts restarts it afterwards
    await serverTasks(() => startServer(context));
}

export async function deactivate(): Promise<void> {
    await serverTasks(stopServer);
}

/**
 * Running, debugging and installing execute code from the workspace, so they wait until
 * the user trusts it; tells the user so when it is not trusted.
 */
function requireTrust(action: string): boolean {
    if (vscode.workspace.isTrusted) {
        return true;
    }
    void vscode.window.showErrorMessage(`QBNex: trust this workspace to ${action}.`);
    return false;
}

function config(): vscode.WorkspaceConfiguration {
    return vscode.workspace.getConfiguration('qbnex');
}

function isFile(p: string): boolean {
    try {
        return fs.statSync(p).isFile();
    } catch {
        return false;
    }
}

/** The qbnex.compilerPath setting with `~` and `${...}` variables expanded. */
function compilerSetting(doc?: vscode.TextDocument): string {
    const unknown: string[] = [];
    const raw = expandHome(config().get<string>('compilerPath', 'qb').trim() || 'qb', os.homedir());
    const cmd = expandVariables(raw, variables(doc), process.env, unknown);
    reportUnknown('qbnex.compilerPath', unknown);
    return cmd;
}

/** The compiler as a program file that can be spawned without a shell. */
function findCompiler(doc?: vscode.TextDocument): { path: string } | { error: string } {
    return resolveCompiler(compilerSetting(doc), process.platform, process.env, isFile);
}

/** A tool's command line (qb-lsp, qb-dap): see resolveTool for the order. */
function toolCommand(context: vscode.ExtensionContext, setting: string, tool: string, subcommand: string): ToolCommand {
    const doc = vscode.window.activeTextEditor?.document;
    const compilerCommand = compilerSetting(doc?.languageId === 'qbasic' ? doc : undefined);
    const found = resolveCompiler(compilerCommand, process.platform, process.env, isFile);
    let compiler: string | undefined;
    if ('path' in found) {
        // ~/.local/bin/qb links into the install folder, where the tools are
        try {
            compiler = fs.realpathSync(found.path);
        } catch {
            compiler = found.path;
        }
    }
    const r = resolveTool({
        tool,
        subcommand,
        configured: config().get<string>(setting, ''),
        extensionPath: context.extensionPath,
        compiler,
        compilerCommand,
        platform: process.platform,
        env: process.env,
        home: os.homedir(),
        exists: isFile,
    });
    if (r.missingConfigured) {
        void vscode.window.showWarningMessage(
            `QBNex: qbnex.${setting} is "${r.missingConfigured}", which does not exist; using ${[r.command.command, ...r.command.args].join(' ')} instead.`);
    }
    return r.command;
}

/**
 * Runs `qbit install [pkg]` in a terminal: in the project folder of the file (the nearest
 * qbnex.toml), else the file's folder. qbit is the one next to the compiler, else on PATH.
 * Installing runs code from the registry, so not in an untrusted workspace.
 */
function qbitInstall(uri: vscode.Uri | undefined, pkg: string | undefined): void {
    if (!requireTrust('install packages')) {
        return;
    }
    const target = uri ?? vscode.window.activeTextEditor?.document.uri;
    if (!target || target.scheme !== 'file') {
        return;
    }
    const file = target.fsPath;
    const doc = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === file);
    const found = findCompiler(doc);
    const name = 'qbit' + exeExtension(process.platform);
    let qbit: string | undefined;
    if ('path' in found) {
        let compiler = found.path;
        try {
            compiler = fs.realpathSync(compiler);
        } catch {
            // the path as found
        }
        const next = path.join(path.dirname(compiler), name);
        qbit = isFile(next) ? next : undefined;
    }
    qbit ??= findOnPath('qbit', process.platform, process.env, isFile);
    if (!qbit) {
        void vscode.window.showErrorMessage('QBNex: qbit was not found next to the compiler or on PATH; it comes with QBNex 2.x.');
        return;
    }
    const cwd = projectFolder(path.dirname(file), process.platform, isFile) ?? path.dirname(file);
    const old = qbitTerminals.get(cwd);
    if (old && old.exitStatus === undefined) {
        // the last install in this folder still runs: show it rather than start a second
        old.show();
        return;
    }
    old?.dispose();
    const term = vscode.window.createTerminal({ name: 'qbit', cwd, shellPath: qbit, shellArgs: pkg ? ['install', pkg] : ['install'] });
    qbitTerminals.set(cwd, term);
    term.show();
}

/** Starts, restarts and stops the server one at a time: two that overlap each started a server and one was never stopped. */
const serverTasks = serialQueue();

function restartServer(context: vscode.ExtensionContext): Promise<void> {
    return serverTasks(async () => {
        await stopServer();
        await startServer(context);
    });
}

async function startServer(context: vscode.ExtensionContext): Promise<void> {
    if (!config().get<boolean>('lsp.enabled', true)) {
        return;
    }
    // finding the server reads settings and the file system: a failure there is told
    // like a server that does not start, not left to reject the activation
    let shown = 'qb-lsp';
    try {
        const { command, args } = toolCommand(context, 'lsp.path', 'qb-lsp', 'lsp');
        shown = [command, ...args].join(' ');
        const serverOptions: ServerOptions = { run: { command, args }, debug: { command, args } };
        const clientOptions: LanguageClientOptions = {
            documentSelector: [
                { scheme: 'file', language: 'qbasic' },
                { scheme: 'untitled', language: 'qbasic' },
            ],
            outputChannel: serverLog,
        };
        client = new LanguageClient('qbnex', 'QBNex Language Server', serverOptions, clientOptions);
        await client.start();
    } catch (err) {
        // a client that did not start still holds its process and listeners
        await client?.dispose().catch(() => undefined);
        client = undefined;
        const msg = `QBNex: could not start the language server "${shown}": ${String(err)}. ` +
            'Set qbnex.lsp.path or qbnex.compilerPath.';
        void vscode.window.showWarningMessage(msg);
    }
}

async function stopServer(): Promise<void> {
    const c = client;
    client = undefined;
    if (c) {
        await c.stop().catch(() => undefined);
    }
}

/** The active QBasic document, saved to disk. */
async function activeSource(): Promise<vscode.TextDocument | undefined> {
    const doc = vscode.window.activeTextEditor?.document;
    if (!doc || doc.languageId !== 'qbasic') {
        void vscode.window.showErrorMessage('QBNex: open a .bas file first.');
        return undefined;
    }
    if (doc.isUntitled) {
        void vscode.window.showErrorMessage('QBNex: save the file first.');
        return undefined;
    }
    if (doc.isDirty && !(await doc.save())) {
        return undefined;
    }
    return doc;
}

/** Values for `${name}` in the settings; the file ones only when there is a file. */
function variables(doc?: vscode.TextDocument): Record<string, string> {
    const v: Record<string, string> = { exeExtension: exeExtension(process.platform), userHome: os.homedir() };
    const file = doc && !doc.isUntitled ? doc.uri.fsPath : undefined;
    if (file) {
        v.file = file;
        v.fileDirname = path.dirname(file);
        v.fileBasename = path.basename(file);
        v.fileExtname = path.extname(file);
        v.fileBasenameNoExtension = path.basename(file, path.extname(file));
    }
    const folder = (doc ? vscode.workspace.getWorkspaceFolder(doc.uri) : vscode.workspace.workspaceFolders?.[0])?.uri.fsPath
        ?? (file ? path.dirname(file) : undefined);
    if (folder) {
        v.workspaceFolder = folder;
    }
    return v;
}

/** Names a setting's `${...}` variables that were left as written. */
function reportUnknown(setting: string, unknown: string[]): void {
    if (unknown.length) {
        const names = [...new Set(unknown)].map((n) => '${' + n + '}').join(', ');
        output.appendLine(`QBNex: ${setting}: unknown variable(s) left as written: ${names}`);
    }
}

interface CompileResult {
    /** The compiler's exit code; -1 when it did not start. */
    code: number;
    /** The message was already shown (no need for the generic "compile failed"). */
    reported?: boolean;
    args: string[];
    /** When the compile started (Date.now()). */
    started: number;
}

/** Runs the compiler, streaming its output; fills the Problems panel from its messages. */
function compile(doc: vscode.TextDocument): Promise<CompileResult> {
    // only this file's last problems: another file's compile keeps its own
    const source = doc.uri.toString();
    for (const uri of compileProblemFiles.get(source) ?? []) {
        diagnostics.delete(uri);
    }
    compileProblemFiles.delete(source);
    output.show(true);
    const unknown: string[] = [];
    const args = expandArgs(config().get<string[]>('compileArgs', ['${file}']), variables(doc), process.env, unknown);
    reportUnknown('qbnex.compileArgs', unknown);
    const started = Date.now();
    const found = findCompiler(doc);
    if ('error' in found) {
        output.appendLine(found.error);
        void vscode.window.showErrorMessage(found.error);
        return Promise.resolve({ code: -1, reported: true, args, started });
    }
    const cmd = found.path;
    const shown = args.map((a) => (a.includes(' ') ? `"${a}"` : a)).join(' ');
    output.appendLine(`> ${cmd} ${shown}`);
    const dir = path.dirname(doc.uri.fsPath);
    return new Promise((resolve) => {
        let text = '';
        let settled = false;
        const finish = (code: number): void => {
            if (settled) {
                return;
            }
            settled = true;
            const byFile = new Map<string, vscode.Diagnostic[]>();
            for (const d of parseDiagnostics(text, dir, process.platform)) {
                const line = Math.max(0, d.line - 1);
                const col = d.column ? d.column - 1 : 0;
                const diag = new vscode.Diagnostic(new vscode.Range(line, col, line, Number.MAX_SAFE_INTEGER), d.message, severities[d.severity]);
                diag.source = 'qb';
                if (d.code) {
                    diag.code = d.code;
                }
                byFile.set(d.file, [...(byFile.get(d.file) ?? []), diag]);
            }
            const uris: vscode.Uri[] = [];
            for (const [file, list] of byFile) {
                const uri = vscode.Uri.file(file);
                diagnostics.set(uri, list);
                uris.push(uri);
            }
            compileProblemFiles.set(source, uris);
            resolve({ code, args, started });
        };
        let child: ChildProcessWithoutNullStreams;
        try {
            child = spawn(cmd, args, { cwd: dir, windowsHide: true });
        } catch (err) {
            // spawn throws instead of emitting 'error' for some bad commands (EINVAL)
            output.appendLine(`QBNex: cannot start "${cmd}": ${err instanceof Error ? err.message : String(err)}`);
            finish(-1);
            return;
        }
        // decoded as a stream: a character split between two chunks stays whole
        child.stdout.setEncoding('utf8');
        child.stderr.setEncoding('utf8');
        const take = (d: string): void => {
            output.append(d);
            text += d;
        };
        child.stdout.on('data', take);
        child.stderr.on('data', take);
        child.on('error', (err) => {
            output.appendLine(`QBNex: cannot start "${cmd}": ${err.message}`);
            finish(-1);
        });
        child.on('close', (code) => {
            if (settled) {
                return;
            }
            output.appendLine(code === 0 ? 'Compiled.' : `Compiler exited with code ${code}.`);
            finish(code ?? -1);
        });
    });
}

/** Runs `work` unless the file already compiles; false when it was skipped. */
async function onePerFile(key: string, work: () => Promise<void>): Promise<boolean> {
    if (compilesInFlight.has(key)) {
        return false;
    }
    compilesInFlight.add(key);
    try {
        await work();
        return true;
    } finally {
        compilesInFlight.delete(key);
    }
}

/** Compiles the file; false (with the message shown) when it failed. */
async function compileReported(doc: vscode.TextDocument): Promise<CompileResult | undefined> {
    const r = await compile(doc);
    if (r.code !== 0) {
        if (!r.reported) {
            void vscode.window.showErrorMessage('QBNex: compile failed (see the QBNex output).');
        }
        return undefined;
    }
    return r;
}

async function compileCommand(): Promise<void> {
    const doc = await activeSource();
    if (doc) {
        await onePerFile(doc.uri.toString(), async () => {
            await compileReported(doc);
        });
    }
}

/**
 * Closes the terminal of the file's last run. That ends the program, so on Windows its
 * executable can be written again; waits until VS Code reports the terminal closed.
 */
function closeRunTerminal(key: string): Promise<void> {
    const term = runTerminals.get(key);
    if (!term) {
        return Promise.resolve();
    }
    runTerminals.delete(key);
    return new Promise((resolve) => {
        const sub = vscode.window.onDidCloseTerminal((t) => {
            if (t === term) {
                done();
            }
        });
        const timer = setTimeout(done, 3000);
        function done(): void {
            clearTimeout(timer);
            sub.dispose();
            resolve();
        }
        term.dispose();
    });
}

async function runCommand(): Promise<void> {
    // the program is code from the workspace
    if (!requireTrust('run programs')) {
        return;
    }
    const doc = await activeSource();
    if (doc) {
        const key = doc.uri.toString();
        await onePerFile(key, () => runCompiled(doc, key));
    }
}

async function runCompiled(doc: vscode.TextDocument, key: string): Promise<void> {
    await closeRunTerminal(key);
    const r = await compileReported(doc);
    if (!r) {
        return;
    }
    const exe = outputPath(r.args, doc.uri.fsPath, process.platform);
    let written = false;
    try {
        const st = fs.statSync(exe);
        written = st.isFile() && writtenSince(st.mtimeMs, r.started);
    } catch {
        written = false;
    }
    if (!written) {
        void vscode.window.showErrorMessage(`QBNex: ${exe} was not written by this compile; check qbnex.compileArgs.`);
        return;
    }
    // The program is the terminal's process: no shell quoting involved.
    const name = path.basename(doc.uri.fsPath, path.extname(doc.uri.fsPath));
    const term = vscode.window.createTerminal({ name: `QBNex: ${name}`, cwd: path.dirname(doc.uri.fsPath), shellPath: exe });
    runTerminals.set(key, term);
    term.show();
}
