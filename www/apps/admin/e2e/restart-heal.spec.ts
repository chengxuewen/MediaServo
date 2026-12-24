import { test, expect } from '@playwright/test';
import { spawn } from 'child_process';
import * as fs from 'fs';
import * as path from 'path';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..', '..', '..');
const HOST_CONFIG = process.env.M6_HOST_CONFIG;
const HOST_PIDFILE = process.env.M6_HOST_PIDFILE;
const HOST_BIN = path.join(REPO_ROOT, 'target', 'debug', 'host-legacy');
const ROOM = process.env.M6_HOST_ROOM || 'test-room';

// H1/H6 refresh-free self-heal regression: the live host restarts and the monitor
// re-selects the recovered producer without a page refresh.
test.describe('restart heal (no refresh)', () => {
  test.skip(!HOST_CONFIG || !HOST_PIDFILE, 'requires lab host fixture (M6_HOST_CONFIG/M6_HOST_PIDFILE)');
  test.setTimeout(180_000);

  async function waitForProducer(page: import('@playwright/test').Page, timeoutMs = 60000) {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const rooms = await page.evaluate(async () => {
        const res = await fetch('/api/admin/sfu/rooms', { credentials: 'same-origin' });
        return res.ok ? res.json() : null;
      });
      const hit = rooms?.rooms?.find((r: { room_id: string; producers: number }) => r.room_id === ROOM && r.producers > 0);
      if (hit) return true;
      await page.waitForTimeout(1000);
    }
    throw new Error(`producer for room ${ROOM} not ready within ${timeoutMs}ms`);
  }

  async function playRoom(page: import('@playwright/test').Page) {
    await page.locator('.open-picker').click();
    await expect(page.locator('.st-device-name', { hasText: ROOM })).toBeVisible({ timeout: 15000 });
    await page.locator('.st-group', { hasText: ROOM }).locator('.st-play-all').click();
    const video = page.locator('.wall-grid .video-player video').first();
    await expect(video).toBeVisible({ timeout: 15000 });
    await page.waitForFunction(() => {
      const v = document.querySelector('.wall-grid video') as HTMLVideoElement | null;
      return !!v && v.readyState >= 2 && v.videoWidth > 0;
    }, { timeout: 30000 });
  }

  test('host restart -> monitor replays recovered stream without refresh', async ({ page }) => {
    await page.goto('/monitor');
    await expect(page.locator('.monitor-home')).toBeVisible();
    await waitForProducer(page);
    await playRoom(page);

    // Restart the lab host process (SIGTERM + fresh spawn with the same identity/config).
    const oldPid = Number(fs.readFileSync(HOST_PIDFILE!, 'utf8').trim());
    if (Number.isFinite(oldPid) && oldPid > 0) {
      try { process.kill(oldPid, 'SIGTERM'); } catch { /* already gone */ }
    }
    await page.waitForTimeout(3000);
    const child = spawn(HOST_BIN, ['--config', HOST_CONFIG!], {
      cwd: REPO_ROOT,
      stdio: 'ignore',
      env: { ...process.env, RUST_LOG: 'info' },
      detached: true,
    });
    child.unref();
    if (child.pid) fs.writeFileSync(HOST_PIDFILE!, String(child.pid));

    await waitForProducer(page, 60000);
    // No page.reload(): the monitor's live list picks up the new producer and replays it.
    await playRoom(page);
  });
});
