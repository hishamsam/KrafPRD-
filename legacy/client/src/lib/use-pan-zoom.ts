import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent } from "react";

export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

export interface UsePanZoomOptions {
  enabled: boolean;
  listenWindowKeys?: boolean;
  minZoom?: number;
  maxZoom?: number;
  zoomStep?: number;
  getContentSize: () => { width: number; height: number };
  onEscape?: () => void;
}

/**
 * Reusable cursor-anchored zoom, drag-to-pan, wheel zoom, and keyboard shortcut controller
 * shared by FeatureGraph and Mermaid diagram viewers.
 */
export function usePanZoom({
  enabled,
  listenWindowKeys = true,
  minZoom = 0.35,
  maxZoom = 2.5,
  zoomStep = 0.15,
  getContentSize,
  onEscape,
}: UsePanZoomOptions) {
  const [zoom, setZoom] = useState(1);
  const [dragging, setDragging] = useState(false);

  const viewportRef = useRef<HTMLDivElement>(null);
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  const pendingScrollRef = useRef<{ left: number; top: number } | null>(null);
  const dragRef = useRef({ active: false, startX: 0, startY: 0, scrollLeft: 0, scrollTop: 0 });

  const clamp = useCallback(
    (z: number) => Math.min(maxZoom, Math.max(minZoom, Math.round(z * 100) / 100)),
    [minZoom, maxZoom],
  );

  const applyZoom = useCallback(
    (nextRaw: number, anchorClientX?: number, anchorClientY?: number) => {
      const nextZoom = clamp(nextRaw);
      const prevZoom = zoomRef.current;
      if (nextZoom === prevZoom) return;

      const vp = viewportRef.current;
      if (vp) {
        const rect = vp.getBoundingClientRect();
        const ox = anchorClientX !== undefined ? anchorClientX - rect.left : vp.clientWidth / 2;
        const oy = anchorClientY !== undefined ? anchorClientY - rect.top : vp.clientHeight / 2;
        const worldX = (vp.scrollLeft + ox) / prevZoom;
        const worldY = (vp.scrollTop + oy) / prevZoom;
        pendingScrollRef.current = {
          left: Math.max(0, worldX * nextZoom - ox),
          top: Math.max(0, worldY * nextZoom - oy),
        };
      }
      setZoom(nextZoom);
    },
    [clamp],
  );

  const fitToView = useCallback(
    (maxFitZoom = 1.25) => {
      const vp = viewportRef.current;
      if (!vp) return;
      const { width, height } = getContentSize();
      if (!width || !height) return;
      const scaleX = (vp.clientWidth - 24) / width;
      const scaleY = (vp.clientHeight - 24) / height;
      const nextZoom = clamp(Math.min(scaleX, scaleY, maxFitZoom));
      pendingScrollRef.current = { left: 0, top: 0 };
      setZoom(nextZoom);
    },
    [clamp, getContentSize],
  );

  useLayoutEffect(() => {
    if (pendingScrollRef.current && viewportRef.current) {
      viewportRef.current.scrollLeft = pendingScrollRef.current.left;
      viewportRef.current.scrollTop = pendingScrollRef.current.top;
      pendingScrollRef.current = null;
    }
  }, [zoom]);

  const handleKeyEvent = useCallback(
    (e: KeyboardEvent | ReactKeyboardEvent) => {
      if (!enabled || isEditableTarget(e.target)) return;
      const vp = viewportRef.current;
      if (!vp) return;

      if (e.key === "Escape" && onEscape) {
        e.preventDefault();
        e.stopPropagation();
        onEscape();
        return;
      }
      if (e.key === "=" || e.key === "+" || ((e.ctrlKey || e.metaKey) && (e.key === "=" || e.key === "+"))) {
        e.preventDefault();
        applyZoom(zoomRef.current + zoomStep);
        return;
      }
      if (e.key === "-" || e.key === "_" || ((e.ctrlKey || e.metaKey) && e.key === "-")) {
        e.preventDefault();
        applyZoom(zoomRef.current - zoomStep);
        return;
      }
      if (e.key === "0" || ((e.ctrlKey || e.metaKey) && e.key === "0")) {
        e.preventDefault();
        applyZoom(1);
        return;
      }
      if (!e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "f" || e.key === "F")) {
        e.preventDefault();
        fitToView();
        return;
      }
      if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.startsWith("Arrow")) {
        const step = e.shiftKey ? 240 : 100;
        if (e.key === "ArrowUp") {
          e.preventDefault();
          vp.scrollBy({ top: -step, behavior: "auto" });
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          vp.scrollBy({ top: step, behavior: "auto" });
        } else if (e.key === "ArrowLeft") {
          e.preventDefault();
          vp.scrollBy({ left: -step, behavior: "auto" });
        } else if (e.key === "ArrowRight") {
          e.preventDefault();
          vp.scrollBy({ left: step, behavior: "auto" });
        }
      }
    },
    [enabled, onEscape, applyZoom, zoomStep, fitToView],
  );

  // Ctrl/Cmd/Alt + Wheel zoom, Shift + Wheel horizontal scroll
  useEffect(() => {
    if (!enabled) return;
    const vp = viewportRef.current;
    if (!vp) return;

    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) {
        e.preventDefault();
        const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1;
        applyZoom(zoomRef.current * factor, e.clientX, e.clientY);
        return;
      }
      if (e.shiftKey && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        e.preventDefault();
        vp.scrollLeft += e.deltaY;
      }
    };

    vp.addEventListener("wheel", onWheel, { passive: false });
    return () => vp.removeEventListener("wheel", onWheel);
  }, [enabled, applyZoom]);

  useEffect(() => {
    if (!enabled || !listenWindowKeys) return;
    window.addEventListener("keydown", handleKeyEvent);
    return () => window.removeEventListener("keydown", handleKeyEvent);
  }, [enabled, listenWindowKeys, handleKeyEvent]);

  useEffect(() => {
    if (!enabled) return;
    const onMouseMove = (e: MouseEvent) => {
      if (!dragRef.current.active || !viewportRef.current) return;
      const dx = e.clientX - dragRef.current.startX;
      const dy = e.clientY - dragRef.current.startY;
      viewportRef.current.scrollLeft = dragRef.current.scrollLeft - dx;
      viewportRef.current.scrollTop = dragRef.current.scrollTop - dy;
    };
    const onMouseUp = () => {
      if (!dragRef.current.active) return;
      dragRef.current.active = false;
      setDragging(false);
    };
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [enabled]);

  const onMouseDown = useCallback((e: ReactMouseEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !viewportRef.current) return;
    dragRef.current = {
      active: true,
      startX: e.clientX,
      startY: e.clientY,
      scrollLeft: viewportRef.current.scrollLeft,
      scrollTop: viewportRef.current.scrollTop,
    };
    setDragging(true);
  }, []);

  const onKeyDown = useCallback(
    (e: ReactKeyboardEvent<HTMLDivElement>) => {
      if (!listenWindowKeys) handleKeyEvent(e);
    },
    [listenWindowKeys, handleKeyEvent],
  );

  return {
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
    onKeyDown,
  };
}
