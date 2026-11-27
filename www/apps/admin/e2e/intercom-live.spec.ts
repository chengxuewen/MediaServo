import { test, expect, type Page, type APIRequestContext } from '@playwright/test';

/**
 * V59 P1 — the intercom's real-state gate (PLAN.md §14.4).
 *
 * Everything here talks to the DEPLOYED entry (:8080) and asserts the server's
 * own numbers (`GET /api/admin/floor`), with DOM assertions limited to the
 * display contract (the row/label a human would read). Mock data is not accepted
 * as evidence: that is what the two mocked specs are for.
 *
 * Synthetic media: `?fake=1` installs an oscillator-backed getUserMedia in the
 * page, and the project's launch args supply a fake device at the browser level.
 * "PTT is enabled" is NOT treated as proof of producing — M2 proves it by the
 * hold surviving past the server's media grace.
 */

const ROOM = 'talk-alpha';
const EMPTY_ROOM = 'talk-charlie';

interface FloorRow {
  room_id: string;
  state: string;
  grants: string[];
  queue: unknown[];
  roster_count: number;
  limits?: { media_grace_secs?: number; max_hold_secs?: number; max_peers?: number };
}

async function token(page: Page): Promise<string> {
  const t = await page.evaluate(() => localStorage.getItem('mediaservo_admin_token'));
  if (!t) throw new Error('no admin token in the live context — setup did not run');
  return t;
}

async function floor(request: APIRequestContext, page: Page, room = ROOM): Promise<FloorRow> {
  const res = await request.get(`/api/admin/floor`, {
    headers: { Authorization: `Bearer ${await token(page)}` },
  });
  expect(res.ok()).toBeTruthy();
  const body = (await res.json()) as { rooms: FloorRow[] };
  const row = body.rooms.find((r) => r.room_id === room);
  if (!row) throw new Error(`room ${room} missing from the aggregate`);
  return row;
}

/** Open the lab on a room; waits until the channel page has mounted and is live. */
async function openLab(page: Page, room = ROOM): Promise<void> {
  await page.goto(`/talk-lab/?room=${room}&fake=1`);
  const ptt = page.locator('.msr-chan-ptt');
  await expect(ptt).toBeVisible();
  await expect(ptt).toBeEnabled({ timeout: 20_000 });
}

test.beforeEach(async ({ request, page }) => {
  // localStorage is per origin: navigate before reading the token.
  await page.goto('/talk-lab/');
  // Clean slate: grants and queue are server-held and outlive a page. force-release
  // returns 409 on an idle floor, which is exactly the "already clean" answer.
  const auth = { Authorization: `Bearer ${await token(page)}` };
  for (const room of [ROOM, EMPTY_ROOM, 'talk-bravo', 'talk-tst']) {
    await request.post(`/api/admin/floor/${room}/force-release`, { headers: auth });
  }
});

test.afterEach(async ({ request, page }) => {
  const auth = { Authorization: `Bearer ${await token(page)}` };
  for (const room of [ROOM, EMPTY_ROOM, 'talk-bravo', 'talk-tst']) {
    await request.post(`/api/admin/floor/${room}/force-release`, { headers: auth });
  }
});

test('M1 idle: no grant, empty queue, placeholder timer', async ({ page, request }) => {
  const row = await floor(request, page);
  expect(row.state).toBe('idle');
  expect(row.grants).toEqual([]);
  expect(row.queue).toEqual([]);

  await page.goto('/intercom');
  const line = page.locator('.msr-board-row', { hasText: ROOM });
  await expect(line).toBeVisible();
  await expect(line.locator('.msr-qdepth')).toHaveText('Q:0');
  await expect(line.locator('.msr-timer')).toHaveText('--:--');
  await expect(line).toHaveAttribute('data-state', 'idle');
});

test('M2 held: the hold survives past the server media grace (produce really works)', async ({
  page,
  request,
}) => {
  await openLab(page);
  const grace = (await floor(request, page)).limits?.media_grace_secs ?? 2;

  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();

  const held = await floor(request, page);
  expect(held.grants.length, 'grant should follow the PTT press').toBe(1);
  const holder = held.grants[0];

  // The proof: a peer with no producer is revoked after the grace window.
  await page.waitForTimeout((grace + 1) * 1000);
  const still = await floor(request, page);
  expect(still.grants, `hold must survive grace (${grace}s) — otherwise produce did not land`).toEqual([holder]);
  expect(still.state).toBe('held');

  // Display contract: the stage says someone is transmitting.
  await expect(page.locator('.msr-chan-name')).not.toHaveText('No one transmitting');
  await expect(ptt).toHaveAttribute('aria-pressed', 'true');

  await page.mouse.up();
  await expect
    .poll(async () => (await floor(request, page)).grants, { timeout: 10_000 })
    .toEqual([]);
});

