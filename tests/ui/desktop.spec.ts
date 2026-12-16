import { test, expect, type Page } from '@playwright/test';
import en from '../../assets/locales/en.json' with { type: 'json' };
import zh from '../../assets/locales/zh-CN.json' with { type: 'json' };
import ja from '../../assets/locales/ja.json' with { type: 'json' };
import ko from '../../assets/locales/ko.json' with { type: 'json' };
import fr from '../../assets/locales/fr.json' with { type: 'json' };
import de from '../../assets/locales/de.json' with { type: 'json' };
import ru from '../../assets/locales/ru.json' with { type: 'json' };
import type { Payload, Provider } from '../../frontend/types';
const fixture: Payload = {
  refreshingProviders: [],
  snapshot: {
    refreshing: false,
    cursor: { provider: 'cursor', status: 'available', plan: 'Pro', capturedAt: '2026-10-25T06:00:00Z', quotas: [{ label: 'Cursor models', usedPercent: 23, remainingPercent: 77, resetsAt: '2030-10-26T06:00:00Z' }], tokens: null, cost: { currency: 'USD', includedUsedCents: 2300, includedLimitCents: 10000, onDemandUsedCents: null, onDemandLimitCents: null, onDemandEnabled: false, periodEnd: null }, stale: false, message: null },
    codex: { provider: 'codex', status: 'available', plan: 'Plus', capturedAt: '2026-10-25T06:00:00Z', quotas: [{ label: '5 hours', usedPercent: 30, remainingPercent: 70, resetsAt: null }], tokens: { today: 12000, lifetime: 900000, peakDaily: null }, cost: null, stale: true, message: 'Cached data' },
    claude: { provider: 'claude', status: 'available', plan: null, capturedAt: '2026-10-25T06:00:00Z', quotas: [], tokens: null, cost: null, stale: false, message: '<script>alert("untrusted")</script>' },
    agy: { provider: 'agy', status: 'available', plan: null, capturedAt: '2026-10-25T06:00:00Z', quotas: [{ label: 'Gemini', usedPercent: 35, remainingPercent: 65, resetsAt: null }], tokens: null, cost: null, stale: false, message: null },
  },
  settings: { displayMode: 'bubble', refreshMinutes: 5, autostart: false, cursorCompatEnabled: false, bubbleSnapEnabled: true, bubblePercentMode: 'remaining', uiLanguage: 'en', bubbleProviderOrder: ['cursor', 'codex', 'claude'], bubbleVisibleProviders: ['cursor', 'codex', 'claude'], cursorBubbleLabel: 'C', codexBubbleLabel: 'X', claudeBubbleLabel: 'A', agyBubbleLabel: 'G', cursorBubbleColor: '#9c83ff', codexBubbleColor: '#4bd8c0', claudeBubbleColor: '#e99068', agyBubbleColor: '#7698ee' },
  entries: [{ provider: 'cursor', label: 'C', value: 77, stale: false, color: '#9c83ff' }, { provider: 'codex', label: 'X', value: 70, stale: true, color: '#4bd8c0' }, { provider: 'claude', label: 'A', value: null, stale: false, color: '#e99068' }],
  locale: 'en', translations: en, palette: ['#9c83ff', '#4bd8c0', '#e99068', '#ff6b6b'],
  update: { version: '0.5.0', notes: 'A newer release', error: null, canDownload: true, portable: false, downloading: false, progress: null, ready: false },
  canInstall: false, version: '0.4.1', panel: 'details', peek: false, loginRunning: null, loginCandidates: [],
};
function providerSettings(order: Provider[], visible = [...order]) {
  return { ...fixture.settings, bubbleProviderOrder: order, bubbleVisibleProviders: visible };
}
// setup installs this in-process bridge before the application loads.
interface UsageFixtureWindow extends Window {
  fixture: Payload;
  visibility(visible: boolean, target?: 'bubble' | 'panel'): void;
  publish(): void;
  progress(): void;
}
async function setup(page: Page, overrides: Partial<Payload> = {}, visible = true) {
  await page.addInitScript(({ initial, catalogs, visible }) => {
    const w = window as any;
    w.fixture = initial; w.calls = []; w.failNext = null; w.viewVisible = visible;
    type Listener = { id: number; target: { kind: string; label?: string } };
    const callbacks = new Map(); const listeners = new Map<string, Listener[]>(); let next = 1;
    const label = new URLSearchParams(location.search).get('view') === 'bubble' ? 'bubble' : 'panel';
    w.visibility = (visible: boolean, target = label) => {
      if (target === label) w.viewVisible = visible;
      listeners.get('metra-visibility')?.forEach(listener => {
        if (listener.target.kind === 'Any' || listener.target.label === target) callbacks.get(listener.id)({ payload: visible });
      });
    };
    w.publish = () => listeners.get('metra-state')?.forEach(({ id }) => callbacks.get(id)({ payload: structuredClone(w.fixture) }));
    w.progress = () => listeners.get('metra-update')?.forEach(({ id }) => callbacks.get(id)({ payload: structuredClone(w.fixture.update) }));
    w.__TAURI_INTERNALS__ = {
      transformCallback: (fn: Function) => { const id = next++; callbacks.set(id, fn); return id; },
      invoke: async (cmd: string, args: any = {}) => {
        w.calls.push({ cmd, args });
        if (w.hold === cmd) await new Promise<void>(resolve => { w.releaseTask = resolve; });
        if (w.failNext === cmd) {
          w.failNext = null;
          if (cmd === 'login_provider') throw w.fixture.translations['provider.loginFailed'].replace('{provider}', 'Codex');
          throw 'Could not save settings';
        }
        if (cmd === 'plugin:event|listen') { const list = listeners.get(args.event) || []; list.push({ id: args.handler, target: args.target }); listeners.set(args.event, list); return args.handler; }
        if (cmd === 'get_state') return structuredClone(w.fixture);
        if (cmd === 'get_view_visible') return w.viewVisible;
        if (cmd === 'open_panel') w.fixture.panel = args.mode;
        if (cmd === 'cancel_update') Object.assign(w.fixture.update, {
          version: null, notes: null, error: null, ready: false, portable: false, canDownload: false,
        });
        if (cmd === 'bubble_hover') w.fixture.peek = !args.hovered && w.fixture.settings.bubbleSnapEnabled;
        if (cmd === 'change_setting') {
          const { kind, value } = args.change; const s = w.fixture.settings;
          const fields: Record<string, string> = { display: 'displayMode', percent: 'bubblePercentMode', refresh: 'refreshMinutes', language: 'uiLanguage', snap: 'bubbleSnapEnabled', autostart: 'autostart', compat: 'cursorCompatEnabled', order: 'bubbleProviderOrder' };
          if (kind === 'visible') {
            if (!value.visible && s.bubbleVisibleProviders.length === 1) throw w.fixture.translations['config.keepOne'];
            s.bubbleVisibleProviders = s.bubbleVisibleProviders.filter((p: Provider) => p !== value.provider);
            if (value.visible) s.bubbleVisibleProviders.push(value.provider);
          } else if (kind === 'label') s[`${value.provider}BubbleLabel`] = [...value.label.trim()].slice(0, 3).join('') || ({ cursor: 'C', codex: 'X', claude: 'A', agy: 'G' } as any)[value.provider];
          else if (kind === 'color') s[`${value.provider}BubbleColor`] = value.color;
          else s[fields[kind]] = value;
          if (kind === 'language') { w.fixture.locale = value === 'system' ? 'en' : value; w.fixture.translations = (catalogs as any)[w.fixture.locale]; }
        }
        w.publish();
      },
    };
  }, { initial: { ...fixture, ...overrides }, catalogs: { en, 'zh-CN': zh, ja, ko, fr, de, ru }, visible });
}
async function settings(page: Page) { await page.getByRole('button', { name: 'Settings', exact: true }).click(); await expect(page.getByText(en['config.title'], { exact: true })).toBeVisible(); }

