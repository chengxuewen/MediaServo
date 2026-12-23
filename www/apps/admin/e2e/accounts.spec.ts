import { test, expect } from '@playwright/test';

// M6 / UI-2: Accounts page (fixed 4 roles, capability summary, device scope, sessions).
async function openAccounts(page: import('@playwright/test').Page) {
  await page.goto('/');
  await page.locator('nav a', { hasText: 'Accounts' }).click();
}

test.describe('Accounts surface (M6 / UI-2)', () => {
  test('head + search + table + role picker + device scope semantics', async ({ page }) => {
    await openAccounts(page);
    await expect(page.getByRole('heading', { name: 'Accounts', exact: true })).toBeVisible();
    await expect(page.getByPlaceholder('Search accounts…')).toBeVisible();
    await expect(page.getByRole('button', { name: /New account/ })).toBeVisible();
    for (const h of ['Username', 'Role', 'Device scope', 'Actions']) {
      await expect(page.getByRole('columnheader', { name: h, exact: true })).toBeVisible();
    }
    await page.getByRole('button', { name: /New account/ }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.locator('[aria-label="Effective permissions"]')).toContainText('viewer');
    await expect(dialog.getByText('Empty = no device access.', { exact: false })).toBeVisible();
    await expect(dialog.getByText('admin and dispatcher can access all devices')).toHaveCount(0);
    // switch role to dispatcher -> all-devices scope + read-only capability copy
    await dialog.getByRole('combobox').click();
    await page.getByRole('option', { name: 'dispatcher' }).click();
    await expect(dialog.locator('[aria-label="Effective permissions"]')).toContainText('write APIs denied');
    await expect(dialog.getByText('admin and dispatcher can access all devices')).toBeVisible();
  });

  test('viewer shows no devices; dispatcher shows all devices (server truth)', async ({ page }) => {
    await openAccounts(page);
    // fixture viewer has allowlist [ms-dev-vehicle] -> chip, not "no devices"
    const viewerRow = page.getByRole('row').filter({ hasText: 'viewer' }).first();
    await expect(viewerRow.getByText('ms-dev-vehicle', { exact: true })).toBeVisible();
    await expect(viewerRow.getByText('— (all devices)')).toHaveCount(0);
    const dispRow = page.getByRole('row').filter({ hasText: 'dispatcher' }).first();
    await expect(dispRow.getByText('— (all devices)')).toBeVisible();
  });

  test('create -> scope search multi-select -> role change confirm warns disconnect -> delete', async ({ page }) => {
    const name = `e2e-acc-${Date.now()}`;
    await openAccounts(page);
    await page.getByRole('button', { name: /New account/ }).click();
    await page.getByLabel('Username').fill(name);
    await page.getByLabel('Password', { exact: true }).fill('e2e-pass-123');
    await page.getByRole('dialog').getByRole('button', { name: 'Create', exact: true }).click();
    await expect(page.getByRole('cell', { name, exact: true })).toBeVisible();

    const row = page.getByRole('row').filter({ hasText: name });
    await expect(row.getByText('no devices', { exact: true })).toBeVisible();
    await row.getByRole('button', { name: 'Edit' }).click();
    const dialog = page.getByRole('dialog');
    // add a device via searchable multi-select (Enter adds typed id)
    await dialog.getByLabel('Device scope (searchable multi-select)').fill('ms-dev-vehicle');
    await dialog.getByLabel('Device scope (searchable multi-select)').press('Enter');
    await expect(dialog.locator('[aria-label="Selected devices"]')).toContainText('ms-dev-vehicle');
    // change role to dispatcher
    await dialog.getByRole('combobox').click();
    await page.getByRole('option', { name: 'dispatcher' }).click();
    await dialog.getByRole('button', { name: 'Save', exact: true }).click();
    // impact confirm must warn about active sessions disconnecting
    const confirm = page.getByRole('dialog').last();
    await expect(confirm).toContainText('WebSocket/audio/video sessions for this account will be disconnected immediately');
    await confirm.getByRole('button', { name: 'Apply changes' }).click();
    await expect(row.getByText('— (all devices)')).toBeVisible();

    await row.getByRole('button', { name: 'Delete' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(page.getByText(`Account ${name} deleted`)).toBeVisible();
    await expect(page.getByRole('cell', { name, exact: true })).toHaveCount(0);
  });

  test('self delete and self role edit are protected; active sessions can be inspected', async ({ page }) => {
    await openAccounts(page);
    const selfRow = page.getByRole('row').filter({ hasText: 'admin' }).first();
    await expect(selfRow.getByRole('button', { name: 'Delete' })).toBeDisabled();
    await selfRow.getByRole('button', { name: 'Edit' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByText('You cannot change your own role')).toBeVisible();
    await expect(dialog.getByRole('combobox')).toBeDisabled();
    await dialog.getByRole('button', { name: 'Cancel' }).click();

    await selfRow.getByRole('button', { name: 'Sessions' }).click();
    const sessDialog = page.getByRole('dialog');
    await expect(sessDialog.getByRole('heading', { name: /Active sessions/ })).toBeVisible();
    await expect(sessDialog.getByRole('button', { name: /Revoke all/ })).toBeDisabled();
  });
});
