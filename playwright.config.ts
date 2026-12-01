import { defineConfig } from "@playwright/test";

/**
 * E2E runs against the Rust server (Axum) serving the built Leptos WASM app,
 * with a local mock model server standing in for a BYOM provider.
 *
 * `npm run test:e2e` builds both crates first (see package.json).
 */
export default defineConfig({
  testDir: "./tests",
  timeout: 180_000,
  expect: { timeout: 45_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [["list"]],
  use: {
    baseURL: "http://127.0.0.1:8799",
    headless: true,
    launchOptions: {
      executablePath: "/usr/bin/google-chrome",
      args: ["--no-sandbox", "--disable-setuid-sandbox"],
    },
    viewport: { width: 1400, height: 900 },
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  webServer: [
    {
      command: "python3 scripts/mock_llm.py",
      url: "http://127.0.0.1:8899/v1/models",
      reuseExistingServer: true,
      timeout: 30_000,
    },
    {
      command:
        "PORT=8799 DATA_DIR=/tmp/krafprd-e2e KRAFPRD_STATIC_DIR=crates/app/dist " +
        "KRAFPRD_MOCK_UPSTREAM=http://127.0.0.1:8899 " +
        "STRIPE_WEBHOOK_SECRET=whsec_e2e_test ADMIN_EMAILS=admin@krafprd.test " +
        "./target/release/krafprd-server",
      url: "http://127.0.0.1:8799/api/health",
      reuseExistingServer: true,
      timeout: 60_000,
    },
  ],
});
