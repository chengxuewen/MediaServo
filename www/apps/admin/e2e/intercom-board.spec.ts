import { test, expect, type Page } from '@playwright/test';

/**
 * Intercom board — prototype row alignment (docs/plans/intercom-board PLAN §3).
 *
 * Row = six columns: name+id | mode | state | timer | queue | actions.
 * Wire values `exclusive`/`hybrid` read `Solo`/`Multi`; the counter is
 * `<n> in room` (connected sessions, never "listening"); the queue column is a
 * people count and never renders a `0:0` clock; the five action icons keep the
 * prototype semantics and are revealed on hover (always visible on touch).
 *
 * Rows come from `GET /api/admin/floor` (read-only aggregate). The WS-driven
 * scenarios below still exercise the store: those tests drive the page's own
 * offline/online listeners, exactly like the previous T13-lite spec.
 */

const FLOOR_ROWS = [
  {
    room_id: 'talk-alpha',
    name: 'Alpha · Gate crew',
    mode: 'exclusive',
    state: 'idle',
    grants: [],
    queue: [],
    roster_count: 0,
  },
  {
    room_id: 'talk-bravo',
    name: 'Bravo · Yard ops',
    mode: 'hybrid',
    state: 'idle',
    grants: [],
    queue: [],
    roster_count: 0,
  },
];

async function stubAggregate(page: Page, rows: unknown[] = FLOOR_ROWS) {
  await page.route('**/api/admin/floor', (route) =>
    route.fulfill({ json: { floor_enabled: true, source: 'floor_rooms', rooms: rows } }),
  );
  await page.route('**/api/admin/rooms', (route) =>
    route.fulfill({
      json: { rooms: (rows as Array<{ room_id: string }>).map((r) => ({ id: r.room_id, kind: 'talk' })) },
    }),
  );
}

async function gotoBoard(page: Page, rows?: unknown[]) {
  await stubAggregate(page, rows);
  await page.goto('/intercom');
  await expect(page.getByRole('heading', { name: 'Intercom' })).toBeVisible();
  await expect(page.locator('.msr-board-row').first()).toBeVisible();
}

test('board renders one row per talk room from the aggregate', async ({ page }) => {
  await gotoBoard(page);
  // E1: containment, not an exact count — room-mutating specs run in parallel.
  await expect(page.getByRole('listitem').filter({ hasText: 'talk-alpha' })).toBeVisible();
  await expect(page.getByRole('listitem').filter({ hasText: 'talk-bravo' })).toBeVisible();
});

test('row keeps the prototype six columns', async ({ page }) => {
  await gotoBoard(page);
  const row = page.locator('.msr-board-row').first();
  await expect(row.locator('.msr-col-name')).toHaveCount(1);
  await expect(row.locator('.msr-mode-chip')).toHaveCount(1);
  await expect(row.locator('.msr-col-state')).toHaveCount(1);
  await expect(row.locator('.msr-timer')).toHaveCount(1);
  await expect(row.locator('.msr-qdepth')).toHaveCount(1);
  await expect(row.locator('.msr-row-actions')).toHaveCount(1);
  expect(await row.evaluate((e) => getComputedStyle(e).gridTemplateColumns.split(' ').length)).toBe(6);
  expect(Math.round((await row.boundingBox())!.height)).toBeGreaterThanOrEqual(44);
});

test('name/id pair and Solo/Multi mode labels come from the prototype', async ({ page }) => {
  await gotoBoard(page);
  await expect(page.locator('.msr-grp-name').first()).toHaveText('Alpha · Gate crew');
  await expect(page.locator('.msr-grp-id').first()).toHaveText('talk-alpha');
  await expect(page.locator('.msr-mode-chip').first()).toHaveText('Solo');
  await expect(page.locator('.msr-mode-chip').nth(1)).toHaveText('Multi');
});

