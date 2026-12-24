import { defineConfig } from '@playwright/test';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

/**
 * V59 P4: Chromium can capture a WAV instead of the microphone
 * (`--use-file-for-fake-audio-capture`), which is how the Jitsi torture suite
 * feeds deterministic audio to headless participants. The file must exist before
 * the browser launches, so it is generated here at config-evaluation time (not
 * committed: a generated 88 KB binary would only be noise in the diff).
 */
function fakeAudioFile(): string {
  const file = path.join(os.tmpdir(), 'mediaservo-live-tone-15s.wav');
  if (fs.existsSync(file)) return file;
  const rate = 44_100;
  const samples = rate * 15; // 15 s: M12 joins after the media grace; a 1 s file runs dry
  const buf = Buffer.alloc(44 + samples * 2);
  buf.write('RIFF', 0);
  buf.writeUInt32LE(36 + samples * 2, 4);
  buf.write('WAVE', 8);
  buf.write('fmt ', 12);
  buf.writeUInt32LE(16, 16); // PCM chunk size
  buf.writeUInt16LE(1, 20); // PCM
  buf.writeUInt16LE(1, 22); // mono
  buf.writeUInt32LE(rate, 24);
  buf.writeUInt32LE(rate * 2, 28); // byte rate
  buf.writeUInt16LE(2, 32); // block align
  buf.writeUInt16LE(16, 34); // bits per sample
  buf.write('data', 36);
  buf.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i += 1) {
    const v = Math.round(Math.sin((2 * Math.PI * 440 * i) / rate) * 0.2 * 32767);
    buf.writeInt16LE(v, 44 + i * 2);
  }
  fs.writeFileSync(file, buf);
  return file;
}

/**
 * V59 live suite — the intercom's real-state gate.
 *
 * It runs against the DEPLOYED entry (`http://127.0.0.1:8080`), not the dev
 * preview: one run then proves three things at once — the shipped /intercom route,
 * that the built artifact is on disk, and that the floor states are real.
 *
 * A separate config on purpose: the default config's `globalSetup` logs in at
 * :5173 (the preview), so folding this suite in would make "prove the deployed
 * intercom works" depend on a preview server that has nothing to do with the
 * artifact under test. Playwright only supports a top-level globalSetup, so the
 * isolation has to happen at the file level.
 *
 * There is deliberately NO skip branch: if :8080 is not deployed, the setup
 * fails and the gate is red. A skipped gate is a green gate with zero
 * assertions — the exact failure mode this suite exists to prevent.
 */
const LIVE_URL = process.env.M6_LIVE_URL || 'http://127.0.0.1:8080';

export default defineConfig({
  testDir: './e2e',
  timeout: 90_000,
  // One worker: every case shares the same seeded rooms, and grants/queue/mode
  // are server-held state that outlives a page. Cases clean up in afterEach;
  // parallelism would make them race each other.
  workers: 1,
  fullyParallel: false,
  retries: 1,
  reporter: [['list']],
  projects: [
    {
      // Captures an admin session on the live entry and writes .auth/live.json.
      name: 'live-setup',
      testMatch: /live-auth\.setup\.ts/,
      use: { baseURL: LIVE_URL },
    },
    {
      name: 'live',
      testMatch: /intercom-live\.spec\.ts/,
      dependencies: ['live-setup'],
      use: {
        baseURL: LIVE_URL,
        storageState: '.auth/live.json',
        launchOptions: {
          // Synthetic media at the browser level (Jitsi-torture style): the page
          // then runs its real produce path without needing a device.
          args: [
            '--use-fake-device-for-media-stream',
            '--use-fake-ui-for-media-stream',
            '--autoplay-policy=no-user-gesture-required',
            `--use-file-for-fake-audio-capture=${fakeAudioFile()}`,
          ],
        },
      },
    },
  ],
});