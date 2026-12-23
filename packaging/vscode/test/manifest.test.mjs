import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { test } from 'node:test';

const { contributes: c } = createRequire(import.meta.url)('../package.json');
const source = readFileSync(new URL('../src/extension.ts', import.meta.url), 'utf8');
const commands = new Set(c.commands.map((x) => x.command));

test('every command of the manifest is registered, and every menu and key names one', () => {
    for (const id of commands) {
        assert.ok(source.includes(`registerCommand('${id}'`), id);
    }
    for (const item of [...Object.values(c.menus).flat(), ...c.keybindings]) {
        assert.ok(commands.has(item.command) || item.command.startsWith('workbench.'), item.command);
    }
});

test('the get-started steps have their page, and links to commands that exist', () => {
    for (const step of c.walkthroughs[0].steps) {
        assert.ok(existsSync(new URL(`../${step.media.markdown}`, import.meta.url)), step.media.markdown);
        const links = [...step.description.matchAll(/\(command:([\w.]+)(?:\?([^)]*))?\)/g)];
        const events = step.completionEvents.filter((e) => e.startsWith('onCommand:')).map((e) => [e, e.slice(10)]);
        for (const [, id, args] of [...links, ...events]) {
            assert.ok(commands.has(id) || id.startsWith('workbench.'), id);
            if (args) {
                assert.ok(Array.isArray(JSON.parse(decodeURIComponent(args))), args);
            }
        }
    }
});
