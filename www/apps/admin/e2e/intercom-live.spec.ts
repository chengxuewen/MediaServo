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

const LIVE_BASE = process.env.M6_LIVE_URL || 'http://127.0.0.1:8080';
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

let cachedSdkToken: string | null = null;
/** Harness-only SDK session for Playwright APIRequestContext setup calls (browser stays token-free). */
async function token(request: APIRequestContext): Promise<string> {
  if (process.env.M6_LIVE_ADMIN_TOKEN) return process.env.M6_LIVE_ADMIN_TOKEN;
  if (cachedSdkToken) return cachedSdkToken;
  for (let i = 0; i < 4; i++) {
    const res = await request.post('/api/auth/login', {
      data: { username: 'admin', password: 'admin123', client: 'sdk' },
    });
    if (res.ok()) {
      const body = (await res.json()) as { token?: string };
      if (body.token) {
        cachedSdkToken = body.token;
        return body.token;
      }
    }
    await new Promise((r) => setTimeout(r, 1200));
  }
  throw new Error('no SDK admin token available for harness API setup');
}

async function floor(request: APIRequestContext, page: Page, room = ROOM): Promise<FloorRow> {
  const res = await request.get(`/api/admin/floor`, {
    headers: { Authorization: `Bearer ${await token(request)}` },
  });
  expect(res.ok()).toBeTruthy();
  const body = (await res.json()) as { rooms: FloorRow[] };
  const row = body.rooms.find((r) => r.room_id === room);
  if (!row) throw new Error(`room ${room} missing from the aggregate`);
  return row;
}

/** Open the SHIPPED channel page for a room (the lab is gone since V60). */
async function openChannel(page: Page, room = ROOM): Promise<void> {
  await page.goto(`/intercom/${room}`);
  const ptt = page.locator('.msr-chan-ptt');
  await expect(ptt).toBeVisible();
  await expect(ptt).toBeEnabled({ timeout: 20_000 });
}

test.beforeEach(async ({ request, page }) => {
  // The context carries the admin storageState; navigate so localStorage is readable.
  await page.goto('/intercom');
  // Clean slate: grants and queue are server-held and outlive a page. force-release
  // returns 409 on an idle floor, which is exactly the "already clean" answer.
  const auth = { Authorization: `Bearer ${await token(request)}` };
  for (const room of [ROOM, EMPTY_ROOM, 'talk-bravo', 'talk-tst']) {
    await request.post(`/api/admin/floor/${room}/force-release`, { headers: auth });
  }
});

