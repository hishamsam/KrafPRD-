import { expect, test, type Page } from "@playwright/test";

/**
 * KrafPRD E2E — full bilingual BYOM workflow against the Rust server.
 *
 * The model provider is a local mock (`scripts/mock_llm.py`) reached through the
 * server's development proxy (`/api/mock/v1`), so these tests never need a real
 * API key or network access.
 */

const MOCK_BYOM = {
  useServerDefault: false,
  provider: "openai",
  protocol: "openai",
  baseUrl: "/api/mock/v1",
  apiKey: "sk-mock",
  model: "mock-large",
  prdModel: "mock-prd",
  requiresKey: true,
};

async function seedByom(page: Page, baseURL = "http://127.0.0.1:8799") {
  await page.goto("/");
  await page.evaluate(
    ([key, value]) => localStorage.setItem(key, value),
    ["krafprd_byom_v1", JSON.stringify({ ...MOCK_BYOM, baseUrl: `${baseURL}/api/mock/v1` })],
  );
  await page.reload();
}

async function createPlan(page: Page, idea: string) {
  await page.locator(".idea-input").fill(idea);
  await page.locator(".idea-actions .btn.primary").click();
  await page.waitForURL(/\/plans\/[0-9a-f-]+\?step=2/, { timeout: 30_000 });
}

async function seedUnreachableByom(page: Page) {
  await page.goto("/");
  await page.evaluate(
    ([key, value]) => localStorage.setItem(key, value),
    [
      "krafprd_byom_v1",
      JSON.stringify({ ...MOCK_BYOM, baseUrl: "http://127.0.0.1:1/v1", apiKey: "sk-test" }),
    ],
  );
  await page.reload();
}

