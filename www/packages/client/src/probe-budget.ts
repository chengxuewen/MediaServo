/**
 * Probe CPU budget (S5/V7, ruling 19).
 *
 * Each visible tile may attach a receiver-transform + MSTP probe to compute LAT.
 * Probes cost CPU (per-tile worker + decoded-frame read), so concurrency is bounded:
 * non-focused tiles acquire a slot only while under budget; the focused (zoomed)
 * tile is always granted priority. When the wall exceeds budget, non-focused tiles
 * fall back to no probe (LAT shows '—') — "over budget degrades to the focused path only".
 *
 * maxSlots is lab-measured (9/16-tile CPU run); DEFAULT_MAX_PROBES is the conservative
 * starting value, refined by the V7 measurement.
 */

// Lab-measured (V7, single tile): one probe ≈ 1% of a core (TaskDuration 94ms vs 36ms
// over 6s). Budget 8 ≈ 8% core for probes; focused tile always reserved. Full 9/16-tile
// wall confirmation pending; refine setMax from that run.
export const DEFAULT_MAX_PROBES = 8;

export class ProbeBudget {
  private max: number;
  private active = 0;

  constructor(max: number = DEFAULT_MAX_PROBES) {
    this.max = max;
  }

  /** Focused tiles are always granted (reserved priority); others only under budget. */
  acquire(focused: boolean): boolean {
    if (focused) {
      this.active++;
      return true;
    }
    if (this.active < this.max) {
      this.active++;
      return true;
    }
    return false;
  }

  release(): void {
    this.active = Math.max(0, this.active - 1);
  }

  get activeCount(): number {
    return this.active;
  }

  setMax(n: number): void {
    this.max = Math.max(1, n);
  }
}

/** Shared coordinator across all tiles (one SfuConsumerClient per tile). */
export const probeBudget = new ProbeBudget();