test.afterEach(async ({ request, page }) => {
  const auth = { Authorization: `Bearer ${await token(request)}` };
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
  await openChannel(page);
  const grace = (await floor(request, page)).limits?.media_grace_secs ?? 2;

  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();

  // Deployed entries add a reverse-proxy round trip: wait for the WS grant
  // instead of reading the aggregate once (same poll shape as M3/M4/M5).
  await expect
    .poll(async () => (await floor(request, page)).grants.length, { timeout: 10_000 })
    .toBe(1);
  const held = await floor(request, page);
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
  await openChannel(page);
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
    await openChannel(pageB);
    await pageB.locator('.msr-chan-ptt').click();

    await expect
      .poll(async () => (await floor(request, page)).queue.length, { timeout: 10_000 })
      .toBe(1);
    const row = await floor(request, page);
    expect(row.state).toBe('held');

    await board.goto(`${LIVE_BASE}/intercom`);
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
  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const member = await ctx.newPage();
    await member.goto(`${LIVE_BASE}/intercom/${ROOM_11}`);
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
  await openChannel(page);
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
    await board.goto(`${LIVE_BASE}/intercom`);
    const row = board.locator('.msr-board-row', { hasText: ROOM });
    await expect(row).toHaveAttribute('data-state', 'held');
    // V60 (O2=A): the holder column resolves the peer id through the roster the
    // board already receives (the holder here is the admin account).
    await expect
      .poll(async () => row.locator('.msr-holder').innerText(), { timeout: 10_000 })
      .toBe('admin');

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

/** Switch a room's floor mode through the admin REST face. */
async function setMode(
  request: APIRequestContext,
  page: Page,
  mode: 'exclusive' | 'hybrid',
  room = ROOM,
): Promise<void> {
  const res = await request.post(`/api/admin/floor/${room}/mode`, {
    headers: { Authorization: `Bearer ${await token(request)}` },
    data: { mode },
  });
  expect(res.ok(), `mode ${mode} should be accepted`).toBeTruthy();
}

/**
 * Join as a second, distinct identity (its own context: empty storage).
 *
 * "PTT enabled" is NOT proof of joining — the page sets `live` even when the
 * microphone never works. The gate is the server's own roster count.
 */
async function joinAs(page: Page, room = ROOM): Promise<void> {
  // The context was created with `.auth/live-dispatcher.json`: no form login here.
  await page.goto(`${LIVE_BASE}/intercom/${room}`);
  await expect(page.locator('.msr-chan-ptt')).toBeEnabled({ timeout: 20_000 });
  await expect
    .poll(
      async () =>
        page.evaluate(async (r) => {
          const res = await fetch('/api/admin/floor', { credentials: 'same-origin' });
          const body = (await res.json()) as { rooms: Array<{ room_id: string; roster_count: number }> };
          return (body.rooms.find((x) => x.room_id === r) || { roster_count: 0 }).roster_count;
        }, room),
      { timeout: 15_000 },
    )
    .toBeGreaterThan(0);
}

test('M4 release promotes the head of the queue', async ({ page, request, browser }) => {
  await openChannel(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const member = await ctx.newPage();
    await joinAs(member);
    await member.locator('.msr-chan-ptt').click();
    await expect.poll(async () => (await floor(request, page)).queue.length, { timeout: 10_000 }).toBe(1);

    await page.mouse.up();
    // Release → the queued peer is promoted by the server.
    await expect
      .poll(async () => (await floor(request, page)).grants, { timeout: 10_000 })
      .toEqual([expect.any(String)]);
    expect((await floor(request, page)).queue).toEqual([]);
  } finally {
    await ctx.close().catch(() => undefined);
  }
});

test('M5 emergency insert wins against an equal-rank holder', async ({ page, request, browser }) => {
  // V59 A1: the emergency click sends the sender's DEFAULT priority, which for
  // admin and dispatcher is both the ceiling (100) and equal — so this scenario
  // only passes because the reducer now accepts `>=`. If it fails, A1 is gone.
  await openChannel(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const member = await ctx.newPage();
    await joinAs(member);
    const emergency = member.getByRole('button', { name: /Emergency insert/ });
    await emergency.click();
    // Two-click arm, with the 150ms floor between clicks (V58 ruling).
    await expect(member.getByRole('button', { name: 'Confirm insert?' })).toBeVisible();
    await member.waitForTimeout(250);
    await member.getByRole('button', { name: 'Confirm insert?' }).click();

    await expect
      .poll(async () => (await floor(request, page)).grants.length, { timeout: 10_000 })
      .toBe(1);
    // The displaced holder is us: our own page must stop claiming the floor.
    await expect(ptt).toHaveAttribute('aria-pressed', 'false');
  } finally {
    await ctx.close().catch(() => undefined);
    await page.mouse.up();
  }
});

test('M7 a muted peer is refused the floor', async ({ page, request, browser }) => {
  // The member joins FIRST: `peer_joined` is presence-only on the wire and the
  // channel page only parses the `room_peers` snapshot, so a peer that arrives
  // after us is not listed until a rejoin (logged as an open item).
  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const member = await ctx.newPage();
    await joinAs(member);
    await openChannel(page);
    await expect(page.locator('.msr-chan-ptt')).toBeEnabled({ timeout: 20_000 });

    // The admin (dispatch scope) mutes the dispatcher from the participants row.
    const row = page.locator('.msr-part-row', { hasText: 'dispatcher' });
    await expect(row).toBeVisible({ timeout: 15_000 });
    await row.getByRole('button', { name: /^Mute dispatcher/ }).click();

    await expect
      .poll(async () => {
        const res = await request.get('/api/admin/floor', {
          headers: { Authorization: `Bearer ${await token(request)}` },
        });
        const body = (await res.json()) as { rooms: Array<{ room_id: string; muted: string[] }> };
        return (body.rooms.find((r) => r.room_id === ROOM)?.muted ?? []).length;
      }, { timeout: 10_000 })
      // Mute is per connection on the wire and a person owns two, so the server
      // records more than one id. Any of them is enough for the assertion below.
      .toBeGreaterThan(0);

    // The muted peer asks for the floor and is refused (reason stays on the wire).
    await member.locator('.msr-chan-ptt').click();
    await expect(member.locator('.msr-chan-cue')).toContainText(/unauthorized/i);
    expect((await floor(request, page)).grants).toEqual([]);
  } finally {
    await ctx.close().catch(() => undefined);
  }
});

test('M8 hybrid lets two peers hold at once (capacity from the endpoint)', async ({
  page,
  request,
  browser,
}) => {
  const capacity = (await floor(request, page)).limits?.max_peers ?? 2;
  await setMode(request, page, 'hybrid');
  expect((await floor(request, page)).mode).toBe('hybrid');

  await openChannel(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const member = await ctx.newPage();
    await joinAs(member);
    const mbox = (await member.locator('.msr-chan-ptt').boundingBox())!;
    await member.mouse.move(mbox.x + mbox.width / 2, mbox.y + mbox.height / 2);
    await member.mouse.down();

    await expect
      .poll(async () => (await floor(request, page)).grants.length, { timeout: 10_000 })
      .toBe(Math.min(2, capacity));
    await member.mouse.up();
  } finally {
    await ctx.close().catch(() => undefined);
    await page.mouse.up();
    await setMode(request, page, 'exclusive');
  }
});

test('M9 the hold times out and releases itself', async ({ page, request }) => {
  test.slow(); // max_hold_secs is 30 by default — this one is deliberately slow
  await openChannel(page);
  const maxHold = (await floor(request, page)).limits?.max_hold_secs ?? 30;
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  // Queue must be empty, otherwise a timeout would promote the head instead.
  expect((await floor(request, page)).queue).toEqual([]);
  await expect
    .poll(async () => (await floor(request, page)).grants, { timeout: (maxHold + 10) * 1000 })
    .toEqual([]);
  await page.mouse.up();
});

test('M12 audio actually flows: the receiver plays the sender', async ({ page, request, browser }) => {
  test.slow();
  // The holder produces (Session produces eagerly; the server pauses the track
  // unless the peer holds the floor), and the browser captures the generated WAV
  // via --use-file-for-fake-audio-capture. "An audio element exists" would prove
  // nothing — the assertion is that its playback clock advances.
  await openChannel(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();

  // The sender must really be producing before we judge the receiver: a peer
  // without a producer is revoked after the media grace and its track stays
  // paused, which would look like an audio bug (this used to flake exactly here).
  const grace = (await floor(request, page)).limits?.media_grace_secs ?? 2;
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);
  await page.waitForTimeout((grace + 1) * 1000);
  expect((await floor(request, page)).grants.length, 'sender lost the floor').toBe(1);

  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const member = await ctx.newPage();
    await member.bringToFront();
    await joinAs(member);
    // Two separate failures deserve two messages: no element at all (signalling)
    // vs an element that never plays (media/autoplay).
    await expect
      .poll(
        () => member.evaluate(() => document.querySelectorAll('audio').length),
        { timeout: 20_000, message: 'the receiver never got a remote track' },
      )
      .toBeGreaterThan(0);
    // A real gesture satisfies any remaining autoplay guard (the login click is
    // enough in most runs, but this one is about media, not about forms).
    await member.mouse.click(8, 8);
    await member.evaluate(() =>
      Promise.all(Array.from(document.querySelectorAll('audio')).map((el) => el.play().catch(() => undefined))),
    );
    const played = async () =>
      member.evaluate(() =>
        Array.from(document.querySelectorAll('audio')).reduce((max, el) => Math.max(max, el.currentTime), 0),
      );
    await expect
      .poll(played, { timeout: 40_000, message: 'the receiver must advance its playback clock' })
      .toBeGreaterThan(0.2);
  } finally {
    await ctx.close().catch(() => undefined);
    await page.mouse.up();
  }
});

