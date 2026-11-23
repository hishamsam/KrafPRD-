import { useEffect, useState } from "react";
import { useByom } from "../lib/byom";
import { interpolate, useI18n } from "../lib/i18n";
import { useToast } from "../lib/toast";
import { cn } from "../lib/cn";
import type { ByomConfig } from "../lib/types";
import { CheckIcon, CloseIcon, ExternalLinkIcon, KeyIcon, SpinnerIconPlaceholder } from "./ByomHelpers";
import { Button, Spinner } from "./ui";

export function ByomDrawer() {
  const { config, providers, serverDefault, drawerOpen, setDrawerOpen, saveConfig, testConfig } = useByom();
  const { t } = useI18n();
  const toast = useToast();

  const [draft, setDraft] = useState<ByomConfig>(config);
  const [showKey, setShowKey] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    if (drawerOpen) {
      setDraft(config);
      setTestResult(null);
      setShowKey(false);
    }
  }, [drawerOpen, config]);

  useEffect(() => {
    if (!drawerOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setDrawerOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [drawerOpen, setDrawerOpen]);

  if (!drawerOpen) return null;

  const activePreset = providers.find((p) => p.id === draft.provider) ?? providers[0];

  const selectProvider = (providerId: string) => {
    const preset = providers.find((p) => p.id === providerId);
    if (!preset) return;
    setTestResult(null);
    setDraft((prev) => ({
      ...prev,
      useServerDefault: false,
      provider: preset.id,
      protocol: preset.protocol,
      baseUrl: preset.baseUrl,
      requiresKey: preset.requiresKey,
      model: preset.models[0]?.id ?? "",
      prdModel: "",
    }));
  };

  const handleTest = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      const res = await testConfig(draft);
      setTestResult({
        ok: true,
        text: `${interpolate(t.byom.testSuccess, { ms: res.latencyMs })} — ${res.model}`,
      });
    } catch (err) {
      setTestResult({
        ok: false,
        text: `${t.byom.testFailed}: ${err instanceof Error ? err.message : "Error"}`,
      });
    } finally {
      setTesting(false);
    }
  };

  const handleSave = () => {
    saveConfig(draft);
    toast.success(t.byom.savedToast);
    setDrawerOpen(false);
  };

  return (
    <div className="fixed inset-0 z-50 flex justify-end" role="dialog" aria-modal="true" aria-labelledby="byom-title">
      <div className="fixed inset-0 bg-black/45 backdrop-blur-[1px]" onClick={() => setDrawerOpen(false)} />

      <aside className="relative z-10 flex h-full w-full max-w-xl flex-col border-l border-border bg-card shadow-2xl">
        <div className="flex items-start justify-between gap-4 border-b border-border bg-surface px-5 py-4">
          <div>
            <h2 id="byom-title" className="text-base font-bold tracking-tight text-foreground">
              {t.byom.title}
            </h2>
            <p className="mt-1 text-xs leading-relaxed text-muted-foreground">{t.byom.subtitle}</p>
          </div>
          <Button type="button" variant="ghost" size="icon" onClick={() => setDrawerOpen(false)} aria-label={t.history.closeAria}>
            <CloseIcon className="size-4" />
          </Button>
        </div>

        <div className="scrollbar-custom flex-1 space-y-6 overflow-y-auto p-5">
          {/* Mode Toggle: BYOM vs Server Fallback */}
          {serverDefault.configured && (
            <div className="grid grid-cols-2 gap-2 rounded-xl border border-border bg-surface p-1">
              <button
                type="button"
                onClick={() => setDraft((d) => ({ ...d, useServerDefault: false }))}
                className={cn(
                  "cursor-pointer rounded-lg px-3 py-2 text-xs font-semibold transition-colors",
                  !draft.useServerDefault ? "bg-card text-foreground shadow-xs" : "text-muted-foreground hover:text-foreground",
                )}
              >
                {t.byom.modeByom}
              </button>
              <button
                type="button"
                onClick={() => setDraft((d) => ({ ...d, useServerDefault: true }))}
                className={cn(
                  "cursor-pointer rounded-lg px-3 py-2 text-xs font-semibold transition-colors",
                  draft.useServerDefault ? "bg-card text-foreground shadow-xs" : "text-muted-foreground hover:text-foreground",
                )}
              >
                {t.byom.modeServer}
              </button>
            </div>
          )}

          {draft.useServerDefault && serverDefault.configured ? (
            <div className="rounded-xl border border-border bg-surface/60 p-4 space-y-2">
              <div className="flex items-center justify-between text-xs">
                <span className="font-medium text-muted-foreground">{t.byom.serverConfigured}</span>
                <span className="rounded-md bg-success/15 px-2 py-0.5 font-mono text-[11px] font-semibold text-success">
                  {serverDefault.provider}
                </span>
              </div>
              <p className="font-mono text-xs text-foreground">
                Model: {serverDefault.model}
                {serverDefault.prdModel && serverDefault.prdModel !== serverDefault.model ? ` · PRD: ${serverDefault.prdModel}` : ""}
              </p>
            </div>
          ) : (
            <>
              {/* Provider Picker */}
              <div className="space-y-2.5">
                <label className="block text-xs font-semibold text-foreground">{t.byom.providerLabel}</label>
                <div className="grid grid-cols-2 gap-2">
                  {providers.map((p) => {
                    const active = p.id === draft.provider;
                    return (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => selectProvider(p.id)}
                        className={cn(
                          "flex cursor-pointer items-center justify-between rounded-xl border px-3 py-2.5 text-left text-xs transition-colors",
                          active
                            ? "border-primary bg-primary/8 font-semibold text-foreground"
                            : "border-border bg-background text-foreground hover:border-primary/40 hover:bg-surface/60",
                        )}
                      >
                        <span className="truncate">{p.name}</span>
                        {active && <CheckIcon className="size-3.5 shrink-0 text-primary" />}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Primary Model Selection */}
              <div className="space-y-2.5">
                <label className="block text-xs font-semibold text-foreground">{t.byom.modelLabel}</label>
                {activePreset?.models.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {activePreset.models.map((m) => {
                      const active = draft.model === m.id;
                      return (
                        <button
                          key={m.id}
                          type="button"
                          onClick={() => setDraft((d) => ({ ...d, model: m.id }))}
                          className={cn(
                            "inline-flex cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs transition-colors",
                            active
                              ? "border-primary bg-primary text-primary-foreground font-medium"
                              : "border-border bg-background text-foreground hover:border-primary/40",
                          )}
                        >
                          <span>{m.label}</span>
                          <span
                            className={cn(
                              "rounded px-1 py-0.5 text-[10px]",
                              active ? "bg-white/20 text-white" : "bg-surface text-muted-foreground",
                            )}
                          >
                            {t.byom.tierLabels[m.tier]}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
                <input
                  type="text"
                  value={draft.model}
                  onChange={(e) => setDraft((d) => ({ ...d, model: e.target.value }))}
                  placeholder={t.byom.customModelPlaceholder}
                  className="h-9.5 w-full rounded-lg border border-border bg-background px-3 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>

              {/* Optional Stronger PRD Model */}
              <div className="space-y-1.5">
                <label className="block text-xs font-semibold text-foreground">{t.byom.prdModelLabel}</label>
                <select
                  value={draft.prdModel}
                  onChange={(e) => setDraft((d) => ({ ...d, prdModel: e.target.value }))}
                  className="h-9.5 w-full rounded-lg border border-border bg-background px-3 text-xs text-foreground focus:border-primary focus:outline-none"
                >
                  <option value="">{t.byom.sameAsMain}</option>
                  {activePreset?.models.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.label} ({m.id})
                    </option>
                  ))}
                </select>
              </div>

              {/* API Key */}
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <label className="text-xs font-semibold text-foreground">
                    {t.byom.apiKeyLabel}{" "}
                    {!draft.requiresKey && <span className="font-normal text-muted-foreground">{t.byom.apiKeyOptional}</span>}
                  </label>
                  {activePreset?.docsUrl && (
                    <a
                      href={activePreset.docsUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-1 text-[11px] font-medium text-primary hover:underline"
                    >
                      {t.byom.getKeyLink}
                      <ExternalLinkIcon className="size-3" />
                    </a>
                  )}
                </div>
                <div className="relative flex items-center">
                  <KeyIcon className="pointer-events-none absolute left-3 size-3.5 text-muted-foreground" />
                  <input
                    type={showKey ? "text" : "password"}
                    value={draft.apiKey}
                    onChange={(e) => setDraft((d) => ({ ...d, apiKey: e.target.value }))}
                    placeholder={activePreset?.keyPlaceholder || "sk-..."}
                    autoComplete="off"
                    spellCheck={false}
                    className="h-9.5 w-full rounded-lg border border-border bg-background pl-9 pr-16 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => setShowKey((s) => !s)}
                    className="absolute right-2.5 cursor-pointer rounded px-1.5 py-0.5 text-[11px] font-medium text-muted-foreground hover:text-foreground"
                  >
                    {showKey ? "Hide" : "Show"}
                  </button>
                </div>
              </div>

              {/* Base URL */}
              <div className="space-y-1.5">
                <label className="block text-xs font-semibold text-foreground">{t.byom.baseUrlLabel}</label>
                <input
                  type="url"
                  value={draft.baseUrl}
                  onChange={(e) => setDraft((d) => ({ ...d, baseUrl: e.target.value }))}
                  className="h-9.5 w-full rounded-lg border border-border bg-background px-3 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>
            </>
          )}

          {/* Privacy Notice */}
          <p className="rounded-xl border border-border bg-surface px-3.5 py-2.5 text-[11px] leading-relaxed text-muted-foreground">
            {t.byom.privacyNote}
          </p>

          {/* Test Connection Feedback */}
          {testResult && (
            <div
              role="status"
              className={cn(
                "rounded-xl border px-3.5 py-2.5 text-xs",
                testResult.ok
                  ? "border-success/40 bg-success/10 text-success"
                  : "border-destructive/40 bg-destructive/10 text-destructive",
              )}
            >
              {testResult.text}
            </div>
          )}
        </div>

        <div className="flex items-center justify-between gap-3 border-t border-border bg-surface px-5 py-3.5">
          <Button type="button" variant="outline" size="md" onClick={handleTest} disabled={testing}>
            {testing ? (
              <>
                <Spinner className="size-3.5" />
                {t.byom.testingBtn}
              </>
            ) : (
              t.byom.testBtn
            )}
          </Button>
          <Button type="button" variant="primary" size="md" onClick={handleSave}>
            {t.byom.saveBtn}
          </Button>
        </div>
      </aside>
    </div>
  );
}
