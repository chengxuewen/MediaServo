import { test, expect } from '@playwright/test';
import { adminFetch } from './helpers';

// I1 operator admission alignment: no monitoring/admin nav; admin REST rejected.
test.describe('M6 operator admission alignment', () => {
  test('operator sees no monitoring/admin nav and gets the server 401 error state', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('.header .version')).toContainText('operator [operator]');
    await expect(page.locator('nav a', { hasText: 'Intercom' })).toHaveCount(0);
    await expect(page.locator('nav a', { hasText: 'Accounts' })).toHaveCount(0);
    await expect(page.locator('nav a', { hasText: 'Monitor' })).toHaveCount(0);
    await expect(page.locator('.error')).toContainText('Authentication required');
  });

  test('operator admin REST denied (server admission, session stays valid)', async ({ page }) => {
    await page.goto('/');
    const status = await adminFetch(page, '/api/admin/status');
    expect(status.status).toBe(401);
    const session = await adminFetch(page, '/api/auth/session');
    expect(session.status).toBe(200);
  });
});

test('operator cannot reach the intercom route by URL', async ({ page }) => {
  await page.goto('/intercom/talk-alpha');
  await expect(page).not.toHaveURL(/\/intercom/);
  await expect(page.locator('body')).toContainText('Dispatch access required');
});
