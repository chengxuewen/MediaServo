import { test, expect } from '@playwright/test';

// M6 Access page: Keys tab (API keys only; no PSK, no admin bootstrap token card).
async function openKeysTab(page: import('@playwright/test').Page) {
  await page.goto('/');
  await page.locator('nav a', { hasText: 'Access' }).click();
  await expect(page.getByRole('tab', { name: 'Keys' })).toHaveAttribute('aria-selected', 'true');
}

test.describe('Access · Keys surface (M6)', () => {
  test('head + search + one-time secret close protection + revoke round-trip', async ({ page }) => {
    const id = `e2e-key-${Date.now()}`;
    await openKeysTab(page);
    await expect(page.getByRole('heading', { name: 'Keys', exact: true })).toBeVisible();
    await expect(page.getByPlaceholder('Search keys…')).toBeVisible();
    const body = await page.locator('body').innerText();
    expect(body.toLowerCase()).not.toContain('pre-shared');
    expect(body.toLowerCase()).not.toContain('bootstrap token');

    await page.getByRole('button', { name: /New key/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Key ID').fill(id);
    await expect(dialog.locator('[aria-label="Effective permissions"]')).toContainText('viewer');
    await dialog.getByRole('button', { name: 'Create', exact: true }).click();

    // one-time secret modal: closing without copying asks for discard confirmation
    const secretDialog = page.getByRole('dialog');
    await expect(secretDialog).toContainText('shown only once');
    await secretDialog.getByRole('button', { name: 'Done' }).click();
    const discard = page.getByRole('dialog').last();
    await expect(discard).toContainText('Discard the one-time secret?');
    await discard.getByRole('button', { name: 'Discard' }).click();

    await expect(page.getByRole('cell', { name: id, exact: true })).toBeVisible();
    for (const h of ['Key', 'Role', 'Device scope', 'Label', 'Actions']) {
      await expect(page.getByRole('columnheader', { name: h, exact: true })).toBeVisible();
    }
    await page.getByPlaceholder('Search keys…').fill(id);
    await expect(page.getByRole('cell', { name: id, exact: true })).toBeVisible();
    await page.getByPlaceholder('Search keys…').fill('zzz-no-match');
    await expect(page.getByText('No keys match.')).toBeVisible();
    await page.getByPlaceholder('Search keys…').fill(id);

    await page.getByRole('button', { name: 'Revoke', exact: true }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Revoke', exact: true }).click();
    await expect(page.getByText(`API key ${id} revoked`)).toBeVisible();
    await expect(page.getByRole('cell', { name: id, exact: true })).toHaveCount(0);
  });

  test('Provider & SSO and Break-glass tabs render capability state and info', async ({ page }) => {
    await openKeysTab(page);
    await page.getByRole('tab', { name: 'Provider & SSO' }).click();
    await expect(page.locator('[data-access-state]')).toBeVisible();
    await expect(page.getByText('/api/auth/capabilities')).toBeVisible();
    await page.getByRole('tab', { name: 'Break-glass' }).click();
    const body = await page.locator('body').innerText();
    expect(body).toContain('break_glass_used');
    expect(body).toContain('docs/reference/break-glass-runbook.md');
  });
});