test('M13 queue clear empties the queue but keeps the holder', async ({ page, request, browser }) => {
  await openChannel(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);

  const ctxB = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  const ctxBoard = await browser.newContext({ storageState: '.auth/live.json' });
  try {
    const member = await ctxB.newPage();
    await joinAs(member);
    await member.locator('.msr-chan-ptt').click();
    await expect.poll(async () => (await floor(request, page)).queue.length, { timeout: 10_000 }).toBe(1);

    const board = await ctxBoard.newPage();
    await board.goto(`${LIVE_BASE}/intercom`);
    const row = board.locator('.msr-board-row', { hasText: ROOM });
    const clear = row.getByRole('button', { name: 'Clear the waiting queue' });
    await clear.click(); // arm
    await expect(clear).toHaveAttribute('title', /confirm/i);
    await clear.click(); // confirm

    // The outcome: queue gone, holder untouched.
    await expect.poll(async () => (await floor(request, page)).queue, { timeout: 10_000 }).toEqual([]);
    expect((await floor(request, page)).grants.length).toBe(1);
    // The board re-read the aggregate, so the row tells the truth without a reload.
    await expect(row.locator('.msr-qdepth')).toHaveText('Q:0');
  } finally {
    await ctxBoard.close().catch(() => undefined);
    await ctxB.close().catch(() => undefined);
    await page.mouse.up();
  }
});