test('held row shows holder, sub line, live timer; queue is a count with no clock', async ({ page }) => {
  await gotoBoard(page, [
    {
      room_id: 'talk-alpha',
      name: 'Alpha · Gate crew',
      mode: 'exclusive',
      state: 'held',
      grants: ['field.03'],
      queue: [],
      roster_count: 5,
    },
    {
      room_id: 'talk-bravo',
      name: 'Bravo · Yard ops',
      mode: 'hybrid',
      state: 'queued',
      grants: [],
      queue: [{ peer: 'p1', priority: false }],
      roster_count: 2,
    },
  ]);

  const held = page.locator('.msr-board-row').first();
  await expect(held.locator('.msr-holder')).toHaveText('field.03');
  await expect(held.locator('.msr-sub')).toContainText('speaking');
  await expect(held.locator('.msr-sub')).toContainText('5 in room');
  await expect(held.locator('.msr-timer')).toHaveText(/^\d+:\d{2}$/);

  const queued = page.locator('.msr-board-row').nth(1);
  await expect(queued.locator('.msr-qdepth')).toHaveText('Q 1');
  await expect(queued.locator('.msr-sub')).toContainText('waiting for floor');
  // "0:0" must never appear: the queue column is a count.
  for (const q of await page.locator('.msr-qdepth').allTextContents()) {
    expect(q).not.toContain(':');
  }
});

test('five 30x30 icon actions with prototype tooltips, revealed on hover', async ({ page }) => {
  await gotoBoard(page);
  const row = page.locator('.msr-board-row').first();
  const acts = row.locator('.msr-act');
  await expect(acts).toHaveCount(5);
  for (const label of [
    'Grant floor to dispatch',
    'Revoke current holder',
    'Clear: revoke floor and empty the queue',
    'Toggle priority queue policy',
    'Monitor (listen) this group alongside others (max 4)',
  ]) {
    await expect(row.locator(`.msr-act[aria-label="${label}"]`)).toHaveCount(1);
  }
  const box = (await acts.first().boundingBox())!;
  expect(Math.round(box.width)).toBe(30);
  expect(Math.round(box.height)).toBe(30);
  expect(await acts.first().evaluate((e) => getComputedStyle(e).borderRadius)).toBe('6px');

  const actions = row.locator('.msr-row-actions');
  expect(await actions.evaluate((e) => getComputedStyle(e).opacity)).toBe('0');
  await row.hover();
  await expect.poll(() => actions.evaluate((e) => getComputedStyle(e).opacity)).toBe('1');
});

test('legend carries the four states and the interaction hint', async ({ page }) => {
  await gotoBoard(page);
  const legend = page.locator('.msr-board-legend');
  for (const label of ['Held', 'Queued', 'Idle', 'Unknown']) {
    await expect(legend).toContainText(label);
  }
  await expect(legend).toContainText('click a row to open');
  await expect(page.getByRole('note').filter({ hasText: 'Floor control across groups' })).toBeVisible();
});

test('offline flips every row to UNKNOWN, online recovers', async ({ page }) => {
  await gotoBoard(page);
  await page.evaluate(() => window.dispatchEvent(new Event('offline')));
  await expect(page.locator('.msr-board-row[data-state="unknown"]').first()).toBeVisible({
    timeout: 5_000,
  });
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(page.locator('.msr-board-row[data-state="unknown"]')).toHaveCount(0, {
    timeout: 10_000,
  });
});

test('session view opens from a row and degrades honestly without a mic', async ({ page }) => {
  await gotoBoard(page);
  await page.locator('.msr-board-row', { hasText: 'talk-alpha' }).click();
  await expect(page.getByRole('button', { name: /HOLD TO TALK/ })).toBeVisible({ timeout: 10_000 });
  // Headless chromium has no microphone. The cue must be a sentence a human can
  // act on (secure-context hint), not a raw TypeError.
  const cue = page.locator('.msr-error');
  await expect(cue).toBeVisible({ timeout: 10_000 });
  await expect(cue).toContainText(/secure page|localhost|permission|microphone/i);
  await expect(cue).not.toContainText('Cannot read properties');
  await expect(page.getByRole('button', { name: /HOLD TO TALK/ })).toBeEnabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('heading', { name: 'Intercom' })).toBeVisible();
});