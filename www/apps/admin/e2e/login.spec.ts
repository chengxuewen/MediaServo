import { test, expect } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import { login } from './helpers';

// M6 anonymous suite (no storageState): route guards + three-mode login + cookie session.
// Prereq: Docker server (9800) + vite dev (5173) + dev accounts.
test.describe('Auth Guard', () => {
  test('unauthenticated visit redirects to /login without admin API spam', async ({ page }) => {
    const apiRequests: string[] = [];
    page.on('request', (req) => {
      if (req.url().includes('/api/admin')) apiRequests.push(req.url());
    });

    await page.goto('/');

    await expect(page).toHaveURL(/\/login/);
    await expect(page.getByRole('heading', { name: 'Account Login' })).toBeVisible();
    expect(apiRequests).toEqual([]);
  });

  test('invalid session cookie self-heals to login (AuthGate 401, no browser token)', async ({ page, context }) => {
    await context.addCookies([{ name: 'ms_session_dev', value: 'invalid-token', domain: 'localhost', path: '/' }]);
    await page.goto('/');

    await expect(page).toHaveURL(/\/login/, { timeout: 15000 });
    const storage = await page.evaluate(() => ({
      local: Object.keys(localStorage),
      session: Object.keys(sessionStorage),
    }));
    expect(storage.local).not.toContain('mediaservo_admin_token');
    expect(storage.session).not.toContain('mediaservo_admin_token');
  });
});

