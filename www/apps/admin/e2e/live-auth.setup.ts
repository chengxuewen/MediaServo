import { test as setup, expect } from '@playwright/test';
import * as fs from 'fs';
import * as path from 'path';

/**
 * V59 live suite authentication — ON THE DEPLOYED ENTRY (:8080).
 *
 * The default suite's `.auth/*.json` are captured at :5173 (the preview) and do
 * not carry over: localStorage is per origin. This setup logs in through the
 * lab's own form and writes `.auth/live.json` for the origin under test.
 *
 * Deliberately no "skip when unreachable": if the deployed entry is not up, the
 * login fails and the live gate is red. A skipped live gate is a green gate with
 * zero assertions.
 */
const AUTH_FILE = '.auth/live.json';

setup('sign in on the deployed entry', async ({ page }) => {
  fs.mkdirSync(path.dirname(AUTH_FILE), { recursive: true });

  await page.goto('/talk-lab/');
  await page.fill('input[aria-label="Username"]', process.env.LIVE_USER ?? 'admin');
  await page.fill('input[aria-label="Password"]', process.env.LIVE_PASS ?? 'admin123');
  await page.click('button[type="submit"]');

  // The room table (not the login card) means the token was accepted.
  await expect(page.getByRole('heading', { name: 'Talk lab' })).toBeVisible({ timeout: 15_000 });
  await page.context().storageState({ path: AUTH_FILE });
});