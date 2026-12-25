// QBNex BASIC extension: starts qb-lsp, registers the qb-dap debugger and
// provides the Run/Debug/Compile commands, tasks and the status bar item.

import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import * as vscode from 'vscode';
import { LanguageClient, LanguageClientOptions, ServerOptions, State } from 'vscode-languageclient/node';
import {
    compilerVersion, completeDebugConfig, expandArgs, expandHome, expandVariables, exeExtension, findOnPath, outputPath, parseDiagnostics, ProgramEnd,
    projectFolder, qbitInstallRequest, resolveCompiler, resolveTool, serialQueue, ServerState, startProgram, Status, statusView,
    stopPrograms, ToolCommand, writtenSince,
} from './util';

let client: LanguageClient | undefined;
let output: vscode.OutputChannel;
let serverLog: vscode.LogOutputChannel;
let diagnostics: vscode.DiagnosticCollection;
let statusItem: vscode.StatusBarItem;
const status: Status = { server: 'off' };
/** The program last worked on: what the commands take from a tab that is no text (the get-started page). */
let lastSource: vscode.TextDocument | undefined;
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
        vscode.commands.registerCommand('qbnex.compile', (uri?: unknown) => compileCommand(uri)),
        vscode.commands.registerCommand('qbnex.run', (uri?: unknown) => runCommand(uri)),
        vscode.commands.registerCommand('qbnex.debug', (uri?: unknown) => debugCommand(uri)),
        vscode.commands.registerCommand('qbnex.newFile', (sample?: unknown) => newFile(sample === true)),
        vscode.commands.registerCommand('qbnex.showMenu', () => showMenu(context)),
        vscode.commands.registerCommand('qbnex.showOutput', () => output.show()),
        vscode.commands.registerCommand('qbnex.getStarted', () =>
            vscode.commands.executeCommand('workbench.action.openWalkthrough', `${context.extension.id}#start`)),
        vscode.tasks.registerTaskProvider('qbnex', {
            provideTasks: () => [makeTask({ type: 'qbnex', task: 'compile' }), makeTask({ type: 'qbnex', task: 'run' })],
            resolveTask: (t) => makeTask(t.definition, t.scope),
        }),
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
            if (e.affectsConfiguration('qbnex.compilerPath')) {
                void checkCompiler();
            }
            if (e.affectsConfiguration('qbnex.lsp') || e.affectsConfiguration('qbnex.compilerPath')) {
                await restartServer(context);
            }
        }),
    );
    statusItem = vscode.window.createStatusBarItem('qbnex.status', vscode.StatusBarAlignment.Right, 100);
    statusItem.name = 'QBNex';
    statusItem.command = 'qbnex.showMenu';
    const editorChanged = (editor: vscode.TextEditor | undefined): void => {
        if (editor?.document.languageId === 'qbasic') {
            lastSource = editor.document;
        }
        showStatus();
    };
    context.subscriptions.push(
        statusItem,
        vscode.window.onDidChangeActiveTextEditor(editorChanged),
        // (a document whose language is changed is closed and opened again)
        vscode.workspace.onDidOpenTextDocument(() => editorChanged(vscode.window.activeTextEditor)),
        vscode.workspace.onDidCloseTextDocument((doc) => {
            if (doc === lastSource) {
                lastSource = undefined;
            }
        }),
        vscode.workspace.onDidGrantWorkspaceTrust(() => checkCompiler()),
        vscode.debug.onDidStartDebugSession((session) => {
            if (session.type === 'qbnex') {
                void vscode.commands.executeCommand('setContext', 'qbnex.debugged', true);
            }
        }),
    );
    editorChanged(vscode.window.activeTextEditor);
    void checkCompiler();
    // The get-started page and a task need no server, and may come before QBNex is installed.
    if (!vscode.workspace.textDocuments.some((d) => d.languageId === 'qbasic')) {
        const first = vscode.workspace.onDidOpenTextDocument((d) => {
            if (d.languageId === 'qbasic') {
                first.dispose();
                void serverTasks(async () => {
                    // (a restart may have started it)
                    if (!client) {
                        await startServer(context);
                    }
                });
            }
        });
        context.subscriptions.push(first);
        return;
    }
    // in the queue too: a setting changed while it starts restarts it afterwards
    await serverTasks(() => startServer(context));
}

