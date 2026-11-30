import { test, expect, type Page } from '@playwright/test';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const PROTOTYPE = path.resolve(HERE, '../../../../docs/ui/prototypes/portal-unified.html');

/**
 * Intercom board — prototype row alignment (docs/plans/intercom-board PLAN §3).
 *
 * Row = six columns: name+id | mode | state | timer | queue | actions.
 * Wire values `exclusive`/`hybrid` read `Solo`/`Multi`; the counter is
 * `<n> in room` (connected sessions, never "listening"); the queue column is a
 * people count and never renders a `0:0` clock; the five action icons keep the
 * prototype semantics, drawn as the prototype's stroked 14px icons and ALWAYS
 * visible in six 30px slots (the prototype does not reveal them on hover).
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

test('rows sit 2px apart and the footer is its own bordered card', async ({ page }) => {
  await gotoBoard(page);
  const rows = page.locator('.msr-board-row');
  const a = (await rows.nth(0).boundingBox())!;
  const b = (await rows.nth(1).boundingBox())!;
  expect(Math.round(b.y - (a.y + a.height))).toBe(2);
  const legend = page.locator('.msr-board-legend');
  expect(await legend.evaluate((e) => getComputedStyle(e).borderRadius)).toBe('8px');
  expect(await legend.evaluate((e) => getComputedStyle(e).backgroundColor)).toBe('rgb(255, 255, 255)');
  expect(await legend.evaluate((e) => getComputedStyle(e).marginTop)).toBe('8px');
  expect(await legend.evaluate((e) => getComputedStyle(e).gap)).toBe('16px');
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
  await expect(queued.locator('.msr-qdepth')).toHaveText('Q:1');
  await expect(queued.locator('.msr-sub')).toContainText('waiting for floor');
  // "0:0" must never appear: the queue column is a count.
  // "0:0" must never appear; `Q:<n>` is the prototype's own format.
  for (const q of await page.locator('.msr-qdepth').allTextContents()) {
    expect(q).toMatch(/^Q:\d+$/);
  }
});

test('six 30px action slots with prototype icons, always visible', async ({ page }) => {
  await gotoBoard(page);
  const row = page.locator('.msr-board-row').first();
  const acts = row.locator('.msr-act');
  await expect(acts).toHaveCount(5);
  for (const label of [
    'Grant floor to dispatch',
    'Revoke current holder',
    'Clear the waiting queue',
    'Toggle priority queue policy',
    'Monitor (listen) this group alongside others (max 4)',
  ]) {
    await expect(row.locator(`.msr-act[aria-label="${label}"]`)).toHaveCount(1);
  }

  // Geometry: 30x30, r6, gap 4, six slots -> 200px (sixth is the placeholder).
  const box = (await acts.first().boundingBox())!;
  expect(Math.round(box.width)).toBe(30);
  expect(Math.round(box.height)).toBe(30);
  expect(await acts.first().evaluate((e) => getComputedStyle(e).borderRadius)).toBe('6px');
  const boxLeft = (await acts.first().boundingBox())!.x;
  const boxRight = (await acts.nth(1).boundingBox())!.x;
  expect(Math.round(boxRight - boxLeft)).toBe(34); // 30 + 4 gap
  const group = row.locator('.msr-row-actions');
  expect(Math.round((await group.boundingBox())!.width)).toBe(200);
  expect(await group.evaluate((e) => getComputedStyle(e).gap)).toBe('4px');
  expect(await row.locator('.msr-act-ph').evaluate((e) => getComputedStyle(e).visibility)).toBe('hidden');

  // Always visible: no hover needed, and hovering must not change the opacity.
  expect(await group.evaluate((e) => getComputedStyle(e).opacity)).toBe('1');
  await row.hover();
  expect(await group.evaluate((e) => getComputedStyle(e).opacity)).toBe('1');

  // Icons are the prototype's stroked SVG paths, not text glyphs.
  for (const name of ['check', 'micOff', 'trash', 'star', 'tower'] as const) {
    void name;
  }
  const svgs = acts.locator('svg.msr-ic');
  await expect(svgs).toHaveCount(5);
  const first = svgs.first();
  expect(Math.round((await first.boundingBox())!.width)).toBe(14);
  expect(await first.evaluate((e) => getComputedStyle(e).strokeWidth)).toBe('1.8px');
  expect(await first.evaluate((e) => getComputedStyle(e).fill)).toBe('none');
  expect(await first.locator('path').first().getAttribute('d')).toBe('M5 12.5l4.5 4.5L19 7.5');

  // No invented table header: the prototype board has none.
  await expect(page.locator('.msr-board-head')).toHaveCount(0);
});

test('in-room count comes only from the aggregate (no phantom +1 from our own WS join)', async ({ page }) => {
  // The board streams floor state over a WS per room, so that room's live
  // roster always contains this tab. If the count were taken from there every
  // row would read "1 in room" while the server reports zero sessions.
  await gotoBoard(page, [
    { room_id: 'talk-alpha', name: 'Alpha', mode: 'exclusive', state: 'idle', grants: [], queue: [], roster_count: 0 },
    { room_id: 'talk-bravo', name: 'Bravo', mode: 'exclusive', state: 'idle', grants: [], queue: [], roster_count: 3 },
  ]);
  const rows = page.locator('.msr-board-row');
  await expect(rows.nth(0).locator('.msr-inroom')).toHaveCount(0);
  await expect(rows.nth(0).locator('.msr-sub')).not.toContainText('in room');
  await expect(rows.nth(1).locator('.msr-sub')).toContainText('3 in room');
});

// Prototype reflow tiers (portal-unified.html): <=1000px the row becomes a
// three-line card ("name mode" / "state timer" / "queue actions"), <=600px a
// five-line card with left-aligned actions. Buttons stay 30x30 and everything
// must remain inside the viewport -- the six fixed columns used to overflow and
// clip the fifth button.
for (const [w, areas, rowH] of [
  [1000, '"name mode" "state timer" "queue actions"', 119],
  [760, '"name mode" "state timer" "queue actions"', 119],
  // 175 = 167 + 8: the mode chip is now 30px like the buttons (V57), so the
  // "mode timer" line grew; the prototype keeps 22px there.
  [600, '"name name" "mode timer" "state state" "queue queue" "actions actions"', 175],
  [420, '"name name" "mode timer" "state state" "queue queue" "actions actions"', 175],
] as const) {
  test(`narrow ${w}px: prototype card reflow, no clipped actions`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: 900 });
    await gotoBoard(page);
    const row = page.locator('.msr-board-row').first();
    expect(await row.evaluate((e) => getComputedStyle(e).gridTemplateAreas)).toBe(areas);
    expect(await row.evaluate((e) => getComputedStyle(e).rowGap)).toBe('6px');
    const box = (await row.boundingBox())!;
    expect(Math.round(box.height)).toBe(rowH);

    // Nothing may stick out of the viewport.
    const doc = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      cw: document.documentElement.clientWidth,
    }));
    expect(doc.sw).toBeLessThanOrEqual(doc.cw + 1);

    // All five actions are visible, 30x30, and fully inside the row.
    const acts = row.locator('.msr-act');
    await expect(acts).toHaveCount(5);
    for (let i = 0; i < 5; i += 1) {
      const b = (await acts.nth(i).boundingBox())!;
      expect(Math.round(b.width)).toBe(30);
      expect(Math.round(b.height)).toBe(30);
      expect(b.x).toBeGreaterThanOrEqual(box.x - 1);
      expect(b.x + b.width).toBeLessThanOrEqual(box.x + box.width + 1);
    }

    // Alignment follows the prototype's own track pairing:
    //   <=1000px: "name mode" / "state timer" / "queue actions" -> the chip and
    //             the actions share the RIGHT column, so their right edges match;
    //   <=600px : "mode timer" / "actions actions" -> the chip and the actions
    //             are both full-width on their row, so their LEFT edges match
    //             and the timer sits alone on the right.
    const edges = await row.evaluate((e) => {
      const r = (sel: string) => e.querySelector(sel)!.getBoundingClientRect();
      return {
        chipLeft: Math.round(r('.msr-mode-chip').left),
        chipRight: Math.round(r('.msr-mode-chip').right),
        actionsLeft: Math.round(r('.msr-row-actions').left),
        actionsRight: Math.round(r('.msr-row-actions').right),
        timerLeft: Math.round(r('.msr-timer').left),
      };
    });
    if (w > 600) {
      expect(Math.abs(edges.chipRight - edges.actionsRight)).toBeLessThanOrEqual(2);
    } else {
      expect(Math.abs(edges.chipLeft - edges.actionsLeft)).toBeLessThanOrEqual(2);
      expect(edges.timerLeft).toBeGreaterThan(edges.chipRight);
    }
  });
}

// V57 (user ruling): the mode chip must be the same height as the icon buttons,
// so the row reads as one control height. V59: the prototype itself was unified
// to the same 30px (it was 22px), so design source and implementation agree.
for (const w of [1600, 1000, 760, 600]) {
  test(`mode chip matches icon-button height @${w}px`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: 900 });
    await gotoBoard(page);
    const row = page.locator('.msr-board-row').first();
    const chip = (await row.locator('.msr-mode-chip').boundingBox())!;
    const act = (await row.locator('.msr-act').first().boundingBox())!;
    expect(Math.round(chip.height)).toBe(30);
    expect(Math.round(act.height)).toBe(30);
    expect(Math.round(chip.height)).toBe(Math.round(act.height));
    // It still hugs the text instead of growing into a band (unless stretched).
    if (w > 1000) expect(Math.round(chip.width)).toBeLessThanOrEqual(92);
  });
}

// V59 (user finding 2026-11-27 15:44): the design source had the mismatch too
// (`.mode-chip` 22px vs `.act` 30px). Compare the rendered prototype against the
// implementation at the same widths so neither side can drift again.
test('prototype and app agree: mode chip height == icon-button height', async ({ page }) => {
  const heights = async (p: Page, chipSel: string, actSel: string) => {
    const row = p.locator('.board-row, .msr-board-row').first();
    await expect(row).toBeVisible();
    const chip = (await row.locator(chipSel).first().boundingBox())!;
    const act = (await row.locator(actSel).first().boundingBox())!;
    return { chip: Math.round(chip.height), act: Math.round(act.height) };
  };

  const proto = await page.context().newPage();
  await proto.goto(`file://${PROTOTYPE}`);
  await proto.waitForFunction(() => typeof (window as unknown as { goto?: unknown }).goto === 'function');
  await proto.evaluate(() => (window as unknown as { goto: (view: string) => void }).goto('intercom'));

  for (const w of [1600, 1000, 760, 600]) {
    await proto.setViewportSize({ width: w, height: 900 });
    const design = await heights(proto, '.mode-chip', '.act');
    expect(design.chip).toBe(design.act);

    await page.setViewportSize({ width: w, height: 900 });
    await gotoBoard(page);
    const ours = await heights(page, '.msr-mode-chip', '.msr-act');
    expect(ours.chip).toBe(ours.act);
    expect(ours.chip).toBe(design.chip);
  }
  await proto.close();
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
  // V58 channel view: the PTT is the prototype's small pill, not a big circle.
  await expect(page.locator('.msr-chan-ptt')).toBeVisible({ timeout: 10_000 });
  // Headless chromium has no microphone. The cue must be a sentence a human can
  // act on, and it must stay a single quiet line (PLAN §13 ruling 5).
  const cue = page.locator('.msr-chan-cue');
  await expect(cue).toBeVisible({ timeout: 10_000 });
  await expect(cue).toContainText(/secure page|localhost|permission|microphone/i);
  await expect(cue).not.toContainText('Cannot read properties');
  // The channel still WORKS: local identity arrives over the consumer socket.
  await expect(page.locator('.msr-part-head')).not.toHaveText('Participants · 0', { timeout: 15_000 });
  await page.keyboard.press('Escape');
  await expect(page.getByRole('heading', { name: 'Intercom' })).toBeVisible();
});
/**
 * V59 P2 — the honesty contract (PLAN §14.7).
 *
 * A slot either has a real capability behind it or it is disabled with the
 * reason the SERVER cannot do it. These assertions make the rule mechanical, so
 * a future edit cannot quietly reintroduce a clickable no-op.
 */
