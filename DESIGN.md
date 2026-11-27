---
name: KrafPRD
description: Open-source BYOM product specification and PRD studio in Bahasa Melayu and English
colors:
  primary: "#F6C90E"
  charcoal: "#303841"
  slate: "#3A4750"
  signal-yellow: "#F6C90E"
  background: "#EEEEEE"
  surface: "#E2E5E8"
  card: "#FFFFFF"
  foreground: "#303841"
  muted-foreground: "#46525D"
  border: "#D3D8DD"
  success: "#2B7A4B"
  warning: "#8A5600"
  destructive: "#B3261E"
typography:
  body:
    fontFamily: "Plus Jakarta Sans, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.6
  mono:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "0.84rem"
    fontWeight: 500
rounded:
  md: "8px"
  lg: "12px"
  xl: "16px"
---

# Design System: KrafPRD

## Overview

**Creative North Star: "The Charcoal Drafting Studio"**

KrafPRD pairs an Operate-mode planning workbench with a Read-mode PRD document canvas. Surfaces use soft grey studio paper in light mode and charcoal in dark mode, anchored by a four-stop palette (`#303841` Charcoal, `#3A4750` Slate, `#F6C90E` Signal Yellow, `#EEEEEE` Paper Grey). Yellow is reserved for primary actions and active state markers; text and borders stay charcoal/slate.

**Key Characteristics:**
- Layered surface hierarchy separating recessed rails (`surface`) from elevated cards (`card`) and canvas (`background`).
- Consistent 1.75px stroke SVG iconography across navigation, stack layers, and document actions.
- Drafting dot-grid blueprint graph connecting `PRD → Features → Sub-features` with slate connectors.

## Colors

### Primary
- **Signal Yellow** (`#F6C90E`, token `--cta`): Primary buttons, active step/language indicators, progress fill and selection. Always paired with Charcoal text (`--cta-on`). In dark mode it doubles as the accent for links and focus states.
- **Slate** (`#3A4750`, token `--accent` in light mode): Links, active outlines, icon emphasis and the blueprint root node.
- **Charcoal** (`#303841`): Light-mode typography, topbar brand mark, and dark-mode elevated surfaces.

### Neutral
- **Paper Grey** (`#EEEEEE`): Primary light canvas.
- **Drafting Wash** (`#E2E5E8`): Segmented wells, recessed rails, and Kanban columns.
- **Dark canvas** (`#22282F`) with Charcoal cards (`#303841`) in dark mode.

## Typography

**Body Font:** `Plus Jakarta Sans` with system-ui fallback across all UI chrome, headings, and prose.
**Mono Font:** `JetBrains Mono` strictly for model identifiers, API base URLs, version tags, feature codes, and Markdown code blocks.

## Layout

- Persistent sticky `TopBar` (`58px` min-height) housing brand mark, responsive wizard progress rail, active BYOM pill, `BM | EN` switcher, and theme toggle.
- PRD Read view constrains prose to `74ch` with a sticky section outline rail and collapsible AI revision chat rail.

## Elevation & Depth

Surfaces rely on crisp `1px` borders, tonal layering (`surface` vs `card`), and restrained elevation shadows on interactive cards, floating stepper docks, and overlays (`ByomDrawer`, `HistoryDrawer`, `TechCombobox`, `Toast`).

## Do's and Don'ts

### Do:
- **Do** keep all UI and generated prompts localized strictly to Bahasa Melayu (`ms`) and English (`en`).
- **Do** show the active BYOM model in the top bar across every screen and respect `prefers-reduced-motion`.

### Don't:
- **Don't** use raw Unicode emojis in place of the SVG icon system.
- **Don't** render eyebrow kickers, gradient text, or side-stripe borders on cards.