export async function deactivate(): Promise<void> {
    // a compile left behind would go on without anyone to read it
    stopPrograms();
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

/** Shows the status item for a QBasic editor, with what is known now. */
function showStatus(): void {
    const view = statusView(status);
    statusItem.text = view.text;
    statusItem.tooltip = [...view.tooltip, 'Click for the QBNex menu'].join('\n');
    statusItem.backgroundColor = view.problem ? new vscode.ThemeColor('statusBarItem.warningBackground') : undefined;
    if (vscode.window.activeTextEditor?.document.languageId === 'qbasic') {
        statusItem.show();
    } else {
        statusItem.hide();
    }
}

function setServerState(state: ServerState): void {
    status.server = state;
    showStatus();
}

/** The number of the last compiler check: an older one that ends later says nothing. */
let compilerCheck = 0;

/** Finds the compiler and asks its version, for the status bar and the get-started page. */
async function checkCompiler(): Promise<void> {
    const check = ++compilerCheck;
    const found = findCompiler(lastSource);
    let version: string | undefined;
    // (a compiler path in the workspace is code from the workspace)
    if ('path' in found && vscode.workspace.isTrusted) {
        let text = '';
        const program = startProgram(found.path, ['--version'], path.dirname(found.path), (d) => {
            text += d;
        });
        const timer = setTimeout(() => program.stop(), 10_000);
        await program.done;
        clearTimeout(timer);
        version = compilerVersion(text);
    }
    if (check === compilerCheck) {
        status.compilerError = 'error' in found ? found.error : undefined;
        status.version = version;
        void vscode.commands.executeCommand('setContext', 'qbnex.compilerFound', !status.compilerError);
        showStatus();
    }
}

/** The menu of the status bar item: what can be done with the program, then the tools. */
async function showMenu(context: vscode.ExtensionContext): Promise<void> {
    void checkCompiler();
    interface Item extends vscode.QuickPickItem {
        run?: () => unknown;
    }
    const command = (label: string, id: string, ...args: unknown[]): Item => ({ label, run: () => vscode.commands.executeCommand(id, ...args) });
    const view = statusView(status);
    const picked = await vscode.window.showQuickPick<Item>([
        command('$(play) Run BASIC Program', 'qbnex.run'),
        command('$(debug-alt) Debug BASIC Program', 'qbnex.debug'),
        command('$(tools) Compile BASIC Program', 'qbnex.compile'),
        command('$(new-file) New BASIC File', 'qbnex.newFile'),
        { label: 'Tools', kind: vscode.QuickPickItemKind.Separator },
        command('$(refresh) Restart Language Server', 'qbnex.restartServer'),
        command('$(output) Show Compiler Output', 'qbnex.showOutput'),
        { label: '$(output) Show Language Server Output', run: () => serverLog.show() },
        command('$(gear) Open Settings', 'workbench.action.openSettings', `@ext:${context.extension.id}`),
        command('$(book) Get Started with QBNex', 'qbnex.getStarted'),
    ], { title: 'QBNex', placeHolder: view.tooltip.join(' · ') });
    await picked?.run?.();
}

/** Opens a new, unsaved BASIC file; `sample`: with a first program in it. */
async function newFile(sample: boolean): Promise<void> {
    const content = sample ? "' A first program: Ctrl+F5 runs it, F5 debugs it.\nFOR i = 1 TO 5\n    PRINT i; \"squared is\"; i * i\nNEXT i\n" : '';
    await vscode.window.showTextDocument(await vscode.workspace.openTextDocument({ language: 'qbasic', content }));
}

/** A tool's command line (qb-lsp, qb-dap): see resolveTool for the order. Throws when there is none. */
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
        platform: process.platform,
        env: process.env,
        home: os.homedir(),
        exists: isFile,
    });
    if (!r.command) {
        throw new Error('error' in found ? found.error : `${tool} was not found.`);
    }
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
        setServerState('off');
        return;
    }
    setServerState('starting');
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
        const started = new LanguageClient('qbnex', 'QBNex Language Server', serverOptions, clientOptions);
        client = started;
        started.onDidChangeState((e) => {
            // (one that was replaced or stopped on purpose no longer counts)
            if (client === started) {
                setServerState(e.newState === State.Running ? 'running' : e.newState === State.Starting ? 'starting' : 'failed');
            }
        });
        await started.start();
    } catch (err) {
        // a client that did not start still holds its process and listeners
        await client?.dispose().catch(() => undefined);
        client = undefined;
        setServerState('failed');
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

/**
 * The program a command is for, saved to disk: the file it was called on (a menu gives its
 * URI), else the active editor's, else the last one when the active tab is no text.
 */
async function sourceFile(uri?: unknown): Promise<vscode.TextDocument | undefined> {
    const active = vscode.window.activeTextEditor?.document ?? lastSource;
    let doc = uri instanceof vscode.Uri ? await vscode.workspace.openTextDocument(uri) : active;
    // (a .bas file chosen in the explorer can have the language of another extension)
    if (!doc || (doc.languageId !== 'qbasic' && !(uri instanceof vscode.Uri && /\.bas$/i.test(uri.path)))) {
        void vscode.window.showErrorMessage('QBNex: open a .bas file first.');
        return undefined;
    }
    if (doc.isUntitled) {
        // asks for a name
        const saved = await vscode.workspace.save(doc.uri);
        doc = saved && await vscode.workspace.openTextDocument(saved);
    } else if (doc.isDirty && !(await doc.save())) {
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
    /** The compiler's exit code; -1 when it did not start or was cancelled. */
    code: number;
    /** The message was already shown (no need for the generic "compile failed"). */
    reported?: boolean;
    args: string[];
    /** When the compile started (Date.now()). */
    started: number;
}

/** How a task compiles: with more switches, and its output in the task's own terminal. */
interface TaskRun {
    args: string[];
    log: (text: string) => void;
    /** Fires when the task is ended. */
    ended: vscode.Event<void>;
}

/** Runs the compiler, streaming its output; fills the Problems panel from its messages. */
async function compile(doc: vscode.TextDocument, task?: TaskRun): Promise<CompileResult> {
    const log = task?.log ?? ((text: string) => output.append(text));
    // only this file's last problems: another file's compile keeps its own
    const source = doc.uri.toString();
    for (const uri of compileProblemFiles.get(source) ?? []) {
        diagnostics.delete(uri);
    }
    compileProblemFiles.delete(source);
    if (!task) {
        output.show(true);
    }
    const unknown: string[] = [];
    const args = expandArgs([...config().get<string[]>('compileArgs', ['${file}']), ...(task?.args ?? [])], variables(doc), process.env, unknown);
    reportUnknown('qbnex.compileArgs', unknown);
    const started = Date.now();
    const found = findCompiler(doc);
    if ('error' in found) {
        log(`${found.error}\n`);
        void vscode.window.showErrorMessage(found.error);
        return { code: -1, reported: true, args, started };
    }
    const cmd = found.path;
    const shown = args.map((a) => (a.includes(' ') ? `"${a}"` : a)).join(' ');
    log(`> ${cmd} ${shown}\n`);
    const dir = path.dirname(doc.uri.fsPath);
    let text = '';
    const work = (cancelled: vscode.Event<unknown>): Promise<ProgramEnd> => {
        const compiler = startProgram(cmd, args, dir, (d) => {
            log(d);
            text += d;
        });
        const sub = cancelled(() => compiler.stop());
        return compiler.done.finally(() => sub.dispose());
    };
    const progress = { location: vscode.ProgressLocation.Notification, title: `QBNex: compiling ${path.basename(doc.uri.fsPath)}`, cancellable: true };
    const end = await (task ? work(task.ended) : vscode.window.withProgress(progress, (_progress, token) => work(token.onCancellationRequested)));
    if (end.stopped) {
        log('Compile cancelled.\n');
        return { code: -1, reported: true, args, started };
    }
    log(`${end.error ? `QBNex: cannot start "${cmd}": ${end.error}` : end.code === 0 ? 'Compiled.' : `Compiler exited with code ${end.code}.`}\n`);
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
    return { code: end.code, args, started };
}

/** Runs `work` unless the file already compiles, and says so when it does; whether `work` succeeded. */
async function onePerFile(doc: vscode.TextDocument, work: () => Promise<boolean>): Promise<boolean> {
    const key = doc.uri.toString();
    if (compilesInFlight.has(key)) {
        void vscode.window.showInformationMessage(`QBNex: ${path.basename(doc.uri.fsPath)} is still compiling.`);
        return false;
    }
    compilesInFlight.add(key);
    try {
        return await work();
    } finally {
        compilesInFlight.delete(key);
    }
}

/** Compiles the file; undefined (with the message shown) when it failed. */
async function compileReported(doc: vscode.TextDocument, task?: TaskRun): Promise<CompileResult | undefined> {
    const r = await compile(doc, task);
    if (r.code !== 0) {
        if (!r.reported && !task) {
            void vscode.window.showErrorMessage('QBNex: compile failed (see the QBNex output).');
        }
        return undefined;
    }
    return r;
}

/** The Compile and Run commands and tasks; whether they succeeded. */
async function compileCommand(uri?: unknown, task?: TaskRun): Promise<boolean> {
    const doc = await sourceFile(uri);
    return !!doc && onePerFile(doc, async () => !!(await compileReported(doc, task)));
}

async function runCommand(uri?: unknown, task?: TaskRun): Promise<boolean> {
    // the program is code from the workspace
    if (!requireTrust('run programs')) {
        return false;
    }
    const doc = await sourceFile(uri);
    return !!doc && onePerFile(doc, () => runCompiled(doc, doc.uri.toString(), task));
}

async function debugCommand(uri?: unknown): Promise<void> {
    const doc = await sourceFile(uri);
    if (doc) {
        const name = `Debug ${path.basename(doc.uri.fsPath)}`;
        await vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(doc.uri), { type: 'qbnex', request: 'launch', name, program: doc.uri.fsPath });
    }
}

/** The task of a definition: Compile or Run of its `file`, else of the active one. */
function makeTask(definition: vscode.TaskDefinition, scope?: vscode.WorkspaceFolder | vscode.TaskScope): vscode.Task {
    const run = definition.task === 'run';
    const execution = new vscode.CustomExecution(async (): Promise<vscode.Pseudoterminal> => {
        const write = new vscode.EventEmitter<string>();
        const close = new vscode.EventEmitter<number>();
        const ended = new vscode.EventEmitter<void>();
        const log = (text: string): void => write.fire(text.replace(/\r?\n/g, '\r\n'));
        const start = async (): Promise<boolean> => {
            const file: unknown = definition.file;
            let uri: vscode.Uri | undefined;
            if (typeof file === 'string' && file) {
                const vars = variables(vscode.window.activeTextEditor?.document);
                const folder = typeof scope === 'object' ? scope.uri.fsPath : vars.workspaceFolder ?? '';
                uri = vscode.Uri.file(path.resolve(folder, expandVariables(file, vars, process.env)));
            }
            const args = Array.isArray(definition.args) ? definition.args.map(String) : [];
            return (run ? runCommand : compileCommand)(uri, { args, log, ended: ended.event });
        };
        return {
            onDidWrite: write.event,
            onDidClose: close.event,
            open: () => void start().catch((err: unknown) => {
                log(`QBNex: ${err instanceof Error ? err.message : String(err)}\n`);
                return false;
            }).then((ok) => close.fire(ok ? 0 : 1)),
            close: () => ended.fire(),
        };
    });
    const task = new vscode.Task(definition, scope ?? vscode.TaskScope.Workspace, run ? 'run' : 'compile', 'qbnex', execution, []);
    task.group = run ? undefined : vscode.TaskGroup.Build;
    const name = typeof definition.file === 'string' ? definition.file : 'the active .bas file';
    task.detail = run ? `Compile ${name}, then start it` : `Compile ${name}`;
    return task;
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

async function runCompiled(doc: vscode.TextDocument, key: string, task?: TaskRun): Promise<boolean> {
    await closeRunTerminal(key);
    const r = await compileReported(doc, task);
    if (!r) {
        return false;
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
        return false;
    }
    // The program is the terminal's process: no shell quoting involved.
    const name = path.basename(doc.uri.fsPath, path.extname(doc.uri.fsPath));
    const term = vscode.window.createTerminal({ name: `QBNex: ${name}`, cwd: path.dirname(doc.uri.fsPath), shellPath: exe });
    runTerminals.set(key, term);
    term.show();
    return true;
}
