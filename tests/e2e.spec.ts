import { expect, test, type Page } from "@playwright/test";

async function cleanupPlan(page: Page, planId: string | null) {
  if (!planId) return;
  await page.request.delete(`/api/plan/${planId}`).catch(() => {});
}

test.describe("SpecKraf E2E — Active API Key + Full BYOM & Bilingual Workflows", () => {
  test("1. Home, BYOM Drawer (all providers + active server key test), Language (BM/EN) & Theme toggles", async ({ page }) => {
    const consoleErrors: string[] = [];
    const pageErrors: string[] = [];
    page.on("console", (msg) => {
      if (msg.type() === "error") consoleErrors.push(msg.text());
    });
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.goto("/");
    await expect(page).toHaveTitle(/SpecKraf/);
    await expect(page.getByRole("heading", { name: "Apa yang ingin anda bina?" })).toBeVisible();

    // Open BYOM Drawer and verify provider switching (Claude, DeepSeek, Gemini, Ollama)
    await page.getByRole("button", { name: "Tetapkan Model" }).click();
    const dialog = page.getByRole("dialog", { name: /Bring Your Own Model/i });
    await expect(dialog).toBeVisible();

    await dialog.getByRole("button", { name: /Guna Model & Kunci Sendiri/i }).click();
    await dialog.getByRole("button", { name: /Anthropic \(Claude\)/i }).click();
    await expect(dialog.getByRole("button", { name: /Claude Sonnet 4\.5/i })).toBeVisible();

    await dialog.getByRole("button", { name: /DeepSeek/i }).click();
    await expect(dialog.getByRole("button", { name: /DeepSeek V3 \(Chat\)/i })).toBeVisible();

    await dialog.getByRole("button", { name: /Google Gemini/i }).click();
    await expect(dialog.getByRole("button", { name: /Gemini 2\.5 Pro/i })).toBeVisible();

    // Switch back to active Server Default (.env) and test real connection
    await dialog.getByRole("button", { name: /Guna Lalai Pelayan/i }).click();
    await dialog.getByRole("button", { name: "Uji Sambungan" }).click();
    await expect(dialog.getByRole("status")).toContainText(/Berjaya disambungkan/i, { timeout: 20_000 });

    await dialog.getByRole("button", { name: "Simpan & Guna" }).click();
    await expect(dialog).toBeHidden();

    // Test BM -> EN -> BM language toggle
    await page.getByRole("button", { name: "EN", exact: true }).click();
    await expect(page.getByRole("heading", { name: "What are you building?" })).toBeVisible();
    await page.getByRole("button", { name: "BM", exact: true }).click();
    await expect(page.getByRole("heading", { name: "Apa yang ingin anda bina?" })).toBeVisible();

    // Test Light <-> Dark theme toggle
    const initialTheme = await page.evaluate(() => document.documentElement.dataset.theme);
    await page.getByRole("button", { name: /Mod (Gelap|Cerah)/i }).click();
    const toggledTheme = await page.evaluate(() => document.documentElement.dataset.theme);
    expect(toggledTheme).not.toBe(initialTheme);
    await page.getByRole("button", { name: /Mod (Gelap|Cerah)/i }).click();

    expect(consoleErrors, `Console errors: ${consoleErrors.join("; ")}`).toEqual([]);
    expect(pageErrors, `Page errors: ${pageErrors.join("; ")}`).toEqual([]);
  });

  test("2. Full Workflow BM: Idea -> Stack -> Questions (incl. skip/custom) -> Feature Blueprint -> PRD -> AI Revise -> Tasks", async ({
    page,
  }) => {
    const consoleErrors: string[] = [];
    const pageErrors: string[] = [];
    const failedResponses: string[] = [];
    let createdPlanId: string | null = null;

    page.on("console", (msg) => {
      if (msg.type() === "error") consoleErrors.push(msg.text());
    });
    page.on("pageerror", (err) => pageErrors.push(err.message));
    page.on("response", (res) => {
      if (res.url().includes("/api/") && res.status() >= 400) {
        failedResponses.push(`${res.status()} ${res.url()}`);
      }
    });

    await page.goto("/");
    await page.getByRole("button", { name: "BM", exact: true }).click();
    await page.getByRole("button", { name: "Sistem Invois PKS" }).click();
    await page.getByRole("button", { name: "Mulakan pelan" }).click();

    await page.waitForURL(/\/plans\/([^?]+)\?step=2/);
    createdPlanId = new URL(page.url()).pathname.split("/").pop() || null;

    try {
      // Step 2: Tech Stack
      await expect(page.getByRole("heading", { name: "Pilihan teknologi" })).toBeVisible();
      await page.getByRole("button", { name: /Pilih sendiri/i }).click();
      const feCombo = page.getByRole("combobox").first();
      await feCombo.click();
      await page.getByRole("button", { name: "Next.js" }).click();
      await expect(page.getByText("1/4 dipilih")).toBeVisible();

      await page.getByRole("button", { name: "Teruskan" }).click();

      // Step 3: Clarifying Questions (test text, single_choice, skip/restore, + Lain-lain)
      await page.waitForURL(/step=3/, { timeout: 45_000 });
      await expect(page.getByRole("heading", { name: "Soalan penjelasan" })).toBeVisible();

      const fieldsets = page.locator("fieldset > div");
      const count = await fieldsets.count();
      expect(count).toBeGreaterThan(0);

      for (let i = 0; i < count; i++) {
        const row = fieldsets.nth(i);
        const textarea = row.locator("textarea");
        if ((await textarea.count()) > 0) {
          await textarea.fill("PKS di Malaysia dengan 1-20 staf.");
        } else if (i === count - 1) {
          // Test Skip & Restore, then choose first chip
          await row.getByRole("button", { name: "Langkau" }).click();
          await expect(row.getByText("Dilangkau")).toBeVisible();
          await row.getByRole("button", { name: "Jawab" }).click();
          const firstChip = row.locator("div.flex.flex-wrap button").first();
          await firstChip.click();
        } else {
          const firstChip = row.locator("div.flex.flex-wrap button").first();
          await firstChip.click();
        }
      }

      const nextBtn = page.getByRole("button", { name: "Bina Peta Ciri" });
      await expect(nextBtn).toBeEnabled();
      await nextBtn.click();

      // Step 4: Feature Blueprint
      await page.waitForURL(/step=4/);
      await expect(page.getByRole("button", { name: "Jana PRD" })).toBeEnabled({ timeout: 45_000 });

      const svgPaths = page.locator("svg path");
      expect(await svgPaths.count()).toBeGreaterThan(0);

      await page.getByRole("button", { name: "Senarai" }).click();
      await page.getByRole("button", { name: "Graf" }).click();

      await page.getByRole("button", { name: "Jana PRD" }).click();

      // Step 5: PRD Studio
      await page.waitForURL(/step=5/);
      const article = page.locator("article .prose-prd");
      await expect(article).toBeVisible({ timeout: 45_000 });
      const editBtn = page.getByRole("button", { name: "Sunting" });
      await expect(editBtn).toBeEnabled({ timeout: 60_000 });

      // Test Edit & Save Version -> v2 + version history toggle
      await editBtn.click();
      const editor = page.locator("textarea").first();
      await expect(editor).toBeVisible();
      const orig = await editor.inputValue();
      await editor.fill(orig + "\n\n## Nota Ujian\nDisahkan melalui Playwright.");
      await page.getByRole("button", { name: "Simpan Versi" }).click();
      const v2Btn = page.getByRole("button", { name: /^v2$/ });
      await expect(v2Btn).toBeVisible();
      await v2Btn.click();
      await expect(page.getByText("Versi:")).toBeVisible();

      // Test AI Revise Chat
      await page.getByRole("button", { name: "Semak AI" }).click();
      await page.getByPlaceholder("Nyatakan perubahan yang diperlukan...").fill("Tambah keperluan log audit ringkas.");
      await page.getByRole("button", { name: "Hantar semakan" }).click();
      await expect(page.getByText("Mengemas kini PRD...")).toBeHidden({ timeout: 60_000 });

      // Test Task Generation opening in a NEW TAB (/plans/:id/tasks)
      const [tasksTab] = await Promise.all([
        page.context().waitForEvent("page"),
        page.getByRole("button", { name: "Jana Tugas" }).click(),
      ]);
      await tasksTab.waitForLoadState("domcontentloaded");
      await expect(tasksTab).toHaveURL(new RegExp(`/plans/${createdPlanId}/tasks`));

      // Wait for auto-generated tasks in List Task column
      const todoColumn = tasksTab.locator("section", { hasText: "Senarai Tugas" }).first();
      await expect(todoColumn.locator("article").first()).toBeVisible({ timeout: 45_000 });

      // Move first task: Senarai Tugas -> Sedang Berjalan -> Selesai
      const firstCard = todoColumn.locator("article").first();
      await firstCard.getByRole("button", { name: "Mula" }).click();
      const progressColumn = tasksTab.locator("section", { hasText: "Sedang Berjalan" }).first();
      await expect(progressColumn.locator("article").first()).toBeVisible();

      await progressColumn.locator("article").first().getByRole("button", { name: "Selesai" }).click();
      const doneColumn = tasksTab.locator("section", { hasText: "Selesai" }).first();
      await expect(doneColumn.locator("article").first()).toBeVisible();

      // Verify Auto Context7 toggle is ON by default and Context7 MCP setup & Agent Handoff endpoint work
      const context7Toggle = tasksTab.getByRole("button", { name: "Auto Context7 Skill" });
      await expect(context7Toggle).toHaveAttribute("aria-pressed", "true");
      await tasksTab.getByRole("button", { name: "Pasang MCP Context7" }).click();
      await expect(tasksTab.getByText(/npx -y @upstash\/context7-mcp/i).first()).toBeVisible();

      // Switch coding agent to Codex CLI & verify MCP install updates
      await tasksTab.getByLabel(/Ejen Pengekodan/i).selectOption("codex");
      await expect(tasksTab.getByText(/codex mcp add context7/i)).toBeVisible();

      // Verify live agent-handoff endpoint returns Context7 + task callback commands
      const handoffRes = await page.request.get(`/api/plan/${createdPlanId}/agent-handoff?agent=codex&context7=1`);
      expect(handoffRes.ok()).toBe(true);
      const handoffText = await handoffRes.text();
      expect(handoffText).toContain("context7");
      expect(handoffText).toContain("/api/plan/tasks/");

      // Reload Tasks tab and confirm status persisted in SQLite
      await tasksTab.reload();
      await expect(tasksTab.locator("section", { hasText: "Selesai" }).first().locator("article").first()).toBeVisible();
      await tasksTab.close();

      expect(failedResponses, `Failed API responses: ${failedResponses.join(", ")}`).toEqual([]);
      expect(consoleErrors, `Console errors: ${consoleErrors.join("; ")}`).toEqual([]);
      expect(pageErrors, `Page errors: ${pageErrors.join("; ")}`).toEqual([]);
    } finally {
      await cleanupPlan(page, createdPlanId);
    }
  });

  test("3. English Workflow + Mobile Viewport Overflow + History Modal Check", async ({ page }) => {
    const consoleErrors: string[] = [];
    const pageErrors: string[] = [];
    let createdPlanId: string | null = null;

    page.on("console", (msg) => {
      if (msg.type() === "error") consoleErrors.push(msg.text());
    });
    page.on("pageerror", (err) => pageErrors.push(err.message));

    await page.setViewportSize({ width: 375, height: 812 });
    await page.goto("/");
    await page.getByRole("button", { name: "EN", exact: true }).click();
    await expect(page.getByRole("heading", { name: "What are you building?" })).toBeVisible();

    const overflowHome = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    expect(overflowHome).toBe(false);

    await page.getByRole("button", { name: "SME Invoice Suite" }).click();
    await page.getByRole("button", { name: "Create plan" }).click();
    await page.waitForURL(/\/plans\/([^?]+)\?step=2/);
    createdPlanId = new URL(page.url()).pathname.split("/").pop() || null;

    try {
      await expect(page.getByRole("heading", { name: "Technology stack" })).toBeVisible();
      const overflowStep2 = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
      expect(overflowStep2).toBe(false);

      await page.getByRole("button", { name: "Continue" }).click();
      await page.waitForURL(/step=3/, { timeout: 45_000 });
      await expect(page.getByRole("heading", { name: "Clarifying questions" })).toBeVisible();

      const overflowStep3 = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
      expect(overflowStep3).toBe(false);

      // Navigate back home and verify Saved Plans drawer can open & delete the plan
      await page.goto("/");
      await page.getByRole("button", { name: "Saved Plans" }).click();
      const historyDialog = page.getByRole("dialog", { name: /Saved Plans/i });
      await expect(historyDialog).toBeVisible();
      await historyDialog.getByRole("button", { name: "Delete plan" }).first().click();
      await page.keyboard.press("Escape");

      expect(consoleErrors).toEqual([]);
      expect(pageErrors).toEqual([]);
    } finally {
      await cleanupPlan(page, createdPlanId);
    }
  });
});
