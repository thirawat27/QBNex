// Editor features around the language server: line numbers, code statistics,
// the TODO view, $INCLUDE links, the CP437 chart, and the qbnex task type.

import * as crypto from 'node:crypto';
import * as fs from 'node:fs';
import * as path from 'node:path';
import * as vscode from 'vscode';
import {
    CONTROL_NAMES, CP437, codeStats, findTodos, includeDirectives, removeLineNumbers, renumberLines, resolveInclude,
    TodoItem,
} from './editorTools';

/** What a qbnex task runs; `error` when the compiler cannot be found. */
export type BuildCommand = { command: string; args: string[]; cwd: string } | { error: string };

interface LspPosition {
    line: number;
    character: number;
}

interface LspLocation {
    uri: string;
    range: { start: LspPosition; end: LspPosition };
}

const SOURCE_GLOB ='**/*.{bas,bi,bm,BAS,BI,BM}';

function config(): vscode.WorkspaceConfiguration {
    return vscode.workspace.getConfiguration('qbnex');
}

function qbEditor(): vscode.TextEditor | undefined {
    const e = vscode.window.activeTextEditor;
    if (!e || e.document.languageId !== 'qbasic') {
        void vscode.window.showErrorMessage('QBNex: open a .bas file first.');
        return undefined;
    }
    return e;
}

/** Replaces the lines whose text changed; the line count stays the same. */
async function replaceLines(editor: vscode.TextEditor, newText: string): Promise<boolean> {
    const doc = editor.document;
    const lines = newText.split(/\r?\n/);
    return editor.edit((b) => {
        for (let i = 0; i < doc.lineCount && i < lines.length; i++) {
            const line = doc.lineAt(i);
            if (line.text !== lines[i]) {
                b.replace(line.range, lines[i]);
            }
        }
    });
}

async function removeLineNumbersCommand(): Promise<void> {
    const editor = qbEditor();
    if (!editor) {
        return;
    }
    const r = removeLineNumbers(editor.document.getText());
    if (r.removed === 0) {
        void vscode.window.showInformationMessage(r.kept
            ? `QBNex: every line number here is used by a jump (${r.kept}); none removed.`
            : 'QBNex: there are no line numbers to remove.');
        return;
    }
    await replaceLines(editor, r.text);
    const kept = r.kept ? ` Kept ${r.kept} that GOTO, GOSUB, RESTORE, ... use.` : '';
    void vscode.window.showInformationMessage(`QBNex: removed ${r.removed} line number(s).${kept}`);
}

async function askNumber(prompt: string, value: number): Promise<number | undefined> {
    const s = await vscode.window.showInputBox({
        prompt,
        value: String(value),
        validateInput: (v) => (/^\s*[1-9]\d*\s*$/.test(v) ? undefined : 'A whole number from 1 up'),
    });
    return s === undefined ? undefined : Number(s.trim());
}

async function renumberCommand(): Promise<void> {
    const editor = qbEditor();
    if (!editor) {
        return;
    }
    const start = await askNumber('First line number', config().get<number>('lineNumbers.start', 10));
    if (start === undefined) {
        return;
    }
    const step = await askNumber('Step between line numbers', config().get<number>('lineNumbers.step', 10));
    if (step === undefined) {
        return;
    }
    const r = renumberLines(editor.document.getText(), start, step);
    if (r.renumbered === 0) {
        void vscode.window.showInformationMessage('QBNex: no line has a number to renumber.');
        return;
    }
    await replaceLines(editor, r.text);
    const missing = r.missing.length ? ` Jumps to lines that do not exist were left: ${r.missing.join(', ')}.` : '';
    void vscode.window.showInformationMessage(`QBNex: renumbered ${r.renumbered} line(s) and ${r.jumps} jump(s).${missing}`);
}

function statsCommand(): void {
    const editor = qbEditor();
    if (!editor) {
        return;
    }
    const s = codeStats(editor.document.getText());
    const detail = [
        `Lines: ${s.lines} (code ${s.code}, comments ${s.comments}, blank ${s.blank})`,
        `SUBs: ${s.subs}   FUNCTIONs: ${s.functions}   TYPEs: ${s.types}`,
        `Line numbers: ${s.lineNumbers}   $INCLUDEs: ${s.includes}`,
    ].join('\n');
    void vscode.window.showInformationMessage(`Code statistics: ${path.basename(editor.document.fileName)}`, { modal: true, detail });
}