test('M14 the group priority policy toggles and is persisted by the server', async ({
  page,
  request,
  browser,
}) => {
  const policy = async (): Promise<boolean | undefined> => {
    const res = await request.get('/api/admin/floor', {
      headers: { Authorization: `Bearer ${await token(request)}` },
    });
    const body = (await res.json()) as { rooms: Array<{ room_id: string; priority_policy?: boolean }> };
    return body.rooms.find((r) => r.room_id === ROOM)?.priority_policy;
  };

  // Default is ON (pre-V59 behaviour: priority ordering). Read it, never assume.
  const before = await policy();
  expect(typeof before).toBe('boolean');

  const ctx = await browser.newContext({ storageState: '.auth/live.json' });
  try {
    const board = await ctx.newPage();
    await board.goto(`${LIVE_BASE}/intercom`);
    const row = board.locator('.msr-board-row', { hasText: ROOM });
    const prio = row.getByRole('button', { name: 'Toggle priority queue policy' });
    await expect(prio).toHaveAttribute('aria-pressed', String(before));

    await prio.click();
    await expect.poll(policy, { timeout: 10_000 }).toBe(!before);
    // The board re-read the aggregate, so the toggle shows the new state.
    await expect(prio).toHaveAttribute('aria-pressed', String(!before));

    await prio.click();
    await expect.poll(policy, { timeout: 10_000 }).toBe(before);
  } finally {
    await ctx.close().catch(() => undefined);
  }
});

// ── V60 synthetic audio ──────────────────────────────────────────────────────

test('M15 a 3s tone holds the floor and releases itself', async ({ page, request }) => {
  await openChannel(page);
  const tone = page.getByRole('button', { name: '3s', exact: true });
  await expect(tone).toBeEnabled();
  await tone.click();

  // The countdown starts on GRANT; the stage says this is not a person talking.
  await expect.poll(async () => (await floor(request, page)).grants.length, { timeout: 10_000 }).toBe(1);
  await expect(page.locator('.msr-chan-name')).toHaveText('Synthetic audio');
  await expect(page.locator('.msr-chan-ptt')).toBeDisabled();

  // …and it yields by itself.
  await expect
    .poll(async () => (await floor(request, page)).grants, { timeout: 15_000 })
    .toEqual([]);
  await expect(page.locator('.msr-chan-name')).not.toHaveText('Synthetic audio');
});