test('details render real payload fields, cached data and escaped provider messages', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel');
  await expect(page.getByText('77% remaining')).toBeVisible();
  await expect(page.getByText('Data is out of date')).toBeVisible();
  await expect(page.getByText('$23.00 / $100.00')).toBeVisible();
  await expect(page.locator('[data-provider="claude"]')).toContainText('<script>alert("untrusted")</script>');
  await expect(page.locator('#app script')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Download update', exact: true })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('details.png') });
});
test('a scan with no tools leaves a rescan action and no provider controls', async ({ page }) => {
  await setup(page, {
    settings: providerSettings([]), entries: [],
    snapshot: {
      refreshing: true,
      cursor: { ...fixture.snapshot.cursor, status: 'not_installed' },
      codex: { ...fixture.snapshot.codex, status: 'not_installed' },
      claude: { ...fixture.snapshot.claude, status: 'not_installed' },
      agy: { ...fixture.snapshot.agy, status: 'not_installed' },
    },
  });
  await page.goto('/?view=panel');
  await expect(page.getByText(en['common.loading'], { exact: true })).toBeVisible();
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.fixture.snapshot.refreshing = false;
    w.publish();
  });
  await expect(page.getByText(en['provider.noneDetected'])).toBeVisible();
  await expect(page.locator('.provider-card, [data-action=recheck]')).toHaveCount(0);
  await settings(page);
  await expect(page.getByText(en['provider.noneDetected'])).toBeVisible();
  await expect(page.locator('[data-order-provider], [data-setting=compat], [data-action=login], #order-help')).toHaveCount(0);
  await page.getByRole('button', { name: en['menu.rescanCli'] }).click();
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.fixture.snapshot.agy.status = 'available';
    w.fixture.settings.bubbleProviderOrder = ['agy'];
    w.fixture.settings.bubbleVisibleProviders = ['agy'];
    w.publish();
    w.publish();
  });
  await expect(page.locator('[data-order-provider]')).toHaveCount(1);
  await expect(page.locator('[data-order-provider=agy]')).toContainText('Antigravity');
  await expect(page.getByRole('checkbox', { name: 'Show Antigravity' })).toBeChecked();
  await expect(page.locator('.order-handle')).toHaveCount(0);
  await expect(page.getByText(en['provider.noneDetected'])).toHaveCount(0);
});
test('only signed-in tools appear in the panel and can be reordered, labeled and recolored', async ({ page }) => {
  await setup(page, {
    settings: providerSettings(['agy', 'codex'], ['codex']),
    loginCandidates: ['claude'],
    snapshot: {
      ...fixture.snapshot,
      cursor: { ...fixture.snapshot.cursor, status: 'not_installed' },
      claude: { ...fixture.snapshot.claude, status: 'not_logged_in' },
    },
  });
  await page.goto('/?view=panel');
  await expect(page.locator('.provider-card')).toHaveCount(2);
  const agy = page.locator('[data-provider=agy]');
  await expect(agy).toContainText('Antigravity');
  await expect(agy.locator('.provider-mark')).toHaveText('G');
  await expect(agy).toContainText('65% remaining');
  await expect(page.locator('[data-action=recheck], [data-action=consent]')).toHaveCount(0);
  await settings(page);
  await expect(page.locator('[data-order-provider]')).toHaveCount(2);
  await expect(page.locator('[data-login-provider]')).toHaveCount(1);
  await expect(page.getByRole('button', { name: 'Sign in Claude Code' })).toBeVisible();
  await expect(page.getByRole('checkbox')).toHaveCount(2);
  const showAgy = page.getByRole('checkbox', { name: 'Show Antigravity' });
  await expect(showAgy).not.toBeChecked();
  await expect(page.locator('[data-setting=compat]')).toHaveCount(0);
  const label = page.getByRole('textbox', { name: 'Antigravity label' });
  await label.fill('AG'); await label.press('Tab');
  await page.locator('#color-agy').click();
  await page.locator('[data-color-provider=agy][data-color="#ff6b6b"]').click();
  await page.locator('[data-order-provider=agy] .order-handle').press('ArrowDown');
  await expect.poll(() => page.evaluate(() => (window as UsageFixtureWindow).fixture.settings.bubbleProviderOrder)).toEqual(['codex', 'agy']);
  await dragProvider(page, 'agy', 'codex', false);
  await expect.poll(() => page.evaluate(() => (window as UsageFixtureWindow).fixture.settings)).toMatchObject({
    bubbleProviderOrder: ['agy', 'codex'], bubbleVisibleProviders: ['codex'], agyBubbleLabel: 'AG', agyBubbleColor: '#ff6b6b',
  });
  await showAgy.press('Space');
  await expect(showAgy).toBeChecked();
});
test('Cursor access can still be revoked after Cursor disappears', async ({ page }) => {
  await setup(page, {
    settings: { ...providerSettings(['codex']), cursorCompatEnabled: true },
    snapshot: { ...fixture.snapshot, cursor: { ...fixture.snapshot.cursor, status: 'not_installed' } },
  });
  await page.goto('/?view=panel'); await settings(page);
  const access = page.locator('wa-switch[data-setting=compat]');
  await access.click();
  await expect(access).toHaveCount(0);
  expect(await page.evaluate(() => (window as UsageFixtureWindow).fixture.settings.cursorCompatEnabled)).toBe(false);
});
test('a desktop-only Cursor install keeps optional access separate from active tools', async ({ page }) => {
  await setup(page, {
    settings: providerSettings(['agy']),
    loginCandidates: ['cursor'],
    snapshot: { ...fixture.snapshot, cursor: { ...fixture.snapshot.cursor, status: 'desktop_installed' } },
  });
  await page.goto('/?view=panel');
  await expect(page.locator('[data-provider=agy]')).toBeVisible();
  await expect(page.locator('[data-provider=cursor], [data-action=recheck]')).toHaveCount(0);
  await settings(page);
  await expect(page.locator('[data-order-provider=cursor]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Sign in Cursor' })).toBeVisible();
  await expect(page.getByText(en['status.desktopInstalled'])).toHaveCount(0);
  await expect(page.getByText(en['status.notLoggedIn'])).toHaveCount(0);
  await page.locator('wa-switch[data-setting=compat]').click();
  await expect(page.getByText(en['consent.cursorReadOnly'])).toBeVisible();
  expect(await page.evaluate(() => (window as UsageFixtureWindow).fixture.settings.cursorCompatEnabled)).toBe(false);
});
test('signed-out tools have named sign-in buttons only in settings and become editable after login', async ({ page }) => {
  const names: Record<Provider, string> = { cursor: 'Cursor', codex: 'Codex', claude: 'Claude Code', agy: 'Antigravity' };
  const candidates = Object.keys(names) as Provider[];
  const snapshot = structuredClone(fixture.snapshot);
  for (const id of candidates) snapshot[id].status = 'not_logged_in';
  await setup(page, {
    settings: providerSettings([]), entries: [],
    snapshot, loginCandidates: candidates,
  });
  await page.goto('/?view=panel');
  await expect(page.locator('.provider-card, [data-action=login], [data-action=recheck]')).toHaveCount(0);
  await settings(page);
  await expect(page.locator('[data-login-provider] strong')).toHaveText(Object.values(names));
  await expect(page.locator('[data-order-provider], wa-checkbox, .order-handle, .label-input, .color-trigger, #order-help')).toHaveCount(0);
  await expect(page.getByText(en['provider.noneDetected'])).toHaveCount(0);
  await expect(page.getByText(en['status.notLoggedIn'])).toHaveCount(0);
  await expect(page.locator('.provider-login .hint')).toHaveCount(0);
  await page.locator('.display-config').scrollIntoViewIfNeeded();
  await page.screenshot({ path: test.info().outputPath('login.png') });
  for (const id of candidates) {
    await page.getByRole('button', { name: `Sign in ${names[id]}`, exact: true }).click();
    await page.evaluate(provider => {
      const w = window as UsageFixtureWindow;
      w.fixture.loginRunning = provider;
      w.publish();
    }, id);
    await expect(page.getByRole('button', { name: `${en['provider.signingIn']} ${names[id]}` })).toBeDisabled();
    await expect(page.getByText(en['provider.loginHint'])).toBeVisible();
    await expect(page.locator('[data-action=login]:not([disabled])')).toHaveCount(0);
    await page.evaluate(provider => {
      const w = window as UsageFixtureWindow;
      w.fixture.loginRunning = null;
      w.fixture.loginCandidates = w.fixture.loginCandidates.filter(p => p !== provider);
      w.fixture.snapshot[provider].status = 'available';
      w.fixture.settings.bubbleProviderOrder.push(provider);
      w.fixture.settings.bubbleVisibleProviders.push(provider);
      w.publish();
      w.publish();
    }, id);
    await expect(page.locator(`[data-login-provider=${id}]`)).toHaveCount(0);
    await expect(page.locator(`[data-order-provider=${id}]`)).toBeVisible();
    await expect(page.getByRole('checkbox', { name: `Show ${names[id]}` })).toBeChecked();
  }
  expect(await page.evaluate(() => (window as any).calls.filter((call: any) => call.cmd === 'login_provider')))
    .toEqual(candidates.map(provider => ({ cmd: 'login_provider', args: { provider } })));
  await expect(page.locator('[data-action=login]')).toHaveCount(0);
  await expect(page.getByRole('switch', { name: en['menu.cursorCompat'] })).not.toBeChecked();
  await page.locator('[data-action=details]').click();
  await expect(page.locator('.provider-card')).toHaveCount(4);
  await expect(page.locator('[data-action=recheck]')).toBeVisible();
});
test('a failed login leaves the sign-in and rescan actions available', async ({ page }) => {
  await setup(page, {
    settings: providerSettings(['cursor', 'claude']),
    loginCandidates: ['codex'],
    snapshot: { ...fixture.snapshot, codex: { ...fixture.snapshot.codex, status: 'not_logged_in' } },
  });
  await page.goto('/?view=panel'); await settings(page);
  await page.evaluate(() => { (window as any).failNext = 'login_provider'; });
  const login = page.getByRole('button', { name: 'Sign in Codex' });
  await login.click();
  await expect(page.getByRole('status')).toContainText(en['provider.loginFailed'].replace('{provider}', 'Codex'));
  await expect(login).toBeEnabled();
  await expect(page.locator('[data-order-provider=codex]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: en['menu.rescanCli'] })).toBeEnabled();
});
test('automatic snapping starts enabled and stays off after a manual change and rescan', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  const snap = page.getByRole('switch', { name: en['menu.autoSnap'] });
  await expect(snap).toBeChecked();
  await snap.press('Space');
  await expect(snap).not.toBeChecked();
  await page.getByRole('button', { name: en['menu.rescanCli'] }).click();
  await page.locator('[data-action=details]').click(); await settings(page);
  await expect(snap).not.toBeChecked();
  expect(await page.evaluate(() => (window as UsageFixtureWindow).fixture.settings.bubbleSnapEnabled)).toBe(false);
});
test('empty bubble shows a placeholder while scanning and when no tools are found', async ({ page }) => {
  await setup(page, { entries: [], settings: providerSettings([]), snapshot: { ...fixture.snapshot, refreshing: true } });
  await page.setViewportSize({ width: 56, height: 56 });
  await page.goto('/?view=bubble');
  const bubble = page.locator('#bubble');
  await expect(bubble).toHaveText('…');
  await expect(bubble).toHaveAttribute('title', en['common.loading']);
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.fixture.snapshot.refreshing = false;
    w.publish();
  });
  await expect(bubble).toHaveText('—');
  await expect(bubble).toHaveAttribute('title', en['provider.noneDetected']);
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.fixture.settings.bubbleProviderOrder = ['codex'];
    w.publish();
  });
  await expect(bubble).toHaveAttribute('title', en['app.usageSubtitle']);
});
test('Cursor keeps the signed-in state when exact usage cannot be read', async ({ page }) => {
  const message = en['cursor.localTokenDecryptionFailed'];
  await setup(page, {
    settings: { ...fixture.settings, cursorCompatEnabled: true },
    snapshot: {
      ...fixture.snapshot,
      cursor: { ...fixture.snapshot.cursor, quotas: [], cost: null, stale: true, message },
    },
  });
  await page.goto('/?view=panel');
  const card = page.locator('[data-provider="cursor"]');
  await expect(card.locator('.status')).toHaveText(en['status.available']);
  await expect(card.getByText(message)).toBeVisible();
  await expect(card.getByRole('button', { name: 'Sign in to Cursor' })).toHaveCount(0);
});
test('compatibility requires the consent screen and explicit enable action', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  await page.getByRole('switch', { name: 'Cursor compatibility' }).focus();
  await page.keyboard.press('Space');
  await expect(page.getByText(en['consent.cursorReadOnly'])).toBeVisible();
  expect(await page.evaluate(() => (window as any).fixture.settings.cursorCompatEnabled)).toBe(false);
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  await page.getByRole('button', { name: 'Read exact Cursor usage' }).click();
  await page.getByRole('button', { name: 'Enable', exact: true }).click();
  await expect(page.getByText('77% remaining')).toBeVisible();
  expect(await page.evaluate(() => (window as any).fixture.settings.cursorCompatEnabled)).toBe(true);
});
test('provider order, label and palette remain usable with visibility controls', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  const handle = page.getByRole('button', { name: "Drag to change Claude Code's display order", exact: true });
  await handle.focus(); await handle.press('ArrowUp');
  expect(await page.locator('[data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(['cursor', 'claude', 'codex']);
  const input = page.getByRole('textbox', { name: 'Cursor label' });
  await input.fill('CU'); await input.press('Tab');
  await expect(input).toHaveValue('CU');
  await page.getByRole('button', { name: 'Choose Cursor marker color', exact: true }).click();
  await page.getByRole('button', { name: 'Choose Cursor marker color; currently #ff6b6b' }).click();
  expect(await page.evaluate(() => (window as any).fixture.settings.cursorBubbleColor)).toBe('#ff6b6b');
  await expect(page.locator('.provider-list')).not.toContainText('Antigravity');
  await expect(page.locator('.provider-list').getByRole('checkbox')).toHaveCount(3);
  await page.locator('wa-checkbox[data-provider-visible=cursor]').click();
  await expect(page.getByRole('checkbox', { name: 'Show Cursor' })).not.toBeChecked();
  await page.screenshot({ path: test.info().outputPath('settings.png') });
});
test('hiding providers keeps their details and prevents hiding the last visible tool', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  for (const provider of ['cursor', 'codex', 'claude']) {
    await page.locator(`wa-checkbox[data-provider-visible=${provider}]`).click();
  }
  await expect(page.getByRole('status')).toContainText(en['config.keepOne']);
  await expect(page.getByRole('checkbox', { name: 'Show Claude Code' })).toBeChecked();
  expect(await page.evaluate(() => (window as UsageFixtureWindow).fixture.settings.bubbleVisibleProviders)).toEqual(['claude']);
  await page.getByRole('button', { name: en['menu.rescanCli'] }).click();
  await page.locator('[data-action=details]').click();
  await expect(page.locator('.provider-card')).toHaveCount(3);
  await settings(page);
  await expect(page.getByRole('checkbox', { name: 'Show Codex' })).not.toBeChecked();
  await page.locator('wa-checkbox[data-provider-visible=codex]').click();
  await expect(page.getByRole('checkbox', { name: 'Show Codex' })).toBeChecked();
});
test('a hidden tool can be shown again when no other service is available', async ({ page }) => {
  await setup(page, { settings: providerSettings(['codex'], []), entries: [] });
  await page.goto('/?view=panel'); await settings(page);
  const show = page.getByRole('checkbox', { name: 'Show Codex' });
  await expect(show).not.toBeChecked();
  await show.press('Space');
  await expect(show).toBeChecked();
  expect(await page.evaluate(() => (window as UsageFixtureWindow).fixture.settings.bubbleVisibleProviders)).toEqual(['codex']);
});
test('failed settings changes report errors and restore persisted values', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  await page.evaluate(() => { (window as any).failNext = 'change_setting'; });
  await page.locator('wa-switch[data-setting=autostart]').click();
  await expect(page.getByRole('status')).toContainText('Could not save settings');
  await expect(page.getByRole('switch', { name: 'Launch at startup' })).not.toBeChecked();
});
test('languages switch live and retain provider preferences', async ({ page }) => {
  await setup(page, {
    loginCandidates: ['agy'],
    snapshot: { ...fixture.snapshot, agy: { ...fixture.snapshot.agy, status: 'not_logged_in' } },
  });
  await page.goto('/?view=panel'); await settings(page);
  for (const locale of ['zh-CN', 'ja', 'ko', 'fr', 'de', 'ru', 'en']) {
    await page.getByRole('combobox').first().click();
    await page.getByRole('option', { name: ({'zh-CN':'简体中文',ja:'日本語',ko:'한국어',fr:'Français',de:'Deutsch',ru:'Русский',en:'English'} as Record<string,string>)[locale], exact:true }).click();
    await expect(page.getByRole('listbox')).toBeHidden();
    await expect(page.locator('html')).toHaveAttribute('lang', locale);
    const catalog = ({ 'zh-CN': zh, ja, ko, fr, de, ru, en } as Record<string, typeof en>)[locale];
    await expect(page.getByText(catalog['config.title'], { exact: true })).toBeVisible();
    await expect(page.getByRole('checkbox', { name: catalog['config.providerVisible'].replace('{provider}', 'Cursor') })).toBeChecked();
    await expect(page.getByRole('button', { name: `${catalog['provider.signIn']} Antigravity`, exact: true })).toBeVisible();
    await expect(page.getByText(catalog['status.notLoggedIn'])).toHaveCount(0);
    expect(await page.evaluate(() => (window as any).fixture.settings.uiLanguage)).toBe(locale);
    await expect(page.getByRole('textbox').first()).toHaveValue('C');
  }
});
test('edge capsule preserves values, expands on hover and supports keyboard opening', async ({ page }) => {
  // Activation must work immediately after startup, before any drag has occurred.
  await page.addInitScript(() => Object.defineProperty(performance, 'now', { value: () => 100 }));
  await setup(page, { peek: true }); await page.setViewportSize({ width: 32, height: 56 });
  await page.goto('/?view=bubble');
  // Navigation may reset the native pointer to (0, 0). Establish a real leave
  // after mounting rather than relying on the browser's initial pointer position.
  await expect(page.locator('#bubble')).toBeVisible();
  await page.mouse.move(15, 20); await page.mouse.move(100, 100);
  await expect(page.locator('#bubble')).toHaveClass(/peek/);
  await expect(page.locator('.bubble-label').first()).toBeHidden();
  await expect(page.locator('.bubble-entry').first()).toContainText('77%');
  await page.screenshot({ path: test.info().outputPath('capsule.png') });
  await page.locator('#bubble').hover();
  await expect(page.locator('#bubble')).not.toHaveClass(/peek/);
  await page.setViewportSize({ width: 56, height: 56 });
  await page.locator('#bubble').focus(); await page.keyboard.press('Enter');
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'open_panel' && c.args.mode === 'details'))).toBe(true);
  await page.screenshot({ path: test.info().outputPath('bubble.png') });
});
test('a natively visible capsule updates usage even when the webview reports hidden', async ({ page }) => {
  await setup(page, { peek: true });
  await page.setViewportSize({ width: 32, height: 56 });
  await page.goto('/?view=bubble');
  await expect(page.locator('.bubble-entry').first()).toContainText('77%');
  await page.evaluate(() => {
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
    const w = window as any;
    w.fixture.entries[0].value = 61;
    w.publish();
  });
  await expect(page.locator('.bubble-entry').first()).toContainText('61%');
});
test('panel visibility cannot pause a visible capsule or resume a hidden one', async ({ page }) => {
  await setup(page, { peek: true });
  await page.setViewportSize({ width: 32, height: 56 });
  await page.goto('/?view=bubble');
  await expect(page.locator('.bubble-entry').first()).toContainText('77%');
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.visibility(false, 'panel');
    w.fixture.entries[0].value = 61;
    w.publish();
  });
  await expect(page.locator('.bubble-entry').first()).toContainText('61%');
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.visibility(false, 'bubble');
    w.fixture.entries[0].value = 42;
    w.publish();
    w.visibility(true, 'panel');
  });
  await expect(page.locator('.bubble-entry').first()).toContainText('61%');
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.visibility(true, 'bubble');
  });
  await expect(page.locator('.bubble-entry').first()).toContainText('42%');
});
test('dragging works without screen coordinates and does not open details', async ({ page }) => {
  // Embedded WebKit can withhold global screen coordinates; local pointer motion still works.
  await page.addInitScript(() => {
    Object.defineProperties(MouseEvent.prototype, {
      screenX: { get: () => 0 }, screenY: { get: () => 0 },
    });
  });
  await setup(page); await page.setViewportSize({ width: 56, height: 56 }); await page.goto('/?view=bubble');
  await expect(page.locator('#bubble')).toBeVisible();
  await page.mouse.move(15, 20); await page.mouse.down(); await page.mouse.move(25, 30); await page.mouse.up();
  await expect.poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'drag_bubble'))).toBe(true);
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'open_panel'))).toBe(false);
});
test('a delayed capsule expansion does not turn a click into a drag', async ({ page }) => {
  await setup(page, { peek: true }); await page.setViewportSize({ width: 56, height: 56 });
  await page.goto('/?view=bubble'); await expect(page.locator('#bubble')).toBeVisible();
  await page.mouse.move(15, 20); await page.mouse.move(100, 100);
  await expect(page.locator('#bubble')).toHaveClass(/peek/);
  await page.evaluate(() => { (window as any).hold = 'bubble_hover'; });
  await page.mouse.move(15, 20);
  await expect.poll(() => page.evaluate(() => typeof (window as any).releaseTask)).toBe('function');
  await page.mouse.down();
  // A right-docked native window moves left as it expands: clientX changes by 24px.
  await page.mouse.move(39, 20);
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'drag_bubble'))).toBe(false);
  await page.evaluate(() => (window as any).releaseTask());
  await expect(page.locator('#bubble')).not.toHaveClass(/peek/);
  await page.mouse.move(40, 20); await page.mouse.up();
  await expect.poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'open_panel'))).toBe(true);
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'drag_bubble'))).toBe(false);
});
test('background updates preserve an unfinished label edit', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  const input = page.getByRole('textbox', { name: 'Cursor label' }); await input.fill('NEW');
  await page.evaluate(() => (window as any).publish());
  await expect(input).toHaveValue('NEW'); await expect(input).toBeFocused();
});