test.describe('action slots match server capability', () => {
  test('no enabled action is a dead end', async ({ page }) => {
    await gotoBoard(page);
    const rows = page.locator('.msr-board-row');
    const n = await rows.count();
    expect(n).toBeGreaterThan(0);
    for (let i = 0; i < n; i += 1) {
      const acts = rows.nth(i).locator('.msr-act');
      const m = await acts.count();
      expect(m).toBe(5); // grant, revoke, clear, priority, monitor (slot 5 is the placeholder)
      for (let j = 0; j < m; j += 1) {
        const act = acts.nth(j);
        const label = (await act.getAttribute('aria-label')) ?? '';
        const title = (await act.getAttribute('title')) ?? '';
        expect(title.trim().length, `${label} must explain itself`).toBeGreaterThan(0);
        // The only wired actions are grant (WS) and revoke (REST).
        // The wired actions only. P5 added the queue clear (still a real command).
        if (await act.isEnabled()) {
          expect([
            'Grant floor to dispatch',
            'Revoke current holder',
            'Clear the waiting queue',
            'Toggle priority queue policy',
          ]).toContain(label);
        }
      }
    }
  });

  test('clear is armed, priority is a toggle, monitor stays disabled', async ({ page }) => {
    await gotoBoard(page);
    const row = page.locator('.msr-board-row').first();
    // P5: the queue clear is a real command now, but it is destructive — the
    // first click only arms it (the prototype shows a confirm dialog instead).
    const clear = row.getByRole('button', { name: 'Clear the waiting queue' });
    await expect(clear).toBeEnabled();
    await clear.click();
    await expect(clear).toHaveAttribute('title', /confirm/i);
    // Priority policy is a real toggle (P5): pressed state comes from the aggregate.
    const prio = row.getByRole('button', { name: 'Toggle priority queue policy' });
    await expect(prio).toBeEnabled();
    await expect(prio).toHaveAttribute('aria-pressed', 'false');
    await expect(row.getByRole('button', { name: /Monitor \(listen\)/ })).toBeDisabled();
    await expect(row.getByRole('button', { name: /Monitor \(listen\)/ })).toHaveAttribute(
      'title',
      /read-only observer/,
    );
  });

  test('a synthetic holder is labelled Synthetic, not a peer id', async ({ page }) => {
    await gotoBoard(page, [
      { room_id: 'talk-alpha', name: 'Alpha', mode: 'exclusive', state: 'held', grants: ['p1'], grant_sources: ['synthetic'], queue: [], roster_count: 1 },
    ]);
    await expect(page.locator('.msr-board-row').first().locator('.msr-holder')).toHaveText('Synthetic');
  });

  test('priority toggle reflects the aggregate policy flag', async ({ page }) => {
    await gotoBoard(page, [
      { room_id: 'talk-alpha', name: 'Alpha', mode: 'exclusive', state: 'idle', grants: [], queue: [], roster_count: 0, priority_policy: true },
    ]);
    await expect(
      page.locator('.msr-board-row').first().getByRole('button', { name: 'Toggle priority queue policy' }),
    ).toHaveAttribute('aria-pressed', 'true');
  });

  test('grant follows the prototype guard: idle yes, held no', async ({ page }) => {
    await gotoBoard(page, [
      { room_id: 'talk-alpha', name: 'Alpha', mode: 'exclusive', state: 'held', grants: ['field.03'], queue: [], roster_count: 1 },
      { room_id: 'talk-bravo', name: 'Bravo', mode: 'exclusive', state: 'idle', grants: [], queue: [], roster_count: 0 },
    ]);
    const held = page.locator('.msr-board-row').first();
    const idle = page.locator('.msr-board-row').nth(1);
    await expect(held.getByRole('button', { name: 'Grant floor to dispatch' })).toBeDisabled();
    await expect(held.getByRole('button', { name: 'Grant floor to dispatch' })).toHaveAttribute(
      'title',
      /already held by field\.03 — revoke first/,
    );
    await expect(idle.getByRole('button', { name: 'Grant floor to dispatch' })).toBeEnabled();
    await expect(idle.getByRole('button', { name: 'Revoke current holder' })).toBeDisabled();
  });

  test('revoke force-releases via REST and patches the row from the response', async ({ page }) => {
    await gotoBoard(page, [
      { room_id: 'talk-alpha', name: 'Alpha', mode: 'exclusive', state: 'held', grants: ['field.03'], queue: [], roster_count: 1 },
    ]);
    let posted = false;
    await page.route('**/api/admin/floor/talk-alpha/force-release', async (route) => {
      posted = route.request().method() === 'POST';
      await route.fulfill({
        json: { room_id: 'talk-alpha', mode: 'exclusive', grants: [], queue: [], generation: 2 },
      });
    });
    const row = page.locator('.msr-board-row').first();
    await expect(row).toHaveAttribute('data-state', 'held');
    await row.getByRole('button', { name: 'Revoke current holder' }).click();
    expect(posted).toBe(true);
    // Patched from the response — no refetch needed for the row to tell the truth.
    await expect(row).toHaveAttribute('data-state', 'idle');
  });

  test('Auto-refresh re-reads the aggregate; Temp group is honest about the missing API', async ({ page }) => {
    let floorCalls = 0;
    page.on('request', (r) => {
      if (r.url().includes('/api/admin/floor') && !r.url().includes('force-release')) floorCalls += 1;
    });
    await gotoBoard(page);
    await expect(page.getByRole('button', { name: 'Temp group' })).toBeDisabled();
    await expect(page.getByRole('button', { name: 'Temp group' })).toHaveAttribute(
      'title',
      /no create-room API/,
    );
    const chip = page.getByRole('button', { name: 'Auto-refresh' });
    await expect(chip).toHaveAttribute('aria-pressed', 'false');
    const before = floorCalls;
    await chip.click();
    await expect(chip).toHaveAttribute('aria-pressed', 'true');
    await expect.poll(() => floorCalls, { timeout: 8000 }).toBeGreaterThan(before);
  });
});