/** Status bar item with the active file's SUB / FUNCTION / code line counts. */
function statsStatusBar(context: vscode.ExtensionContext): void {
    const item = vscode.window.createStatusBarItem('qbnex.codeStats', vscode.StatusBarAlignment.Right, 100);
    item.name = 'QBNex code statistics';
    item.command = 'qbnex.showCodeStats';
    let timer: NodeJS.Timeout | undefined;
    const update = (): void => {
        const doc = vscode.window.activeTextEditor?.document;
        if (!doc || doc.languageId !== 'qbasic' || !config().get<boolean>('codeStats.statusBar', true)) {
            item.hide();
            return;
        }
        const s = codeStats(doc.getText());
        item.text = `$(symbol-method) ${s.subs} $(symbol-function) ${s.functions} $(code) ${s.code}`;
        item.tooltip = `${s.subs} SUB, ${s.functions} FUNCTION, ${s.code} lines of code (${s.lines} lines). Click for more.`;
        item.show();
    };
    const later = (): void => {
        clearTimeout(timer);
        timer = setTimeout(update, 300);
    };
    context.subscriptions.push(
        item,
        { dispose: () => clearTimeout(timer) },
        vscode.window.onDidChangeActiveTextEditor(update),
        vscode.workspace.onDidChangeTextDocument((e) => {
            if (e.document === vscode.window.activeTextEditor?.document) {
                later();
            }
        }),
        vscode.workspace.onDidChangeConfiguration((e) => {
            if (e.affectsConfiguration('qbnex.codeStats')) {
                update();
            }
        }),
    );
    update();
}

type TodoNode = { file: vscode.Uri; items: TodoItem[] } | { file: vscode.Uri; item: TodoItem };

/** The QBNex TODOs view: TODO, FIXME, BUG, HACK and NOTE comments of the workspace's sources. */
class TodoTree implements vscode.TreeDataProvider<TodoNode> {
    private readonly changed = new vscode.EventEmitter<TodoNode | undefined>();
    readonly onDidChangeTreeData = this.changed.event;
    private files = new Map<string, { uri: vscode.Uri; items: TodoItem[] }>();

    async scanAll(): Promise<void> {
        const next = new Map<string, { uri: vscode.Uri; items: TodoItem[] }>();
        const uris = await vscode.workspace.findFiles(SOURCE_GLOB, '**/node_modules/**', 5000);
        for (const uri of uris) {
            const items = await this.read(uri);
            if (items.length) {
                next.set(uri.toString(), { uri, items });
            }
        }
        this.files = next;
        void vscode.commands.executeCommand('setContext', 'qbnex.hasSources', uris.length > 0);
        this.changed.fire(undefined);
    }

    private async read(uri: vscode.Uri): Promise<TodoItem[]> {
        const open = vscode.workspace.textDocuments.find((d) => d.uri.toString() === uri.toString());
        if (open) {
            return findTodos(open.getText());
        }
        try {
            const bytes = await vscode.workspace.fs.readFile(uri);
            // QBasic sources are often CP437 or Latin-1: the tags are ASCII either way
            return findTodos(Buffer.from(bytes).toString('latin1'));
        } catch {
            return [];
        }
    }

    async update(uri: vscode.Uri, text?: string): Promise<void> {
        const items = text === undefined ? await this.read(uri) : findTodos(text);
        if (items.length) {
            this.files.set(uri.toString(), { uri, items });
        } else if (!this.files.delete(uri.toString())) {
            return;
        }
        this.changed.fire(undefined);
    }

    remove(uri: vscode.Uri): void {
        if (this.files.delete(uri.toString())) {
            this.changed.fire(undefined);
        }
    }

    getChildren(node?: TodoNode): TodoNode[] {
        if (!node) {
            return [...this.files.values()]
                .sort((a, b) => a.uri.fsPath.localeCompare(b.uri.fsPath))
                .map((f) => ({ file: f.uri, items: f.items }));
        }
        return 'items' in node ? node.items.map((item) => ({ file: node.file, item })) : [];
    }

