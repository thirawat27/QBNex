import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const language = JSON.parse(readFileSync(new URL('../language-configuration.json', import.meta.url), 'utf8'));

/** A pattern of the file as the editor makes it: a string, or an object with flags. */
const regex = (p) => (typeof p === 'string' ? new RegExp(p) : new RegExp(p.pattern, p.flags));

test('the patterns run in every supported editor', () => {
    const { increaseIndentPattern, decreaseIndentPattern } = language.indentationRules;
    const { start, end } = language.folding.markers;
    // `(?i:...)` is a syntax error in the engine of older editors, which then drop the rules
    for (const p of [language.wordPattern, increaseIndentPattern, decreaseIndentPattern, start, end]) {
        assert.doesNotMatch(typeof p === 'string' ? p : p.pattern, /\(\?[a-z]+:/);
        regex(p);
    }
    // VS Code 1.91 makes these two with `new RegExp(value)`, which takes no object
    assert.equal(typeof start, 'string');
    assert.equal(typeof end, 'string');
});

test('lines that indent the next one', () => {
    const more = regex(language.indentationRules.increaseIndentPattern);
    for (const line of ['IF a THEN', '  if a then \' why', 'Else', 'FOR i = 1 TO 2', 'SUB s (a)', 'try', 'TRY \' it', 'CATCH', 'CATCH err1', 'FINALLY',
        'enum', 'ENUM Color', 'CLASS Dog EXTENDS Pet', 'METHOD Bark (n AS LONG)', 'Constructor', 'CONSTRUCTOR(n AS LONG)', 'DEF FNx (a)', 'def fn y']) {
        assert.match(line, more);
    }
    for (const line of ['IF a THEN b = 1', 'PRINT 1', 'try = 1', 'enum = 2', 'enum(1) = 2', 'catch = 1', 'finally = try + 1', 'method = 1', 'method',
        'constructor = 1', 'DEF FNx (a) = a * 2', 'DEFINT A-Z', 'FORMAT 1']) {
        assert.doesNotMatch(line, more);
    }
});

test('lines that end a block', () => {
    const less = regex(language.indentationRules.decreaseIndentPattern);
    for (const line of ['END IF', 'endif', 'end sub', 'NEXT i', 'LOOP UNTIL a', 'Else', 'CATCH err1', 'finally', 'END TRY', 'END METHOD', 'end constructor', 'END CLASS', 'END DEF']) {
        assert.match(line, less);
    }
    for (const line of ['END', 'END 1', 'ENDING = 1', 'catch = 1', 'finally = 2', 'NEXTONE']) {
        assert.doesNotMatch(line, less);
    }
});

test('folding markers', () => {
    const start = regex(language.folding.markers.start);
    const end = regex(language.folding.markers.end);
    for (const line of ['SUB a', '  function b&', 'Type T', 'CLASS c', 'METHOD m', 'constructor (n)', "'#region x", "' #Region"]) {
        assert.match(line, start);
        assert.doesNotMatch(line, end);
    }
    for (const line of ['END SUB', 'end  function', 'End Type', 'END CLASS', 'end method', 'END CONSTRUCTOR', "'#endregion", "' #EndRegion"]) {
        assert.match(line, end);
        assert.doesNotMatch(line, start);
    }
    for (const line of ['method = 1', 'constructor = 2', 'SUBTOTAL = 1', 'END']) {
        assert.doesNotMatch(line, start);
        assert.doesNotMatch(line, end);
    }
});

