---
name: KrafPRD
description: Open-source BYOM product specification and PRD studio in Bahasa Melayu and English
colors:
  paper-light: "oklch(96% 0.009 82)"
  plate-light: "oklch(99.5% 0.003 82)"
  ink-light: "oklch(16% 0.006 60)"
  accent-light: "oklch(53% 0.15 38)"
  paper-dark: "oklch(14% 0.005 60)"
  plate-dark: "oklch(19.5% 0.006 60)"
  ink-dark: "oklch(96% 0.01 80)"
  accent-dark: "oklch(68% 0.14 40)"
typography:
  display:
    fontFamily: "Syne, ui-sans-serif, sans-serif"
    fontWeight: 700
    letterSpacing: "-0.025em"
    lineHeight: 1.05
  body:
    fontFamily: "Onest, ui-sans-serif, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.55
  mono:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "0.75rem"
    fontWeight: 500
rounded:
  card: "0px"
  pill: "0px"
---

# Design System: KrafPRD (Hallmark · Terrazzo)

## Overview

KrafPRD uses the **Terrazzo** design system (`modern-minimal`, `app` scope) dealt via Hallmark: an architectural specification workbench built around warm stone paper (`Off-white` light mode) and deep obsidian stone (`Black` dark mode), crisp `0px` radii, `2px` ink rules, hard offset shadows (`10px 10px 0`), and a single rust signal (`--color-accent`) reserved for active steps, selected states, codes, and focus rings.

## Tokens

All colours, typography, spacing (`--space-3xs` through `--space-4xl`), z-index layers, durations (`--dur-micro`, `--dur-short`, `--dur-long`), and easings live in `crates/app/assets/tokens.css` and `crates/app/assets/base.css`. No colour literal or `font-family` declaration appears outside the token files.

### Light Mode (Terrazzo Off-white)
- `--color-paper`: `oklch(96% 0.009 82)`
- `--color-paper-2`: `oklch(92% 0.012 82)`
- `--color-paper-3`: `oklch(87.5% 0.014 80)`
- `--color-plate`: `oklch(99.5% 0.003 82)`
- `--color-ink`: `oklch(16% 0.006 60)`
- `--color-accent`: `oklch(53% 0.15 38)` (rust)

### Dark Mode (Terrazzo Black)
- `--color-paper`: `oklch(14% 0.005 60)`
- `--color-paper-2`: `oklch(18% 0.006 60)`
- `--color-paper-3`: `oklch(22.5% 0.007 60)`
- `--color-plate`: `oklch(19.5% 0.006 60)`
- `--color-ink`: `oklch(96% 0.01 80)`
- `--color-accent`: `oklch(68% 0.14 40)` (lifted rust)

## Typography

- **Display:** `Syne` 700, `-0.025em` tracking, sentence case, `text-wrap: balance`.
- **Body & UI Labels:** `Onest` 400 and 500, `1rem` base (`16px`), sentence case, untracked.
- **Codes & Measures:** `JetBrains Mono` 500 strictly for step codes (`01`..`06`), feature codes (`F1`..`Fn`), model IDs, CLI commands, tabular counts, and Markdown code blocks. Never used on general UI labels or badges.

## Surfaces & Controls

- **Radius:** `0px` everywhere (`--radius-card: 0px`, `--radius-pill: 0px`).
- **Primary CTA:** Ink-filled `.btn.primary` (`--color-ink` fill with `--color-paper` text).
- **Secondary / Ghost:** Outlined (`2px solid var(--color-ink)` or `1px solid var(--color-rule)`), transparent background.
- **Active Tabs & Switches:** `--color-plate` fill with a `2px` `--color-accent` bottom inset rule.
- **Inputs & Focus:** Constant `1px solid var(--color-muted)` border; `:focus-visible` uses an instant `2px solid var(--color-focus)` outline (`outline-offset: -3px` inside fields).
- **Accessibility & Motion:** Every animated transition uses `--dur-micro` / `--dur-short` on `background-color`, `color`, `border-color`, `transform`, or `opacity`, with `prefers-reduced-motion: reduce` fallback and `overflow-x: clip` on `html, body`.
