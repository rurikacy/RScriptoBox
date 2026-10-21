import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

test('every application command is declared and allowed for the main window', () => {
  const read = path => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
  const handler = read('src-tauri/src/commands.rs').match(/generate_handler!\[([\s\S]*?)\]/)[1];
  const registered = [...handler.matchAll(/\b[a-z]+(?:_[a-z]+)+\b/g)].map(match => match[0]).sort();
  const quoted = text => [...text.matchAll(/"([a-z_]+)"/g)].map(match => match[1]).sort();
  const declared = quoted(read('src-tauri/build.rs').match(/COMMANDS:[\s\S]*?=\s*&\[([\s\S]*?)\]/)[1]);
  const allowed = quoted(read('src-tauri/permissions/toolbox.toml').match(/commands\.allow\s*=\s*\[([\s\S]*?)\]/)[1]);
  assert.deepEqual(declared, registered, 'build manifest must declare every registered command');
  assert.deepEqual(allowed, registered, 'toolbox ACL must allow every registered business command');
  const capability = JSON.parse(read('src-tauri/capabilities/main.json'));
  assert.ok(capability.windows.includes('main'));
  assert.ok(capability.permissions.includes('allow-toolbox'));
});
