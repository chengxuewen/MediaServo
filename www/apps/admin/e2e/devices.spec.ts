import { test, expect } from '@playwright/test';

// M6 / UI-3: unified devices, pending queue, enrollment tokens, drawer sections.
async function openDevices(page: import('@playwright/test').Page) {
  await page.goto('/');
  await page.locator('nav a', { hasText: 'Devices' }).click();
  await expect(page.getByRole('heading', { name: 'Devices', exact: true })).toBeVisible();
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

  test('issue token(s) -> one-time close protection -> CSV download -> revoke', async ({ page }) => {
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

    // closing without saving -> discard confirm
    await dialog.getByRole('button', { name: 'Done' }).click();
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

  test('device drawer shows Overview / Identity & labels / Credentials & sessions', async ({ page }) => {
    await openDevices(page);
    const rows = page.locator('table').last().getByRole('row');
    const dataRows = await rows.count();
    if (dataRows <= 1) {
      // honest empty state when the fixture server has no registered devices
      await expect(page.getByRole('status', { name: '' }).filter({ hasText: 'No devices registered' }).first()).toBeVisible();
      return;
    }
    await rows.nth(1).getByRole('button', { name: 'Open' }).click();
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
});
