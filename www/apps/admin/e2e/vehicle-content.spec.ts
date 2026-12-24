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

test('vehicle frame content: timestamp watermark + moving squares', async ({ page }) => {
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
  await page.waitForTimeout(1500);

  const result = await page.evaluate(async () => {
    const v = document.querySelector('.wall-grid video') as HTMLVideoElement;
    const grab = () => {
      const c = document.createElement('canvas');
      c.width = v.videoWidth;
      c.height = v.videoHeight;
      const ctx = c.getContext('2d')!;
      ctx.drawImage(v, 0, 0);
      return { data: ctx.getImageData(0, 0, c.width, c.height).data, width: c.width, height: c.height };
    };
    const a = grab();
    await new Promise((r) => setTimeout(r, 600));
    const b = grab();
    let diffPixels = 0;
    for (let i = 0; i < a.data.length; i += 16) {
      if (
        Math.abs(a.data[i] - b.data[i]) +
        Math.abs(a.data[i + 1] - b.data[i + 1]) +
        Math.abs(a.data[i + 2] - b.data[i + 2]) > 30
      ) diffPixels += 1;
    }
    let cornerNonBlack = 0;
    for (let y = 4; y < 40; y += 1) {
      for (let x = 4; x < 200; x += 1) {
        const i = (y * a.width + x) * 4;
        if (a.data[i] + a.data[i + 1] + a.data[i + 2] > 60) cornerNonBlack += 1;
      }
    }
    return { diffPixels, cornerNonBlack };
  });
  expect(result.diffPixels).toBeGreaterThan(50);
  expect(result.cornerNonBlack).toBeGreaterThan(100);
});
