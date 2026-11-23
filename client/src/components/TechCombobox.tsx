import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useI18n } from "../lib/i18n";
import { cn } from "../lib/cn";
import type { TechOption } from "../lib/tech-options";
import { CheckIcon, ChevronDownIcon } from "./Icons";

export function TechCombobox({
  label,
  description,
  icon,
  options,
  value,
  placeholder,
  accent,
  onChange,
}: {
  label: string;
  description: string;
  icon: ReactNode;
  options: TechOption[];
  value: string;
  placeholder: string;
  accent: string;
  onChange: (value: string) => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);

  const selected = options.find((o) => o.value === value);
  const isCustom = !selected && value.trim().length > 0;

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter((o) => o.label.toLowerCase().includes(q));
  }, [options, query]);

  const customValue = query.trim();
  const showCustom = customValue.length > 0 && !options.some((o) => o.label.toLowerCase() === customValue.toLowerCase());

  return (
    <div
      ref={containerRef}
      className={cn(
        "relative rounded-xl border border-border bg-card p-4 transition-colors",
        open && "z-30 border-primary/50",
      )}
    >
      <div className="mb-3 flex items-start gap-3">
        <div className={cn("flex size-9 shrink-0 items-center justify-center rounded-lg", accent)}>{icon}</div>
        <div className="min-w-0">
          <div className="text-sm font-semibold text-foreground">{label}</div>
          <div className="mt-0.5 text-xs text-muted-foreground">{description}</div>
        </div>
      </div>

      <button
        type="button"
        role="combobox"
        aria-expanded={open}
        onClick={() => {
          setOpen((v) => !v);
          setQuery("");
        }}
        className={cn(
          "flex h-10 w-full cursor-pointer items-center justify-between rounded-lg border px-3 text-sm transition-colors",
          "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50",
          selected || isCustom
            ? "border-primary/35 bg-primary/6 font-medium text-foreground"
            : "border-border bg-background text-muted-foreground hover:bg-surface",
        )}
      >
        <span className="truncate">{selected?.label ?? (isCustom ? value : placeholder)}</span>
        <ChevronDownIcon className={cn("size-4 shrink-0 text-muted-foreground transition-transform duration-150", open && "rotate-180")} />
      </button>

      {open && (
        <div className="absolute left-4 right-4 z-40 mt-1.5 overflow-hidden rounded-xl border border-border bg-card shadow-xl">
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={`${t.tech.searchPrefix} ${label.toLowerCase()}...`}
            className="w-full border-b border-border bg-surface/50 px-3 py-2 text-sm text-foreground placeholder:text-muted-foreground focus:outline-none"
          />
          <ul className="scrollbar-custom max-h-56 overflow-y-auto py-1">
            {showCustom && (
              <li>
                <button
                  type="button"
                  className="flex w-full cursor-pointer items-center gap-2 px-3 py-2 text-left text-sm hover:bg-accent"
                  onClick={() => {
                    onChange(customValue);
                    setOpen(false);
                  }}
                >
                  <span className="text-muted-foreground">{t.tech.useCustomPrefix}</span>
                  <span className="font-semibold text-primary">“{customValue}”</span>
                </button>
              </li>
            )}
            {filtered.map((o) => {
              const isSelected = o.value === value;
              return (
                <li key={o.value}>
                  <button
                    type="button"
                    className={cn(
                      "flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-sm hover:bg-accent",
                      isSelected && "bg-primary/6 font-semibold text-primary",
                    )}
                    onClick={() => {
                      onChange(o.value);
                      setOpen(false);
                    }}
                  >
                    <span className="truncate">{o.label}</span>
                    {isSelected && <CheckIcon className="size-3.5 shrink-0" />}
                  </button>
                </li>
              );
            })}
            {filtered.length === 0 && !showCustom && (
              <li className="px-3 py-2.5 text-sm text-muted-foreground">{t.tech.notFound}</li>
            )}
          </ul>
        </div>
      )}
    </div>
  );
}
