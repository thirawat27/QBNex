// Editor tools that work on the source text alone (no VS Code API, so the tests can
// load them): line numbers, code statistics, TODO comments, $INCLUDE directives and
// the CP437 character table.

import * as path from 'node:path';

/** A piece of one source line. */
interface Piece {
    kind: 'word' | 'number' | 'string' | 'comment' | 'other';
    text: string;
    /** Column (UTF-16 index) where the piece starts. */
    start: number;
}

/** Splits one line into words, numbers, strings, a comment and single characters. */
function pieces(line: string): Piece[] {
    const out: Piece[] = [];
    let i = 0;
    let statementStart = true;
    while (i < line.length) {
        const c = line[i];
        if (c === ' ' || c === '\t') {
            i++;
            continue;
        }
        const start = i;
        if (c === "'") {
            out.push({ kind: 'comment', text: line.slice(i), start });
            break;
        }
        if (c === '"') {
            const close = line.indexOf('"', i + 1);
            i = close < 0 ? line.length : close + 1;
            out.push({ kind: 'string', text: line.slice(start, i), start });
            statementStart = false;
            continue;
        }
        let m: RegExpExecArray | null;
        const rest = line.slice(i);
        if ((m = /^[A-Za-z_][A-Za-z0-9_.]*[%&!#$~`]*/.exec(rest))) {
            if (statementStart && /^REM$/i.test(m[0])) {
                out.push({ kind: 'comment', text: rest, start });
                break;
            }
            out.push({ kind: 'word', text: m[0], start });
            i += m[0].length;
            statementStart = false;
            continue;
        }
        if ((m = /^(?:&[HhOoBb][0-9A-Fa-f]+|\d+(?:\.\d*)?(?:[EeDd][+-]?\d+)?|\.\d+(?:[EeDd][+-]?\d+)?)[%&!#~`]*/.exec(rest))) {
            out.push({ kind: 'number', text: m[0], start });
            i += m[0].length;
            statementStart = false;
            continue;
        }
        out.push({ kind: 'other', text: c, start });
        i++;
        statementStart = c === ':';
    }
    return out;
}

/** Text split into lines, with the line break it used and whether it ends with one. */
interface Lines {
    lines: string[];
    eol: string;
    trailing: boolean;
}

function splitLines(text: string): Lines {
    const eol = /\r\n/.test(text) ? '\r\n' : '\n';
    const lines = text.split(/\r?\n/);
    const trailing = lines.length > 1 && lines[lines.length - 1] === '';
    if (trailing) {
        lines.pop();
    }
    return { lines, eol, trailing };
}

function joinLines(l: Lines): string {
    return l.lines.join(l.eol) + (l.trailing ? l.eol : '');
}

/** A line ending in ` _` goes on: the next line's first number is not a line number. */
function continues(line: string): boolean {
    const code = pieces(line).filter((p) => p.kind !== 'comment');
    const last = code[code.length - 1];
    return last !== undefined && last.kind === 'word' && last.text === '_';
}

/** Keywords followed by a line number: `GOTO 100`, `THEN 100`, `RESTORE 100`, ... */
const JUMP_WORDS = new Set(['GOTO', 'GOSUB', 'THEN', 'ELSE', 'RESTORE', 'RESUME', 'RETURN', 'RUN']);

/** Where a line number is: line, start and end column, and the number. */
export interface NumberSpot {
    line: number;
    start: number;
    end: number;
    value: string;
}

/** The line numbers that start lines, and the numbers jumps refer to. */
export function lineNumberSpots(text: string): { labels: NumberSpot[]; jumps: NumberSpot[] } {
    const { lines } = splitLines(text);
    const labels: NumberSpot[] = [];
    const jumps: NumberSpot[] = [];
    let continued = false;
    lines.forEach((line, n) => {
        const ps = pieces(line);
        const first = ps[0];
        if (!continued && first?.kind === 'number' && /^\d+$/.test(first.text)) {
            labels.push({ line: n, start: first.start, end: first.start + first.text.length, value: first.text });
        }
        continued = continues(line);
        let afterJump = false;
        let inList = false;
        let inData = false;
        ps.forEach((p, i) => {
            if (i === 0 && labels.length && labels[labels.length - 1].line === n && p.kind === 'number') {
                return;
            }
            if (inData) {
                if (p.kind === 'other' && p.text === ':') {
                    inData = false;
                }
                return;
            }
            const up = p.text.toUpperCase();
            if (p.kind === 'number' && /^\d+$/.test(p.text) && (afterJump || inList)) {
                jumps.push({ line: n, start: p.start, end: p.start + p.text.length, value: p.text });
            }
            if (p.kind === 'word' && up === 'DATA') {
                inData = true;
            }
            afterJump = p.kind === 'word' && JUMP_WORDS.has(up);
            if (p.kind === 'word' && (up === 'GOTO' || up === 'GOSUB')) {
                inList = true;
            } else if (!(p.kind === 'number' || (p.kind === 'other' && p.text === ','))) {
                inList = false;
            }
        });
    });
    return { labels, jumps };
}

/** Same number: `0100` is line 100. */
function sameNumber(a: string, b: string): boolean {
    return BigInt(a) === BigInt(b);
}

/** Puts `spots` (sorted by line and column) back into `lines` with new texts. */
function replaceSpots(lines: string[], edits: { spot: NumberSpot; text: string }[]): void {
    const sorted = [...edits].sort((a, b) => b.spot.line - a.spot.line || b.spot.start - a.spot.start);
    for (const { spot, text } of sorted) {
        const l = lines[spot.line];
        lines[spot.line] = l.slice(0, spot.start) + text + l.slice(spot.end);
    }
}

export interface RemoveResult {
    text: string;
    removed: number;
    /** Numbers left because a GOTO, GOSUB, RESTORE, ... uses them. */
    kept: number;
}

/**
 * Removes the line numbers nothing jumps to. A number that a GOTO, GOSUB, THEN,
 * RESTORE, RESUME, RETURN or RUN uses stays, so the program still runs the same.
 */
export function removeLineNumbers(text: string): RemoveResult {
    const l = splitLines(text);
    const { labels, jumps } = lineNumberSpots(text);
    const edits: { spot: NumberSpot; text: string }[] = [];
    let kept = 0;
    for (const spot of labels) {
        if (jumps.some((j) => sameNumber(j.value, spot.value))) {
            kept++;
            continue;
        }
        // the number and the blanks after it
        const after = /^[ \t]*/.exec(l.lines[spot.line].slice(spot.end))![0].length;
        edits.push({ spot: { ...spot, end: spot.end + after }, text: '' });
    }
    replaceSpots(l.lines, edits);
    return { text: joinLines(l), removed: edits.length, kept };
}

export interface RenumberResult {
    text: string;
    /** Lines that got a new number. */
    renumbered: number;
    /** Jumps changed to the new numbers. */
    jumps: number;
    /** Numbers jumped to that no line has: left as they were. */
    missing: string[];
}

/**
 * Gives the numbered lines new numbers (start, start + step, ...) in order and
 * changes every GOTO, GOSUB, THEN, RESTORE, ... to match. Lines without a number
 * keep having none. `0` after `ON ERROR GOTO` and `RESUME` is not a line, so it stays.
 */
export function renumberLines(text: string, start: number, step: number): RenumberResult {
    const first = Number.isInteger(start) && start > 0 ? start : 10;
    const by = Number.isInteger(step) && step > 0 ? step : 10;
    const l = splitLines(text);
    const { labels, jumps } = lineNumberSpots(text);
    const map = new Map<string, string>();
    const edits: { spot: NumberSpot; text: string }[] = [];
    labels.forEach((spot, i) => {
        const key = BigInt(spot.value).toString();
        const next = String(first + i * by);
        if (!map.has(key)) {
            map.set(key, next);
        }
        edits.push({ spot, text: next });
    });
    const missing = new Set<string>();
    let changedJumps = 0;
    for (const j of jumps) {
        const key = BigInt(j.value).toString();
        if (key === '0') {
            continue;
        }
        const to = map.get(key);
        if (to === undefined) {
            missing.add(j.value);
            continue;
        }
        edits.push({ spot: j, text: to });
        changedJumps++;
    }
    replaceSpots(l.lines, edits);
    return { text: joinLines(l), renumbered: labels.length, jumps: changedJumps, missing: [...missing] };
}

export interface CodeStats {
    lines: number;
    code: number;
    comments: number;
    blank: number;
    subs: number;
    functions: number;
    types: number;
    lineNumbers: number;
    includes: number;
}

/** Counts lines and definitions. SUBs and FUNCTIONs inside DECLARE LIBRARY are not counted. */
export function codeStats(text: string): CodeStats {
    const { lines } = splitLines(text);
    const s: CodeStats = { lines: text === '' ? 0 : lines.length, code: 0, comments: 0, blank: 0, subs: 0, functions: 0, types: 0, lineNumbers: 0, includes: 0 };
    let inLibrary = false;
    let continued = false;
    for (const line of lines) {
        const ps = pieces(line);
        if (ps.length === 0) {
            s.blank++;
            continued = false;
            continue;
        }
        if (/^\s*(?:\d+\s+)?(?:(?:'|REM\s+)\s*)?\$INCLUDE\s*:/i.test(line)) {
            s.includes++;
        }
        if (ps[0].kind === 'comment') {
            s.comments++;
            continued = false;
            continue;
        }
        s.code++;
        let i = 0;
        if (!continued && ps[0].kind === 'number' && /^\d+$/.test(ps[0].text)) {
            s.lineNumbers++;
            i = 1;
        }
        continued = continues(line);
        const w = (k: number): string => (ps[k]?.kind === 'word' ? ps[k].text.toUpperCase() : '');
        const head = w(i);
        if (head === 'DECLARE' && ps.slice(i).some((p) => p.kind === 'word' && /^(?:LIBRARY|DYNAMIC|CUSTOMTYPE|STATIC)$/i.test(p.text))) {
            inLibrary = true;
        } else if (head === 'END' && w(i + 1) === 'DECLARE') {
            inLibrary = false;
        } else if (!inLibrary && head === 'SUB' && ps[i + 1]?.kind === 'word') {
            s.subs++;
        } else if (!inLibrary && head === 'FUNCTION' && ps[i + 1]?.kind === 'word') {
            s.functions++;
        } else if (head === 'TYPE' && ps[i + 1]?.kind === 'word') {
            s.types++;
        }
    }
    return s;
}

/** A TODO-style comment. */
export interface TodoItem {
    line: number;
    column: number;
    tag: string;
    text: string;
}

export const TODO_TAGS = ['TODO', 'FIXME', 'BUG', 'HACK', 'NOTE'];

/** `' TODO: text` and `REM FIXME text` (tags in capitals, so `note` in prose is not one). */
export function findTodos(text: string): TodoItem[] {
    const { lines } = splitLines(text);
    const re = new RegExp(`\\b(${TODO_TAGS.join('|')})\\b:?\\s*(.*)$`);
    const out: TodoItem[] = [];
    lines.forEach((line, n) => {
        const c = pieces(line).find((p) => p.kind === 'comment');
        if (!c) {
            return;
        }
        const m = re.exec(c.text);
        if (m) {
            out.push({ line: n, column: c.start + m.index, tag: m[1], text: m[2].trim() });
        }
    });
    return out;
}

/** The file name in an `'$INCLUDE: 'file'` line and where it is. */
export interface IncludeDirective {
    line: number;
    start: number;
    end: number;
    file: string;
}

/** `'$INCLUDE: 'x.bi'`, `REM $INCLUDE: 'x.bi'` and QB64's `$INCLUDE:'x.bi'`. */
export function includeDirectives(text: string): IncludeDirective[] {
    const { lines } = splitLines(text);
    const out: IncludeDirective[] = [];
    lines.forEach((line, n) => {
        const m = /^(\s*(?:\d+\s+)?(?:(?:'|REM\s+)\s*)?\$INCLUDE\s*:\s*')([^']+)'/i.exec(line);
        if (m && m[2].trim()) {
            out.push({ line: n, start: m[1].length, end: m[1].length + m[2].length, file: m[2].trim() });
        }
    });
    return out;
}

/**
 * The file an `$INCLUDE` names: tried in each folder of `dirs` in order (the
 * including file's folder first), with the letter case of the names on disk
 * when it differs (code written on DOS or Windows, opened on Linux or macOS).
 */
export function resolveInclude(
    written: string,
    dirs: readonly string[],
    exists: (p: string) => boolean,
    list: (dir: string) => string[] | undefined,
    p: typeof path = path,
): string | undefined {
    const name = written.replace(/[\\/]/g, p.sep);
    const bases = p.isAbsolute(name) ? [''] : dirs;
    for (const base of bases) {
        const full = base ? p.resolve(base, name) : p.normalize(name);
        if (exists(full)) {
            return full;
        }
        // case-insensitive walk from the folder down
        const root = base ? p.resolve(base) : p.parse(full).root;
        const rel = p.relative(root, full).split(p.sep).filter(Boolean);
        let cur = root;
        let ok = true;
        for (const seg of rel) {
            if (seg === '..') {
                cur = p.dirname(cur);
                continue;
            }
            const hit = list(cur)?.find((e) => e.toLowerCase() === seg.toLowerCase());
            if (!hit) {
                ok = false;
                break;
            }
            cur = p.join(cur, hit);
        }
        if (ok && exists(cur)) {
            return cur;
        }
    }
    return undefined;
}

/** Code page 437: the character PRINT CHR$(n) shows, for n = 0..255. */
export const CP437 = [
    '\u0000', '☺', '☻', '♥', '♦', '♣', '♠', '•', '◘', '○', '◙', '♂', '♀', '♪', '♫', '☼',
    '►', '◄', '↕', '‼', '¶', '§', '▬', '↨', '↑', '↓', '→', '←', '∟', '↔', '▲', '▼',
    ...Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)), '⌂',
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ',
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»',
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩',
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', ' ',
];

/** Names of the control and blank codes, for the chart. */
export const CONTROL_NAMES: Record<number, string> = {
    0: 'NUL', 7: 'BEL', 8: 'BS', 9: 'TAB', 10: 'LF', 13: 'CR', 27: 'ESC', 32: 'space', 127: 'DEL', 255: 'NBSP',
};
