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

async function seedMockByom(page: Page) {
  await page.evaluate(
    ([k, v]) => localStorage.setItem(k, v),
    ["krafprd_byom_v1", JSON.stringify({ ...MOCK_BYOM, savedAt: Date.now() })],
  );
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
  expect(
    roadmapResp.ok(),
    `roadmap status=${roadmapResp.status()} body=${await roadmapResp.text()}`,
  ).toBeTruthy();

  const tasksResp = await page.request.post("/api/plan/tasks/generate", {
    data: { planId, byom: MOCK_BYOM },
  });
  expect(
    tasksResp.ok(),
    `tasks status=${tasksResp.status()} body=${await tasksResp.text()}`,
  ).toBeTruthy();

  return planId;
}

test.describe("Open Source Workspace, Unlimited PRDs, Redesigned Dashboard & Agent Handoff", () => {
  test("unlimited PRDs, PDF export, redesigned Dashboard search/delete, and Agent Handoff work for signed-in users", async ({
    page,
  }) => {
    await page.goto("/");
    await seedMockByom(page);

    // Create 3 local plans without registering an account and generate PRDs on all 3.
    const uniqueTag = Date.now().toString().slice(-6);
    const p1 = await createSeededPlan(page, `Clinic Booking App ${uniqueTag}`);
    const p2 = await createSeededPlan(page, `Inventory Tracker ${uniqueTag}`);
    const p3 = await createSeededPlan(page, `Payroll Portal ${uniqueTag}`);

    for (const planId of [p1, p2]) {
      const gen = await page.request.post("/api/plan/generate", {
        data: { planId, byom: MOCK_BYOM },
      });
      expect(gen.ok()).toBeTruthy();
    }

    // 3rd plan PRD Studio generates without any quota lock card.
    await page.goto(`/plans/${p3}?step=5`);
    await expect(page.locator(".quota-lock-card")).toHaveCount(0);
    await expect(page.locator(".prd-doc .markdown")).toBeVisible({ timeout: 60_000 });

    // PDF export button is immediately available.
    const pdfBtn = page.getByRole("button", { name: /PDF/i });
    await expect(pdfBtn).toBeVisible();

    // Registering claims the anonymous plans and unlocks the Dashboard.
    const gateReg = await page.request.post("/api/auth/register", {
      data: { email: `dash-${Date.now()}@example.com`, password: "password123" },
    });
    expect(gateReg.status()).toBe(201);

    // Redesigned Dashboard shows telemetry, cards, search, and delete after login.
    await page.goto("/dashboard");
    await expect(page.locator(".dashboard-page")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(".dash-kpi-strip .dash-kpi-cell")).toHaveCount(4);
    await expect(page.locator(".dash-plan-item", { hasText: uniqueTag })).toHaveCount(3);

    // Search narrows down to matching plan card.
    await page.locator(".dash-search-input").fill(`Inventory Tracker ${uniqueTag}`);
    await expect(page.locator(".dash-plan-item")).toHaveCount(1);
    await expect(page.locator(".dash-plan-item")).toContainText(`Inventory Tracker ${uniqueTag}`);

    // Delete with 2-step confirmation removes the plan card.
    const delBtn = page.locator(".dash-plan-item .dash-del-btn").first();
    await delBtn.click();
    await expect(delBtn).toHaveClass(/armed/);
    await delBtn.click();
    await page.locator(".dash-search-input").fill(uniqueTag);
    await expect(page.locator(".dash-plan-item")).toHaveCount(2);

    // Tasks page unlocks Full Agent Execution Handoff and skill toggles.
    await page.goto(`/plans/${p3}/tasks`);
    await page.locator('[data-testid="handoff-skills-toggle"]').click();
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

    // Preview handoff markdown renders full handoff in preview box.
    await page.locator('[data-testid="handoff-preview-btn"]').click();
    const previewBox = page.locator('[data-testid="handoff-preview-box"]');
    await expect(previewBox).toBeVisible({ timeout: 20_000 });
    await expect(previewBox).toContainText("Agent Execution Handoff");
  });

  test("dashboard, filter pills, quick starters, and /admin require login", async ({
    page,
  }) => {
    await page.goto("/admin");
    await expect(page.locator(".modal .auth-tabs")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(".dashboard-page")).toHaveCount(0);

    const reg = await page.request.post("/api/auth/register", {
      data: { email: `admin-${Date.now()}@example.com`, password: "password123" },
    });
    expect(reg.status()).toBe(201);

    await page.goto("/admin");
    await expect(page.locator(".dashboard-page")).toBeVisible({ timeout: 20_000 });
    await expect(page.locator(".dash-oss-panel")).toBeVisible();
    await expect(page.locator(".dash-quick-panel .dash-quick-card")).toHaveCount(3);
  });
});
