---
name: Open Dock
description: Scalable glass desktop widgets and a separate control center.
colors:
  aurora-ink-1: "#FFFFFF"
  aurora-ink-2: "rgba(255,255,255,.88)"
  aurora-ink-3: "rgba(255,255,255,.62)"
  aurora-panel: "rgba(255,255,255,.10)"
  aurora-panel-2: "rgba(255,255,255,.17)"
  aurora-chip-bg: "rgba(255,255,255,.175)"
  aurora-accent: "#FFFFFF"
  aurora-accent-ink: "#09090B"
  aurora-warn: "#FFD27A"
  aurora-crit: "#FF9F8C"
  laerk-ink-1: "#2E2D2A"
  laerk-panel: "#EAE6DE"
  laerk-accent: "#F6B733"
  laerk-accent-2: "#FBD06A"
  grafit-ink-1: "#F4F5F6"
  grafit-panel: "rgba(255,255,255,.06)"
  grafit-accent: "#F4F5F6"
  grafit-accent-ink: "#0B0B0D"
  c-canvas: "rgba(0, 0, 0, 0.94)"
  c-surface-1: "#0B0B0D"
  c-surface-2: "#121216"
  c-ink-1: "#FFFFFF"
  c-ink-2: "#A6A6AE"
  c-cta-bg: "#FFFFFF"
  c-cta-ink: "#000000"
  c-cta-hover: "#E6E6EB"
  c-input-bg: "#050506"
  light-c-canvas: "rgba(246, 246, 248, 0.95)"
  light-c-surface-1: "#FFFFFF"
  light-c-ink-1: "#09090B"
  light-c-cta-bg: "#09090B"
  light-c-cta-ink: "#FFFFFF"
typography:
  display-xl:
    fontFamily: "Inter Tight Variable, Inter Variable, Segoe UI, sans-serif"
    fontSize: "calc(58 * var(--u))"
    lineHeight: 1
  display-l:
    fontSize: "calc(42 * var(--u))"
    lineHeight: 1
  display-m:
    fontSize: "calc(32 * var(--u))"
    lineHeight: 1
  display-s:
    fontSize: "calc(22 * var(--u))"
    letterSpacing: "-.03em"
    lineHeight: 1
  title:
    fontSize: "calc(15 * var(--u))"
    letterSpacing: "-.01em"
    lineHeight: 1.28
  body:
    fontSize: "calc(12.5 * var(--u))"
    lineHeight: 1.28
  value:
    fontSize: "calc(13.5 * var(--u))"
    lineHeight: 1.15
  cc-page-title:
    fontSize: "26px"
    fontWeight: 500
    lineHeight: 1.15
    letterSpacing: "-0.025em"
rounded:
  c-r-xs: "6px"
  c-r-s: "8px"
  c-r-m: "12px"
  c-r-l: "16px"
  od-chip: "999px"
spacing:
  g2: "calc(2 * var(--u))"
  g4: "calc(4 * var(--u))"
  g6: "calc(6 * var(--u))"
  g8: "calc(8 * var(--u))"
  g10: "calc(10 * var(--u))"
  g12: "calc(12 * var(--u))"
components:
  od-btn-primary:
    backgroundColor: "{colors.aurora-panel-2}"
    textColor: "{colors.aurora-ink-1}"
    rounded: "50%"
  od-chip:
    backgroundColor: "{colors.aurora-chip-bg}"
    textColor: "{colors.aurora-ink-1}"
    rounded: "{rounded.od-chip}"
    height: "calc(19 * var(--u))"
    padding: "0 calc(8 * var(--u))"
  cc-btn-primary:
    backgroundColor: "{colors.c-cta-bg}"
    textColor: "{colors.c-cta-ink}"
    height: "32px"
    padding: "0 13px"
    rounded: "{rounded.c-r-s}"
  cc-btn-primary-hover:
    backgroundColor: "{colors.c-cta-hover}"
  cc-card:
    backgroundColor: "{colors.c-surface-1}"
    padding: "16px"
    rounded: "{rounded.c-r-m}"
  cc-input:
    backgroundColor: "{colors.c-input-bg}"
    textColor: "{colors.c-ink-1}"
    height: "34px"
    padding: "0 11px"
    rounded: "{rounded.c-r-s}"
---

# Design System: Open Dock

## Overview

**Creative North Star: "Open Dock"**

[Plan 03](plan/03-design-system.md) defines the widget system and takes precedence over the [visual reference](design/reference.html). A single large reading sits on the wallpaper, framed by translucent material and two inset highlights. Secondary figures stay compact. [WidgetShell](src/widget/WidgetShell.tsx) supplies the common layers and geometry.

[Plan 05](plan/05-kontrolcenter.md) covers the desktop control center. Its current [CSS](src/control/control.css) uses independent light and dark palettes, where the plan describes an always-dark window. The frontmatter records implemented values, with Aurora for widget examples and the dark palette for control examples. The [landing site](landing/src/styles/site.css) has separate styles.