test.describe("KrafPRD E2E — Rust server + Leptos client", () => {
  test("1. Home, BYOM configuration, language & theme toggles", async ({ page }) => {
    const errors: string[] = [];
    page.on("console", (msg) => {
      if (msg.type() === "error" && !msg.text().includes("404")) errors.push(msg.text());
    });
    page.on("pageerror", (err) => errors.push(err.message));

    await page.goto("/");
    await expect(page).toHaveTitle(/KrafPRD/);
    await expect(page.getByRole("heading", { name: "Apa yang ingin anda bina?" })).toBeVisible();
    await expect(page.locator(".starter-card")).toHaveCount(3);

    // BYOM drawer lists every provider preset.
    await page.locator(".byom-banner").click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.locator("select").first().locator("option")).toHaveCount(10);
    await expect(dialog.locator(".privacy-note")).toContainText(/localStorage/i);

    // Switching provider swaps the model list and base URL.
    await dialog.locator("select").first().selectOption("anthropic");
    await expect(dialog.locator("input.mono-input").first()).toHaveValue("claude-sonnet-4-5");
    await expect(dialog.locator(".combobox-input")).toHaveCount(0);
    await dialog.locator("select").first().selectOption("deepseek");
    await expect(dialog.locator("select").nth(1).locator("option")).toHaveCount(2);

    // Test connection against the mock provider.
    await dialog.locator("select").first().selectOption("openai");
    await dialog.locator("input.mono-input").first().fill("mock-large");
    await dialog.locator("input.mono-input").nth(1).fill("");
    await dialog.locator("input.mono-input").nth(2).fill(`${test.info().project.use.baseURL}/api/mock/v1`);
    await dialog.locator("input.mono-input").nth(3).fill("sk-mock");
    await dialog.getByRole("button", { name: /Uji Sambungan/ }).click();
    await expect(dialog.locator(".test-ok")).toContainText(/Berjaya disambungkan/i, { timeout: 30_000 });
    await dialog.getByRole("button", { name: /Simpan & Guna/ }).click();
    await expect(dialog).toBeHidden();
    await expect(page.locator(".byom-banner.ok")).toBeVisible();

    // BM -> EN -> BM
    await page.locator(".lang-switch button", { hasText: "EN" }).click();
    await expect(page.getByRole("heading", { name: "What are you building?" })).toBeVisible();
    await page.locator(".lang-switch button", { hasText: "BM" }).click();
    await expect(page.getByRole("heading", { name: "Apa yang ingin anda bina?" })).toBeVisible();

    // Theme toggle persists across a reload.
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
    await page.locator(".topbar-actions .icon-btn").last().click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await page.locator(".topbar-actions .icon-btn").last().click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");

    expect(errors).toEqual([]);
  });

  test("2. Full workflow BM: discovery → tech → blueprint → PRD → chat → tasks", async ({ page }) => {
    const errors: string[] = [];
    page.on("console", (msg) => {
      if (msg.type() === "error" && !msg.text().includes("404")) errors.push(msg.text());
    });
    page.on("pageerror", (err) => errors.push(err.message));

    await seedByom(page);
    await createPlan(
      page,
      "Sistem tempahan klinik pergigian dengan kalendar doktor, notifikasi SMS dan deposit dalam talian",
    );

    // --- Discovery questions ---------------------------------------------
    await expect(page.locator(".question-card")).toHaveCount(3);
    await expect(page.locator(".question-card").first().locator(".choice").first()).toBeVisible();
    await page.locator(".question-card").nth(0).locator(".choice").first().click();
    await expect(page.locator(".question-card").nth(0).locator(".choice.active")).toHaveCount(1);
    await page.locator(".question-card").nth(1).locator(".choice").first().click();
    await page.locator(".question-card").nth(2).locator("textarea").fill("Ya, perlu jejak audit.");
    await page.waitForTimeout(500);
    await page.locator(".stepper-actions .btn.primary").click();

    // --- Tech stack -------------------------------------------------------
    await expect(page.locator(".layer-grid")).toBeVisible();
    await page.locator(".mode-grid .mode-card").first().click();
    await page.locator(".tech-ai-panel .btn.primary").click();
    await expect(page.locator(".rationale")).toBeVisible({ timeout: 30_000 });
    const layers = await page.locator(".combobox-input").evaluateAll((els) =>
      els.map((el) => (el as HTMLInputElement).value),
    );
    expect(layers).toEqual(["Next.js", "Node.js (Fastify)", "PostgreSQL", "Better Auth", "Railway"]);
    await page.locator(".stepper-actions .btn.primary").click();

    // --- Feature blueprint -------------------------------------------------
    await expect(page.locator(".tree-feature")).toHaveCount(4, { timeout: 60_000 });
    await expect(page.locator(".title-input")).toHaveValue("Tempahan Klinik Pergigian");
    await expect(page.locator(".tree-sub")).toHaveCount(6);
    await page.locator(".seg button").nth(1).click();
    await expect(page.locator(".graph-columns .graph-node")).toHaveCount(10);
    await page.locator(".seg button").nth(0).click();
    await page.locator(".stepper-actions .btn.primary").click();

    // --- PRD studio --------------------------------------------------------
    await expect(page.locator(".markdown h1")).toBeVisible({ timeout: 90_000 });
    await expect(page.locator(".markdown h2")).not.toHaveCount(0);
    await expect(page.locator(".outline-item")).not.toHaveCount(0);
    await expect(page.locator(".markdown table").first()).toBeVisible();
    // Mermaid diagrams are rendered to inline SVG by the client with Fit/Zoom/Fullscreen controls.
    await expect(page.locator(".markdown .mermaid svg").first()).toBeVisible({ timeout: 30_000 });
    const firstFrame = page.locator(".mermaid-frame").first();
    await expect(firstFrame.locator(".mermaid-zoom")).toHaveText("Fit");
    await firstFrame.locator('[data-act="in"]').click();
    await expect(firstFrame.locator(".mermaid-zoom")).toHaveText("125%");
    await firstFrame.locator('[data-act="fit"]').click();
    await expect(firstFrame.locator(".mermaid-zoom")).toHaveText("Fit");
    await firstFrame.locator('[data-act="fs"]').click();
    await expect(firstFrame).toHaveClass(/is-fullscreen/);
    await page.keyboard.press("Escape");
    await expect(firstFrame).not.toHaveClass(/is-fullscreen/);
    await expect(page.locator(".version-select option")).toHaveCount(1);

    // --- Chat revision (collapsible + live update) ---------------------------
    await page.locator(".chat-head .icon-btn").click();
    await expect(page.locator(".chat-rail")).toBeHidden();
    await page.locator(".chat-fab").click();
    await expect(page.locator(".chat-rail")).toBeVisible();
    await page.locator(".chat-input textarea").fill("Tambah keperluan audit log dan had kadar API.");
    await page.locator(".chat-input .btn.primary").click();
    await expect(page.locator(".chat-bubble")).toHaveCount(3, { timeout: 60_000 });
    await expect(page.locator(".version-select option")).toHaveCount(2, { timeout: 30_000 });

    // --- Tasks --------------------------------------------------------------
    await page.locator(".prd-footer .btn.primary").click();
    await page.locator(".tabs button").nth(2).click();
    await expect(page.locator(".task-item")).toHaveCount(5, { timeout: 90_000 });
    await page.locator(".task-item .task-check").first().click();
    await expect(page.locator(".task-item.done")).toHaveCount(1);

    expect(errors).toEqual([]);
  });

  test("3. Tasks workspace, English UI, saved plans & deep links", async ({ page, context }) => {
    await seedByom(page);
    await createPlan(
      page,
      "Aplikasi inventori runcit berbilang cawangan dengan imbasan kod bar dan amaran stok rendah",
    );
    await page.locator(".stepper-actions .btn.primary").click();
    await expect(page.locator(".layer-grid")).toBeVisible();
    await page.locator(".stepper-actions .btn.primary").click();
    await expect(page.locator(".tree-feature")).toHaveCount(4, { timeout: 60_000 });
    await page.locator(".stepper-actions .btn.primary").click();
    await expect(page.locator(".markdown h1")).toBeVisible({ timeout: 90_000 });
    await page.locator(".prd-footer .btn.primary").click();
    await page.locator(".tabs button").nth(2).click();
    await expect(page.locator(".task-item")).toHaveCount(5, { timeout: 90_000 });

    // Tasks workspace opens in a new tab.
    const [tasksPage] = await Promise.all([
      context.waitForEvent("page"),
      page.locator(".prd-footer .btn.ghost").click(),
    ]);
    await tasksPage.waitForURL(/\/plans\/[0-9a-f-]+\/tasks$/);
    await expect(tasksPage.locator(".board-column")).toHaveCount(3);
    await expect(tasksPage.locator(".task-card")).toHaveCount(5);
    await expect(tasksPage.locator(".filter-pill")).not.toHaveCount(0);

    // Board → list view.
    await tasksPage.locator(".seg button").nth(1).click();
    await expect(tasksPage.locator(".task-item")).toHaveCount(5);
    await tasksPage.locator(".seg button").nth(0).click();

    // English UI.
    await tasksPage.locator(".lang-switch button", { hasText: "EN" }).click();
    await expect(tasksPage.getByText("Back to PRD")).toBeVisible();

    // Saved plans drawer lists the plan and can reopen it.
    await tasksPage.locator(".topbar-actions .icon-btn").first().click();
    await expect(tasksPage.locator(".plan-item")).not.toHaveCount(0);
    await tasksPage.locator(".plan-open").first().click();
    await tasksPage.waitForURL(/\/plans\/[0-9a-f-]+\?step=2/);
    await expect(tasksPage.locator(".question-card")).toHaveCount(3);

    // Deep link into the PRD step survives a hard reload.
    const url = tasksPage.url().replace("?step=2", "?step=5");
    await tasksPage.goto(url);
    await expect(tasksPage.locator(".markdown h1")).toBeVisible({ timeout: 60_000 });
  });

  test("4. Unreachable model shows an actionable error with BYOM shortcut", async ({ page }) => {
    await seedUnreachableByom(page);
    await createPlan(page, "Sistem contoh untuk menguji ralat sambungan model");

    const alert = page.locator(".alert.error");
    await expect(alert).toContainText(/Could not connect to the model server/i, {
      timeout: 20_000,
    });
    await expect(alert).toContainText("127.0.0.1:1");
    await expect(alert).not.toContainText("reqwest");
    await alert.getByRole("button", { name: / tetapan BYOM/ }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
  });

  test("5. Empty question list shows an explanatory state with a retry", async ({ page }) => {
    await seedByom(page);
    const emptyResponse = { questions: [] };
    await page.route("**/api/plan/questions", (route) =>
      route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(emptyResponse) }),
    );

    await createPlan(page, "Sistem contoh untuk menguji keadaan soalan kosong");
    const emptyState = page.locator(".center-pad");
    await expect(emptyState).toContainText(/Tiada soalan dijana lagi/);
    await expect(emptyState.getByRole("button", { name: /Jana Soalan/ })).toBeVisible();

    await page.unroute("**/api/plan/questions");
    await emptyState.getByRole("button", { name: /Jana Soalan/ }).click();
    await expect(page.locator(".question-card")).toHaveCount(3, { timeout: 20_000 });
  });
});
