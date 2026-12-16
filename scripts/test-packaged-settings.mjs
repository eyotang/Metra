#!/usr/bin/env node
// Exercise a published binary and the candidate against the same isolated SQLite settings.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const [published, candidate] = process.argv.slice(2);
assert.ok(published && candidate, 'Usage: test-packaged-settings.mjs <published executable> <candidate executable>');
const profile = mkdtempSync(join(tmpdir(), 'metra-packaged-settings-'));
const legacy = join(profile, 'settings.json');
const databasePath = join(profile, 'settings.db');
const expected = {
  autostart: false,
  bubbleProviderOrder: ['claude', 'cursor', 'codex'],
  bubbleVisibleProviders: ['cursor', 'claude'],
  bubblePercentMode: 'used',
  bubbleSnapEnabled: false,
  bubblePosition: { x: 130, y: 240 },
  bubblePositionVersion: 2,
  claudeBubbleColor: '#ff6b6b',
  cursorBubbleLabel: 'CU',
  cursorCompatEnabled: false,
  displayMode: 'statusBar',
  refreshMinutes: 15,
  uiLanguage: 'ja',
};
function storedSettings() {
  const db = new DatabaseSync(databasePath, { readOnly: true });
  try {
    return JSON.parse(db.prepare('SELECT settings_json FROM app_settings WHERE id = 1').get().settings_json);
  } finally {
    db.close();
  }
}
function usage(executable) {
  const result = JSON.parse(execFileSync(resolve(executable), ['--usage-json'], {
    cwd: profile,
    env: {
      HOME: profile, USERPROFILE: profile, APPDATA: profile, LOCALAPPDATA: profile,
      XDG_CONFIG_HOME: profile, XDG_DATA_HOME: profile, PATH: profile, METRA_CONFIG_DIR: profile,
      // A restricted PATH alone still permits discovery in system locations and via login shells.
      METRA_CURSOR_PATH: join(profile, 'cursor-agent'), METRA_CODEX_PATH: join(profile, 'codex'),
      METRA_CLAUDE_PATH: join(profile, 'claude'), METRA_AGY_PATH: join(profile, 'agy'),
      ...(process.env.SystemRoot ? { SystemRoot: process.env.SystemRoot } : {}),
    },
    encoding: 'utf8', timeout: 20000,
  }));
  assert.equal(result.snapshot.refreshing, false);
  const scanning = Object.hasOwn(result.snapshot, 'agy');
  const providers = ['cursor', 'codex', 'claude'];
  if (scanning) providers.push('agy');
  for (const provider of providers) {
    const supplied = result.snapshot[provider];
    assert.equal(supplied.provider, provider);
    assert.deepEqual(supplied.quotas, [], `${provider} fabricated a quota for an empty profile`);
  }
  // The persisted order includes absent tools, while newer binaries show only signed-in ones.
  const saved = storedSettings();
  for (const [key, value] of Object.entries(expected)) {
    assert.deepEqual(saved[key], value, `${executable} changed stored ${key}`);
  }
  const view = { ...saved };
  if (scanning) {
    view.bubbleProviderOrder = [];
    if (Object.hasOwn(result.settings, 'bubbleVisibilityVersion')) {
      view.bubbleVisibleProviders = [];
      view.bubbleVisibilityVersion = 1;
    }
    view.agyBubbleLabel = 'G';
    view.agyBubbleColor = '#7698ee';
  } else {
    delete view.agyBubbleLabel;
    delete view.agyBubbleColor;
  }
  assert.deepEqual(result.settings, view, `${executable} did not recover the saved settings`);
}
try {
  writeFileSync(legacy, `${JSON.stringify(expected)}\n`);
  usage(published);
  const database = readFileSync(databasePath);
  assert.equal(database.subarray(0, 16).toString(), 'SQLite format 3\0');
  rmSync(legacy);
  usage(candidate);
  assert.deepEqual(readFileSync(databasePath), database);
  console.log('Published configuration recovered from SQLite by candidate: PASS');
} finally {
  rmSync(profile, { recursive: true, force: true });
}
