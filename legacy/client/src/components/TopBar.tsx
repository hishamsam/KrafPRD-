import { useEffect, useState, type ReactNode } from "react";
import { useByom } from "../lib/byom";
import { useI18n } from "../lib/i18n";
import { cn } from "../lib/cn";
import { CpuIcon, HistoryIcon, MoonIcon, SunIcon } from "./Icons";
import { Button, Logo } from "./ui";

const THEME_KEY = "speckraf_theme";

export function useTheme() {
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    try {
      const saved = localStorage.getItem(THEME_KEY);
      if (saved === "dark" || saved === "light") return saved;
    } catch {
      /* ignore */
    }
    return window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  });

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem(THEME_KEY, theme);
    } catch {
      /* ignore */
    }
  }, [theme]);

  const toggle = () => setTheme((t) => (t === "dark" ? "light" : "dark"));
  return { theme, toggle };
}

export function TopBar({
  center,
  breadcrumb,
  onOpenHistory,
  rightExtra,
}: {
  center?: ReactNode;
  breadcrumb?: string | null;
  onOpenHistory?: () => void;
  rightExtra?: ReactNode;
}) {
  const { lang, setLang, t } = useI18n();
  const { isConfigured, activeDisplayName, setDrawerOpen } = useByom();
  const { theme, toggle } = useTheme();

  return (
    <header className="sticky top-0 z-30 flex h-14 shrink-0 items-center justify-between gap-3 border-b border-border bg-surface/90 px-3 backdrop-blur-sm sm:px-5">
      <div className="flex min-w-0 items-center gap-2.5">
        <Logo size="md" showBadge />
        {breadcrumb && (
          <>
            <span className="shrink-0 text-border">/</span>
            <span className="truncate text-sm font-medium text-foreground max-w-[180px] sm:max-w-[260px]">{breadcrumb}</span>
          </>
        )}
      </div>

      {center && <div className="hidden xl:flex shrink-0 items-center justify-center">{center}</div>}

      <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
        {rightExtra}

        {/* Active BYOM Model trigger */}
        <button
          type="button"
          onClick={() => setDrawerOpen(true)}
          title={t.nav.configureModel}
          className={cn(
            "inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors",
            "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50",
            isConfigured
              ? "border-border bg-card text-foreground hover:border-primary/40"
              : "border-warning/60 bg-warning/10 text-foreground hover:bg-warning/15",
          )}
        >
          <span
            className={cn("size-1.5 shrink-0 rounded-full", isConfigured ? "bg-success" : "bg-warning")}
            aria-hidden="true"
          />
          <CpuIcon className="size-3.5 text-muted-foreground" />
          <span className="max-w-[110px] truncate font-mono text-[11px] sm:max-w-[150px]">{activeDisplayName}</span>
        </button>

        {/* Bilingual BM | EN switcher */}
        <div
          className="inline-flex h-8 items-center rounded-lg border border-border bg-card p-0.5"
          role="group"
          aria-label="Language"
        >
          {(["ms", "en"] as const).map((code) => (
            <button
              key={code}
              type="button"
              onClick={() => setLang(code)}
              className={cn(
                "h-6.5 cursor-pointer rounded-md px-2 text-[11px] font-semibold uppercase tracking-wide transition-colors",
                lang === code ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:text-foreground",
              )}
            >
              {code === "ms" ? "BM" : "EN"}
            </button>
          ))}
        </div>

        {onOpenHistory && (
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={onOpenHistory}
            className="h-8 gap-1.5 px-2.5"
            aria-label={t.nav.savedPlans}
          >
            <HistoryIcon className="size-3.5" />
            <span className="hidden lg:inline">{t.nav.savedPlans}</span>
          </Button>
        )}

        <Button
          type="button"
          variant="ghost"
          size="icon"
          onClick={toggle}
          className="size-8"
          aria-label={theme === "dark" ? t.nav.themeLight : t.nav.themeDark}
          title={theme === "dark" ? t.nav.themeLight : t.nav.themeDark}
        >
          {theme === "dark" ? <SunIcon className="size-4" /> : <MoonIcon className="size-4" />}
        </Button>
      </div>
    </header>
  );
}
