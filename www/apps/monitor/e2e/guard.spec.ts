import { test, expect } from '@playwright/test';
import { login } from './helpers';

// M6 monitor anonymous suite: guards + cookie login + logout (no localStorage token).
test.describe('Monitor Auth Guard', () => {
  test('unauthenticated visit redirects to /login without admin API spam', async ({ page }) => {
    const apiRequests: string[] = [];
    page.on('request', (req) => {
      if (req.url().includes('/api/admin')) apiRequests.push(req.url());
    });

    await page.goto('/');

    await expect(page).toHaveURL(/#\/login/);
    expect(apiRequests).toEqual([]);
  });

  test('invalid session cookie self-heals to login', async ({ page, context }) => {
    await context.addCookies([{ name: 'ms_session_dev', value: 'invalid-token', domain: 'localhost', path: '/' }]);
    await page.goto('/');

    await expect(page).toHaveURL(/#\/login/, { timeout: 15000 });
    const keys = await page.evaluate(() => Object.keys(localStorage));
    expect(keys).not.toContain('mediaservo_admin_token');
  });
});

test.describe('Monitor Login Page', () => {
  test('wrong password shows generic error and stays on login', async ({ page }) => {
    await page.goto('/#/login');
    await page.getByPlaceholder('username').fill('admin');
    await page.getByPlaceholder('password').fill('wrong-password');
    await page.getByRole('button', { name: 'Login', exact: true }).click();

    await expect(page.getByRole('alert')).toBeVisible();
    await expect(page).toHaveURL(/#\/login/);
    expect(await page.evaluate(() => localStorage.getItem('mediaservo_admin_token'))).toBeNull();
  });

  test('valid login reaches the monitor home shell with no browser token', async ({ page }) => {
    await login(page, { username: 'admin', password: 'admin123', role: 'admin' });

    await expect(page.locator('.monitor-home')).toBeVisible();
    await expect(page.locator('.header .version')).toContainText('[admin]');
    const keys = await page.evaluate(() => Object.keys(localStorage));
    expect(keys).not.toContain('mediaservo_admin_token');
    expect(page.url()).not.toContain('token=');
  });

  test('logout clears session and returns to login', async ({ page }) => {
    await login(page, { username: 'dispatcher', password: 'dispatch123', role: 'dispatcher' });
    await expect(page.locator('.monitor-home')).toBeVisible();

    await page.locator('.logout-btn').click();

    await expect(page).toHaveURL(/#\/login/, { timeout: 10000 });
    const status = await page.evaluate(async () => (await fetch('/api/auth/session', { credentials: 'same-origin' })).status);
    expect(status).toBe(401);
  });
});
