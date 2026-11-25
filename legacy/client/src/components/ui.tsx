import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Link } from "react-router-dom";
import { cn } from "../lib/cn";
import { SpecKrafMark } from "./Icons";

type Variant = "primary" | "outline" | "ghost" | "secondary" | "destructive";
type Size = "sm" | "md" | "lg" | "icon";

const variants: Record<Variant, string> = {
  primary: "bg-primary text-primary-foreground hover:brightness-110 active:scale-[0.98]",
  outline: "border border-border bg-card text-foreground hover:bg-accent active:scale-[0.98]",
  ghost: "text-muted-foreground hover:bg-accent hover:text-foreground active:scale-[0.98]",
  secondary: "bg-accent text-accent-foreground hover:brightness-95 active:scale-[0.98]",
  destructive: "bg-destructive text-white hover:brightness-110 active:scale-[0.98]",
};

const sizes: Record<Size, string> = {
  sm: "h-8 px-3 text-xs rounded-lg",
  md: "h-9.5 px-4 text-sm rounded-lg",
  lg: "h-11 px-5 text-sm rounded-xl",
  icon: "size-9 rounded-lg",
};

export function Button({
  variant = "primary",
  size = "md",
  className,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; size?: Size }) {
  return (
    <button
      {...props}
      className={cn(
        "inline-flex cursor-pointer items-center justify-center gap-2 font-medium transition-[background-color,color,border-color,transform,filter] duration-150",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50 focus-visible:ring-offset-1 focus-visible:ring-offset-background",
        "disabled:pointer-events-none disabled:opacity-45",
        variants[variant],
        sizes[size],
        className,
      )}
    />
  );
}

export function Spinner({ className }: { className?: string }) {
  return (
    <svg className={cn("size-4 animate-spin", className)} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <circle cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="3" className="opacity-20" />
      <path d="M22 12a10 10 0 0 1-10 10" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
    </svg>
  );
}

export function Logo({ size = "md", showBadge = false }: { size?: "sm" | "md" | "lg"; showBadge?: boolean }) {
  const textCls = size === "lg" ? "text-lg" : size === "sm" ? "text-sm" : "text-base";
  const markCls = size === "lg" ? "size-7" : size === "sm" ? "size-5" : "size-6";
  return (
    <Link to="/" className="inline-flex shrink-0 items-center gap-2.5 whitespace-nowrap rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50">
      <SpecKrafMark className={markCls} />
      <span className={cn("font-bold tracking-tight text-foreground", textCls)}>
        Spec<span className="text-primary">Kraf</span>
      </span>
      {showBadge && (
        <span className="hidden rounded-md border border-border bg-surface px-1.5 py-0.5 font-mono text-[10px] font-medium text-muted-foreground sm:inline-block">
          MIT
        </span>
      )}
    </Link>
  );
}

export function Card({ children, className }: { children: ReactNode; className?: string }) {
  return <div className={cn("rounded-xl border border-border bg-card p-5", className)}>{children}</div>;
}
