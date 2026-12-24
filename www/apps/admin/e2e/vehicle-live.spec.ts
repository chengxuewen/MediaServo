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

test('vehicle live video renders in the admin monitor', async ({ page }) => {
  const logs: string[] = [];
  page.on('console', (m) => {
    if (/sfu|SDP|error|failed|ONTRACK|consume|producer|video/i.test(m.text())) logs.push(m.text().slice(0, 150));
  });
  page.on('pageerror', (e) => logs.push('PAGEERROR: ' + e.message.slice(0, 200)));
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
  const dims = await video.evaluate((v) => {
    const el = v as HTMLVideoElement;
    return { w: el.videoWidth, h: el.videoHeight, rs: el.readyState };
  });
  expect(dims.w).toBeGreaterThan(0);
  expect(dims.h).toBeGreaterThan(0);
  expect(dims.rs).toBeGreaterThanOrEqual(2);
  expect(logs.length).toBeGreaterThanOrEqual(0);
});
