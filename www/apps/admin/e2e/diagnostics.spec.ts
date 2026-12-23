import { test, expect } from '@playwright/test';
import { adminFetch } from './helpers';

// Phase S S8: Bundles page + /api/admin/diagnostics contract across roles.
// Admin: list 200 + ordinary anchor download path. Dispatcher: list 200 but
// can_download false; direct valid-ticket download 403 + denied audit (server
// side). Viewer: API 401 and no Bundles nav entry/guard.

const roleOf = (project: string) => project;

test.describe('diagnostics Bundles contract', () => {
  test('role visibility and API list status', async ({ page }, testInfo) => {
    const role = roleOf(testInfo.project.name);
    await page.goto('/');
    // positive control: browser stores no token (cookie session only)
    expect(await page.evaluate(() => localStorage.getItem('mediaservo_admin_token'))).toBeNull();

    if (role === 'viewer') {
      await expect(page.locator('nav a', { hasText: 'Bundles' })).toHaveCount(0);
      const res = await adminFetch(page, '/api/admin/diagnostics');
      expect(res.status).toBe(401);
      await page.goto('/bundles');
      await expect(page).not.toHaveURL(/\/bundles/);
      return;
    }

    await expect(page.locator('nav a', { hasText: 'Bundles' })).toBeVisible();
    await page.goto('/bundles');
    await expect(page.getByRole('heading', { name: 'Bundles' })).toBeVisible();
    await expect(page.getByTestId('bundles-status')).toBeVisible();
    const list = await adminFetch(page, '/api/admin/diagnostics');
    expect(list.status).toBe(200);
    expect(Array.isArray(list.body?.items)).toBeTruthy();
    if (role === 'dispatcher') {
      for (const it of list.body.items as Array<{ name: string; can_download: boolean; download_url: string }>) {
        expect(it.can_download).toBe(false);
        expect(it.download_url).toContain('/api/admin/diagnostics/download/');
        // control files and .tmp are never listed
        expect(it.name).not.toBe('trigger');
        expect(it.name).not.toBe('capture-window');
        expect(it.name).not.toContain('.tmp');
      }
    }
  });

  test('dispatcher valid ticket download is 403; admin download headers are no-store/no-referrer', async ({ page }, testInfo) => {
    const role = testInfo.project.name;
    if (role !== 'admin' && role !== 'dispatcher') test.skip();
    await page.goto('/bundles');
    const listResp = await adminFetch(page, '/api/admin/diagnostics');
    const list = listResp.body;
    const items = (list?.items ?? []) as Array<{ id: string; kind: string; download_url: string; can_download: boolean }>;
    if (!items.length) {
      // honest empty state path when no sealed artifacts exist in this fixture
      await expect(page.getByText(/No sealed slices or complete bundles yet/)).toBeVisible();
      return;
    }
    const item = items[0];
    if (role === 'dispatcher') {
      const st = await page.evaluate(async (url) => (await fetch(url, { credentials: 'same-origin' })).status, item.download_url);
      expect(st).toBe(403);
      return;
    }
    const result = await page.evaluate(async (url) => {
      const res = await fetch(url);
      const buf = await res.arrayBuffer();
      return {
        status: res.status,
        cache: res.headers.get('cache-control'),
        referrer: res.headers.get('referrer-policy'),
        disposition: res.headers.get('content-disposition'),
        bytes: buf.byteLength,
      };
    }, item.download_url);
    expect(result.status).toBe(200);
    expect(result.cache).toBe('no-store');
    expect(result.referrer).toBe('no-referrer');
    expect(result.disposition).toContain('attachment');
    expect(result.bytes).toBeGreaterThan(0);
    // UI download must be an ordinary anchor (not a Blob button handler).
    const row = page.getByRole('row').filter({ hasText: item.id }).first();
    await expect(row.locator('a[href*="/api/admin/diagnostics/download/"]')).toBeVisible();
  });
});
