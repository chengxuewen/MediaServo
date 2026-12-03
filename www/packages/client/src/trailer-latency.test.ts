import { describe, expect, it } from 'vitest';
import { findAnchor, latencySamples, summarize } from './trailer-latency';

const A = 1000 / 90;

// Non-linear RTP timestamps (variable frame intervals): real streams jitter, and
// that jitter is what makes the frame alignment identifiable. Perfectly linear
// rtp makes var(ts - a*rtp[i+k]) equal for every k (degenerate).
function makeRtps(n: number): number[] {
  let t = 100000;
  return Array.from({ length: n }, (_, i) => {
    const v = t;
    t += 3000 + (((i * 13) % 7) - 3) * 200;
    return v;
  });
}

describe('findAnchor', () => {
  it('recovers the frame alignment k and offset b', () => {
    const rtps = makeRtps(20);
    const b = 5_000_000;
    const tss = rtps.map((r) => A * r + b).slice(5); // MSTP starts at frame 5
    const anchor = findAnchor(rtps, tss);
    expect(anchor).not.toBeNull();
    expect(anchor!.k).toBe(5);
    expect(anchor!.b).toBeCloseTo(b, 0);
  });

  it('returns null when too few samples', () => {
    expect(findAnchor([1, 2], [1, 2, 3])).toBeNull();
    expect(findAnchor([1, 2, 3], [])).toBeNull();
  });

  it('anchor is independent of delivery delay (uses rtp/ts only)', () => {
    const rtps = makeRtps(15);
    const tss = rtps.map((r) => A * r + 7_000_000).slice(3);
    const a1 = findAnchor(rtps, tss);
    const a2 = findAnchor(rtps, tss);
    expect(a1!.b).toBe(a2!.b);
    expect(a1!.k).toBe(a2!.k);
  });
});

describe('latencySamples', () => {
  const rtps = makeRtps(20);
  const captureUs = rtps.map((_, i) => BigInt(1_700_000_000_000_000 + i * 33_000));
  const timeOrigin = 1_700_000_000_000;
  const tss = rtps.map((r) => A * r + 5_000_000).slice(5);
  const anchor = findAnchor(rtps, tss)!;
  // delivery of frame i+5 at its capture (i+5)*33 ms + 12 ms latency
  const deliveries = Array.from({ length: 15 }, (_, i) => (i + 5) * 33 + 12);

  it('computes capture -> decoded delivery latency', () => {
    expect(anchor.k).toBe(5);
    const s = latencySamples(deliveries, captureUs, timeOrigin, anchor);
    expect(s.length).toBe(15);
    expect(summarize(s).p50).toBe(12);
  });

  it('an injected 100ms delivery delay shifts latency by 100ms', () => {
    const delayed = deliveries.map((d) => d + 100);
    const s = latencySamples(delayed, captureUs, timeOrigin, anchor);
    expect(summarize(s).p50).toBe(112);
  });

  it('drops negative (clock-skew) samples, never presents 0', () => {
    const skew = deliveries.map((d) => d - 50);
    const s = latencySamples(skew, captureUs, timeOrigin, anchor);
    expect(s.length).toBe(0);
    expect(summarize(s).p50).toBeNull();
  });
});

describe('summarize', () => {
  it('empty -> null p50', () => {
    expect(summarize([])).toEqual({ p50: null, n: 0 });
  });
  it('median of samples', () => {
    expect(summarize([10, 20, 30]).p50).toBe(20);
  });
});