test('M15b a machine WITHOUT a microphone can still put a tone in the room', async ({
  browser,
  request,
  page,
}) => {
  // The feature's headline case: getUserMedia is refused, so only the bus tone
  // can produce. If this passes, "no microphone needed" is true.
  const ctx = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  await ctx.addInitScript(() => {
    const md = navigator.mediaDevices;
    if (md) {
      Object.defineProperty(md, 'getUserMedia', {
        value: () => Promise.reject(new DOMException('denied', 'NotAllowedError')),
      });
    }
  });
  try {
    const member = await ctx.newPage();
    await member.goto(`${LIVE_BASE}/intercom/talk-alpha`);
    // 5s is longer than grace+1, so "still held" can only mean the tone track
    // really produced (a silent/no track is revoked after the grace window).
    const five = member.getByRole('button', { name: '5s', exact: true });
    await expect(five).toBeEnabled({ timeout: 20_000 });
    await five.click();

    await expect
      .poll(async () => (await floor(request, page)).grants.length, { timeout: 10_000 })
      .toBe(1);
    const grace = (await floor(request, page)).limits?.media_grace_secs ?? 2;
    await member.waitForTimeout((grace + 1) * 1000);
    expect((await floor(request, page)).grants.length, 'tone did not produce').toBe(1);
    await expect
      .poll(async () => (await floor(request, page)).grants, { timeout: 15_000 })
      .toEqual([]);
  } finally {
    await ctx.close().catch(() => undefined);
  }
});

test('M16 Hold plays while held and stops on release', async ({ page, request }) => {
  await openChannel(page);
  const hold = page.getByRole('button', { name: 'Hold', exact: true });
  const box = (await hold.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length, { timeout: 10_000 }).toBe(1);
  await page.waitForTimeout(1500);
  expect((await floor(request, page)).grants.length, 'hold ended early').toBe(1);
  await page.mouse.up();
  await expect
    .poll(async () => (await floor(request, page)).grants, { timeout: 10_000 })
    .toEqual([]);
});

test('M17 the tone and the microphone are mutually exclusive', async ({ page, request }) => {
  await openChannel(page);
  const ptt = page.locator('.msr-chan-ptt');
  const box = (await ptt.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect.poll(async () => (await floor(request, page)).grants.length).toBe(1);
  // Mic held -> the tone controls explain why they cannot act.
  await expect(page.getByRole('button', { name: '3s', exact: true })).toBeDisabled();
  await expect(page.getByRole('button', { name: '3s', exact: true })).toHaveAttribute(
    'title',
    /release the microphone first/,
  );
  await page.mouse.up();
  await expect
    .poll(async () => (await floor(request, page)).grants, { timeout: 10_000 })
    .toEqual([]);
  await expect(page.getByRole('button', { name: '3s', exact: true })).toBeEnabled();
});

test('M18 the room can see the tone is synthetic, not a voice', async ({ page, request, browser }) => {
  // A plays first; B then joins. That order matters: the roster snapshot is sent
  // at join time, and a peer that joins AFTER you is presence-only (no identity),
  // so the participant row (and its SYNTH badge) only exists if A is in the
  // snapshot B receives.
  await openChannel(page);
  await page.getByRole('button', { name: '5s', exact: true }).click();
  await expect
    .poll(async () => (await floor(request, page)).grant_sources, { timeout: 10_000 })
    .toEqual(['synthetic']);

  const ctxB = await browser.newContext({ storageState: '.auth/live-dispatcher.json' });
  try {
    const b = await ctxB.newPage();
    await b.goto(`${LIVE_BASE}/intercom/talk-alpha`);
    await expect(b.locator('.msr-chan-ptt')).toBeEnabled({ timeout: 20_000 });
    // The other side reads "not a voice" instead of a person transmitting.
    await expect
      .poll(async () => b.locator('.msr-chan-name').innerText(), { timeout: 10_000 })
      .toBe('Synthetic audio');
    // The sub line names WHO (the stage title already says Synthetic audio).
    await expect
      .poll(async () => b.locator('.msr-chan-stage-sub').innerText(), { timeout: 10_000 })
      .toContain('admin');
    await expect.poll(async () => b.locator('.msr-synth-tag').count(), { timeout: 10_000 }).toBeGreaterThan(0);
  } finally {
    await ctxB.close().catch(() => undefined);
  }
});
