import { createHmac } from "node:crypto";
import { expect, test, type Page } from "@playwright/test";

const MOCK_BYOM = {
  useServerDefault: false,
  provider: "openai",
  protocol: "openai",
  baseUrl: "http://127.0.0.1:8799/api/mock/v1",
  apiKey: "sk-mock",
  model: "mock-large",
  prdModel: "mock-prd",
  requiresKey: true,
  savedAt: Date.now(),
};

const WEBHOOK_SECRET = "whsec_e2e_test";

function signStripeWebhook(payload: string): string {
  const ts = Math.floor(Date.now() / 1000);
  const mac = createHmac("sha256", WEBHOOK_SECRET)
    .update(`${ts}.${payload}`)
    .digest("hex");
  return `t=${ts},v1=${mac}`;
}

async function seedMockByom(page: Page) {
  await page.evaluate(
    ([k, v]) => localStorage.setItem(k, v),
    ["krafprd_byom_v1", JSON.stringify({ ...MOCK_BYOM, savedAt: Date.now() })],
  );
}

async function registerUser(page: Page, email: string, password = "password123") {
  const resp = await page.request.post("/api/auth/register", {
    data: { email, password },
  });
  expect(resp.status()).toBe(201);
  return resp.json();
}

async function ensureAdminSignedIn(page: Page) {
  const email = "admin@krafprd.test";
  const password = "password123";
  const reg = await page.request.post("/api/auth/register", {
    data: { email, password },
  });
  if (reg.status() === 201) {
    return reg.json();
  }
  const login = await page.request.post("/api/auth/login", {
    data: { email, password },
  });
  expect(login.ok()).toBeTruthy();
  return login.json();
}

async function createSeededPlan(page: Page, title: string): Promise<string> {
  const createResp = await page.request.post("/api/plan/create", {
    data: { idea: title, language: "en" },
  });
  expect(createResp.ok()).toBeTruthy();
  const { planId } = await createResp.json();

  const roadmapResp = await page.request.put(`/api/plan/${planId}/roadmap`, {
    data: {
      title,
      features: [
        {
          id: `${planId}-f1`,
          name: "Core Workflow",
          summary: "Main user workflow",
          subFeatures: [],
        },
      ],
    },
  });
  expect(roadmapResp.ok(), `roadmap status=${roadmapResp.status()} body=${await roadmapResp.text()}`).toBeTruthy();

  const tasksResp = await page.request.post("/api/plan/tasks/generate", {
    data: { planId, byom: MOCK_BYOM },
  });
  expect(tasksResp.ok(), `tasks status=${tasksResp.status()} body=${await tasksResp.text()}`).toBeTruthy();

  return planId;
}

