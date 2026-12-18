import { expect, test } from "@playwright/test";

test.describe("Authenticated Workspace Gate & 24h BYOM Key Expiry", () => {
  test("dashboard requires login while anonymous plan creation still works and is claimed on register", async ({
    page,
  }) => {
    await page.goto("/");

    // Logged-out topbar shows Login and hides the Dashboard link.
    await expect(page.locator(".auth-login-btn")).toBeVisible({ timeout: 15_000 });
    await expect(page.locator('a.dashboard-link[href="/dashboard"]')).toHaveCount(0);

    // Directly visiting /dashboard redirects to / and opens the login dialog.
    await page.goto("/dashboard");
    await expect(page).not.toHaveURL(/\/dashboard$/);
    await expect(page.locator(".modal .auth-tabs")).toBeVisible({ timeout: 15_000 });

    // Creating a plan still works without login and remains readable.
    const createResp = await page.request.post("/api/plan/create", {
      data: { idea: "Sistem pengurusan tempahan kafe tanpa akaun", language: "ms" },
    });
    expect(createResp.ok()).toBeTruthy();
    const { planId } = await createResp.json();

    const getPlan = await page.request.get(`/api/plan/${planId}`);
    expect(getPlan.ok()).toBeTruthy();

    // Registering claims the anonymous plan and unlocks the dashboard.
    const reg = await page.request.post("/api/auth/register", {
      data: { email: `gate-${Date.now()}@example.com`, password: "password123" },
    });
    expect(reg.status()).toBe(201);

    await page.goto("/dashboard");
    await expect(page).toHaveURL(/\/dashboard$/);
    await expect(page.locator(".dashboard-page")).toBeVisible({ timeout: 15_000 });
    await expect(page.locator(".dash-kpi-strip")).toBeVisible();
    await expect(page.locator(".dash-plan-item").first()).toBeVisible();
  });

  test("24-hour old BYOM API key is cleared on load with bilingual re-entry prompt", async ({
    page,
  }) => {
    await page.goto("/");

    const expiredByom = {
      useServerDefault: false,
      provider: "openai",
      protocol: "openai",
      baseUrl: "https://api.openai.com/v1",
      apiKey: "sk-expired-secret",
      model: "gpt-4.1",
      prdModel: "",
      requiresKey: true,
      savedAt: Date.now() - 25 * 60 * 60 * 1000,
    };

    await page.evaluate(
      ([key, value]) => localStorage.setItem(key, value),
      ["krafprd_byom_v1", JSON.stringify(expiredByom)],
    );

    await page.reload();

    // Stored key should be cleared in localStorage and banner should be unconfigured.
    const storedAfter = await page.evaluate(() =>
      JSON.parse(localStorage.getItem("krafprd_byom_v1") || "{}"),
    );
    expect(storedAfter.apiKey).toBe("");
    expect(storedAfter.savedAt).toBeNull();
    await expect(page.locator(".byom-banner.ok")).toHaveCount(0);

    // Opening BYOM drawer displays the bilingual expiry prompt.
    await page.locator(".byom-banner").click();
    await expect(page.locator(".byom-expired-banner")).toContainText(
      /tamat tempoh selepas 24 jam|expired after 24 hours/i,
    );
  });
});
