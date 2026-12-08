import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { posix, win32 } from 'node:path';
import { test } from 'node:test';

const require = createRequire(import.meta.url);
const {
    CP437, codeStats, findTodos, includeDirectives, lineNumberSpots, removeLineNumbers, renumberLines, resolveInclude,
} = require('../out/editorTools.js');

test('line numbers and the jumps that use them', () => {
    const src = [
        '10 PRINT "GOTO 99"',
        '20 IF x THEN 10 ELSE 40',
        '30 ON k GOSUB 10, 20, 40 \' GOTO 30',
        '40 RESTORE 50: DATA 1, 2, 30',
        '50 ON ERROR GOTO 0',
        '60 x = 5 + _',
        '70',
    ].join('\n');
    const { labels, jumps } = lineNumberSpots(src);
    assert.deepEqual(labels.map((l) => l.value), ['10', '20', '30', '40', '50', '60']);
    assert.deepEqual(jumps.map((j) => j.value), ['10', '40', '10', '20', '40', '50', '0']);
});

test('remove keeps the numbers a jump uses', () => {
    const src = '10 CLS\r\n20 PRINT 1\r\n  30 GOTO 20\r\n40\r\n';
    const r = removeLineNumbers(src);
    assert.equal(r.text, 'CLS\r\n20 PRINT 1\r\n  GOTO 20\r\n\r\n');
    assert.equal(r.removed, 3);
    assert.equal(r.kept, 1);
    assert.equal(removeLineNumbers('PRINT 10\n').removed, 0);
});

test('renumber changes the jumps too', () => {
    const src = '5 INPUT a\n7 IF a THEN 12\nPRINT "no number"\n12 GOSUB 5: GOTO 99\nRESUME 0\n';
    const r = renumberLines(src, 100, 10);
    assert.equal(r.text, '100 INPUT a\n110 IF a THEN 120\nPRINT "no number"\n120 GOSUB 100: GOTO 99\nRESUME 0\n');
    assert.equal(r.renumbered, 3);
    assert.equal(r.jumps, 2);
    assert.deepEqual(r.missing, ['99']);
    // nonsense start and step fall back to 10
    assert.equal(renumberLines('1 GOTO 1\n', 0, -3).text, '10 GOTO 10\n');
});

test('code statistics', () => {
    const src = [
        "' comment",
        'REM another',
        "'$INCLUDE: 'lib.bi'",
        '',
        'DECLARE LIBRARY',
        '    FUNCTION ext& (BYVAL n AS LONG)',
        'END DECLARE',
        'TYPE pt',
        '    x AS INTEGER',
        'END TYPE',
        '10 CLS: PRINT 1',
        'SUB a',
        'END SUB',
        'FUNCTION f%',
        'END FUNCTION',
        'DECLARE SUB a ()',
    ].join('\n');
    const s = codeStats(src);
    assert.deepEqual(
        { lines: s.lines, code: s.code, comments: s.comments, blank: s.blank, subs: s.subs, functions: s.functions, types: s.types, lineNumbers: s.lineNumbers, includes: s.includes },
        { lines: 16, code: 12, comments: 3, blank: 1, subs: 1, functions: 1, types: 1, lineNumbers: 1, includes: 1 },
    );
    assert.equal(codeStats('').lines, 0);
});

test('TODO comments, not TODO in strings or prose', () => {
    const src = [
        "PRINT \"TODO: not this\" ' FIXME: wrong colour",
        'REM TODO tidy up',
        "' a note about something",
        "x = 1 ' BUG",
    ].join('\n');
    assert.deepEqual(findTodos(src), [
        { line: 0, column: 25, tag: 'FIXME', text: 'wrong colour' },
        { line: 1, column: 4, tag: 'TODO', text: 'tidy up' },
        { line: 3, column: 8, tag: 'BUG', text: '' },
    ]);
});

test('$INCLUDE directives in their three spellings', () => {
    const src = "'$INCLUDE: 'a.bi'\nREM $include:'sub/b.bi'\n$INCLUDE:'c.bm'\nPRINT \"'$INCLUDE: 'no.bi'\"\n";
    assert.deepEqual(includeDirectives(src), [
        { line: 0, start: 12, end: 16, file: 'a.bi' },
        { line: 1, start: 14, end: 22, file: 'sub/b.bi' },
        { line: 2, start: 10, end: 14, file: 'c.bm' },
    ]);
});

test('includes resolve in folder order and across letter case', () => {
    const disk = {
        '/w/src': ['main.bas'],
        '/w': ['src', 'LIB'],
        '/w/LIB': ['Util.BI'],
    };
    const files = new Set(['/w/src/main.bas', '/w/LIB/Util.BI']);
    const exists = (p) => files.has(p);
    const list = (d) => disk[d];
    assert.equal(resolveInclude('lib/util.bi', ['/w/src', '/w'], exists, list, posix), '/w/LIB/Util.BI');
    assert.equal(resolveInclude('../lib/util.bi', ['/w/src'], exists, list, posix), '/w/LIB/Util.BI');
    assert.equal(resolveInclude('missing.bi', ['/w/src', '/w'], exists, list, posix), undefined);
    const win = new Set(['C:\\w\\inc.bi']);
    assert.equal(resolveInclude('inc.bi', ['C:\\w'], (p) => win.has(p), () => undefined, win32), 'C:\\w\\inc.bi');
});

test('CP437 has 256 characters', () => {
    assert.equal(CP437.length, 256);
    assert.equal(CP437[65], 'A');
    assert.equal(CP437[1], '☺');
    assert.equal(CP437[127], '⌂');
    assert.equal(CP437[219], '█');
    assert.equal(CP437[254], '■');
});