test('long refreshes keep settings and close controls responsive', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel');
  await page.evaluate(() => { (window as any).hold = 'refresh'; });
  await page.getByRole('button', { name: 'Refresh usage now' }).click();
  await settings(page);
  await expect(page.getByRole('button', { name: 'Close', exact: true })).toBeEnabled();
  await page.evaluate(() => { (window as any).releaseTask(); });
});

test('each provider shows and clears its own loading animation', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel');
  await page.evaluate(() => { (window as any).hold = 'refresh'; });
  await page.getByRole('button', { name: 'Refresh usage now' }).click();
  for (const p of ['cursor','codex','claude']) await expect(page.locator(`[data-provider="${p}"]`)).toHaveAttribute('aria-busy','true');
  await page.evaluate(() => {
    const w=window as any; w.fixture.snapshot.refreshing=true; w.fixture.refreshingProviders=['cursor','claude']; w.publish();
  });
  await expect(page.locator('[data-provider="codex"]')).toHaveAttribute('aria-busy','false');
  await expect(page.locator('[data-provider="cursor"] wa-spinner')).toBeVisible();
  await expect(page.locator('[data-provider="claude"] wa-progress-bar')).toBeVisible();
  await page.evaluate(() => { const w=window as any; w.fixture.refreshingProviders=[]; w.fixture.snapshot.refreshing=false; w.publish(); });
  for (const p of ['cursor','codex','claude']) await expect(page.locator(`[data-provider="${p}"]`)).toHaveAttribute('aria-busy','false');
  await page.evaluate(() => (window as any).releaseTask());
});

