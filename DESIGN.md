---
name: SpecKraf
description: Open-source BYOM product specification and PRD studio in Bahasa Melayu and English
colors:
  primary: "oklch(0.48 0.18 258)"
  background: "oklch(0.982 0.004 85)"
  surface: "oklch(0.956 0.008 245)"
  card: "oklch(1 0 0)"
  foreground: "oklch(0.2 0.02 255)"
  muted-foreground: "oklch(0.46 0.02 255)"
  border: "oklch(0.89 0.012 250)"
  success: "oklch(0.52 0.15 158)"
  warning: "oklch(0.64 0.16 70)"
  destructive: "oklch(0.54 0.21 25)"
typography:
  body:
    fontFamily: "Figtree, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.7
  mono:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "0.85rem"
    fontWeight: 500
rounded:
  md: "8px"
  lg: "12px"
  xl: "16px"
---

# Design System: SpecKraf

## Overview

**Creative North Star: "The Drafting Desk"**

SpecKraf pairs an Operate-mode planning workbench with a Read-mode PRD document canvas. Surfaces use mineral alabaster paper in light mode and obsidian slate in dark mode, anchored by a single Cobalt Blueprint accent reserved for active progress, primary actions, and focused controls.

**Key Characteristics:**
- Two-layer neutral hierarchy separating workspace chrome (`surface`) from content cards (`card`) and canvas (`background`).
- Consistent 1.75px stroke SVG iconography across navigation, stack layers, and document actions.
- Authored SVG Bezier blueprint graph connecting `PRD → Features → Sub-features` with synchronized hover highlighting.

## Colors

### Primary
- **Cobalt Blueprint** (`oklch(0.48 0.18 258)` light / `oklch(0.64 0.17 256)` dark): Primary actions, active language/step indicators, and active blueprint connectors.

### Neutral
- **Alabaster Paper** (`oklch(0.982 0.004 85)`): Primary light canvas.
- **Drafting Rail** (`oklch(0.956 0.008 245)`): Top bars, drawers, and secondary panels.
- **Obsidian Ink** (`oklch(0.2 0.02 255)`): Primary text with high readability.

### Named Rules
**The Rare Accent Rule.** Primary Cobalt appears only on primary actions, active step markers, and selected states—never as decorative fills.

## Typography

**Body Font:** `Figtree` with system-ui fallback across all UI chrome, headings, and prose.
**Mono Font:** `JetBrains Mono` strictly for model identifiers, API base URLs, version tags, and Markdown code blocks.

## Layout

- Persistent sticky `TopBar` (`56px` height) housing brand mark, wizard progress rail, active BYOM pill, `BM | EN` switcher, and theme toggle.
- PRD Read view constrains prose to `72ch` with an optional section outline rail at `xl` viewports.

## Elevation & Depth

Surfaces rely on crisp `1px` borders and subtle tonal layering (`surface` vs `card`) at rest. Shadows are reserved exclusively for floating overlays (`ByomDrawer`, `PlansHistory`, `TechCombobox` dropdown, and `Toast`).

## Do's and Don'ts

### Do:
- **Do** keep all UI and generated prompts localized strictly to Bahasa Melayu (`ms`) and English (`en`).
- **Do** show the active BYOM model in the top bar across every screen.

### Don't:
- **Don't** use raw Unicode emojis in place of the SVG icon system.
- **Don't** render eyebrow kickers, gradient text, or side-stripe borders on cards.