/**
 * V59 P3 — M10: a lost connection must read UNKNOWN, never Idle (K discipline).
 * Two independent paths, because the server has no `unknown` state of its own:
 * the aggregate's contract value (10a) and a real dropped socket (10b).
 */
test.describe('M10 unknown is not idle', () => {
  test('M10a the aggregate contract value renders Unknown', async ({ page }) => {
    await gotoBoard(page, [
      { room_id: 'talk-alpha', name: 'Alpha', mode: null, state: 'unknown', grants: [], queue: [], roster_count: 0 },
    ]);
    const row = page.locator('.msr-board-row').first();
    await expect(row).toHaveAttribute('data-state', 'unknown');
    await expect(row.locator('.msr-holder')).toHaveText('Unknown');
    await expect(row.locator('.msr-sub')).toContainText('state unknown — not idle');
  });

  test('M10b a dropped socket renders Unknown, not Idle', async ({ page }) => {
    // Every WS attempt is closed by the route: the board can never reach
    // `connected`, so the row must fall back to the UNKNOWN contract.
    await page.routeWebSocket(/\/ws(\?|$)/, (ws) => ws.close());
    await stubAggregate(page, [
      { room_id: 'talk-alpha', name: 'Alpha', mode: 'exclusive', state: 'idle', grants: [], queue: [], roster_count: 0 },
    ]);
    await page.goto('/intercom');
    const row = page.locator('.msr-board-row').first();
    await expect(row).toBeVisible();
    await expect.poll(async () => row.getAttribute('data-state')).toBe('unknown');
    await expect(row.locator('.msr-holder')).toHaveText('Unknown');
  });
});