test('library controls and icons are bundled locally and remain stable across updates', async ({ page }) => {
  const external: string[]=[];
  const errors: string[]=[];
  page.on('console', message => { if(message.type() === 'error') errors.push(message.text()); });
  page.on('pageerror', error => errors.push(error.message));
  page.on('request', request => { if (/^https?:/.test(request.url()) && !request.url().startsWith('http://127.0.0.1:1420')) external.push(request.url()); });
  await setup(page); await page.goto('/?view=panel');
  await expect(page.locator('wa-button[data-action=settings] wa-icon svg')).toBeVisible();
  await settings(page);
  await expect(page.locator('wa-switch')).toHaveCount(3);
  await expect(page.locator('wa-select')).toHaveCount(4);
  await expect(page.locator('wa-input')).toHaveCount(3);
  const input=page.getByRole('textbox',{name:'Cursor label'}); await input.fill('ABC');
  const element=await input.elementHandle(); await page.evaluate(()=>(window as any).publish());
  expect(await input.evaluate((current, previous)=>current===previous,element)).toBe(true);
  await page.getByRole('button',{name:'Choose Cursor marker color',exact:true}).click();
  await expect(page.getByRole('button',{name:'Choose Cursor marker color; currently #ff6b6b'})).toBeVisible();
  await page.evaluate(()=>(window as any).publish());
  await expect(page.getByRole('button',{name:'Choose Cursor marker color; currently #ff6b6b'})).toBeVisible();
  expect(external).toEqual([]);
  expect(errors).toEqual([]);
});