**Key Characteristics:**
- A scaled widget coordinate system and fixed CSS pixels in the control center.
- Tabular display numbers, small labels and clipped panels.
- Wallpaper visible through the widget, with contrast adjusted behind the content.

## Colors

[Shared theme CSS](src/shared/theme.css) loads three widget palettes. Theme classes live on the widget root, allowing side-by-side previews. WidgetShell can override `--accent` locally outside scene mode.

### Primary

- [Aurora](src/shared/theme/themes/aurora.css) uses white on a white gradient with alpha stops .20, .258, .252 and .232. The current accent ink, black scrim and neutral solid tint differ from the blue-black reference treatment.
- [Lærk](src/shared/theme/themes/laerk.css) uses `rgba(244,240,233,.94)`, dark ink and amber. Its primary icon buttons use accent-2.
- [Grafit](src/shared/theme/themes/grafit.css) blends `rgba(22,24,28,.50)` into `rgba(18,20,24,.60)`. The plan's mint accent and blue second pin have become near-white and `#A1A1AA` respectively.
- [ColorSwatches](src/control/components/ColorSwatches.tsx) extends the plan's preset-only choice with a native color picker. Its common swatches are blue `#5CA9FF`, green `#34D399`, yellow `#F6B733`, orange `#FB7A54` and red `#F25C69`. Lærk adds dark ink where the other themes add white. The automatic choice restores the theme accent.

### Neutral

Ink 1 carries readings, ink 2 supporting copy, ink 3 metadata and ink 4 the faintest details. Panel and panel-2 distinguish nested and emphasized controls. Track sits beneath progress. Warn and crit replace the normal bar fill.

[Control tokens](src/control/styles/tokens.css) use `--c-*` under `data-ui-theme`. The primary button inverts between white on a black window and dark ink on a light window. The Windows 10 window class uses the solid canvas. The public site uses `#08090B` behind `#F4F5F6` text.

## Typography

**Display** uses Inter Tight Variable. **UI** uses `Inter Variable, Segoe UI Variable Text, Segoe UI, system-ui, sans-serif` except in Lærk, which uses the tight face. **Mono** uses `JetBrains Mono, Cascadia Mono, ui-monospace, monospace`. [Fonts](src/shared/theme/fonts.css) load locally via Fontsource. [Base CSS](src/shared/theme/base.css) enables kern and cv11 and assigns tabular figures to display, value, micro and rolling numbers.

### Hierarchy

| Widget theme | Display weight and tracking | Label | Secondary value |
|---|---|---|---|
| Aurora | 500, −.045em | Inter 11.5u, 500, natural case | Inter 600 |
| Lærk | 300, −.045em | Mono 10u, 500, uppercase, .06em, `::` prefix | Mono 500, .02em |
| Grafit | 500, −.035em | Inter 10u, 600, uppercase, .08em | Inter 600 |

- The smallest display role has its own tracking. [Clock](src/widget/kinds/clock/Clock.tsx) uses display-s in a pill and display-l in the small square, where [clock CSS](src/widget/kinds/clock/clock.css) overrides the size to 40u.
- Title and title-s use 600, or 500 in Lærk. Title-s is 13u/1.28 with −.005em tracking. Meta is 11u/1.28 at 500, or 400 in Lærk. The plan specifies 450 for ordinary Aurora/Grafit body copy. The shared body class inherits its weight. The shared `.trunc` helper uses ellipsis where the plan describes a fade.
- Control pages use `cc-page-title` in Inter Tight. Numeric inputs use the mono stack. The landing site uses 16px/1.5 Inter for body text.

## Layout

[Geometry](src/shared/widgetGeometry.json) supplies these base units. [Shell CSS](src/widget/WidgetShell.css) sets `--u: calc(100vw / var(--base-w))`. The preview root sets 1u to 1px before external scaling. The shell positions content with vertical then horizontal padding.

| Size | Width × height | Padding Y / X | Soft / round / extra radii before multipliers |
|---|---|---|---|
| pill | 204 × 48 | 8 / 12 | 8 / 14 / 24 |
| s | 132 × 132 | 14 / 14 | 10 / 22 / 36 |
| m | 276 × 132 | 14 / 14 | 10 / 22 / 36 |
| l | 276 × 276 | 16 / 16 | 12 / 26 / 42 |

- [Control shell](src/control/styles/shell.css) pairs a 44px [TitleBar](src/control/components/TitleBar.tsx) with a 208px rail. Navigation rows are 34px high, 13px/500, with 10px gaps and 8px corners. Hover and active use surface-2. Active adds line and an inset highlight.
- [Gallery](src/control/routes/Gallery.tsx) uses [auto-fill columns](src/control/styles/gallery.css) with a 260px minimum and 14px gaps. The plan gives 300px and 16px. Cluster cards switch to two columns at 1260px and one at 760px.
- The landing wrapper caps at 1240px with `clamp(24px, 5vw, 112px)` gutters. Its base h1 uses Inter at 510, `clamp(50px, 6.5vw, 124px)`, 1.025 line height and −.052em tracking. The site button is 54px tall with 0 25px padding, reduced to 40px and 0 18px in the top navigation.

