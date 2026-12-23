import { test, expect } from '@playwright/test';

test.describe('Admin Layout', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/');
  });

  test('renders header and grouped sidebar navigation', async ({ page }) => {
    await expect(page.locator('header')).toContainText('MediaServo');
    await expect(page.locator('nav a', { hasText: 'Overview' })).toBeVisible();
    await expect(page.locator('nav a', { hasText: 'Admin hub' })).toBeVisible();
  });

  test('dashboard is the default route', async ({ page }) => {
    await expect(page.locator('nav a.active')).toContainText('Overview');
    await expect(page.locator('.header-page')).toHaveText('Overview');
  });

  test('navigates to settings via the Admin hub', async ({ page }) => {
    await page.locator('nav a', { hasText: 'Admin hub' }).click();
    await expect(page).toHaveURL('/admin');
    await page.getByRole('tab', { name: 'Settings' }).click();
    await expect(page.getByRole('tab', { name: 'Settings' })).toHaveAttribute('aria-selected', 'true');
  });

  test('Settings is reachable from the user menu', async ({ page }) => {
    await page.locator('[aria-label="User menu"]').click();
    await page.getByRole('menuitem', { name: 'Settings' }).click();
    await expect(page).toHaveURL('/settings');
  });
});

test.describe('Dashboard Page', () => {
  test('shows dashboard content on load', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('.dashboard')).toBeVisible();
  });
});

test.describe('Overview health summary (W1 prototype parity)', () => {
  test('six health stats replace the resource counters', async ({ page }) => {
    await page.goto('/');
    const labels = page.locator('.ov-stat .ov-stat-k');
    await expect(labels).toHaveCount(6);
    await expect(labels).toHaveText([
      'Devices online', 'Degraded', 'Offline', 'Pending approval', 'Live rooms', 'Active alerts',
    ]);
    await expect(page.locator('.stats-card')).toHaveCount(0);
  });

  test('fleet / alerts cards render; no quick-check card; no device table', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('.ov-fleet .ov-card-title')).toHaveText('Fleet');
    await expect(page.locator('.ov-fleet-summary')).toContainText('vehicles');
    await expect(page.getByRole('button', { name: 'Open fleet lens' })).toBeVisible();
    await expect(page.locator('.ov-card-title', { hasText: 'Alerts · last 24 h' })).toBeVisible();
    await expect(page.locator('.ov-card-title', { hasText: 'Quick check' })).toHaveCount(0);
    await expect(page.locator('.ov-quick')).toHaveCount(0);
    await expect(page.locator('.ov-card', { hasText: 'Alerts · last 24 h' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Active Devices' })).toHaveCount(0);
    await expect(page.locator('.device-list')).toHaveCount(0);
  });

  test('device wall lives on /devices; fleet lens deep-links to Admin hub Fleet tab', async ({ page }) => {
    await page.goto('/');
    await page.getByRole('button', { name: 'Open fleet lens' }).click();
    await expect(page).toHaveURL('/admin');
    await expect(page.getByRole('tab', { name: 'Fleet' })).toHaveAttribute('aria-selected', 'true');
    await page.locator('nav a', { hasText: 'Devices' }).click();
    await expect(page).toHaveURL('/devices');
    await expect(page.getByRole('heading', { name: 'Active Devices' })).toBeVisible();
  });
});

test.describe('Settings Page (read-only config index)', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto('/settings');
  });

  test('renders read-only authentication summary and health version', async ({ page }) => {
    await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Appearance' })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Authentication' })).toBeVisible();
    await expect(page.getByText('Session TTL', { exact: true })).toBeVisible();
    await expect(page.getByRole('region', { name: 'About' })).toContainText('v');
  });

  test('no admin token paste/save card, no PSK card, no login form or secret inputs', async ({ page }) => {
    await expect(page.getByRole('region', { name: 'Admin bootstrap token' })).toHaveCount(0);
    await expect(page.getByLabel('Admin bootstrap token')).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Clear', exact: true })).toHaveCount(0);
    await expect(page.getByRole('region', { name: 'Account Login' })).toHaveCount(0);
    await expect(page.locator('input[type="password"]')).toHaveCount(0);
    const body = await page.locator('body').innerText();
    expect(body.toLowerCase()).not.toContain('pre-shared');
    expect(body.toLowerCase()).not.toContain('bootstrap token');
  });
});