test.describe('scaled display',()=>{
  test.use({deviceScaleFactor:1.25});
  test('dropdown stays inside the small desktop panel with keyboard access',async({page})=>{
    await setup(page); await page.goto('/?view=panel'); await settings(page);
    const select=page.getByRole('combobox').first(); await select.focus(); await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('option',{name:'English',exact:true})).toBeVisible();
    const box=await page.getByRole('listbox').boundingBox();
    expect(box).not.toBeNull(); expect(box!.x).toBeGreaterThanOrEqual(0); expect(box!.x+box!.width).toBeLessThanOrEqual(361);
    await page.keyboard.press('Escape'); await expect(page.getByRole('option',{name:'English',exact:true})).toBeHidden();
    expect(await page.locator('.panel').evaluate(el=>el.scrollWidth<=el.clientWidth)).toBe(true);
    expect(await page.evaluate(()=>(window as any).calls.some((c:any)=>c.cmd==='hide_panel'))).toBe(false);
  });
});

test('app version stays beside the title across all panels',async({page})=>{
  await setup(page); await page.goto('/?view=panel');
  const version=page.locator('.panel-header .brand-title .version');
  await expect(version).toHaveText('v0.4.1'); await expect(version).toBeVisible();
  await settings(page); await page.locator('.scroll').evaluate(el=>el.scrollTop=el.scrollHeight);
  await expect(version).toBeVisible();
  await page.locator('wa-switch[data-setting=compat]').click();
  await expect(page.getByText(en['consent.cursorReadOnly'])).toBeVisible();
  await expect(version).toBeVisible();
});

