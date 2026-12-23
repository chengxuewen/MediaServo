import { expect, type Page } from '@playwright/test';

export interface Creds { username: string; password: string; role: string; }
const MONITOR_BASE = process.env.M6_MONITOR_URL || 'http://localhost:5176';

/** Sign in via /login (cookie session). Rate-limited → retry after bucket refill. */
export async function login(page: Page, creds: Creds, attempts = 4): Promise<void> {
  for (let i = 0; i < attempts; i++) {
    await page.goto(`${MONITOR_BASE}/#/login`);
    await page.getByPlaceholder('username').fill(creds.username);
    await page.getByPlaceholder('password').fill(creds.password);
    await page.getByRole('button', { name: 'Login', exact: true }).click();
    try {
      await expect(page).not.toHaveURL(/#\/login/, { timeout: 5000 });
      await expect(page.locator('.header .version')).toContainText(`[${creds.role}]`);
      return;
    } catch {
      await page.waitForTimeout(1200);
    }
  }
  throw new Error(`login failed for ${creds.username} after ${attempts} attempts`);
}
