import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import mermaid from "mermaid";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { cn } from "../lib/cn";
import { useI18n } from "../lib/i18n";
import { usePanZoom } from "../lib/use-pan-zoom";
import { CloseIcon, CopyIcon, DownloadIcon, MaximizeIcon } from "./Icons";

export function cleanPrdMarkdown(content: string) {
  let out = content.trimStart();
  if (/^```(?:markdown|md)?\s*\n/i.test(out)) {
    out = out.replace(/^```(?:markdown|md)?\s*\n/i, "");
    out = out.replace(/\n```\s*$/, "");
  }
  return out.replace(/<!--[\s\S]*?-->\s*/g, "");
}

function currentMermaidTheme(): "dark" | "default" {
  if (typeof document === "undefined") return "default";
  return document.documentElement.dataset.theme === "dark" ? "dark" : "default";
}

function detectDiagramLabel(code: string): string {
  const firstLine = code.trim().split(/\r?\n/)[0]?.trim().toLowerCase() ?? "";
  if (/^(flowchart|graph)\b/.test(firstLine)) return "Flowchart";
  if (/^sequencediagram\b/.test(firstLine)) return "Sequence";
  if (/^erdiagram\b/.test(firstLine)) return "ER Diagram";
  if (/^statediagram/.test(firstLine)) return "State";
  if (/^classdiagram/.test(firstLine)) return "Class";
  if (/^gantt\b/.test(firstLine)) return "Gantt";
  return "Mermaid";
}

function downloadSvgMarkup(svg: string, name: string) {
  const blob = new Blob([svg], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}.svg`;
  a.click();
  URL.revokeObjectURL(url);
}

/** Measures the SVG's natural intrinsic dimensions and enforces crisp unscaled layout size. */
function normalizeSvgElement(container: HTMLElement | null): { width: number; height: number } {
  const svgEl = container?.querySelector("svg");
  if (!svgEl) return { width: 0, height: 0 };

  svgEl.style.maxWidth = "none";
  svgEl.style.display = "block";

  let w = 0;
  let h = 0;
  const vb = svgEl.viewBox?.baseVal;
  if (vb && vb.width > 0 && vb.height > 0) {
    w = vb.width;
    h = vb.height;
  } else {
    const attrW = parseFloat(svgEl.getAttribute("width") || "0");
    const attrH = parseFloat(svgEl.getAttribute("height") || "0");
    if (attrW > 0 && attrH > 0) {
      w = attrW;
      h = attrH;
    } else {
      const rect = svgEl.getBoundingClientRect();
      w = rect.width;
      h = rect.height;
    }
  }

  if (w > 0 && h > 0) {
    svgEl.style.width = `${w}px`;
    svgEl.style.height = `${h}px`;
  }
  return { width: w + 32, height: h + 32 };
}

function MermaidViewport({
  svg,
  fullscreen,
  onOpenFullscreen,
  onCloseFullscreen,
}: {
  svg: string;
  fullscreen: boolean;
  onOpenFullscreen?: () => void;
  onCloseFullscreen?: () => void;
}) {
  const canvasRef = useRef<HTMLDivElement>(null);
  const [baseSize, setBaseSize] = useState({ width: 0, height: 0 });
  const autoFittedRef = useRef(false);

  const getContentSize = useCallback(
    () => ({
      width: canvasRef.current?.offsetWidth || baseSize.width,
      height: canvasRef.current?.offsetHeight || baseSize.height,
    }),
    [baseSize.width, baseSize.height],
  );

  const {
    viewportRef,
    zoom,
    minZoom,
    maxZoom,
    zoomStep,
    dragging,
    applyZoom,
    fitToView,
    onMouseDown,
    onKeyDown,
  } = usePanZoom({
    enabled: true,
    listenWindowKeys: fullscreen,
    minZoom: 0.35,
    maxZoom: 3.0,
    zoomStep: 0.2,
    getContentSize,
    onEscape: fullscreen ? onCloseFullscreen : undefined,
  });

  useLayoutEffect(() => {
    const measured = normalizeSvgElement(canvasRef.current);
    if (measured.width > 0 && measured.height > 0) {
      setBaseSize(measured);
    }
  }, [svg]);

  // In fullscreen, auto-fit once on open so large diagrams fill the viewport cleanly
  useEffect(() => {
    if (!fullscreen) {
      autoFittedRef.current = false;
      return;
    }
    if (autoFittedRef.current || baseSize.width <= 0) return;
    autoFittedRef.current = true;
    const raf = requestAnimationFrame(() => fitToView(1.5));
    return () => cancelAnimationFrame(raf);
  }, [fullscreen, baseSize.width, fitToView]);

  const { t } = useI18n();
  const scaledW = baseSize.width > 0 ? Math.ceil(baseSize.width * zoom) : undefined;
  const scaledH = baseSize.height > 0 ? Math.ceil(baseSize.height * zoom) : undefined;

  return (
    <div className={cn("relative w-full overflow-hidden", fullscreen ? "flex-1" : "h-[360px] sm:h-[420px]")}>
      <div
        ref={viewportRef}
        tabIndex={0}
        onMouseDown={onMouseDown}
        onKeyDown={onKeyDown}
        onDoubleClick={() => {
          if (!fullscreen) onOpenFullscreen?.();
        }}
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
            className="mermaid-wrap inline-block p-4"
            dangerouslySetInnerHTML={{ __html: svg }}
          />
        </div>
      </div>

      {/* Floating Zoom HUD */}
      <div className="pointer-events-none absolute right-3 bottom-3 z-20 flex flex-col items-end gap-1">
        <div className="pointer-events-auto inline-flex items-center gap-0.5 rounded-xl border border-border bg-card/95 p-1 shadow-md backdrop-blur-xs">
          <button
            type="button"
            onClick={() => applyZoom(zoom - zoomStep)}
            disabled={zoom <= minZoom}
            title={t.roadmap.zoomOut}
            aria-label={t.roadmap.zoomOut}
            className="flex size-6.5 cursor-pointer items-center justify-center rounded-lg font-mono text-xs font-semibold text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-40"
          >
            −
          </button>
          <button
            type="button"
            onClick={() => applyZoom(1)}
            title={t.roadmap.zoomReset}
            aria-label={t.roadmap.zoomReset}
            className="min-w-11 cursor-pointer rounded-lg px-1.5 py-0.5 text-center font-mono text-[11px] font-semibold text-foreground tabular-nums transition-colors hover:bg-accent"
          >
            {Math.round(zoom * 100)}%
          </button>
          <button
            type="button"
            onClick={() => applyZoom(zoom + zoomStep)}
            disabled={zoom >= maxZoom}
            title={t.roadmap.zoomIn}
            aria-label={t.roadmap.zoomIn}
            className="flex size-6.5 cursor-pointer items-center justify-center rounded-lg font-mono text-xs font-semibold text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-40"
          >
            +
          </button>
          <span className="mx-0.5 h-3.5 w-px bg-border" aria-hidden="true" />
          <button
            type="button"
            onClick={() => fitToView(fullscreen ? 1.5 : 1.0)}
            title={t.roadmap.zoomFit}
            aria-label={t.roadmap.zoomFit}
            className="cursor-pointer rounded-lg px-1.5 py-0.5 text-[11px] font-semibold text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            Fit
          </button>
        </div>
        {fullscreen && (
          <span className="hidden rounded-md border border-border/80 bg-card/90 px-2 py-0.5 text-[10px] text-muted-foreground shadow-xs sm:inline-block">
            {t.prd.mermaidShortcutsHint}
          </span>
        )}
      </div>
    </div>
  );
}

function MermaidBlock({ code }: { code: string }) {
  const { t } = useI18n();
  const uid = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const [svg, setSvg] = useState<string | null>(null);
  const [showCode, setShowCode] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [theme, setTheme] = useState<"dark" | "default">(currentMermaidTheme);

  const label = useMemo(() => detectDiagramLabel(code), [code]);

  useEffect(() => {
    if (typeof MutationObserver === "undefined") return;
    const observer = new MutationObserver(() => setTheme(currentMermaidTheme()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    let cancelled = false;
    const trimmed = code.trim();
    if (!trimmed) {
      setSvg(null);
      return;
    }

    const timer = setTimeout(async () => {
      try {
        mermaid.initialize({
          startOnLoad: false,
          theme,
          securityLevel: "strict",
          fontFamily: "Figtree, ui-sans-serif, system-ui, sans-serif",
        });
        const renderId = `sk-mermaid-${uid}-${Date.now()}`;
        const { svg: rendered } = await mermaid.render(renderId, trimmed);
        if (!cancelled) setSvg(rendered);
      } catch {
        // Keep previous valid SVG or show clean code fallback during streaming/invalid input.
        if (!cancelled) setSvg((prev) => prev);
      }
    }, 180);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [code, theme, uid]);

  const copySource = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      /* ignore */
    }
  };

  const closeFullscreen = useCallback(() => setFullscreen(false), []);

  useEffect(() => {
    if (!fullscreen || !showCode) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        closeFullscreen();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [fullscreen, showCode, closeFullscreen]);

  const toolbarActions = (inModal: boolean) => (
    <div className="flex flex-wrap items-center gap-1.5">
      {svg && (
        <button
          type="button"
          onClick={() => setShowCode((s) => !s)}
          className={cn(
            "cursor-pointer rounded-md border border-border px-2 py-0.5 text-[11px] font-medium transition-colors",
            showCode ? "border-primary/40 bg-primary/10 text-primary" : "bg-card text-muted-foreground hover:text-foreground",
          )}
        >
          {showCode ? t.prd.mermaidDiagram : t.prd.mermaidCode}
        </button>
      )}
      {svg && (
        <button
          type="button"
          onClick={() => downloadSvgMarkup(svg, `speckraf-${label}`)}
          title={`Download ${t.prd.mermaidDownloadSvg}`}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-card px-2 py-0.5 text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground"
        >
          <DownloadIcon className="size-3" />
          <span>{t.prd.mermaidDownloadSvg}</span>
        </button>
      )}
      <button
        type="button"
        onClick={copySource}
        className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-card px-2 py-0.5 text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground"
      >
        <CopyIcon className="size-3" />
        <span>{copied ? t.prd.mermaidCopied : t.prd.mermaidCopy}</span>
      </button>
      {svg && !inModal && (
        <button
          type="button"
          onClick={() => {
            setShowCode(false);
            setFullscreen(true);
          }}
          title={t.prd.mermaidFullscreen}
          aria-label={t.prd.mermaidFullscreen}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-card px-2 py-0.5 text-[11px] font-medium text-foreground transition-colors hover:border-primary/40 hover:text-primary"
        >
          <MaximizeIcon className="size-3" />
          <span className="hidden sm:inline">{t.prd.mermaidFullscreen}</span>
        </button>
      )}
      {inModal && (
        <button
          type="button"
          onClick={closeFullscreen}
          title={t.prd.mermaidCloseEsc}
          aria-label={t.prd.mermaidCloseEsc}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-card px-2.5 py-0.5 text-[11px] font-semibold text-foreground transition-colors hover:border-destructive/40 hover:text-destructive"
        >
          <CloseIcon className="size-3" />
          <span>{t.prd.mermaidCloseEsc}</span>
        </button>
      )}
    </div>
  );

  return (
    <>
      <div className="my-4 overflow-hidden rounded-xl border border-border bg-card">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-surface/75 px-3.5 py-2">
          <div className="flex items-center gap-2">
            <span className="size-2 rounded-full bg-primary" />
            <span className="font-mono text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
              {label} · Mermaid
            </span>
          </div>
          {toolbarActions(false)}
        </div>

        {svg && !showCode ? (
          <MermaidViewport
            svg={svg}
            fullscreen={false}
            onOpenFullscreen={() => setFullscreen(true)}
          />
        ) : (
          <pre className="m-0! rounded-none! border-0!">
            <code>{code}</code>
          </pre>
        )}
      </div>

      {fullscreen &&
        svg &&
        createPortal(
          <div
            role="dialog"
            aria-modal="true"
            aria-label={`${label} Mermaid Diagram`}
            className="fixed inset-0 z-50 flex flex-col bg-background/95 backdrop-blur-xs"
            onClick={(e) => {
              if (e.target === e.currentTarget) closeFullscreen();
            }}
          >
            <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-border bg-surface px-4 py-2.5 sm:px-6">
              <div className="flex items-center gap-2.5">
                <span className="size-2.5 rounded-full bg-primary" />
                <span className="font-mono text-xs font-semibold uppercase tracking-wide text-foreground">
                  {label} · Mermaid
                </span>
              </div>
              {toolbarActions(true)}
            </div>

            {showCode ? (
              <div className="scrollbar-custom flex-1 overflow-auto p-6">
                <pre className="mx-auto max-w-4xl rounded-xl border border-border bg-card p-5 font-mono text-sm leading-relaxed text-foreground">
                  <code>{code}</code>
                </pre>
              </div>
            ) : (
              <MermaidViewport
                svg={svg}
                fullscreen={true}
                onCloseFullscreen={closeFullscreen}
              />
            )}
          </div>,
          document.body,
        )}
    </>
  );
}

/** Renders PRD markdown with GFM tables/lists, interactive zoomable/fullscreen Mermaid diagrams, responsive table wrappers, and `.prose-prd` styles. */
export function Markdown({ content, className }: { content: string; className?: string }) {
  return (
    <div className={className ?? "prose-prd"}>
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          table: ({ children }) => (
            <div className="table-wrap">
              <table>{children}</table>
            </div>
          ),
          code: ({ className: codeClass, children, ...props }) => {
            const match = /language-([^\s]+)/.exec(codeClass || "");
            const raw = String(children ?? "").replace(/\n$/, "");
            if (match?.[1]?.toLowerCase() === "mermaid") {
              return <MermaidBlock code={raw} />;
            }
            return (
              <code className={codeClass} {...props}>
                {children}
              </code>
            );
          },
          pre: ({ children }) => {
            // Avoid wrapping custom MermaidBlock card inside an extra dark <pre> shell
            if (
              children &&
              typeof children === "object" &&
              "props" in children &&
              typeof (children as any).props?.className === "string" &&
              /language-mermaid\b/i.test((children as any).props.className)
            ) {
              return <>{children}</>;
            }
            return <pre>{children}</pre>;
          },
        }}
      >
        {cleanPrdMarkdown(content)}
      </ReactMarkdown>
    </div>
  );
}
