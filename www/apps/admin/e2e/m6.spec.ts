import { test, expect } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

// M6 acceptance: no browser tokens, Access/Audit/Settings, a11y smoke, no console errors.
test.describe('M6 Web UI acceptance', () => {
  test('no token storage or ?token= after login', async ({ page }) => {
    await page.goto('/');
    const state = await page.evaluate(() => ({
      local: Object.keys(localStorage),
      session: Object.keys(sessionStorage),
      url: window.location.href,
    }));
    expect(state.local).not.toContain('mediaservo_admin_token');
    expect(state.session).not.toContain('mediaservo_admin_token');
    expect(state.url).not.toContain('token=');

  });

  test('Access page tabs (Keys / Provider & SSO / Break-glass) work and deep-link', async ({ page }) => {
    await page.goto('/access?tab=provider');
    await expect(page.getByRole('heading', { name: 'Access', exact: true })).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Provider & SSO' })).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('[data-access-state]')).toBeVisible();
    await page.getByRole('tab', { name: 'Break-glass' }).click();
    await expect(page).toHaveURL(/tab=break-glass/);
    await page.reload();
    await expect(page.getByRole('tab', { name: 'Break-glass' })).toHaveAttribute('aria-selected', 'true');
    await page.getByRole('tab', { name: 'Keys' }).click();
    await expect(page.getByRole('heading', { name: 'Keys', exact: true })).toBeVisible();
  });

  test('Audit page shows source/retention, UTC timestamps and filter/pagination', async ({ page }) => {
    await page.goto('/audit');
    await expect(page.getByRole('heading', { name: 'Audit', exact: true })).toBeVisible();
    await expect(page.getByText('Source:')).toBeVisible();
    await expect(page.getByText('Retention:')).toBeVisible();
    await expect(page.getByRole('columnheader', { name: 'Time (UTC)' })).toBeVisible();
    await page.getByLabel('Filter by event kind').fill('auth_success');
    await page.getByRole('button', { name: 'Apply filter' }).click();
    await expect(page.getByText(/Showing \d+ event/)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Previous' })).toBeDisabled();
  });

  test('authenticated pages render without console errors', async ({ page }) => {
    const errors: string[] = [];
    page.on('console', (msg) => { if (msg.type() === 'error') errors.push(msg.text()); });
    page.on('pageerror', (err) => errors.push(String(err)));
    for (const path of ['/', '/devices', '/accounts', '/access', '/audit', '/settings', '/admin']) {
      await page.goto(path);
      await page.waitForLoadState('networkidle');
    }
    expect(errors).toEqual([]);
  });

  test('authenticated pages have no critical/serious axe violations', async ({ page }) => {
    const routes = ['/', '/monitor', '/devices', '/accounts', '/access', '/audit', '/admin', '/settings', '/bundles', '/rooms', '/vehicles', '/intercom'];
    for (const route of routes) {
      await page.goto(route);
      await expect(page.locator('.header')).toBeVisible();
      await page.waitForLoadState('networkidle');
      const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
      const critical = results.violations.filter((v) => v.impact === 'critical' || v.impact === 'serious');
      expect(critical.map((v) => `${route} ${v.id}: ${v.nodes.length}`)).toEqual([]);
    }
  });

  test('admin events WebSocket authenticates via cookie (no token in URL)', async ({ page }) => {
    await page.goto('/');
    const result = await page.evaluate(() => new Promise<{ opened: boolean; url: string }>((resolve) => {
      const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
      const url = `${proto}//${location.host}/api/admin/events`;
      const ws = new WebSocket(url);
      const timer = setTimeout(() => { ws.close(); resolve({ opened: false, url }); }, 5000);
      ws.onopen = () => { clearTimeout(timer); (window as unknown as { __m6ws?: WebSocket }).__m6ws = ws; resolve({ opened: true, url }); };
      ws.onerror = () => { clearTimeout(timer); resolve({ opened: false, url }); };
    }));
    expect(result.url).not.toContain('token=');
    expect(result.opened).toBe(true);
    await page.evaluate(() => { (window as unknown as { __m6ws?: WebSocket }).__m6ws?.close(); });
  });
});
