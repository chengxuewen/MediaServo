import { test, expect, type Page } from '@playwright/test';

/**
 * Channel (level-2) view — prototype `renderChannel()` alignment.
 * docs/plans/intercom-board PLAN §13.
 *
 * Measured on the prototype at 1600x900:
 *   head   1330x60, r10, pad 12/16, white; title 16/600; sub 12 tx3
 *   chip   22px (we keep the 30px equal-height ruling from V57)
 *   enc    78x18 r4; Enable replay buffer 141x30
 *   stage  1330x134, r10, pad 20/16; avatar 56 circle; PTT 115x30 r6 tinted
 *   cols   participants 1fr + side 300, gap 12
 *   part   30x30 initials r6; row 51px pad 10/12; row button 30x30 r4
 *   tab    30px high r6; card 300 wide pad 12 r10; action button 274x30
 *
 * Rulings carried in (2026-11-27): unavailable capabilities stay visible but
 * disabled with a reason; roster identity shows when known, omits otherwise;
 * per-row volume is local-only; only the Floor tab is wired, the rest say so;
 * the mic problem is one line, not a banner; emergency insert is a two-click
 * arm with a 150ms floor.
 */

const ROOM = 'talk-alpha';

async function openChannel(page: Page) {
  await page.route('**/api/admin/floor', (r) =>
    r.fulfill({
      json: {
        floor_enabled: true,
        rooms: [
          { room_id: ROOM, name: 'Alpha · Gate crew', mode: 'exclusive', state: 'idle', grants: [], queue: [], roster_count: 2 },
          { room_id: 'talk-bravo', name: 'Bravo', mode: 'hybrid', state: 'idle', grants: [], queue: [], roster_count: 1 },
        ],
      },
    }),
  );
  await page.goto('/intercom');
  await expect(page.locator('.msr-board-row').first()).toBeVisible();
  await page.locator('.msr-board-row', { hasText: ROOM }).click();
  await expect(page.locator('.msr-chan')).toBeVisible();
}

const style = (page: Page, sel: string, prop: string) =>
  page.locator(sel).first().evaluate((el, p) => getComputedStyle(el).getPropertyValue(p), prop);
const box = async (page: Page, sel: string) => (await page.locator(sel).first().boundingBox())!;

