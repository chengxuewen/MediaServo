#!/usr/bin/env node
// M6: real Chromium OIDC redirect flow against a live provider (Keycloak dev profile).
// Usage: node www/scripts/oidc-real-browser.mjs <web-port> <keycloak-port> [user] [password]
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const SUB = path.resolve(SCRIPT_DIR, '../..');
const adminReq = createRequire(path.join(SUB, 'www/apps/admin/package.json'));
const { chromium } = adminReq('@playwright/test');

const [, , webPort, kcPort, user = 'admin', password = 'msrtc-dev-pass'] = process.argv;
if (!webPort || !kcPort) {
  console.error('usage: oidc-real-browser.mjs <web-port> <keycloak-port> [user] [password]');
  process.exit(2);
}

const browser = await chromium.launch();
try {
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  await page.goto(`http://127.0.0.1:${webPort}/admin/login?returnTo=/admin/`, {
    waitUntil: 'domcontentloaded',
  });
  const sso = page.getByRole('button', { name: 'Sign in with SSO' });
  await sso.waitFor({ state: 'visible', timeout: 15000 });
  await sso.click();
  await page.waitForURL(new RegExp(`:${kcPort}/realms/msrtc/.*openid-connect/auth`), {
    timeout: 20000,
  });
  await page.locator('#username').fill(user);
  await page.locator('#password').fill(password);
  await page.locator('#kc-login').click();
  await page.waitForURL(new RegExp(`:${webPort}/admin/?$`), { timeout: 30000 });
  await page.getByRole('heading', { name: 'Overview', exact: true }).waitFor({
    state: 'visible',
    timeout: 15000,
  });
  const cookies = await ctx.cookies();
  const session = cookies.find((c) => /ms_session/.test(c.name));
  if (!session || !session.httpOnly) {
    throw new Error('no HttpOnly session cookie after OIDC login');
  }
  const stores = await page.evaluate(() => ({
    local: Object.keys(localStorage),
    session: Object.keys(sessionStorage),
    url: location.href,
  }));
  if (/[?&](token|access_token|id_token)=/.test(stores.url)) {
    throw new Error('token leaked in browser URL');
  }
  if ([...stores.local, ...stores.session].some((k) => /token/i.test(k))) {
    throw new Error('token found in browser storage');
  }
  console.log('OK: real Chromium OIDC redirect login -> cookie session + admin shell');
} finally {
  await browser.close();
}