## Elevation & Depth

The HTML reference simulates the glass with backdrop blur. The app stacks the optional plate, scrim, ambient color, surface, hover veil, content, edge and editing controls. Aurora, Lærk and Grafit use blur bases 26, 14 and 24, and saturation 118%, 100% and 150%. The shell clamps glass strength to .6–1.4 and adjusts blur and surface opacity. Live backdrop retains a half-opacity plate, measured live glass hides it, tint uses surface-solid and scene mode hides the glass layers. [Decisions](DECISIONS.md) records the live glass changes.

**Shadow Vocabulary**

- The widget outline uses `inset 0 0 0 1px var(--edge), inset 0 1px 0 0 var(--edge-top)`. Aurora content has `0 1px 14px rgba(0,0,0,.24)` text shadow. The other themes omit it.
- Control cards use `inset 0 1px 0 rgba(255,255,255,0.06)` in dark mode and `0 1px 2px rgba(0,0,0,0.045), 0 0 0 1px rgba(0,0,0,0.015)` in light mode.
- The shell forms over 640ms, and [entry motion](src/shared/theme/motion.css) raises content over 600ms with [e-out](src/shared/theme/tokens.css), `cubic-bezier(.16,1,.3,1)`. The reference's final sheen layer is absent from WidgetShell. Reduced motion and motion-off suppress animations.

## Shapes

The geometry table differs from the reference's round pill/s/m/l bases of 24/28/28/32. The shell defaults to round. Clusters use 10/22/34. Lærk multiplies by .72. Supported squircle corners multiply the outer radius by 1.5 except for extra-round pills. Inner panels subtract horizontal padding from the pre-squircle radius with an 8u minimum. Live acrylic uses a fixed 8px round corner. The control window uses 8px and becomes square when maximized.

## Components

- **Widget actions and chips.** `.od-btn` is a 28u circle by default. Hover adds panel, press scales to .94 over 120ms, visible focus uses a 2u ink outline offset 2u, and disabled opacity is .36. Chips have a 4u gap and 10.5u/500 text, changing to 9.5u uppercase mono in Lærk. Bars are 2.5u high and scale from the left. Their update transition is 140ms where the plan gives 600ms.
- **Widget states.** [States](src/widget/components/States.tsx) supplies a skeleton, compact and full status layouts, an alert and stale microcopy. [Empty states](src/widget/components/states.css) center a 26u icon with 8u above the title. Edit mode reduces content to .94 scale and disables its pointer events. A 1.5px inset outline becomes 2px when selected.
- **Control buttons.** [Button](src/control/components/Button.tsx) defaults to secondary. [Controls CSS](src/control/styles/controls.css) uses surface-2, a line-2 border and surface-3 hover. Primary uses weight 600, secondary 500. Ghost starts transparent. Danger has dedicated fill, border and text. Small buttons are 26px high with 0 10px padding. Press scales to .98 and disabled opacity is .42.
- **Cards and filters.** [Card](src/control/components/Card.tsx) wraps settings rows in a bordered surface. Compact removes padding and clips contents. Gallery cards use 16px corners, zero outer padding and a stronger hover border. Filter chips are 24px high with 6px corners and 0 8px padding. Active uses surface-3.
- **Inputs.** [Input](src/control/components/Input.tsx) has a line-2 border that strengthens on hover and a 2px translucent white focus halo. Window keyboard focus uses a 2px control accent outline offset 2px. [Slider](src/control/components/Slider.tsx) uses a 3px track split at `--pct`, a 14px thumb and a value chip separated by 10px. The thumb scales to 1.1 on hover.
- **Notifications.** [Toast](src/control/components/Toast.tsx) announces status politely. [Overlay CSS](src/control/styles/overlays.css) gives it 38px height, 0 14px padding, 12px corners, 20px backdrop blur and the popover shadow.

## Do's and Don'ts

### Do:

- **Do** use the geometry and shared unit formulas for widget content. Keep changing numbers tabular and use the actual widget in previews.
- **Do** follow “Brug dansk som standard i kontrolcenter, widgets, bakke, beskeder og fejl. Formatér danske tal og datoer med da-DK.” [Settings](src/control/routes/Settings.tsx) exposes a language choice. The [locale loader](src/shared/i18n/index.ts) supports English and falls back to Danish while loading. [Landing copy](landing/src/shared/i18n/da.ts) is Danish.

### Don't:

- **Don't** add a widget drop shadow, brand logo or emoji. Missing measurements stay hidden or display “—”.
- **Don't** translate the release fragments in the Danish window. “Hvad er nyt viser engelske ændringsnoter i den danske brugerflade.” This is an explicit [project exception](AGENTS.md).