    getTreeItem(node: TodoNode): vscode.TreeItem {
        if ('items' in node) {
            const t = new vscode.TreeItem(node.file, vscode.TreeItemCollapsibleState.Expanded);
            t.description = `${node.items.length}`;
            return t;
        }
        const { item } = node;
        const t = new vscode.TreeItem(`${item.tag}: ${item.text || '(no text)'}`);
        t.description = `line ${item.line + 1}`;
        t.iconPath = new vscode.ThemeIcon(item.tag === 'BUG' || item.tag === 'FIXME' ? 'bug' : item.tag === 'NOTE' ? 'note' : 'checklist');
        const pos = new vscode.Position(item.line, item.column);
        t.command = { command: 'vscode.open', title: 'Open', arguments: [node.file, { selection: new vscode.Range(pos, pos) }] };
        return t;
    }
}

function todoView(context: vscode.ExtensionContext): void {
    const tree = new TodoTree();
    const watcher = vscode.workspace.createFileSystemWatcher(SOURCE_GLOB);
    let timer: NodeJS.Timeout | undefined;
    context.subscriptions.push(
        vscode.window.registerTreeDataProvider('qbnex.todos', tree),
        vscode.commands.registerCommand('qbnex.refreshTodos', () => tree.scanAll()),
        watcher,
        watcher.onDidCreate((u) => tree.update(u)),
        watcher.onDidChange((u) => tree.update(u)),
        watcher.onDidDelete((u) => tree.remove(u)),
        { dispose: () => clearTimeout(timer) },
        vscode.workspace.onDidChangeTextDocument((e) => {
            if (e.document.languageId === 'qbasic' && e.document.uri.scheme === 'file') {
                clearTimeout(timer);
                timer = setTimeout(() => void tree.update(e.document.uri, e.document.getText()), 500);
            }
        }),
    );
    void tree.scanAll();
}

/** Ctrl+click on the file name of an `$INCLUDE` opens it. */
class IncludeLinks implements vscode.DocumentLinkProvider {
    provideDocumentLinks(doc: vscode.TextDocument): vscode.DocumentLink[] {
        const dirs: string[] = [];
        if (doc.uri.scheme === 'file') {
            dirs.push(path.dirname(doc.uri.fsPath));
        }
        for (const f of vscode.workspace.workspaceFolders ?? []) {
            dirs.push(f.uri.fsPath);
        }
        const exists = (p: string): boolean => {
            try {
                return fs.statSync(p).isFile();
            } catch {
                return false;
            }
        };
        const list = (d: string): string[] | undefined => {
            try {
                return fs.readdirSync(d);
            } catch {
                return undefined;
            }
        };
        const links: vscode.DocumentLink[] = [];
        for (const inc of includeDirectives(doc.getText())) {
            const file = resolveInclude(inc.file, dirs, exists, list);
            if (file) {
                const link = new vscode.DocumentLink(new vscode.Range(inc.line, inc.start, inc.line, inc.end), vscode.Uri.file(file));
                link.tooltip = file;
                links.push(link);
            }
        }
        return links;
    }
}

/** The editor `CHR$(n)` goes into: the active QBasic one, else the last one that was. */
let lastBasicEditor: vscode.TextEditor | undefined;

async function insertChr(n: number): Promise<void> {
    const active = vscode.window.activeTextEditor;
    const editor = active?.document.languageId === 'qbasic' ? active
        : vscode.window.visibleTextEditors.find((e) => e === lastBasicEditor);
    if (!editor) {
        void vscode.window.showErrorMessage('QBNex: open a .bas file to insert CHR$() into.');
        return;
    }
    await editor.edit((b) => {
        for (const s of editor.selections) {
            b.replace(s, `CHR$(${n})`);
        }
    });
    await vscode.window.showTextDocument(editor.document, { viewColumn: editor.viewColumn, preserveFocus: false });
}


async function insertChrCommand(): Promise<void> {
    const picks = CP437.map((c, n) => ({
        label: `${n}`,
        description: `${n === 0 || n === 32 || n === 255 ? '' : c}   &H${n.toString(16).toUpperCase().padStart(2, '0')}${CONTROL_NAMES[n] ? '   ' + CONTROL_NAMES[n] : ''}`,
        n,
    }));
    const pick = await vscode.window.showQuickPick(picks, { placeHolder: 'Character code to insert as CHR$(n)', matchOnDescription: true });
    if (pick) {
        await insertChr(pick.n);
    }
}