test.describe("Quota, Subscriptions, Dashboard, Admin & Handoff Skills", () => {
  test("free tier 2-PRD quota lock screen triggers in UI and Stripe webhook unlocks PRD, PDF, and Full Handoff", async ({
    page,
  }) => {
    const email = `quota-${Date.now()}@example.com`;
    await page.goto("/");
    const authJson = await registerUser(page, email);
    const userId = authJson.user.id as string;

    await seedMockByom(page);

    // Create 3 owned plans via API (no PRD generated yet).
    const p1 = await createSeededPlan(page, "Clinic Booking App");
    const p2 = await createSeededPlan(page, "Inventory Tracker");
    const p3 = await createSeededPlan(page, "Payroll Portal");

    // Generate 2 PRDs via API to consume the Free Tier limit of 2.
    for (const planId of [p1, p2]) {
      const gen = await page.request.post("/api/plan/generate", {
        data: { planId, byom: MOCK_BYOM },
      });
      expect(gen.ok()).toBeTruthy();
    }

    // Visit 3rd plan's PRD Studio -> auto-generation triggers 402 -> .quota-lock-card must appear.
    await page.goto(`/plans/${p3}?step=5`);
    await expect(page.locator(".quota-lock-card")).toBeVisible({ timeout: 30_000 });

    // Trigger mock Stripe checkout.session.completed webhook to upgrade user to active subscription.
    const webhookPayload = JSON.stringify({
      id: `evt_${Date.now()}`,
      type: "checkout.session.completed",
      data: {
        object: {
          id: `cs_${Date.now()}`,
          client_reference_id: userId,
          customer: `cus_${Date.now()}`,
          current_period_end: Math.floor(Date.now() / 1000) + 30 * 24 * 3600,
        },
      },
    });
    const hookResp = await page.request.post("/api/billing/webhook", {
      headers: {
        "content-type": "application/json",
        "stripe-signature": signStripeWebhook(webhookPayload),
      },
      data: webhookPayload,
    });
    expect(hookResp.ok()).toBeTruthy();

    // Dashboard reflects active subscription tier.
    await page.goto("/dashboard");
    await expect(page.locator(".dashboard-page")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(".dashboard-page")).toContainText(email);
    await expect(page.locator(".tier-badge.premium")).toBeVisible();

    // 3rd plan PRD generation now succeeds without quota lock.
    await page.goto(`/plans/${p3}?step=5`);
    await expect(page.locator(".quota-lock-card")).toHaveCount(0);
    await expect(page.locator(".prd-doc .markdown")).toBeVisible({ timeout: 60_000 });

    // PDF export button is available and does not open an upgrade gate.
    const pdfBtn = page.getByRole("button", { name: /PDF/i });
    await expect(pdfBtn).toBeVisible();

    // Tasks page shows Full Agent Execution Handoff and skill toggles work.
    await page.goto(`/plans/${p3}/tasks`);
    const skillsPanel = page.locator('[data-testid="handoff-skills-panel"]');
    await expect(skillsPanel).toBeVisible({ timeout: 20_000 });
    await expect(skillsPanel.locator(".tier-badge.premium")).toBeVisible();

    // Toggle playwright off -> CLI preview updates playwright=0.
    const playwrightCheckbox = skillsPanel.locator('input[data-skill="playwright"]');
    await expect(playwrightCheckbox).toBeChecked();
    await playwrightCheckbox.uncheck();
    await expect(page.locator('[data-testid="handoff-cli-preview"]')).toContainText(
      "playwright=0",
    );

    // Preview handoff markdown renders in preview box.
    await page.locator('[data-testid="handoff-preview-btn"]').click();
    await expect(page.locator('[data-testid="handoff-preview-box"]')).toBeVisible({
      timeout: 20_000,
    });
  });

  test("admin panel manages free_premium toggle and dynamic free_prd_limit", async ({
    page,
  }) => {
    // Register a regular user to manage.
    const targetEmail = `target-${Date.now()}@example.com`;
    await page.goto("/");
    await registerUser(page, targetEmail);

    // Sign out regular user, then register/login as admin@krafprd.test (elevated via ADMIN_EMAILS).
    await page.request.post("/api/auth/logout");
    await ensureAdminSignedIn(page);

    await page.goto("/admin");
    await expect(page.locator(".dashboard-page")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(".admin-stats-grid")).toBeVisible();

    // Search for the target user and grant free_premium.
    await page.locator('.admin-search-form input').fill(targetEmail);
    await page.locator('.admin-search-form button[type="submit"]').click();

    const userRow = page.locator(".admin-table tbody tr", { hasText: targetEmail });
    await expect(userRow).toBeVisible({ timeout: 15_000 });
    await userRow.locator("button").click();
    await expect(userRow.locator(".tier-badge.premium")).toBeVisible({ timeout: 15_000 });

    // Update free_prd_limit to 5, then restore back to 2.
    const limitInput = page.locator('.admin-inline-form input[type="number"]');
    await limitInput.fill("5");
    await page.locator('.admin-inline-form button[type="submit"]').click();
    await expect(limitInput).toHaveValue("5");

    await limitInput.fill("2");
    await page.locator('.admin-inline-form button[type="submit"]').click();
    await expect(limitInput).toHaveValue("2");
  });
});
