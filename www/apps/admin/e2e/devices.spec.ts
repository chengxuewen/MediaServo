import fs from 'node:fs';
import { test, expect } from '@playwright/test';

// M6 / UI-3: unified devices, pending queue, enrollment tokens, drawer sections.
async function openDevices(page: import('@playwright/test').Page) {
  await page.goto('/');
  await page.locator('nav a', { hasText: 'Devices' }).click();
  await expect(page.getByRole('heading', { name: 'Devices', exact: true })).toBeVisible();
}

// Report an unknown Ed25519 device through the real /ws handshake so the server's
// in-memory pending queue has a browser-visible awaiting-approval entry.
async function reportPendingDevice(page: import('@playwright/test').Page, deviceId: string) {
  return page.evaluate(async (id) => {
    const room = 'pending-e2e-room';
    const toB64 = (buf: ArrayBuffer) => btoa(String.fromCharCode(...new Uint8Array(buf)));
    const key = await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify']);
    const pub = toB64(await crypto.subtle.exportKey('raw', key.publicKey));
    const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
    const ws = new WebSocket(`${scheme}://${location.host}/ws`);
    let audience = 'mediaservo';
    const settled = await new Promise<string>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('pending device WS timeout')), 10000);
      ws.onerror = () => reject(new Error('pending device WS error'));
      ws.onopen = () => {
        ws.send(JSON.stringify({
          type: 'room_join',
          room_id: room,
          peer_role: 'host',
          device_id: id,
          device_pubkey: pub,
          device_name: 'Pending E2E',
        }));
      };
      ws.onmessage = async (event) => {
        try {
          const msg = JSON.parse(String(event.data)) as {
            type: string;
            code?: number;
            nonce?: string;
            server_audience?: string;
            message?: string;
          };
          if (msg.type === 'device_auth_challenge' && msg.nonce) {
            audience = msg.server_audience || audience;
            const nonce = Uint8Array.from(atob(msg.nonce), (c) => c.charCodeAt(0));
            const bytes: number[] = [];
            bytes.push(...new TextEncoder().encode('ms-device-auth-v2\0'), ...nonce);
            for (const part of [id, room, audience]) {
              const encoded = new TextEncoder().encode(part);
              bytes.push((encoded.length >> 8) & 0xff, encoded.length & 0xff, ...encoded);
            }
            const sig = toB64(await crypto.subtle.sign('Ed25519', key.privateKey, new Uint8Array(bytes)));
            ws.send(JSON.stringify({ type: 'device_auth_response', room_id: room, sig }));
          } else if (msg.type === 'device_auth_pending') {
            clearTimeout(timer);
            ws.close();
            resolve(id);
          } else if (msg.type === 'error' && msg.code !== 0) {
            clearTimeout(timer);
            reject(new Error(msg.message ?? 'pending device rejected'));
          }
        } catch (err) {
          clearTimeout(timer);
          reject(err instanceof Error ? err : new Error(String(err)));
        }
      };
    });
    return settled;
  }, deviceId);
}