let chartPanel: vscode.WebviewPanel | undefined;

function chartHtml(webview: vscode.Webview): string {
    const nonce = crypto.randomBytes(16).toString('base64');
    const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
    let cells = '';
    for (let n = 0; n < 256; n++) {
        const glyph = n === 0 || n === 32 || n === 255 ? '&nbsp;' : esc(CP437[n]);
        const hex = n.toString(16).toUpperCase().padStart(2, '0');
        cells += `<button class="c" data-n="${n}" title="CHR$(${n})  &amp;H${hex}${CONTROL_NAMES[n] ? '  ' + CONTROL_NAMES[n] : ''}">` +
            `<span class="g">${glyph}</span><span class="d">${n}</span></button>`;
    }
    return `<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}';">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style nonce="${nonce}">
body { background: #0000aa; color: #aaaaaa; font-family: "Cascadia Mono", Consolas, "DejaVu Sans Mono", Menlo, monospace; margin: 0; padding: 12px; }
h1 { font-size: 14px; font-weight: normal; margin: 0 0 8px; color: #ffffff; background: #00aaaa; color: #000000; padding: 2px 8px; display: inline-block; }
p { margin: 0 0 10px; font-size: 12px; }
.grid { display: grid; grid-template-columns: repeat(16, minmax(40px, 1fr)); gap: 2px; max-width: 900px; }
.c { background: #000000; color: #aaaaaa; border: 1px solid #5555ff; padding: 4px 0; cursor: pointer; font: inherit; display: flex; flex-direction: column; align-items: center; }
.c:hover, .c:focus { background: #aaaaaa; color: #0000aa; outline: none; }
.g { font-size: 20px; line-height: 24px; min-height: 24px; }
.d { font-size: 10px; color: #55ffff; }
.c:hover .d, .c:focus .d { color: #000000; }
#status { margin-top: 10px; font-size: 12px; color: #ffff55; min-height: 16px; }
</style></head><body>
<h1>ASCII / CP437</h1>
<p>Click a character to insert CHR$(n) at the cursor in the .bas file.</p>
<div class="grid">${cells}</div>
<div id="status"></div>
<script nonce="${nonce}">
const vscode = acquireVsCodeApi();
const status = document.getElementById('status');
document.querySelectorAll('.c').forEach((b) => {
  b.addEventListener('click', () => vscode.postMessage({ insert: Number(b.dataset.n) }));
  b.addEventListener('mouseenter', () => { status.textContent = b.title; });
  b.addEventListener('focus', () => { status.textContent = b.title; });
});
</script></body></html>`;
}

function showChart(context: vscode.ExtensionContext): void {
    if (chartPanel) {
        chartPanel.reveal(vscode.ViewColumn.Beside, true);
        return;
    }
    chartPanel = vscode.window.createWebviewPanel('qbnex.asciiChart', 'ASCII Chart (CP437)', { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true }, {
        enableScripts: true,
        localResourceRoots: [],
    });
    chartPanel.webview.html = chartHtml(chartPanel.webview);
    chartPanel.webview.onDidReceiveMessage((m: { insert?: unknown }) => {
        const n = Number(m?.insert);
        if (Number.isInteger(n) && n >= 0 && n <= 255) {
            void insertChr(n);
        }
    }, undefined, context.subscriptions);
    chartPanel.onDidDispose(() => {
        chartPanel = undefined;
    }, undefined, context.subscriptions);
}

/** A task of type `qbnex` as tasks.json writes it. */
interface QbnexTaskDefinition extends vscode.TaskDefinition {
    file?: string;
    args?: string[];
}

const MATCHERS = ['$qbnex', '$qbnex-warning', '$qbnex-lint'];

