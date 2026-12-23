import { test, expect } from '@playwright/test';
import { adminFetch } from './helpers';

// M6 admin role view (storageState cookie signed in as admin).
test.describe('M6 admin role-aware views', () => {
  test('admin sees Administration group links and header role', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('.header .version')).toContainText('admin [admin]');
    for (const label of ['Devices', 'Accounts', 'Access', 'Audit']) {
      await expect(page.locator('nav a', { hasText: label }).first()).toBeVisible();
    }
    await page.locator('nav a', { hasText: 'Intercom' }).click();
    await expect(page.getByRole('tab', { name: 'Rooms' })).toBeVisible();
  });

  test('admin cookie+CSRF write passes auth gate', async ({ page }) => {
    await page.goto('/');
    const res = await adminFetch(page, '/api/admin/rooms/nope', { method: 'DELETE' });
    expect(res.status).toBe(404); // auth passed -> falls through to room lookup
  });

  test('intercom board renders', async ({ page }) => {
    await page.goto('/intercom');
    await expect(page.getByRole('heading', { name: 'Intercom' })).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Board' })).toBeVisible();
  });

  test('fleet view renders', async ({ page }) => {
    await page.goto('/vehicles');
    await expect(page.locator('h2', { hasText: 'Vehicle Status' })).toBeVisible();
    const hasVehicles = await page.locator('.vehicle-card').count();
    if (hasVehicles === 0) {
      await expect(page.locator('.empty')).toContainText('No vehicle status reports');
    }
  });
});
