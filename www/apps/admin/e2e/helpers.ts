import { expect, type Page } from '@playwright/test';

export interface Creds { username: string; password: string; role: string; }
const ADMIN_BASE = process.env.M6_ADMIN_URL || 'http://localhost:5173';

/**
 * Sign in via the real /login form (cookie session). Rate-limited by tower_governor
 * (2 req/s burst 5) — on 429 wait for the bucket refill and retry. Success = leaving
 * /login and the header identity showing the expected role (never a browser token).
 */
export async function login(page: Page, creds: Creds, attempts = 4): Promise<void> {
  for (let i = 0; i < attempts; i++) {
    await page.goto(`${ADMIN_BASE}/login`);
    await page.getByPlaceholder('username').fill(creds.username);
    await page.getByPlaceholder('password').fill(creds.password);
    await page.getByRole('button', { name: 'Login', exact: true }).click();
    try {
      await expect(page).not.toHaveURL(/\/login/, { timeout: 5000 });
      await expect(page.locator('.header .version')).toContainText(`[${creds.role}]`);
      return;
    } catch {
      await page.waitForTimeout(1200); // rate-limit bucket refill
    }
  }
  throw new Error(`login failed for ${creds.username} after ${attempts} attempts`);
}

/** Cookie-authenticated API call from the page (adds in-memory CSRF for mutations). */
export async function adminFetch(
  page: Page,
  path: string,
  init: RequestInit = {},
): Promise<{ status: number; body: unknown }> {
  return page.evaluate(
    async ({ path, init }) => {
      const method = (init.method ?? 'GET').toUpperCase();
      let csrf = '';
      if (!['GET', 'HEAD', 'OPTIONS'].includes(method)) {
        const s = await fetch('/api/auth/session', { credentials: 'same-origin' });
        if (s.ok) csrf = ((await s.json()) as { csrf_token?: string }).csrf_token ?? '';
      }
      const headers: Record<string, string> = { ...((init.headers as Record<string, string>) ?? {}) };
      if (csrf) headers['X-CSRF-Token'] = csrf;
      const res = await fetch(path, { ...init, credentials: 'same-origin', headers });
      const body = await res.json().catch(() => null);
      return { status: res.status, body };
    },
    { path, init },
  );
}