test('M3 queued: a second peer waits behind the holder', async ({ page, request, browser }) => {
  await openLab(page);
  const pttA = page.locator('.msr-chan-ptt');
  const box = (await pttA.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  // Second member: its own context (one page = one member). A plain click sends
  // request + release; release on a non-granted peer is a no-op, so it stays queued.
  const ctxB = await browser.newContext({ storageState: '.auth/live.json' });
  // The board is read in a THIRD context: navigating the holder's page away would
  // drop its pointer-up and auto-promote the queued peer before we can assert.
  const ctxBoard = await browser.newContext({ storageState: '.auth/live.json' });
  const pageB = await ctxB.newPage();
  const board = await ctxBoard.newPage();
  try {
    await openLab(pageB);
    await pageB.locator('.msr-chan-ptt').click();

    await expect
      .poll(async () => (await floor(request, page)).queue.length, { timeout: 10_000 })
      .toBe(1);
    const row = await floor(request, page);
    expect(row.state).toBe('held');

    await board.goto('http://127.0.0.1:8080/intercom');
    const line = board.locator('.msr-board-row', { hasText: ROOM });
    await expect(line.locator('.msr-qdepth')).toHaveText('Q:1');
    await expect(line).toHaveAttribute('data-state', 'held');
  } finally {
    await ctxBoard.close();
    await ctxB.close();
  }
  await page.mouse.up();
});

test('M11a observing does not inflate the roster', async ({ page, request }) => {
  const ROOM_11 = EMPTY_ROOM;
  // Baseline is read, never assumed: another operator may already have a board open.
  const base = (await floor(request, page, ROOM_11)).roster_count;

  await page.goto('/intercom');
  await expect(page.locator('.msr-board-row').first()).toBeVisible();
  await page.waitForTimeout(2500); // let every observer WS register

  expect(
    (await floor(request, page, ROOM_11)).roster_count,
    'observers (?observe=1) must not inflate the count',
  ).toBe(base);
});

test('M11b one member counts once, however many connections it opens', async ({
  page,
  request,
  browser,
}) => {
  const ROOM_11 = EMPTY_ROOM;
  const base = (await floor(request, page, ROOM_11)).roster_count;

  // A different account, so identity dedup cannot hide a wrong count; the lab
  // opens two connections (listen + produce) and must still count as one person.
  // Empty storageState: a plain newContext can pick up the project's session.
  const ctx = await browser.newContext({ storageState: { cookies: [], origins: [] } });
  try {
    const member = await ctx.newPage();
    await member.goto(`http://127.0.0.1:8080/talk-lab/?room=${ROOM_11}&fake=1`);
    await member.fill('input[aria-label="Username"]', 'dispatcher');
    await member.fill('input[aria-label="Password"]', 'dispatch123');
    await member.click('button[type="submit"]');
    await expect(member.locator('.msr-chan-ptt')).toBeEnabled({ timeout: 25_000 });

    await expect
      .poll(async () => (await floor(request, page, ROOM_11)).roster_count, { timeout: 20_000 })
      .toBe(base + 1);

    // Display contract: the board says the same number.
    await page.goto('/intercom');
    await expect(
      page.locator('.msr-board-row', { hasText: ROOM_11 }).locator('.msr-inroom'),
    ).toHaveText(new RegExp(`${base + 1} in room`));
  } finally {
    await ctx.close().catch(() => undefined);
  }
});
test('M6 force-release: the board drops the holder, end to end', async ({ page, request, browser }) => {
  await openLab(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  // The board runs in its own context: navigating the holder's page away would
  // end the hold before the revoke could be observed.
  const ctx = await browser.newContext({ storageState: '.auth/live.json' });
  try {
    const board = await ctx.newPage();
    await board.goto('http://127.0.0.1:8080/intercom');
    const row = board.locator('.msr-board-row', { hasText: ROOM });
    await expect(row).toHaveAttribute('data-state', 'held');

    await row.getByRole('button', { name: 'Revoke current holder' }).click();

    // The assertion is the OUTCOME: the holder's grant is gone on the server.
    await expect
      .poll(async () => (await floor(request, page)).grants, { timeout: 10_000 })
      .toEqual([]);
    // ...and the row says so without waiting for a refresh (patched from the POST response).
    await expect(row).toHaveAttribute('data-state', 'idle');
  } finally {
    await ctx.close().catch(() => undefined);
  }
  await page.mouse.up();
});
