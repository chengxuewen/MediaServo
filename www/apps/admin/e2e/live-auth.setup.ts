import { test as setup, expect } from '@playwright/test';
import * as fs from 'node:fs';

/**
 * V60 live-suite authentication — ON THE DEPLOYED ENTRY (:8080).
 *
 * One login per identity, saved as storageState: the lab is gone, so every
 * context starts from the product's own /login and the suite never fills a form
 * inside a test (fewer logins, no rate-limit flake).
 *
 * Deliberately no "skip when unreachable": if the deployed entry is not up, the
 * login fails and the live gate is red. A skipped live gate is a green gate with
 * zero assertions.
 */
const BASE = process.env.M6_LIVE_URL || 'http://127.0.0.1:8080';
const ACCOUNTS = [
  { file: '.auth/live.json', user: process.env.LIVE_USER ?? 'admin', pass: process.env.LIVE_PASS ?? 'admin123' },
  { file: '.auth/live-dispatcher.json', user: 'dispatcher', pass: 'dispatch123' },
];

setup('sign in on the live entry (admin + dispatcher)', async ({ browser }) => {
  fs.mkdirSync('.auth', { recursive: true });
  for (const account of ACCOUNTS) {
    const ctx = await browser.newContext();
    try {
      const page = await ctx.newPage();
      await page.goto(`${BASE}/login`);
      await page.fill('input[aria-label="Username"]', account.user);
      await page.fill('input[aria-label="Password"]', account.pass);
      await page.click('button[type="submit"]');
      // Leaving /login means the cookie session was accepted.
      await expect(page).not.toHaveURL(/\/login/, { timeout: 15_000 });
      await ctx.storageState({ path: account.file });
    } finally {
      await ctx.close();
    }
  }
});