/** The source a task builds: its `file` (relative to its folder), else the active .bas file. */
function taskFile(def: QbnexTaskDefinition, scope: vscode.WorkspaceFolder | vscode.TaskScope | undefined): string | undefined {
    if (def.file) {
        const folder = typeof scope === 'object' ? scope.uri.fsPath : vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
        return folder && !path.isAbsolute(def.file) ? path.join(folder, def.file) : def.file;
    }
    const doc = vscode.window.activeTextEditor?.document;
    return doc?.languageId === 'qbasic' && doc.uri.scheme === 'file' ? doc.uri.fsPath : undefined;
}

function buildTask(def: QbnexTaskDefinition, scope: vscode.WorkspaceFolder | vscode.TaskScope, name: string,
    command: (file: string) => BuildCommand): vscode.Task {
    const file = taskFile(def, scope);
    let execution: vscode.ProcessExecution | vscode.CustomExecution;
    const r: BuildCommand = file ? command(file) : { error: 'QBNex: open a .bas file, or give the task a "file".' };
    if ('error' in r) {
        // the reason, in the task terminal, instead of a task that runs the wrong thing
        const error = r.error;
        execution = new vscode.CustomExecution(async () => {
            const written = new vscode.EventEmitter<string>();
            const closed = new vscode.EventEmitter<number>();
            return {
                onDidWrite: written.event,
                onDidClose: closed.event,
                open: () => {
                    written.fire(error + '\r\n');
                    closed.fire(1);
                },
                close: () => undefined,
            };
        });
    } else {
        execution = new vscode.ProcessExecution(r.command, [...r.args, ...(def.args ?? [])], { cwd: r.cwd, env: { NO_COLOR: '1' } });
    }
    const task = new vscode.Task(def, scope, name, 'qbnex', execution, MATCHERS);
    task.group = vscode.TaskGroup.Build;
    task.presentationOptions = { reveal: vscode.TaskRevealKind.Always, clear: true };
    return task;
}

function taskProvider(context: vscode.ExtensionContext, command: (file: string) => BuildCommand): void {
    context.subscriptions.push(vscode.tasks.registerTaskProvider('qbnex', {
        provideTasks: () => {
            const doc = vscode.window.activeTextEditor?.document;
            if (doc?.languageId !== 'qbasic' || doc.uri.scheme !== 'file') {
                return [];
            }
            const scope = vscode.workspace.getWorkspaceFolder(doc.uri) ?? vscode.TaskScope.Workspace;
            return [buildTask({ type: 'qbnex' }, scope, 'Build current file', command)];
        },
        resolveTask: (task) => {
            const def = task.definition as QbnexTaskDefinition;
            return buildTask(def, task.scope ?? vscode.TaskScope.Workspace, task.name, command);
        },
    }));
}

export function registerFeatures(context: vscode.ExtensionContext, command: (file: string) => BuildCommand): void {
    context.subscriptions.push(
        vscode.commands.registerCommand('qbnex.removeLineNumbers', removeLineNumbersCommand),
        vscode.commands.registerCommand('qbnex.renumberLines', renumberCommand),
        vscode.commands.registerCommand('qbnex.showCodeStats', statsCommand),
        vscode.commands.registerCommand('qbnex.showAsciiChart', () => showChart(context)),
        vscode.commands.registerCommand('qbnex.insertChr', insertChrCommand),
        // the language server's call-count lenses: (uri, position, locations) as JSON
        vscode.commands.registerCommand('qbnex.showReferences', (uri: string, at: LspPosition, places: LspLocation[]) => {
            const pos = (p: LspPosition): vscode.Position => new vscode.Position(p.line, p.character);
            const locations = (places ?? []).map((l) => new vscode.Location(vscode.Uri.parse(l.uri), new vscode.Range(pos(l.range.start), pos(l.range.end))));
            return vscode.commands.executeCommand('editor.action.showReferences', vscode.Uri.parse(uri), pos(at), locations);
        }),
        vscode.languages.registerDocumentLinkProvider({ language: 'qbasic' }, new IncludeLinks()),
        vscode.window.onDidChangeActiveTextEditor((e) => {
            if (e?.document.languageId === 'qbasic') {
                lastBasicEditor = e;
            }
        }),
    );
    if (vscode.window.activeTextEditor?.document.languageId === 'qbasic') {
        lastBasicEditor = vscode.window.activeTextEditor;
    }
    statsStatusBar(context);
    todoView(context);
    taskProvider(context, command);
}

