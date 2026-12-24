import { test, expect, type Page } from '@playwright/test';
import { spawn, execSync, type ChildProcess } from 'child_process';
import * as path from 'path';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

// SFU video rendering e2e — requires a live SFU server (9800, mediasoup feature) and a
// producer for ROOM. The e2e-admin-ui gate provisions an approved host-legacy fixture
// (M6_HOST_CONFIG); without one this test starts its own host and polls until ready.

const REPO_ROOT = path.resolve(__dirname, '..', '..', '..', '..');
const HOST_BIN = path.join(REPO_ROOT, 'target', 'debug', 'host-legacy');
const HOST_CONFIG = process.env.M6_HOST_CONFIG;
const ROOM = process.env.M6_HOST_ROOM || 'test-room';

function hostRunning(): boolean {
  try {
    return execSync('pgrep -x host-legacy || true', { encoding: 'utf8' }).trim().length > 0;
  } catch {
    return false;
  }
}

async function startCleanProducer(): Promise<ChildProcess> {
  const args = HOST_CONFIG ? ['--config', HOST_CONFIG] : [];
  return spawn(HOST_BIN, args, {
    cwd: REPO_ROOT,
    stdio: 'ignore',
    env: { ...process.env, RUST_LOG: 'info' },
  });
}

async function waitForProducer(page: Page, timeoutMs = 30000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const rooms = await page.evaluate(async () => {
      const res = await fetch('/api/admin/sfu/rooms', { credentials: 'same-origin' });
      return res.ok ? res.json() : null;
    });
    const matched = rooms?.rooms?.find((r: { room_id: string }) => r.room_id === ROOM);
    if (matched && matched.producers > 0) return;
    await page.waitForTimeout(1000);
  }
  throw new Error(`producer for room ${ROOM} not ready within ${timeoutMs}ms`);
}

async function playRoom(page: Page): Promise<void> {
  await page.goto('/monitor');
  await expect(page.locator('.monitor-home')).toBeVisible();
  await waitForProducer(page);
  await page.locator('.open-picker').click();
  await expect(page.locator('.st-device-name', { hasText: ROOM })).toBeVisible({ timeout: 15000 });
  await page.locator('.st-group', { hasText: ROOM }).locator('.st-play-all').click();
}

test.describe('SFU Video Rendering', () => {
  test.setTimeout(120_000);
  let producer: ChildProcess | null = null;

  test.beforeAll(async () => {
    if (!hostRunning()) producer = await startCleanProducer();
  });

  test.afterAll(() => {
    producer?.kill();
    producer = null;
  });

  test('admin monitor plays the live SFU video tile', async ({ page }) => {
    await playRoom(page);
    const video = page.locator('.wall-grid .video-player video').first();
    await expect(video).toBeVisible({ timeout: 15000 });
    await page.waitForFunction(() => {
      const v = document.querySelector('.wall-grid video') as HTMLVideoElement | null;
      return !!v && v.readyState >= 2;
    }, { timeout: 20000 });
    const readyState = await video.evaluate((el: HTMLVideoElement) => el.readyState);
    expect(readyState).toBeGreaterThanOrEqual(2);
  });

  test('does not render video for a room without a producer', async ({ page }) => {
    const ghost = 'ghost-room';
    await page.route('**/api/admin/sfu/stats', (route) =>
      route.fulfill({
        json: {
          streams: [{
            room: ghost, owner: null, peer_id: 'host-ghost', role: 'producer', id: 'g0', kind: 'video',
            byte_count: 1, packet_count: 1, score: 10, transport_id: 't0', local_port: 1,
            remote_ip: '127.0.0.1', remote_port: 1, rtp_packet_loss_sent: 0,
            rtp_packet_loss_received: 0, available_outgoing_bitrate: null,
            available_incoming_bitrate: 1000000,
          }],
        },
      }),
    );
    await page.goto('/monitor');
    await expect(page.locator('.monitor-home')).toBeVisible();
    await page.locator('.open-picker').click();
    await expect(page.locator('.st-device-name', { hasText: ghost })).toBeVisible({ timeout: 15000 });
    await page.locator('.st-group', { hasText: ghost }).locator('.st-play-all').click();
    const video = page.locator('.wall-grid .video-player video').first();
    await expect(video).toBeVisible({ timeout: 15000 });
    await page.waitForTimeout(5000);
    expect(await video.evaluate((v) => (v as HTMLVideoElement).readyState)).toBeLessThan(2);
  });

  test('video stream has non-zero dimensions', async ({ page }) => {
    await playRoom(page);
    const video = page.locator('.wall-grid .video-player video').first();
    await expect(video).toBeVisible({ timeout: 15000 });
    await page.waitForFunction(() => {
      const v = document.querySelector('.wall-grid video') as HTMLVideoElement | null;
      return !!v && v.videoWidth > 0 && v.videoHeight > 0;
    }, { timeout: 20000 });
    const dimensions = await video.evaluate((el: HTMLVideoElement) => ({
      width: el.videoWidth,
      height: el.videoHeight,
    }));
    expect(dimensions.width).toBeGreaterThan(0);
    expect(dimensions.height).toBeGreaterThan(0);
  });
});