test.describe('Login Page (local mode)', () => {
  test('wrong password shows generic error and stays on login', async ({ page }) => {
    await page.goto('/login');
    await page.getByPlaceholder('username').fill('admin');
    await page.getByPlaceholder('password').fill('wrong-password');
    await page.getByRole('button', { name: 'Login', exact: true }).click();

    await expect(page.getByRole('alert')).toBeVisible();
    await expect(page.getByRole('alert')).toContainText('Sign in failed');
    await expect(page).toHaveURL(/\/login/);
    expect(await page.evaluate(() => localStorage.getItem('mediaservo_admin_token'))).toBeNull();
  });

  test('valid login reaches dashboard, rooms API 200, and no token is stored', async ({ page }) => {
    const roomsResponse = page.waitForResponse(
      (res) => res.url().includes('/api/admin/rooms') && res.request().method() === 'GET',
    );

    await login(page, { username: 'admin', password: 'admin123', role: 'admin' });

    await expect(page.locator('.dashboard')).toBeVisible();
    const rooms = await roomsResponse;
    expect(rooms.status()).toBe(200);

    // positive control for "no token in browser": storage is empty of credentials and URL has no ?token=
    const storage = await page.evaluate(() => ({
      local: Object.keys(localStorage),
      session: Object.keys(sessionStorage),
      url: window.location.href,
    }));
    expect(storage.local).not.toContain('mediaservo_admin_token');
    expect(storage.session).not.toContain('mediaservo_admin_token');
    expect(storage.url).not.toContain('token=');
    // cookies are HttpOnly session cookies (not readable values in JS)
    const cookies = await page.context().cookies();
    const sessionCookie = cookies.find((c) => c.name.includes('ms_session'));
    expect(sessionCookie?.httpOnly).toBe(true);
  });

  test('logout revokes session and returns to login with cookie cleared', async ({ page }) => {
    await login(page, { username: 'dispatcher', password: 'dispatch123', role: 'dispatcher' });
    await expect(page.locator('.dashboard')).toBeVisible();

    await page.locator('[aria-label="User menu"]').click();
    await page.locator('.logout-btn').click();

    await expect(page).toHaveURL(/\/login/, { timeout: 10000 });
    const cookies = await page.context().cookies();
    expect(cookies.find((c) => c.name === 'ms_session_dev')?.value ?? '').toBe('');
    // session endpoint is now 401
    const status = await page.evaluate(async () => (await fetch('/api/auth/session', { credentials: 'same-origin' })).status);
    expect(status).toBe(401);
  });

  test('returnTo accepts in-app route and rejects external target', async ({ page }) => {
    await page.goto('/login?returnTo=%2Fdevices');
    await page.getByPlaceholder('username').fill('admin');
    await page.getByPlaceholder('password').fill('admin123');
    await page.getByRole('button', { name: 'Login', exact: true }).click();
    await expect(page).toHaveURL(/\/devices/);

    // fresh context -> external returnTo falls back to '/'
    const ctx2 = await page.context().browser()!.newContext();
    const p2 = await ctx2.newPage();
    await p2.goto('/login?returnTo=https%3A%2F%2Fevil.example%2Fdevices');
    await p2.getByPlaceholder('username').fill('admin');
    await p2.getByPlaceholder('password').fill('admin123');
    await p2.getByRole('button', { name: 'Login', exact: true }).click();
    await expect(p2).toHaveURL(/\/$/);
    await ctx2.close();
  });
});
test.describe('Login Page (break-glass entry)', () => {
  test('break-glass success issues a cookie session and lands in the admin shell', async ({ page }) => {
    const credential = process.env.M6_BREAK_GLASS_CREDENTIAL;
    test.skip(!credential, 'M6_BREAK_GLASS_CREDENTIAL not set');
    const user = process.env.M6_BREAK_GLASS_USER || 'bg-admin';
    await page.goto('/login');
    await page.getByRole('button', { name: 'Break-glass emergency sign-in' }).click();
    const form = page.getByRole('form', { name: 'Break-glass emergency sign-in' });
    await form.getByLabel('Emergency username').fill(user);
    await form.getByLabel('Reason').fill('provider outage e2e');
    await form.getByLabel('One-time credential').fill(credential!);
    await form.getByRole('button', { name: 'Break-glass sign in' }).click();
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole('heading', { name: 'Overview', exact: true })).toBeVisible();
    const stores = await page.evaluate(() => ({
      local: Object.keys(localStorage),
      session: Object.keys(sessionStorage),
    }));
    expect(stores.local.join(',')).not.toMatch(/token/i);
    expect(stores.session.join(',')).not.toMatch(/token/i);
  });

  test('break-glass entry is visible, validates input, and rejects non-emergency credentials generically', async ({ page }) => {
    await page.goto('/login');
    await page.getByRole('button', { name: 'Break-glass emergency sign-in' }).click();
    const form = page.getByRole('form', { name: 'Break-glass emergency sign-in' });
    await expect(form).toBeVisible();
    await form.getByLabel('Emergency username').fill('admin');
    await form.getByLabel('Reason').fill('provider outage INC-1');
    await form.getByLabel('One-time credential').fill('wrong-credential');
    await form.getByRole('button', { name: 'Break-glass sign in' }).click();
    await expect(form.getByRole('alert')).toBeVisible();
    await expect(form.getByRole('alert')).toContainText(/Sign in failed|not permitted/);
    await expect(page).toHaveURL(/\/login/);
  });
});
test.describe('M6 anonymous security + a11y', () => {
  test('legacy ?token= REST query is rejected without a session cookie', async ({ page }) => {
    await page.goto('/login');
    const status = await page.evaluate(async () => {
      const r = await fetch('/api/admin/accounts?token=not-a-session', { credentials: 'same-origin' });
      return r.status;
    });
    expect(status).toBe(401);
  });

  test('Login page has no critical/serious axe violations', async ({ page }) => {
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Account Login' })).toBeVisible();
    const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
    const critical = results.violations.filter((v) => v.impact === 'critical' || v.impact === 'serious');
    expect(critical.map((v) => `${v.id}: ${v.nodes.length}`)).toEqual([]);
  });
});
test.describe('Login Page (OIDC mode UI contract)', () => {
  test('OIDC reachable shows hosted SSO button + break-glass and hides local form', async ({ page }) => {
    await page.route('**/api/auth/capabilities', (route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ schema_version: 1, provider_id: 'keycloak-dev', auth_mode: 'oidc', health: 'reachable', checked_at: 1, source: 'live' }),
      }),
    );
    await page.goto('/login');
    await expect(page.getByRole('button', { name: 'Sign in with SSO' })).toBeVisible();
    await expect(page.getByPlaceholder('username')).toHaveCount(0);
    await page.getByRole('button', { name: 'Break-glass emergency sign-in' }).click();
    await expect(page.getByRole('form', { name: 'Break-glass emergency sign-in' })).toBeVisible();
  });

  test('OIDC degraded shows degraded warning and SSO button', async ({ page }) => {
    await page.route('**/api/auth/capabilities', (route) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ schema_version: 1, provider_id: 'keycloak-dev', auth_mode: 'oidc', health: 'unreachable', checked_at: 1, source: 'unknown' }),
      }),
    );
    await page.goto('/login');
    await expect(page.getByRole('alert')).toContainText('Identity provider is unreachable');
    await expect(page.getByRole('button', { name: 'Sign in with SSO' })).toBeVisible();
  });
});

