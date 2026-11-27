import { defineConfig } from '@playwright/test';

/**
 * V59 live suite — the intercom's real-state gate.
 *
 * It runs against the DEPLOYED entry (`http://127.0.0.1:8080`), not the dev
 * preview: one run then proves three things at once — the caddy /talk-lab route,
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
export default defineConfig({
  testDir: './e2e',
  timeout: 90_000,
  // One worker: every case shares the same seeded rooms, and grants/queue/mode
  // are server-held state that outlives a page. Cases clean up in afterEach;
  // parallelism would make them race each other.
  workers: 1,
  fullyParallel: false,
  reporter: [['list']],
  projects: [
    {
      // Captures an admin session ON :8080 and writes .auth/live.json. The
      // existing .auth/*.json are :5173-origin and do not carry over (localStorage
      // is per origin).
      name: 'live-setup',
      testMatch: /live-auth\.setup\.ts/,
      use: { baseURL: 'http://127.0.0.1:8080' },
    },
    {
      name: 'live',
      testMatch: /intercom-live\.spec\.ts/,
      dependencies: ['live-setup'],
      use: {
        baseURL: 'http://127.0.0.1:8080',
        storageState: '.auth/live.json',
        launchOptions: {
          // Synthetic media at the browser level (Jitsi-torture style): the page
          // then runs its real produce path without needing a device.
          args: [
            '--use-fake-device-for-media-stream',
            '--use-fake-ui-for-media-stream',
            '--autoplay-policy=no-user-gesture-required',
          ],
        },
      },
    },
  ],
});