test('details and settings share header geometry and start at the top', async ({ page }) => {
  await setup(page, { locale: 'ru', translations: ru });
  await page.goto('/?view=panel');
  await expect(page.locator('[data-action=settings]')).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  const bounds = (action: string) => page.locator(`.panel, .panel-header, .brand img, .brand-title h1, [data-action=${action}], [data-action=close]`)
    .evaluateAll(elements => elements.map(element => element.getBoundingClientRect().toJSON()));
  const scroll = page.locator('.scroll');
  for (const width of [360, 280]) {
    await page.setViewportSize({ width, height: 450 });
    const original = await bounds('settings');
    expect(original).toHaveLength(6);
    for (const [from, to] of [['settings', 'details'], ['details', 'settings']]) {
      await scroll.evaluate(el => el.scrollTop = el.scrollHeight);
      await page.locator(`[data-action=${from}]`).click();
      await expect(page.locator(`[data-action=${to}]`)).toBeVisible();
      expect(await bounds(to)).toEqual(original);
      expect(await scroll.evaluate(el => el.scrollTop)).toBe(0);
    }
  }
});

test('update card stays beneath the title while usage scrolls',async({page})=>{
  await setup(page); await page.goto('/?view=panel');
  const banner=page.locator('.panel > .update'); await expect(banner).toBeVisible();
  const before=await banner.boundingBox();
  await page.locator('.scroll').evaluate(el=>el.scrollTop=el.scrollHeight);
  await expect(banner).toBeVisible();
  const after=await banner.boundingBox(); expect(after!.y).toBe(before!.y);
});

test('one manual check starts the download and exposes progress and restart at the bottom', async ({ page }) => {
  await setup(page, { update: { ...fixture.update, version: null }, canInstall: true });
  await page.goto('/?view=panel');
  await page.evaluate(() => { (window as any).hold = 'check_update'; });
  const check = page.locator('[data-action=check-update]');
  await check.click();
  await expect(check).toHaveAttribute('disabled', '');
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    Object.assign(w.fixture.update, { version: '0.5.0', downloading: true,
      progress: { downloaded: 34_600_000, total: 45_400_000, speed: 2_300_000 } });
    w.progress();
  });
  const inline = page.locator('.inline-update');
  await expect(inline).toBeInViewport();
  await expect(inline).toContainText('Downloading Metra 0.5.0');
  await expect(inline).toContainText('76% complete · 34.6 MB / 45.4 MB · 2.3 MB/s');
  await expect(inline.locator('wa-progress-bar')).toHaveAttribute('value', '76');
  await expect(page.locator('.panel > .update, [data-action=check-update], [data-action=install]')).toHaveCount(0);
  await page.screenshot({ path: test.info().outputPath('update-download.png') });
  await page.getByRole('button', { name: en['update.openRelease'] }).click();
  expect(await page.evaluate(() => (window as any).calls.filter((c: any) => c.cmd.includes('update')).map((c: any) => c.cmd)))
    .toEqual(['check_update', 'open_update_release']);
  await page.evaluate(() => {
    const w = window as any;
    Object.assign(w.fixture.update, { downloading: false, progress: null, ready: true });
    w.releaseTask();
  });
  await expect(inline).toContainText('Metra 0.5.0 downloaded');
  await expect(page.getByRole('button', { name: en['common.cancel'] })).toBeInViewport();
  await page.screenshot({ path: test.info().outputPath('update-ready.png') });
  await page.getByRole('button', { name: en['update.restartNow'] }).click();
  await expect.poll(() => page.evaluate(() => (window as any).calls.filter((c: any) => c.cmd === 'install_update').length)).toBe(1);
});

test('a passive update waits for a click and cancelling a manual package restores the check button', async ({ page }) => {
  await page.setViewportSize({ width: 280, height: 450 });
  await setup(page);
  await page.goto('/?view=panel');
  const download = page.locator('[data-action=download]');
  await expect(download).toBeVisible();
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd.includes('update')))).toBe(false);
  await page.evaluate(() => { (window as any).hold = 'download_update'; });
  await download.click();
  await expect(page.locator('[data-action=check-update]')).toHaveAttribute('disabled', '');
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    Object.assign(w.fixture.update, { downloading: true, progress: { downloaded: 4_000_000, total: null, speed: 0 } });
    w.progress();
  });
  const inline = page.locator('.inline-update');
  await expect(inline).toContainText('4.0 MB downloaded');
  await expect(inline.locator('wa-progress-bar')).toHaveAttribute('indeterminate', '');
  expect(await inline.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.evaluate(() => {
    const w = window as any;
    Object.assign(w.fixture.update, { downloading: false, progress: null, ready: true });
    w.releaseTask();
  });
  await expect(page.getByRole('button', { name: en['update.openPackage'] })).toBeEnabled();
  await page.evaluate(() => { const w = window as UsageFixtureWindow; w.fixture.update.portable = true; w.publish(); });
  await expect(page.getByRole('button', { name: en['update.showDownload'] })).toBeEnabled();
  await page.getByRole('button', { name: en['common.cancel'] }).click();
  await expect(inline).toHaveCount(0);
  await expect(download).toHaveCount(0);
  await expect(page.locator('[data-action=check-update]')).toBeEnabled();
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'install_update'))).toBe(false);
});

test('failed manual update can be retried inline without scrolling to the banner', async ({ page }) => {
  await setup(page, { update: { ...fixture.update, canDownload: false } });
  await page.goto('/?view=panel');
  await expect(page.locator('.panel > .update [data-action=download]')).toHaveText(en['update.openRelease']);
  await page.evaluate(() => { (window as any).failNext = 'check_update'; });
  await page.locator('[data-action=check-update]').click();
  await expect(page.locator('.inline-update [role=alert]')).toHaveText(en['update.failed']);
  await expect(page.getByRole('button', { name: en['update.openRelease'] })).toBeEnabled();
  await page.evaluate(() => { (window as UsageFixtureWindow).fixture.update.version = null; });
  await page.getByRole('button', { name: en['common.retry'] }).click();
  await expect(page.locator('#notice')).toHaveText(en['native.upToDate']);
  await expect(page.locator('.inline-update')).toHaveCount(0);
});

