import { describe, expect, it } from 'vitest';
import { ProbeBudget } from './probe-budget';

describe('ProbeBudget', () => {
  it('grants non-focused slots up to the budget then denies', () => {
    const b = new ProbeBudget(2);
    expect(b.acquire(false)).toBe(true);
    expect(b.acquire(false)).toBe(true);
    expect(b.acquire(false)).toBe(false); // over budget -> fall back to no probe
    expect(b.activeCount).toBe(2);
  });

  it('always grants the focused tile (reserved priority)', () => {
    const b = new ProbeBudget(1);
    expect(b.acquire(false)).toBe(true);
    expect(b.acquire(false)).toBe(false);
    expect(b.acquire(true)).toBe(true); // focused granted even over budget
    expect(b.activeCount).toBe(2);
  });

  it('release frees a slot for a non-focused tile', () => {
    const b = new ProbeBudget(1);
    b.acquire(false);
    expect(b.acquire(false)).toBe(false);
    b.release();
    expect(b.acquire(false)).toBe(true);
  });

  it('release never goes negative', () => {
    const b = new ProbeBudget(1);
    b.release();
    b.release();
    expect(b.activeCount).toBe(0);
  });

  it('setMax adjusts the budget (min 1)', () => {
    const b = new ProbeBudget(1);
    b.setMax(3);
    expect(b.acquire(false)).toBe(true);
    expect(b.acquire(false)).toBe(true);
    expect(b.acquire(false)).toBe(true);
    expect(b.acquire(false)).toBe(false);
    b.setMax(0); // clamped to 1; active already 3 -> denied
    expect(b.acquire(false)).toBe(false);
  });
});