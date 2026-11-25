import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../lib/i18n";
import { cn } from "../lib/cn";
import { usePanZoom } from "../lib/use-pan-zoom";
import type { Feature, SubFeature } from "../lib/types";

interface Curve {
  d: string;
  highlighted: boolean;
}

/**
 * Architectural feature blueprint tree (PRD → Core Features → Sub-features)
 * with measured SVG Bezier connectors, zoom/pan controls & keyboard/scroll shortcuts.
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

  const getContentSize = useCallback(
    () => ({
      width: canvasRef.current?.offsetWidth ?? 0,
      height: canvasRef.current?.offsetHeight ?? 0,
    }),
    [],
  );

  const {
    viewportRef,
    zoom,
    zoomRef,
    minZoom,
    maxZoom,
    zoomStep,
    dragging,
    applyZoom,
    fitToView,
    onMouseDown,
  } = usePanZoom({
    enabled: view === "graph" && features.length > 0,
    listenWindowKeys: true,
    minZoom: 0.35,
    maxZoom: 2.0,
    zoomStep: 0.15,
    getContentSize,
  });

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

      const z = zoomRef.current || 1;
      const cRect = container.getBoundingClientRect();
      setSvgSize({ w: container.offsetWidth, h: container.offsetHeight });

      const nextCurves: Curve[] = [];
      const rootRect = rootEl.getBoundingClientRect();
      const rootX = (rootRect.right - cRect.left) / z;
      const rootY = (rootRect.top + rootRect.height / 2 - cRect.top) / z;

      for (const f of features) {
        const fEl = featureRefs.current[f.name];
        if (!fEl) continue;
        const fRect = fEl.getBoundingClientRect();
        const fxIn = (fRect.left - cRect.left) / z;
        const fxOut = (fRect.right - cRect.left) / z;
        const fy = (fRect.top + fRect.height / 2 - cRect.top) / z;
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
          const sxIn = (sRect.left - cRect.left) / z;
          const sy = (sRect.top + sRect.height / 2 - cRect.top) / z;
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
  }, [features, subFeatures, byParent, selectedFeature, view, zoom, zoomRef]);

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

  const scaledW = svgSize.w > 0 ? Math.ceil(svgSize.w * zoom) : undefined;
  const scaledH = svgSize.h > 0 ? Math.ceil(svgSize.h * zoom) : undefined;

  return (
    <div className="relative h-full w-full overflow-hidden">
      <div
        ref={viewportRef}
        tabIndex={0}
        onMouseDown={onMouseDown}
        className={cn(
          "scrollbar-custom flex h-full w-full overflow-auto select-none focus:outline-none",
          dragging ? "cursor-grabbing" : "cursor-grab",
        )}
      >
        <div
          className="relative m-auto shrink-0"
          style={scaledW && scaledH ? { width: scaledW, height: scaledH } : undefined}
        >
          <div
            ref={canvasRef}
            style={{ transform: `scale(${zoom})`, transformOrigin: "0 0" }}
            className="relative flex w-max items-center gap-16 px-8 py-12 sm:px-12"
          >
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
                      <div className="flex items-start gap-2">
                        <span className="mt-0.5 flex size-5 shrink-0 items-center justify-center rounded bg-primary/10 font-mono text-[11px] font-semibold text-primary tabular-nums">
                          F{i + 1}
                        </span>
                        <span className="text-sm font-semibold leading-snug text-foreground">{f.name}</span>
                      </div>
                      {f.summary && <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">{f.summary}</p>}
                    </div>

                    <div className="flex w-84 shrink-0 flex-col gap-2">
                      {subs.map((s, j) => (
                        <div
                          key={`${s.name}-${j}`}
                          ref={(el) => {
                            subRefs.current[`${f.name}::${s.name}::${j}`] = el;
                          }}
                          className={cn(
                            "rounded-lg border bg-surface/75 px-3 py-2.5 transition-colors",
                            active ? "border-primary/45 bg-card" : "border-border",
                          )}
                        >
                          <div className="flex items-start gap-2">
                            <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-success" />
                            <span className="text-xs font-semibold leading-snug text-foreground">{s.name}</span>
                          </div>
                          {s.summary && <p className="mt-1 pl-3.5 text-[11px] leading-relaxed text-muted-foreground">{s.summary}</p>}
                        </div>
                      ))}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </div>

      {/* Floating Zoom & Shortcut Controls */}
      <div className="pointer-events-none absolute right-4 bottom-4 z-20 flex flex-col items-end gap-1.5">
        <div className="pointer-events-auto inline-flex items-center gap-1 rounded-xl border border-border bg-card/95 p-1 shadow-lg backdrop-blur-xs">
          <button
            type="button"
            onClick={() => applyZoom(zoom - zoomStep)}
            disabled={zoom <= minZoom}
            title={t.roadmap.zoomOut}
            aria-label={t.roadmap.zoomOut}
            className="flex size-7 cursor-pointer items-center justify-center rounded-lg font-mono text-sm font-semibold text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-40"
          >
            −
          </button>
          <button
            type="button"
            onClick={() => applyZoom(1)}
            title={t.roadmap.zoomReset}
            aria-label={t.roadmap.zoomReset}
            className="min-w-12 cursor-pointer rounded-lg px-2 py-1 text-center font-mono text-xs font-semibold text-foreground tabular-nums transition-colors hover:bg-accent"
          >
            {Math.round(zoom * 100)}%
          </button>
          <button
            type="button"
            onClick={() => applyZoom(zoom + zoomStep)}
            disabled={zoom >= maxZoom}
            title={t.roadmap.zoomIn}
            aria-label={t.roadmap.zoomIn}
            className="flex size-7 cursor-pointer items-center justify-center rounded-lg font-mono text-sm font-semibold text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-40"
          >
            +
          </button>
          <span className="mx-0.5 h-4 w-px bg-border" aria-hidden="true" />
          <button
            type="button"
            onClick={() => fitToView(1.15)}
            title={t.roadmap.zoomFit}
            aria-label={t.roadmap.zoomFit}
            className="cursor-pointer rounded-lg px-2 py-1 text-[11px] font-semibold text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            Fit
          </button>
        </div>
        <span className="hidden rounded-md border border-border/80 bg-card/90 px-2 py-0.5 text-[10px] text-muted-foreground shadow-xs sm:inline-block">
          {t.roadmap.graphShortcutsHint}
        </span>
      </div>
    </div>
  );
}