for (const scale of [1, 1.25, 1.5, 2]) {
  test.describe(`solid surfaces at ${scale * 100}% scaling`, () => {
    test.use({ deviceScaleFactor: scale });
    test('surfaces stay opaque inside and keep antialiased transparent outlines', async ({ page }) => {
      await setup(page);
      for (const [name, width, height, peek] of [
        ['capsule', 32, 56, true], ['bubble', 56, 56, false], ['panel', 360, 560, false],
      ] as const) {
        await page.setViewportSize({ width, height });
        await page.goto(`/?view=${name === 'panel' ? 'panel' : 'bubble'}`);
        await expect(page.locator(name === 'panel' ? '.panel' : '#bubble')).toBeVisible();
        await page.evaluate(peek => { (window as any).fixture.peek = peek; (window as any).publish(); }, peek);
        const png = await page.screenshot({ omitBackground: true, animations: 'disabled', path: test.info().outputPath(`${name}.png`) });
        const pixels = await page.evaluate(async base64 => {
          const image = new Image(); image.src = `data:image/png;base64,${base64}`; await image.decode();
          const canvas = document.createElement('canvas'); canvas.width = image.naturalWidth; canvas.height = image.naturalHeight;
          const context = canvas.getContext('2d')!; context.drawImage(image, 0, 0);
          const { width, height, data } = context.getImageData(0, 0, canvas.width, canvas.height);
          const alpha = (x: number, y: number) => data[(y * width + x) * 4 + 3];
          const interior = [];
          for (let y = Math.floor(height / 2) - 2; y <= Math.floor(height / 2) + 2; y++)
            for (let x = Math.floor(width / 2) - 2; x <= Math.floor(width / 2) + 2; x++) interior.push(alpha(x, y));
          return { corners: [alpha(0, 0), alpha(width - 1, 0), alpha(0, height - 1), alpha(width - 1, height - 1)],
            interior: Math.min(...interior), smoothTop: Array.from({ length: width }, (_, x) => alpha(x, 0)).some(a => a > 0 && a < 255) };
        }, png.toString('base64'));
        expect(pixels.corners, `${name}: outside the rounded outline`).toEqual([0, 0, 0, 0]);
        expect(pixels.interior, `${name}: opaque surface`).toBe(255);
        expect(pixels.smoothTop, `${name}: antialiased outline`).toBe(true);
      }
    });
  });
}

test('provider sorting has visible handles and a compact live drag preview', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  const handle = page.getByRole('button', { name: "Drag to change Cursor's display order", exact: true });
  await expect(handle).toBeVisible();
  await page.locator('.provider-list').scrollIntoViewIfNeeded();
  const source = await handle.boundingBox();
  const target = await page.locator('[data-order-provider=claude]').boundingBox();
  if (!source || !target) throw new Error('Missing drag geometry');
  await page.mouse.move(source.x + source.width / 2, source.y + source.height / 2);
  await page.mouse.down();
  await page.mouse.move(source.x + source.width / 2, source.y + source.height / 2 + 8, { steps: 4 });
  const preview = page.locator('.order-drag-preview');
  await expect(preview).toBeVisible();
  expect((await preview.boundingBox())!.height).toBeLessThan(60);
  await page.mouse.move(target.x + 30, target.y + target.height - 8, { steps: 20 });
  await expect.poll(() => page.locator('.provider-list [data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(['codex', 'claude', 'cursor']);
  expect(await page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['cursor', 'codex', 'claude']);
  await expect.poll(() => page.locator('.provider-list > li').evaluateAll(rows => rows.every(row => !(row as HTMLElement).style.transform))).toBe(true);
  await page.screenshot({ path: test.info().outputPath('provider-dragging.png') });
  await page.evaluate(() => { (window as any).hold = 'change_setting'; });
  await page.mouse.up();
  await expect.poll(() => page.locator('.provider-list [data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(['codex', 'claude', 'cursor']);
  expect(await page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['cursor', 'codex', 'claude']);
  await page.evaluate(() => { const w = window as any; w.hold = null; w.releaseTask(); });
  await expect(preview).toHaveCount(0);
  await expect.poll(() => page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['codex', 'claude', 'cursor']);
  await page.getByRole('textbox', { name: 'Cursor label' }).fill('CU');
  await page.getByRole('textbox', { name: 'Cursor label' }).press('Tab');
  await expect(page.getByRole('textbox', { name: 'Cursor label' })).toHaveValue('CU');
  await dragProvider(page, 'cursor', 'codex', false);
  await expect.poll(() => page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['cursor', 'codex', 'claude']);
  await expect(page.getByRole('textbox', { name: 'Cursor label' })).toHaveValue('CU');
});

async function dragProvider(page: Page, source: string, target: string, after = true, release = true) {
  await page.locator('.provider-list').scrollIntoViewIfNeeded();
  const from = await page.locator(`[data-order-provider="${source}"] .order-handle`).boundingBox();
  const to = await page.locator(`[data-order-provider="${target}"]`).boundingBox();
  if (!from || !to) throw new Error('Missing provider drag geometry');
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2 + 8, { steps: 4 });
  await expect(page.locator('.order-drag-preview')).toBeVisible();
  await page.mouse.move(to.x + 30, after ? to.y + to.height - 8 : to.y + 8, { steps: 20 });
  if (release) {
    const expected = await page.evaluate(({ source, target, after }) => { const order = (window as any).fixture.settings.bubbleProviderOrder.filter((p: string) => p !== source); order.splice(order.indexOf(target) + (after ? 1 : 0), 0, source); return order; }, { source, target, after });
    await expect.poll(() => page.locator('.provider-list [data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(expected);
    await page.mouse.up();
  }
}

test('provider drag cancels with Escape and fields cannot initiate sorting', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  await page.locator('.provider-list').scrollIntoViewIfNeeded();
  const title = await page.locator('[data-order-provider=cursor] strong').boundingBox();
  if (!title) throw new Error('Missing provider title');
  await page.mouse.move(title.x + 5, title.y + 5); await page.mouse.down();
  await page.mouse.move(title.x + 5, title.y + 80, { steps: 10 }); await page.mouse.up();
  await expect(page.locator('.order-drag-preview')).toHaveCount(0);
  await dragProvider(page, 'cursor', 'claude', true, false);
  await expect.poll(() => page.locator('.provider-list [data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(['codex', 'claude', 'cursor']);
  await page.keyboard.press('Escape'); await page.mouse.up();
  await expect(page.locator('.order-drag-preview')).toHaveCount(0);
  await expect.poll(() => page.locator('.provider-list [data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(['cursor', 'codex', 'claude']);
  expect(await page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['cursor', 'codex', 'claude']);
  expect(await page.evaluate(() => (window as any).calls.filter((c: any) => c.cmd === 'hide_panel' || c.cmd === 'drag_bubble' || (c.cmd === 'change_setting' && c.args.change.kind === 'order')))).toEqual([]);
});

test('ending a drag cannot overwrite a concurrent scan result', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  await dragProvider(page, 'cursor', 'claude', true, false);
  await page.evaluate(() => {
    const w = window as UsageFixtureWindow;
    w.fixture.snapshot.cursor.status = 'not_logged_in';
    w.fixture.loginCandidates = ['cursor'];
    w.fixture.settings.bubbleProviderOrder = ['codex', 'claude', 'agy'];
    w.fixture.settings.bubbleVisibleProviders = ['codex', 'claude', 'agy'];
    w.publish();
  });
  await page.mouse.up();
  await expect(page.locator('[data-order-provider=cursor]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Sign in Cursor' })).toBeVisible();
  await expect(page.locator('.provider-config-title strong')).toHaveText(['Codex', 'Claude Code', 'Antigravity']);
  expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'change_setting'))).toBe(false);
});

test('failed drag saves restore order and keep the handle usable', async ({ page }) => {
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  await page.evaluate(() => { (window as any).failNext = 'change_setting'; });
  await dragProvider(page, 'cursor', 'claude');
  await expect(page.getByRole('status')).toContainText('Could not save settings');
  await expect.poll(() => page.locator('.provider-list [data-order-provider]').evaluateAll(rows => rows.map(el => (el as HTMLElement).dataset.orderProvider))).toEqual(['cursor', 'codex', 'claude']);
  const handle = page.getByRole('button', { name: "Drag to change Cursor's display order", exact: true });
  await expect(handle).toBeFocused(); await page.keyboard.press('ArrowDown');
  await expect.poll(() => page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['codex', 'cursor', 'claude']);
  await expect(handle).toBeFocused();
});

test('provider handle dragging also works with reduced motion', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await setup(page); await page.goto('/?view=panel'); await settings(page);
  await dragProvider(page, 'cursor', 'claude');
  await expect.poll(() => page.evaluate(() => (window as any).fixture.settings.bubbleProviderOrder)).toEqual(['codex', 'claude', 'cursor']);
  await expect(page.locator('.order-drag-preview')).toHaveCount(0);
});

// Observe the actual app subtree so redundant Lit patches are detected even when
// text is unchanged (the former timer rewrote aria-busy on every wakeup).
async function observeRendering(page: Page) {
  await page.evaluate(() => {
    const w = window as any;
    w.renderMutations = 0;
    new MutationObserver(records => { w.renderMutations += records.length; })
      .observe(document.querySelector('#app')!, { subtree: true, childList: true, attributes: true, characterData: true });
  });
}
test('hidden panels cache shared data without rendering and show it on opening', async ({ page }) => {
  await setup(page, {}, false); await page.goto('/?view=panel');
  await expect.poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'get_state'))).toBe(true);
  await expect(page.locator('#app')).toBeEmpty();
  await observeRendering(page);
  await page.evaluate(() => {
    const w = window as any; w.fixture.snapshot.cursor.quotas[0].remainingPercent = 88; w.publish();
  });
  expect(await page.evaluate(() => (window as any).renderMutations)).toBe(0);
  await page.evaluate(() => (window as any).visibility(true));
  await expect(page.getByText('88% remaining')).toBeVisible();
  expect(await page.evaluate(() => (window as any).calls.filter((c: any) => c.cmd === 'refresh'))).toEqual([]);
  await page.evaluate(() => (window as any).visibility(false));
  await page.evaluate(() => { const w = window as any; w.renderMutations = 0; w.fixture.snapshot.cursor.quotas[0].remainingPercent = 92; w.publish(); });
  expect(await page.evaluate(() => (window as any).renderMutations)).toBe(0);
  await expect(page.getByText('88% remaining')).toBeVisible();
  await page.evaluate(() => (window as any).visibility(true));
  await expect(page.getByText('92% remaining')).toBeVisible();
});
test('idle views have no periodic rendering timer', async ({ page }) => {
  await page.clock.install();
  await setup(page); await page.goto('/?view=panel');
  await expect(page.getByText('77% remaining')).toBeVisible();
  await observeRendering(page);
  await page.clock.runFor(61000);
  expect(await page.evaluate(() => (window as any).renderMutations)).toBe(0);
});
test('bubbles only render changes to their displayed data', async ({ page }) => {
  await setup(page); await page.goto('/?view=bubble');
  await expect(page.locator('#bubble')).toContainText('77%');
  await observeRendering(page);
  await page.evaluate(() => {
    const w = window as any;
    w.fixture.snapshot.cursor.capturedAt = '2026-10-25T07:00:00Z';
    w.fixture.update.version = '0.9.0'; w.fixture.settings.refreshMinutes = 15;
    w.publish(); w.publish();
  });
  expect(await page.evaluate(() => (window as any).renderMutations)).toBe(0);
  await page.evaluate(() => { const w = window as any; w.fixture.entries[0].value = 91; w.publish(); });
  await expect(page.locator('#bubble')).toContainText('91%');
  await page.evaluate(() => { const w = window as any; w.visibility(false); w.renderMutations = 0; w.fixture.entries[0].value = 93; w.publish(); });
  expect(await page.evaluate(() => (window as any).renderMutations)).toBe(0);
  await page.evaluate(() => (window as any).visibility(true));
  await expect(page.locator('#bubble')).toContainText('93%');
});

