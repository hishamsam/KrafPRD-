import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../lib/i18n";
import { cn } from "../lib/cn";
import type { Feature, SubFeature } from "../lib/types";

interface Curve {
  d: string;
  highlighted: boolean;
}

/**
 * Architectural feature blueprint tree (PRD → Core Features → Sub-features)
 * with measured SVG Bezier connectors and responsive list view support.
 */
export function FeatureGraph({
  title,
  features,
  subFeatures,
  generating,
  view = "graph",
}: {
  title: string | null;
  features: Feature[];
  subFeatures: SubFeature[];
  generating: boolean;
  view?: "graph" | "list";
}) {
  const { t } = useI18n();
  const [selectedFeature, setSelectedFeature] = useState<string | null>(null);
  const canvasRef = useRef<HTMLDivElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const featureRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const subRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const [curves, setCurves] = useState<Curve[]>([]);
  const [svgSize, setSvgSize] = useState({ w: 0, h: 0 });

  const byParent = useMemo(() => {
    const map = new Map<string, SubFeature[]>();
    for (const s of subFeatures) {
      const list = map.get(s.parentName) ?? [];
      list.push(s);
      map.set(s.parentName, list);
    }
    return map;
  }, [subFeatures]);

  useLayoutEffect(() => {
    if (view !== "graph") return;
    const measure = () => {
      const container = canvasRef.current;
      const rootEl = rootRef.current;
      if (!container || !rootEl) return;

      const cRect = container.getBoundingClientRect();
      setSvgSize({ w: container.scrollWidth, h: container.scrollHeight });

      const nextCurves: Curve[] = [];
      const rootX = rootEl.getBoundingClientRect().right - cRect.left;
      const rootY = rootEl.getBoundingClientRect().top + rootEl.getBoundingClientRect().height / 2 - cRect.top;

      for (const f of features) {
        const fEl = featureRefs.current[f.name];
        if (!fEl) continue;
        const fRect = fEl.getBoundingClientRect();
        const fxIn = fRect.left - cRect.left;
        const fxOut = fRect.right - cRect.left;
        const fy = fRect.top + fRect.height / 2 - cRect.top;
        const isHighlighted = selectedFeature === f.name;

        const c1x = rootX + (fxIn - rootX) * 0.52;
        nextCurves.push({
          d: `M ${rootX} ${rootY} C ${c1x} ${rootY}, ${c1x} ${fy}, ${fxIn} ${fy}`,
          highlighted: isHighlighted,
        });

        const subs = byParent.get(f.name) ?? [];
        subs.forEach((s, idx) => {
          const sEl = subRefs.current[`${f.name}::${s.name}::${idx}`];
          if (!sEl) return;
          const sRect = sEl.getBoundingClientRect();
          const sxIn = sRect.left - cRect.left;
          const sy = sRect.top + sRect.height / 2 - cRect.top;
          const c2x = fxOut + (sxIn - fxOut) * 0.52;
          nextCurves.push({
            d: `M ${fxOut} ${fy} C ${c2x} ${fy}, ${c2x} ${sy}, ${sxIn} ${sy}`,
            highlighted: isHighlighted,
          });
        });
      }
      setCurves(nextCurves);
    };

    const raf = requestAnimationFrame(measure);
    window.addEventListener("resize", measure);
    const observer = typeof ResizeObserver !== "undefined" && canvasRef.current ? new ResizeObserver(measure) : null;
    if (observer && canvasRef.current) observer.observe(canvasRef.current);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", measure);
      observer?.disconnect();
    };
  }, [features, subFeatures, byParent, selectedFeature, view]);

  if (generating && features.length === 0) {
    return (
      <div className="mx-auto grid max-w-5xl grid-cols-1 gap-4 p-6 md:grid-cols-3 md:p-10">
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <div key={i} className="h-24 animate-pulse rounded-xl border border-border bg-surface/80" />
        ))}
      </div>
    );
  }

  if (features.length === 0) {
    return (
      <div className="flex h-full items-center justify-center p-8 text-sm text-muted-foreground">
        {t.roadmap.emptyTree}
      </div>
    );
  }

  if (view === "list") {
    return (
      <div className="scrollbar-custom h-full overflow-y-auto px-4 py-6 sm:px-8">
        <div className="mx-auto max-w-4xl space-y-4">
          {features.map((f, i) => {
            const subs = byParent.get(f.name) ?? [];
            return (
              <div key={`${f.name}-${i}`} className="rounded-xl border border-border bg-card p-4">
                <div className="flex items-start justify-between gap-3">
                  <div className="flex items-center gap-2.5">
                    <span className="flex size-6 shrink-0 items-center justify-center rounded-md bg-primary/10 font-mono text-xs font-semibold text-primary tabular-nums">
                      {i + 1}
                    </span>
                    <h3 className="text-sm font-semibold text-foreground">{f.name}</h3>
                  </div>
                  <span className="font-mono text-[11px] text-muted-foreground tabular-nums">{subs.length}</span>
                </div>
                {f.summary && <p className="mt-1.5 pl-8.5 text-xs leading-relaxed text-muted-foreground">{f.summary}</p>}
                {subs.length > 0 && (
                  <ul className="mt-3 grid gap-2 pl-8.5 sm:grid-cols-2">
                    {subs.map((s, j) => (
                      <li key={`${s.name}-${j}`} className="rounded-lg border border-border bg-surface/60 px-3 py-2">
                        <div className="text-xs font-medium text-foreground">{s.name}</div>
                        {s.summary && <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">{s.summary}</p>}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  return (
    <div className="scrollbar-custom h-full w-full overflow-auto">
      <div ref={canvasRef} className="relative mx-auto flex min-w-max items-center gap-16 px-8 py-12 sm:px-12">
        {/* Measured SVG Bezier Connector Layer */}
        {svgSize.w > 0 && (
          <svg
            width={svgSize.w}
            height={svgSize.h}
            className="pointer-events-none absolute inset-0"
            aria-hidden="true"
          >
            {curves.map((c, idx) => (
              <path
                key={idx}
                d={c.d}
                fill="none"
                stroke="currentColor"
                strokeWidth={c.highlighted ? 2 : 1.35}
                className={cn(
                  "transition-colors duration-150",
                  c.highlighted ? "text-primary" : "text-border",
                )}
              />
            ))}
          </svg>
        )}

        {/* Column 1: PRD Root */}
        <div ref={rootRef} className="relative z-10 w-52 shrink-0">
          <div className="rounded-xl border border-primary/40 bg-card p-4 shadow-xs">
            <div className="flex items-center gap-2">
              <span className="size-2.5 shrink-0 rounded-full bg-primary" />
              <span className="font-mono text-[11px] font-semibold uppercase tracking-wide text-primary">
                {t.roadmap.rootSubtitle}
              </span>
            </div>
            <p className="mt-1.5 text-sm font-bold leading-snug text-foreground">{title || t.roadmap.drafting}</p>
          </div>
        </div>

        {/* Column 2 & 3: Paired Feature Rows + Sub-feature Clusters */}
        <div className="relative z-10 flex flex-col gap-5">
          {features.map((f, i) => {
            const subs = byParent.get(f.name) ?? [];
            const active = selectedFeature === f.name;
            return (
              <div key={`${f.name}-${i}`} className="flex items-center gap-16">
                <div
                  ref={(el) => {
                    featureRefs.current[f.name] = el;
                  }}
                  onMouseEnter={() => setSelectedFeature(f.name)}
                  onMouseLeave={() => setSelectedFeature((prev) => (prev === f.name ? null : prev))}
                  className={cn(
                    "w-68 shrink-0 rounded-xl border bg-card p-3.5 transition-colors",
                    active ? "border-primary bg-primary/5" : "border-border hover:border-primary/45",
                  )}
                >
                  <div className="flex items-center gap-2">
                    <span className="flex size-5 shrink-0 items-center justify-center rounded bg-surface font-mono text-[11px] font-semibold text-foreground tabular-nums">
                      {i + 1}
                    </span>
                    <span className="truncate text-sm font-semibold text-foreground">{f.name}</span>
                  </div>
                  {f.summary && <p className="mt-1.5 line-clamp-2 text-xs leading-relaxed text-muted-foreground">{f.summary}</p>}
                </div>

                <div className="flex w-80 shrink-0 flex-col gap-2">
                  {subs.map((s, j) => (
                    <div
                      key={`${s.name}-${j}`}
                      ref={(el) => {
                        subRefs.current[`${f.name}::${s.name}::${j}`] = el;
                      }}
                      className={cn(
                        "rounded-lg border bg-surface/75 px-3 py-2 transition-colors",
                        active ? "border-primary/45 bg-card" : "border-border",
                      )}
                    >
                      <div className="flex items-center gap-2">
                        <span className="size-1.5 shrink-0 rounded-full bg-success" />
                        <span className="truncate text-xs font-medium text-foreground">{s.name}</span>
                      </div>
                      {s.summary && <p className="mt-0.5 line-clamp-2 text-[11px] leading-relaxed text-muted-foreground">{s.summary}</p>}
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
