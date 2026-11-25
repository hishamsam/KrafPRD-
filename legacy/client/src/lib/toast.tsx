import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";
import { AlertIcon, CheckIcon, CloseIcon } from "../components/Icons";
import { cn } from "./cn";

type Toast = { id: number; kind: "success" | "error" | "info"; message: string; description?: string };
type ToastInput = Omit<Toast, "id">;

const ToastContext = createContext<{ push: (t: ToastInput) => void } | null>(null);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);

  const push = useCallback((t: ToastInput) => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { ...t, id }]);
    setTimeout(() => setToasts((prev) => prev.filter((x) => x.id !== id)), 4400);
  }, []);

  const dismiss = (id: number) => setToasts((prev) => prev.filter((x) => x.id !== id));

  const value = useMemo(() => ({ push }), [push]);

  return (
    <ToastContext.Provider value={value}>
      {children}
      <div className="fixed bottom-5 right-5 z-50 flex w-84 max-w-[calc(100vw-2.5rem)] flex-col gap-2">
        {toasts.map((t) => (
          <div
            key={t.id}
            role="status"
            className={cn(
              "flex items-start gap-2.5 rounded-xl border bg-card p-3.5 shadow-lg",
              t.kind === "error" ? "border-destructive/40" : t.kind === "success" ? "border-success/40" : "border-border",
            )}
          >
            <span
              className={cn(
                "mt-0.5 shrink-0",
                t.kind === "error" ? "text-destructive" : t.kind === "success" ? "text-success" : "text-primary",
              )}
            >
              {t.kind === "error" ? <AlertIcon className="size-4" /> : <CheckIcon className="size-4" />}
            </span>
            <div className="min-w-0 flex-1">
              <p className="text-sm font-medium text-foreground">{t.message}</p>
              {t.description && <p className="mt-0.5 text-xs text-muted-foreground">{t.description}</p>}
            </div>
            <button
              type="button"
              onClick={() => dismiss(t.id)}
              className="cursor-pointer text-muted-foreground hover:text-foreground"
              aria-label="Dismiss"
            >
              <CloseIcon className="size-3.5" />
            </button>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast() {
  const ctx = useContext(ToastContext);
  if (!ctx) throw new Error("useToast must be used within ToastProvider");
  return useMemo(
    () => ({
      success: (message: string, description?: string) => ctx.push({ kind: "success", message, description }),
      error: (message: string, description?: string) => ctx.push({ kind: "error", message, description }),
      info: (message: string, description?: string) => ctx.push({ kind: "info", message, description }),
    }),
    [ctx],
  );
}
