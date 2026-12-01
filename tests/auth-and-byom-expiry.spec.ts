import { expect, test } from "@playwright/test";

test.describe("User Auth & 24h BYOM Key Expiry", () => {
  test("register, persist session across reload, sign out, sign in, and scope plan ownership", async ({
    page,
  }) => {
    const email = `user-${Date.now()}@example.com`;
    const password = "password123";

    await page.goto("/");

    // Open Sign In / Register modal from topbar.
    await page.locator(".auth-pill").click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();

    // Switch to Register tab and create an account.
    await dialog.getByRole("button", { name: /Daftar|Register/ }).click();
    await dialog.locator('input[type="email"]').fill(email);
    await dialog.locator('input[type="password"]').fill(password);
    await dialog.locator('button[type="submit"]').click();

    await expect(dialog).toBeHidden({ timeout: 15_000 });
    await expect(page.locator(".auth-pill")).toHaveText(email);

    // Reload: HttpOnly cookie keeps the session active.
    await page.reload();
    await expect(page.locator(".auth-pill")).toHaveText(email, { timeout: 15_000 });

    // Create a plan while signed in: it should be owned by this user.
    const createResp = await page.request.post("/api/plan/create", {
      data: { idea: "Sistem pengurusan tempahan kafe", language: "ms" },
    });
    expect(createResp.ok()).toBeTruthy();
    const { planId } = await createResp.json();

    const getOwned = await page.request.get(`/api/plan/${planId}`);
    expect(getOwned.ok()).toBeTruthy();
    const ownedJson = await getOwned.json();
    expect(ownedJson.plan.userId).toBeTruthy();

    // Sign out.
    await page.locator(".auth-pill").click();
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: /Log Keluar|Sign Out/ }).click();
    await expect(dialog).toBeHidden({ timeout: 15_000 });
    await expect(page.locator(".auth-pill")).toHaveText(/Log Masuk|Sign In/);

    // Unauthenticated request cannot read the owned plan.
    const getAnon = await page.request.get(`/api/plan/${planId}`);
    expect(getAnon.status()).toBe(401);

    // Sign back in.
    await page.locator(".auth-pill").click();
    await expect(dialog).toBeVisible();
    await dialog.locator('input[type="email"]').fill(email);
    await dialog.locator('input[type="password"]').fill(password);
    await dialog.locator('button[type="submit"]').click();
    await expect(dialog).toBeHidden({ timeout: 15_000 });
    await expect(page.locator(".auth-pill")).toHaveText(email);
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
