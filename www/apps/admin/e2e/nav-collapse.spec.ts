import { test, expect } from '@playwright/test';
import { inkBox } from '../../../pixels/ink';

// V21 desktop collapse + UI-1 (B'): narrow/mobile navigation is a drawer.
const width = async (page: import('@playwright/test').Page) =>
  (await page.locator('.sidebar').boundingBox())!.width;
const x = async (page: import('@playwright/test').Page) =>
  (await page.locator('.sidebar').boundingBox())!.x;

test('desktop nav collapses to 58px rail, persists, and narrow viewport uses a drawer', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('.sidebar')).toBeVisible();
  await expect(page.locator('.nav-label').first()).toBeVisible();
  expect(await width(page)).toBeGreaterThan(120);

  // collapse -> icon rail, labels hidden
  await page.locator('.nav-collapse').click();
  await expect(page.locator('.nav-label').first()).toBeHidden();
  await expect.poll(async () => Math.round(await width(page))).toBeLessThanOrEqual(60);

  // persisted across reload
  await page.reload();
  await expect.poll(async () => Math.round(await width(page))).toBeLessThanOrEqual(60);

  // expand again
  await page.locator('.nav-collapse').click();
  await expect.poll(async () => Math.round(await width(page))).toBeGreaterThan(120);
  await expect(page.locator('.nav-label').first()).toBeVisible();

  // narrow viewport -> drawer off-canvas, not a squeezed icon rail
  await page.setViewportSize({ width: 820, height: 900 });
  await expect(page.locator('.nav-drawer-toggle')).toBeVisible();
  await expect.poll(async () => Math.round(await x(page))).toBeLessThan(0);
  await page.locator('.nav-drawer-toggle').click();
  await expect.poll(async () => Math.round(await x(page))).toBeGreaterThanOrEqual(0);
  await expect(page.locator('.nav-label').first()).toBeVisible();

  // back to wide -> sidebar restored
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect.poll(async () => Math.round(await width(page))).toBeGreaterThan(120);
});

test('header shows the current page name beside the brand', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('.header-page')).toHaveText('Overview');
  await page.locator('nav a', { hasText: 'Monitor' }).click();
  await expect(page.locator('.header-page')).toHaveText('Monitor Center');
  await expect(page.locator('.sidebar')).toBeVisible();

  const geo = await page.evaluate(() => {
    const b = (s: string) => document.querySelector(s)!.getBoundingClientRect();
    const rule = b('.header-rule'); const head = b('.header');
    const logos = b('.header .logo');
    const pageBox = b('.header-page');
    return {
      ruleSpans: Math.abs(Math.round(rule.height) - Math.round(head.height)) <= 1,
      ruleWidth: getComputedStyle(document.querySelector('.header-rule')!).width,
      align: getComputedStyle(document.querySelector('.header-left')!).alignItems,
      brandToCentre: Math.abs((logos.top + logos.height / 2) - (head.top + head.height / 2)),
      pageToCentre: Math.abs((pageBox.top + pageBox.height / 2) - (head.top + head.height / 2)),
    };
  });
  expect(geo.ruleSpans).toBe(true);
  expect(geo.ruleWidth).toBe('1px');
  expect(geo.align).toBe('center');

  const header = page.locator('.header');
  const brand = await inkBox(header, { xRange: [60, 165] });
  const pageName = await inkBox(header, { xRange: [178, 300] });
  expect(Math.abs(brand.bottom - pageName.bottom)).toBeLessThanOrEqual(1);
  const sizes = await page.evaluate(() => ({
    brand: parseFloat(getComputedStyle(document.querySelector('.header .logo')!).fontSize),
    page: parseFloat(getComputedStyle(document.querySelector('.header-page')!).fontSize),
  }));
  expect(sizes.page).toBeLessThanOrEqual(sizes.brand - 2);
});
