import { expect, test } from "@playwright/test";

/**
 * Regression: the PRD studio used to hang on "Menjana dokumen PRD secara
 * langsung..." over a blank canvas while the model was still thinking, and a
 * failed generation only surfaced as an empty page.
 *
 * Uses the suite's mock model through the server's dev proxy, like e2e.spec.ts.
 */
const MOCK_BYOM = {
    useServerDefault: false,
    provider: "openai",
    protocol: "openai",
    baseUrl: "http://127.0.0.1:8799/api/mock/v1",
    apiKey: "sk-mock",
    model: "mock-large",
    prdModel: "mock-prd",
    requiresKey: true,
};

test("6. PRD generation shows a live state and resolves to content or a clear error", async ({
    page,
}) => {
    await page.goto("/");
    await page.evaluate(
        ([key, value]) => localStorage.setItem(key, value),
        ["krafprd_byom_v1", JSON.stringify(MOCK_BYOM)],
    );

    const created = await page.request.post("/api/plan/create", {
        data: { idea: "Sistem tempahan klinik", language: "ms" },
    });
    const { planId } = await created.json();
    await page.request.patch(`/api/plan/${planId}`, {
        data: {
            roadmap: {
                title: "Tempahan Klinik",
                features: [{ name: "Tempahan Janji Temu", summary: "Slot doktor" }],
                subFeatures: [],
            },
        },
    });

    await page.goto(`/plans/${planId}?step=5`);

    // While generating, the canvas shows a loader — never a blank document.
    const banner = page.locator(".prd-doc .streaming-banner");
    const heading = page.locator(".prd-doc .markdown h1");
    const failure = page.locator(".prd-doc .streaming-banner.error");
    await expect(banner.or(heading).first()).toBeVisible({ timeout: 60_000 });

    // It always resolves to a rendered document or an explicit error.
    await expect(heading.or(failure)).toBeVisible({ timeout: 120_000 });
    await expect(banner).toHaveCount(0, { timeout: 120_000 });
});