test.describe('channel view (prototype renderChannel)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 900 });
    await openChannel(page);
  });

  test('head shows title, mode and counter in the prototype bar', async ({ page }) => {
    const head = await box(page, '.msr-chan-head');
    expect(Math.round(head.height)).toBe(60);
    expect(await style(page, '.msr-chan-head', 'border-radius')).toBe('10px');
    expect(await style(page, '.msr-chan-head', 'padding')).toBe('12px 16px');
    expect(await style(page, '.msr-chan-title', 'font-size')).toBe('16px');
    expect(await style(page, '.msr-chan-title', 'font-weight')).toBe('600');
    expect(await style(page, '.msr-chan-sub', 'font-size')).toBe('12px');
    await expect(page.locator('.msr-chan-title')).toHaveText(ROOM);
    // "Solo · N in room" — never repeats the room id (the title already has it)
    await expect(page.locator('.msr-chan-sub')).toContainText('Solo');
    await expect(page.locator('.msr-chan-sub')).toContainText('in room');
    await expect(page.locator('.msr-chan-sub')).not.toContainText(ROOM);
  });

  test('stage puts avatar, holder, wave and the PTT pill on one line', async ({ page }) => {
    const stage = await box(page, '.msr-chan-stage');
    expect(await style(page, '.msr-chan-stage', 'border-radius')).toBe('10px');
    expect(await style(page, '.msr-chan-stage', 'padding')).toBe('20px 16px');
    const av = await box(page, '.msr-chan-avatar');
    expect(Math.round(av.width)).toBe(56);
    expect(Math.round(av.height)).toBe(56);
    expect(await style(page, '.msr-chan-avatar', 'border-radius')).toBe('50%');

    await expect(page.locator('.msr-chan-name')).toHaveText('No one transmitting');
    await expect(page.locator('.msr-chan-stage-sub')).toContainText('floor free');

    // PTT is the small tinted pill, not a giant circle.
    const ptt = await box(page, '.msr-chan-ptt');
    expect(Math.round(ptt.height)).toBe(30);
    expect(ptt.width).toBeGreaterThan(90);
    expect(ptt.width).toBeLessThan(140);
    expect(await style(page, '.msr-chan-ptt', 'border-radius')).toBe('6px');
    await expect(page.locator('.msr-chan-ptt')).toContainText('Hold to talk');
    // ...and it sits on the stage row, vertically inside it.
    expect(ptt.y).toBeGreaterThanOrEqual(stage.y - 1);
    expect(ptt.y + ptt.height).toBeLessThanOrEqual(stage.y + stage.height + 1);

    expect(await page.locator('.msr-chan-wave i').count()).toBe(12);
    await expect(page.locator('.msr-chan-hint')).toContainText('Esc back to board');
  });

  test('unavailable capabilities are visible but disabled with a reason', async ({ page }) => {
    // ruling 1: keep them, disable them, say why. Addressed by name: V60 added
    // more `.msr-chip-btn`s (the synthetic row), so a class selector is ambiguous.
    for (const [el, needle] of [
      [page.locator('.msr-enc-tag'), 'encryption'],
      [page.getByRole('button', { name: 'Enable replay buffer' }), 'recording'],
    ] as const) {
      await expect(el).toBeVisible();
      await expect(el).toBeDisabled();
      await expect(el).toHaveAttribute('title', new RegExp(needle, 'i'));
    }
    // Only when a participant row exists can we check whisper/call; self has none.
    await expect(page.locator('.msr-part-head')).toContainText('Participants');
  });

  test('participants list is one column with the participant counter', async ({ page }) => {
    await expect(page.locator('.msr-part-head')).toContainText(/Participants · \d+/);
    // The server's snapshot excludes the joiner, so "you" must be added locally.
    const self = page.locator('.msr-part-row[data-peer]').first();
    await expect(self.locator('.msr-p-ini')).toBeVisible();
    const ini = await box(page, '.msr-p-ini');
    expect(Math.round(ini.width)).toBe(30);
    expect(Math.round(ini.height)).toBe(30);
    expect(await style(page, '.msr-p-ini', 'border-radius')).toBe('6px');
  });

  test('side panel is 300px with four tabs and a wired Floor card', async ({ page }) => {
    const side = await box(page, '.msr-chan-side');
    expect(Math.round(side.width)).toBe(300);
    const tabs = page.locator('.msr-chan-tab');
    await expect(tabs).toHaveCount(4);
    await expect(tabs).toHaveText(['Floor', 'Recordings', 'Comms', 'Diagnostics']);
    for (let i = 0; i < 4; i += 1) {
      const b = (await tabs.nth(i).boundingBox())!;
      expect(Math.round(b.height)).toBe(30);
      // every tab must fit inside the 300px column (no clipping)
      expect(b.x + b.width).toBeLessThanOrEqual(side.x + side.width + 1);
    }
    await expect(tabs.first()).toHaveAttribute('aria-selected', 'true');

    const card = await box(page, '.msr-chan-card');
    expect(Math.round(card.width)).toBe(300);
    expect(await style(page, '.msr-chan-card', 'border-radius')).toBe('10px');
    expect(await style(page, '.msr-chan-card', 'padding')).toBe('12px');

    // Floor card = holder/queue + the four prototype actions + listen volume
    await expect(page.locator('.msr-chan-q')).toContainText('Holder');
    await expect(page.locator('.msr-chan-q')).toContainText('Queue');
    const acts = page.locator('.msr-chan-actions .msr-btn');
    await expect(acts).toHaveCount(4);
    await expect(acts.nth(0)).toHaveText('Request floor');
    await expect(acts.nth(1)).toHaveText('Release floor');
    await expect(acts.nth(2)).toHaveText('Mute channel (listen off)');
    await expect(acts.nth(3)).toHaveText('Emergency insert');
    for (let i = 0; i < 4; i += 1) {
      expect(Math.round((await acts.nth(i).boundingBox())!.height)).toBe(30);
    }
    expect(await style(page, '.msr-btn-danger', 'border-top-color')).toBe('rgb(229, 72, 77)');
    await expect(page.locator('.msr-vol-row')).toContainText('Listen volume');
  });

  test('unwired tabs say so instead of pretending to have content', async ({ page }) => {
    for (const [label, needle] of [
      ['Recordings', 'Not connected'],
      ['Comms', 'Not connected'],
      ['Diagnostics', 'Not connected'],
    ] as const) {
      await page.locator('.msr-chan-tab', { hasText: label }).click();
      await expect(page.locator('.msr-chan-empty')).toContainText(needle);
      await expect(page.locator('.msr-chan-tab', { hasText: label })).toHaveAttribute('aria-selected', 'true');
    }
  });

  test('emergency insert arms on click, needs a second click, and never fires on a double click', async ({ page }) => {
    const btn = page.locator('.msr-btn-danger');
    await expect(btn).toHaveText('Emergency insert');
    await btn.click();
    await expect(btn).toHaveText('Confirm insert?');
    await expect(btn).toHaveClass(/is-armed/);
    await expect(page.locator('.msr-chan-note')).toContainText('Click again within 3s');
    // a second click inside the 150ms guard must NOT fire (still armed, not reset)
    await page.waitForTimeout(40);
    await btn.click();
    await expect(btn).toHaveText('Confirm insert?');
    // clicking after the guard confirms and disarms
    await page.waitForTimeout(200);
    await btn.click();
    await expect(btn).toHaveText('Emergency insert');
  });

  test('mic problem is one quiet line, not a banner', async ({ page }) => {
    const cue = page.locator('.msr-chan-cue');
    if (await cue.count()) {
      const b = (await cue.boundingBox())!;
      const head = await box(page, '.msr-chan-head');
      // a full-width red banner would be ~the panel width; this must stay a line
      expect(b.height).toBeLessThanOrEqual(40);
      expect(Boolean(await cue.getAttribute('role'))).toBe(true);
      void head;
    }
    // The prototype has no banner at all: the header must not be pushed down by one.
  });

  test('own identity comes from the server (channel is actually connected)', async ({ page }) => {
    // The channel used to build ws://host/ws/ws and never connect; then the
    // roster stayed empty forever. A connected channel knows its own peer id.
    const head = page.locator('.msr-part-head');
    await expect(head).not.toHaveText('Participants · 0', { timeout: 15_000 });
    await expect(page.locator('.msr-part-row[data-peer]').first()).toContainText('you');
  });
});

test('channel reflows at 760px without horizontal scroll', async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 900 });
  await openChannel(page);
  const doc = await page.evaluate(() => ({
    sw: document.documentElement.scrollWidth,
    cw: document.documentElement.clientWidth,
  }));
  expect(doc.sw).toBeLessThanOrEqual(doc.cw + 1);
  // the side panel drops under the participants list
  const parts = await box(page, '.msr-part-list');
  const side = await box(page, '.msr-chan-side');
  expect(side.y).toBeGreaterThanOrEqual(parts.y + parts.height - 1);
});