test.describe('Devices surface (M6 / UI-3)', () => {
  test('no PSK / provided-secret register form; pending + enroll tokens sections render', async ({ page }) => {
    await openDevices(page);
    const body = await page.locator('body').innerText();
    expect(body.toLowerCase()).not.toContain('provided secret');
    expect(body.toLowerCase()).not.toContain('pre-shared');
    await expect(page.getByRole('button', { name: /Register device/ })).toHaveCount(0);
    await expect(page.getByRole('heading', { name: 'Pending approval' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Enroll tokens' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Registered devices' })).toBeVisible();
    await expect(page.getByRole('group', { name: 'Filter by status' })).toBeVisible();
  });

  test('issue token(s) -> CSV download -> one-time close protection -> revoke', async ({ page }) => {
    await openDevices(page);
    await page.getByLabel('Count (1–50)').fill('2');
    await page.getByLabel('Token TTL').selectOption('3600');
    await page.getByLabel('Label (optional)').fill(`e2e-${Date.now()}`);
    await page.getByRole('button', { name: /Issue token\(s\)/ }).click();

    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('shown only once');
    const tokensText = await dialog.getByLabel('One-time enrollment tokens').inputValue();
    const lines = tokensText.split('\n').filter(Boolean);
    expect(lines).toHaveLength(2);
    expect(lines[0]).toMatch(/\./);

    // one-time CSV export downloads the same two plaintext tokens
    const [download] = await Promise.all([
      page.waitForEvent('download'),
      dialog.getByRole('button', { name: /Download CSV/ }).click(),
    ]);
    expect(download.suggestedFilename()).toMatch(/\.csv$/);
    const csvPath = await download.path();
    if (!csvPath) throw new Error('CSV download has no path');
    const csv = fs.readFileSync(csvPath, 'utf8');
    const csvLines = csv.split('\n').filter(Boolean);
    expect(csvLines[0]).toBe('prefix,token,expires_at,bound_device_id');
    expect(csvLines).toHaveLength(3);
    expect(csv).toContain(lines[0]);

    // saved via CSV -> Done closes without a discard prompt
    await dialog.getByRole('button', { name: 'Done' }).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);

    // not saved -> closing prompts for discard confirmation
    await page.getByLabel('Count (1–50)').fill('1');
    await page.getByRole('button', { name: /Issue token\(s\)/ }).click();
    const dialog2 = page.getByRole('dialog');
    await dialog2.getByRole('button', { name: 'Done' }).click();
    const discard = page.getByRole('dialog').last();
    await expect(discard).toContainText('Discard the one-time token(s)?');
    await discard.getByRole('button', { name: 'Discard' }).click();

    // newly issued tokens are listed (prefix = first part) and can be revoked
    const prefix = lines[0].split('.')[0];
    const row = page.getByRole('row').filter({ hasText: prefix });
    await expect(row).toBeVisible();
    await row.getByRole('button', { name: 'Revoke' }).click();
    await expect(page.getByText(`Enrollment token ${prefix} revoked`)).toBeVisible();
  });

  test('expired enrollment token renders expired state with revoke disabled', async ({ page }) => {
    await openDevices(page);
    const row = page.getByRole('row').filter({ hasText: 'deadbeef' });
    await expect(row).toContainText('expired');
    await expect(row.getByRole('button', { name: 'Revoke' })).toBeDisabled();
  });

  test('revoked device can be restored from the list', async ({ page }) => {
    await openDevices(page);
    const row = page.getByRole('row').filter({ hasText: 'ms-retired-1' });
    await expect(row).toContainText('revoked');
    await row.getByRole('button', { name: 'Restore' }).click();
    await expect(page.getByText('Device ms-retired-1 restored from tombstone')).toBeVisible();
    await expect(row).not.toContainText('revoked');
  });

  test('device drawer shows Overview / Identity & labels / Credentials & sessions', async ({ page }) => {
    await openDevices(page);
    const rows = page.locator('table').last().getByRole('row');
    const dataRows = await rows.count();
    if (dataRows <= 1) {
      // honest empty state when the fixture server has no registered devices
      await expect(page.getByRole('status', { name: '' }).filter({ hasText: 'No devices registered' }).first()).toBeVisible();
      return;
    }
    // Do not reset ms-dev-vehicle: it is the approved live host fixture used by SFU tests.
    await page.getByRole('row').filter({ hasText: 'ms-dup-1' }).getByRole('button', { name: 'Open' }).click();
    const drawer = page.getByRole('dialog');
    await expect(drawer.getByRole('heading', { name: 'Overview' })).toBeVisible();
    await expect(drawer.getByRole('heading', { name: 'Identity & labels' })).toBeVisible();
    await expect(drawer.getByRole('heading', { name: 'Credentials & sessions' })).toBeVisible();
    await expect(drawer).toContainText('identity rotate-key');
    await expect(drawer).toContainText('residual risk');
    await expect(drawer).toContainText('identity rotate-key');

    // reset-key -> semantics confirm -> one-time pre-bound token (close protection)
    await drawer.getByRole('button', { name: 'Reset key' }).click();
    const confirm = page.getByRole('dialog').last();
    await expect(confirm).toContainText('mediaservo-host identity rotate-key');
    await confirm.getByRole('button', { name: 'Reset key' }).click();
    const tokenDialog = page.getByRole('dialog').last();
    await expect(tokenDialog).toContainText('shown only once');
    await tokenDialog.getByRole('button', { name: 'Done' }).click();
    const discard = page.getByRole('dialog').last();
    if (await discard.getByText('Discard the one-time token(s)?').count()) {
      await discard.getByRole('button', { name: 'Discard' }).click();
    }
  });

  test('duplicate device name shows a hint in the drawer', async ({ page }) => {
    await openDevices(page);
    const rows = page.locator('table').last().getByRole('row');
    const count = await rows.count();
    if (count <= 1) test.skip();
    const dupRow = page.getByRole('row').filter({ hasText: 'ms-dup-1' });
    await dupRow.getByRole('button', { name: 'Open' }).click();
    await expect(page.getByRole('dialog').getByText(/Another device already uses this name/)).toBeVisible();
  });

  test('reported pending device is approved from the pending queue', async ({ page }) => {
    await openDevices(page);
    const deviceId = `ms-pending-${Date.now().toString(36)}`;
    await reportPendingDevice(page, deviceId);
    await page.reload();
    await page.getByRole('heading', { name: 'Devices', exact: true }).waitFor();
    const pendingRow = page.getByRole('row').filter({ hasText: deviceId });
    await expect(pendingRow).toBeVisible();
    await page.getByLabel(`Name for ${deviceId}`).fill('Approved unit');
    await pendingRow.getByRole('button', { name: 'Approve' }).click();
    await expect(page.getByText(new RegExp(`${deviceId} approved`))).toBeVisible();
    await expect(page.getByText('No pending devices')).toBeVisible();
    await expect(page.getByRole('row').filter({ hasText: deviceId }).last()).toContainText('approved');
  });
});
