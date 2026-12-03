import { describe, expect, it } from 'vitest';
import { avgDecodeMs, playoutMs, rttMs } from './stats-math';

describe('rttMs', () => {
  it('uses currentRoundTripTime in ms', () => {
    expect(rttMs({ currentRoundTripTime: 0.012 })).toBe(12);
  });

  it('rounds sub-millisecond RTT up to 1 instead of 0', () => {
    expect(rttMs({ currentRoundTripTime: 0.0002 })).toBe(1);
  });

  it('falls back to the average when currentRoundTripTime is 0 (ICE-lite passive)', () => {
    expect(rttMs({ currentRoundTripTime: 0, totalRoundTripTime: 0.2, responsesReceived: 4 })).toBe(50);
  });

  it('returns 0 when no source exists', () => {
    expect(rttMs({})).toBe(0);
    expect(rttMs({ currentRoundTripTime: 0 })).toBe(0);
    expect(rttMs({ currentRoundTripTime: 0, totalRoundTripTime: 0.2 })).toBe(0);
  });
});

describe('avgDecodeMs', () => {
  it('returns undefined on the first sample (no baseline)', () => {
    expect(avgDecodeMs(0, 0, 0.5, 100)).toBeUndefined();
  });

  it('computes the delta ratio in ms/frame', () => {
    expect(avgDecodeMs(0.5, 100, 0.7, 200)).toBe(2);
  });

  it('returns undefined when no frame was decoded in the window', () => {
    expect(avgDecodeMs(0.5, 100, 0.7, 100)).toBeUndefined();
  });

  it('clamps a counter reset to 0 instead of a negative value', () => {
    expect(avgDecodeMs(5, 100, 1, 150)).toBe(0);
  });

  it('keeps one decimal place', () => {
    expect(avgDecodeMs(1, 0, 1.0123, 34)).toBe(0.4);
  });
});

describe('playoutMs', () => {
  it('returns undefined on the first sample (no baseline)', () => {
    expect(playoutMs(0, 0, 1.2, 100)).toBeUndefined();
  });

  it('computes average buffer residency per emitted frame', () => {
    expect(playoutMs(1, 100, 1.2, 150)).toBe(4);
  });

  it('returns undefined when nothing was emitted in the window', () => {
    expect(playoutMs(1, 100, 1.2, 100)).toBeUndefined();
  });

  it('clamps a counter reset to 0 instead of a negative value', () => {
    expect(playoutMs(10, 100, 2, 150)).toBe(0);
  });
});