test('a narrow capsule hides labels even before the peek state arrives', async ({ page }) => {
  await setup(page, { peek: false, entries: fixture.entries.map((entry, i) => ({ ...entry, value: i === 0 ? 100 : entry.value })) });
  await page.setViewportSize({ width: 32, height: 56 });
  await page.goto('/?view=bubble');
  await expect(page.locator('#bubble')).toBeVisible();
  await expect(page.locator('.bubble-label').first()).toBeHidden();
  for (const value of ['100%', '70%', '—']) await expect(page.locator('.bubble-entry strong').filter({ hasText: value })).toBeVisible();
  const fits = await page.locator('.bubble-entry strong').evaluateAll(values => values.every(value => {
    const text = value.getBoundingClientRect(); const window = document.documentElement.getBoundingClientRect();
    return text.left >= 0 && text.right <= window.width;
  }));
  expect(fits).toBe(true);
  await page.screenshot({ path: test.info().outputPath('capsule-before-peek-event.png') });
  for (const width of [38, 44, 49, 54]) {
    await page.setViewportSize({ width, height: 56 });
    await expect(page.locator('.bubble-label').first()).toBeHidden();
    expect(await page.locator('.bubble-entry').evaluateAll(rows =>
      rows.every(row => row.scrollWidth <= row.clientWidth))).toBe(true);
  }
  await page.setViewportSize({ width: 56, height: 56 });
  await expect(page.locator('.bubble-label').first()).toBeVisible();
});
test('all four signed-in tools fit inside the floating bubble', async ({ page }) => {
  await setup(page, {
    settings: providerSettings(['cursor', 'codex', 'claude', 'agy']),
    entries: [...fixture.entries, { provider: 'agy', label: 'G', value: 65, stale: false, color: '#7698ee' }],
  });
  await page.setViewportSize({ width: 56, height: 56 });
  await page.goto('/?view=bubble');
  await expect(page.locator('.bubble-label')).toHaveText(['C', 'X', 'A', 'G']);
  await expect(page.locator('.bubble-entry strong')).toHaveText(['77%', '70%', '—', '65%']);
  expect(await page.locator('.bubble-entry strong').evaluateAll(values => values.every(value => {
    const bounds = value.getBoundingClientRect();
    return bounds.top >= 0 && bounds.bottom <= window.innerHeight && bounds.right <= window.innerWidth;
  }))).toBe(true);
});
