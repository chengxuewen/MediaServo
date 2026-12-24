import { test, expect, type Page } from '@playwright/test';

const ROOM = process.env.M6_HOST_ROOM || 'test-room';

async function waitForProducer(page: Page, timeoutMs = 30000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const rooms = await page.evaluate(async () => {
      const res = await fetch('/api/admin/sfu/rooms', { credentials: 'same-origin' });
      return res.ok ? res.json() : null;
    });
    const hit = rooms?.rooms?.find((r: { room_id: string }) => r.room_id === ROOM);
    if (hit && hit.producers > 0) return;
    await page.waitForTimeout(1000);
  }
  throw new Error(`producer for room ${ROOM} not ready within ${timeoutMs}ms`);
}

test('live video stats panel reports FPS/RES/BIT metrics', async ({ page }) => {
  await page.goto('/monitor');
  await expect(page.locator('.monitor-home')).toBeVisible();
  await waitForProducer(page);
  await page.locator('.open-picker').click();
  await expect(page.locator('.st-device-name', { hasText: ROOM })).toBeVisible({ timeout: 15000 });
  await page.locator('.st-group', { hasText: ROOM }).locator('.st-play-all').click();
  const video = page.locator('.wall-grid .video-player video').first();
  await expect(video).toBeVisible({ timeout: 15000 });
  await page.waitForFunction(() => {
    const v = document.querySelector('.wall-grid video') as HTMLVideoElement | null;
    return !!v && v.readyState >= 2 && v.videoWidth > 0;
  }, { timeout: 20000 });
  await page.locator('.global-stats-toggle').click();
  await expect(page.locator('.wall-grid')).toHaveClass(/stats-on/);
  await page.waitForTimeout(6500);
  const stats = page.locator('.wall-grid .vp-mini-stats').first();
  await expect(stats).toBeVisible();
  const text = await stats.innerText();
  expect(text).toMatch(/FPS/);
  expect(text).toMatch(/RES/);
  expect(text).toMatch(/BIT/);
  expect(text).toMatch(/\d/);
});
