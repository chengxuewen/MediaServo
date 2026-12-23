import { test, expect } from '@playwright/test';
import { adminFetch } from './helpers';

// AU-D5 / UI-1: dispatcher = operational reads + POST evidence only; no Administration group.
test.describe('M6 dispatcher role-aware views', () => {
  test('dispatcher sees operational nav but no Administration group', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('.header .version')).toContainText('dispatcher [dispatcher]');
    await expect(page.locator('nav a', { hasText: 'Monitor' })).toBeVisible();
    await expect(page.locator('nav a', { hasText: 'Bundles' })).toBeVisible();
    await expect(page.locator('nav a', { hasText: 'Intercom' })).toBeVisible();
    await expect(page.locator('nav a', { hasText: 'Accounts' })).toHaveCount(0);
    await expect(page.locator('nav a', { hasText: 'Access' })).toHaveCount(0);
    await expect(page.locator('nav a', { hasText: 'Audit' })).toHaveCount(0);
    await page.locator('[aria-label="User menu"]').click();
    await page.getByRole('menuitem', { name: 'Admin hub' }).click();
    await expect(page.getByRole('tab', { name: 'Fleet' })).toBeVisible();
  });

  test('dispatcher sensitive admin REST denied (403), operational read allowed', async ({ page }) => {
    await page.goto('/');
    const config = await adminFetch(page, '/api/admin/config');
    expect(config.status).toBe(403);
    const del = await adminFetch(page, '/api/admin/rooms/nope', { method: 'DELETE' });
    expect(del.status).toBe(403);
    const accounts = await adminFetch(page, '/api/admin/accounts');
    expect(accounts.status).toBe(403);
    const pending = await adminFetch(page, '/api/admin/devices/pending');
    expect(pending.status).toBe(403);
    const status = await adminFetch(page, '/api/admin/status');
    expect(status.status).toBe(200);
  });

  test('intercom board renders', async ({ page }) => {
    await page.goto('/intercom');
    await expect(page.getByRole('heading', { name: 'Intercom' })).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Board' })).toBeVisible();
  });
});
