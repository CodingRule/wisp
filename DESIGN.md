---
name: Wisp
description: "A whole browser on one floppy: the website drawn as a single 3.5-inch disk."
colors:
  cobalt: "#1d3fd0"
  cobalt-deep: "#152fa3"
  cobalt-ink: "#0c1c66"
  cobalt-tint: "#c9d4ff"
  paper: "#ffffff"
  rule: "#a9bcff"
  ink: "#12131a"
  ink-soft: "#3a3f55"
  ink-on-steel: "#2a2d36"
  steel: "#b9bec6"
  steel-deep: "#8d95a1"
  red: "#d9361f"
  red-tint: "#ffd9d2"
  yellow: "#f5c518"
  media: "#241f1c"
typography:
  display:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "clamp(2.5rem, min(0.9rem + 6.6vw, 9.6vh), 6rem)"
    fontWeight: 800
    lineHeight: 0.98
    letterSpacing: "-0.03em"
    fontVariation: "'wdth' 122"
  headline:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "clamp(2rem, 1.2rem + 3.6vw, 4rem)"
    fontWeight: 800
    lineHeight: 0.98
    letterSpacing: "-0.03em"
    fontVariation: "'wdth' 122"
  figure:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "clamp(3.4rem, 1.6rem + 5.6vw, 6rem)"
    fontWeight: 850
    lineHeight: 0.9
    letterSpacing: "-0.04em"
    fontVariation: "'wdth' 118"
  brand:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "clamp(1.5rem, 1rem + 2vw, 2.4rem)"
    fontWeight: 850
    lineHeight: 1
    letterSpacing: "-0.03em"
    fontVariation: "'wdth' 140"
  title:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "1.2rem"
    fontWeight: 750
    lineHeight: 1.15
    letterSpacing: "-0.015em"
    fontVariation: "'wdth' 116"
  button:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "1.05rem"
    fontWeight: 750
    letterSpacing: "-0.01em"
    fontVariation: "'wdth' 112"
  label:
    fontFamily: "Anybody, Arial Black, sans-serif"
    fontSize: "0.72rem"
    fontWeight: 700
    letterSpacing: "0.14em"
    fontVariation: "'wdth' 150"
  lede:
    fontFamily: "Hanken Grotesk, system-ui, sans-serif"
    fontSize: "clamp(1.1rem, 1rem + 0.5vw, 1.35rem)"
    fontWeight: 400
    lineHeight: 1.45
  body:
    fontFamily: "Hanken Grotesk, system-ui, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.55
  small:
    fontFamily: "Hanken Grotesk, system-ui, sans-serif"
    fontSize: "0.9rem"
    fontWeight: 400
    lineHeight: 1.55
  figures:
    fontFamily: "Martian Mono, ui-monospace, Consolas, monospace"
    fontSize: "0.98rem"
    fontWeight: 700
    fontFeature: "'tnum' 1, 'zero' 0"
  hand:
    fontFamily: "Covered By Your Grace, cursive"
    fontSize: "1.75rem"
    fontWeight: 400
    lineHeight: 1
rounded:
  pill: "999px"
  label: "1.25rem"
  switch: "0.75rem"
  plate: "0.6rem"
  row: "0.5rem"
  part: "0.4rem"
  part-inner: "0.25rem"
  focus: "4px"
spacing:
  gutter: "clamp(1rem, 4vw, 3.5rem)"
  wide: "76rem"
  label-inset: "clamp(1.25rem, 4vw, 3.5rem)"
  head-gap: "clamp(1rem, 4vw, 3.5rem)"
  band-y: "clamp(3.5rem, 8vw, 6rem)"
  head-to-content: "clamp(2rem, 5vw, 3.5rem)"
  measure: "34rem"
  chip-gap: "0.5rem"
components:
  button:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.button}"
    rounded: "{rounded.pill}"
    padding: "0.5rem 1.6rem 0.5rem 0.6rem"
    height: "3.5rem"
  button-hover:
    backgroundColor: "{colors.cobalt}"
  button-cap:
    backgroundColor: "{colors.yellow}"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    size: "2.5rem"
  button-on-yellow-hover:
    backgroundColor: "{colors.red}"
  button-on-yellow-cap:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
  nav-link:
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "0.55rem 0.8rem"
  nav-link-hover:
    backgroundColor: "{colors.paper}"
  chip:
    textColor: "{colors.paper}"
    rounded: "{rounded.pill}"
    padding: "0.45rem 1rem"
  label-card:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.label}"
  label-band:
    backgroundColor: "{colors.red}"
    textColor: "{colors.paper}"
    typography: "{typography.label}"
    padding: "0.55rem clamp(1.25rem, 4vw, 3.5rem)"
  ruled-row-honest:
    backgroundColor: "{colors.red-tint}"
    rounded: "{rounded.row}"
  gauge-track:
    rounded: "{rounded.pill}"
    height: "1.1rem"
    padding: "2px"
  gauge-fill:
    backgroundColor: "{colors.red}"
    rounded: "{rounded.pill}"
  shutter-plate:
    backgroundColor: "{colors.steel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.plate}"
    width: "35rem"
    height: "clamp(6.5rem, min(14vw, 15vh), 10rem)"
  shutter-opening:
    backgroundColor: "{colors.media}"
    textColor: "{colors.yellow}"
    width: "6rem"
  skip-link:
    backgroundColor: "{colors.yellow}"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: "0.6rem 1rem"
---

# Design System: Wisp

## Overview

**Creative North Star: "The Diskette"**

The site is one 3.5-inch floppy disk seen at screen scale, front then back, because zipped Wisp really fits on one. Every surface is a part of that object: moulded cobalt plastic is the ground, a white paper label with a red stripe and blue ruled lines is the reading surface, a steel shutter carries the navigation, the write-protect red carries the limits, and the insert arrow's yellow carries the closing download. The parts are flat. Depth comes from one thing sitting on top of another, never from a shadow, a glow or a painted gradient.

The voice is the lettering. One variable family, Anybody, does all the loud work by changing width: stretched to its widest for markings moulded into the plastic, wide and heavy for headlines, narrow only inside the media window. A plain grotesque writes on the label, a monospace appears only where a figure was measured, and one felt-tip note is allowed on the whole page. The page moves on one clock, the 900 ms slide of the shutter, and it rests fully visible when nothing is moving. The contract asked for brushed steel; the build ships steel as a flat grey, and the flat grey is the system.

This document covers the website only. The Wisp browser's own interface (dark, all pills and circles, drawn natively in Rust) is a separate thing and out of scope here.

**Key Characteristics:**
- One object, many materials: each full-width band is a single flat colour that names a part of the disk.
- Width-axis hierarchy: rank is set by how wide Anybody is drawn, before size or weight.
- Pills and circles for anything you can press; small rounded rectangles for parts of the plastic.
- 2px lines and overlap in place of elevation. No `box-shadow` anywhere.
- One motion clock (900 ms, long ease-out). Entrances start part-visible and settle; nothing appears from nothing, and nothing loops.
- The page is complete at rest. Motion is an opt-in layer that script adds only for a visitor who can use it.
- Numbers are printed with their method beside them, in mono.

## Colors

Five saturated materials and one ink, each tied to a physical part of a floppy disk and used at full strength as a ground.

### Primary
- **Disk Cobalt** (`cobalt`): the moulded plastic. Page ground, `theme-color`, the emphasised phrase in the hero headline, the "Wisp, measured" column head, the felt-tip note, and the hover state of the ink button. On paper, steel and yellow grounds it is also the focus-ring colour.
- **Cobalt Deep** (`cobalt-deep`): the back of the disk (features band), the scrollbar track, the corner notch, and the cut-outs in the hub.
- **Cobalt Ink** (`cobalt-ink`): the write-protect tab's recess on the front. One use; the darkest plastic.
- **Cobalt Tint** (`cobalt-tint`): quiet text on cobalt grounds (feature descriptions, the corner marking) and the 2px outline of chips.

### Secondary
- **Write-Protect Red** (`red`): the label's top stripe, the capacity figure and its fill, and the entire limits band. Red means "this is the honest part": the measured size and what the product does not do.
- **Red Tint** (`red-tint`): the highlighted row in the comparison table, the one row where the figure is unflattering.

### Tertiary
- **Insert Yellow** (`yellow`): the insert arrow, the circular cap on the download button, the dot that pins each feature, the byte count in the media window, text selection, the default focus ring, the skip link, and the whole closing band.

### Neutral
- **Label Paper** (`paper`): the label surface and text on cobalt and red grounds.
- **Ruled Blue** (`rule`): the 2px ruled lines printed on the label. They are the table's row lines and the divider above the numbers section.
- **Marker Ink** (`ink`): text on paper, steel and yellow; the primary button; the gauge track outline; the footer rule.
- **Soft Ink** (`ink-soft`): secondary text on paper (lede, fine print, table heads, method notes).
- **Ink on Steel** (`ink-on-steel`): secondary text on the steel band, darker than Soft Ink to hold contrast on grey. A literal in the stylesheet, not yet a custom property.
- **Shutter Steel** (`steel`): the shutter plate, the screenshot band, the hub disc, leader lines, the scrollbar thumb.
- **Steel Deep** (`steel-deep`): the hub's ring and rotor.
- **Media Brown** (`media`): the magnetic disk seen through the shutter window. One use.

### Named Rules
**The Material Rule.** A colour is a part of the disk and appears only as that part. Cobalt is plastic, white is the label, grey is steel, red is write-protect, yellow is the insert arrow. Do not introduce a colour that has no part to belong to.

**The One Ground Per Band Rule.** Each full-width band is one flat material edge to edge: cobalt, steel, cobalt-deep, red, yellow. No tints of the page ground behind sections, no alternating greys.

**The Focus Flip Rule.** The focus ring is 3px yellow at 3px offset on cobalt grounds and flips to cobalt on paper, steel and yellow. On the shutter's slide control the cobalt ring is drawn 5px inside the plate so the page edge does not clip it. The red band has no interactive elements in the build; if one is added there, choose its ring colour for that ground instead of inheriting yellow.

## Typography

**Display Font:** Anybody, variable weight 100 to 900 and width 50% to 150% (with Arial Black, sans-serif)
**Body Font:** Hanken Grotesk, variable weight 100 to 900 (with system-ui, sans-serif)
**Label/Mono Font:** Martian Mono, variable weight 100 to 800 (with ui-monospace, Consolas, monospace)
**Hand Font:** Covered By Your Grace 400 (with cursive)

All four are self-hosted latin-subset woff2 files with `font-display: swap`.

**Character:** Wide, heavy and tightly tracked lettering that reads as moulded into plastic, set against a calm grotesque that reads as type printed on a label. The contrast is between an object's markings and a document's sentences.

### Hierarchy
- **Display** (800, width 122%, line-height 0.98, tracking -0.03em, balanced wrap): the hero headline. Its size is bounded by the viewport's height as well as its width, so the first screen holds on short windows; the closing headline runs the same style at `clamp(2.6rem, 1rem + 7vw, 6rem)`.
- **Headline** (800, width 122%, `clamp(2rem, 1.2rem + 3.6vw, 4rem)`, 0.98): one per band.
- **Figure** (850, width 118%, `clamp(3.4rem, 1.6rem + 5.6vw, 6rem)`, 0.9, -0.04em): the capacity number. Its unit is set at 0.42em. This is the largest figure on the page by design.
- **Brand** (850, width 140%, `clamp(1.5rem, 1rem + 2vw, 2.4rem)`): the product name moulded beside the shutter.
- **Title** (750, width 116%, 1.2rem, 1.15 to 1.2, -0.015em, balanced wrap): feature and limit headings.
- **Button** (750, width 112%, 1.05rem, -0.01em).
- **Lede** (Hanken 400, `clamp(1.1rem, 1rem + 0.5vw, 1.35rem)`, 1.45, pretty wrap, max 34rem).
- **Body** (Hanken 400, 1.0625rem, 1.55; paragraphs capped at 34 to 36rem). Emphasis weights in use: 500 row heads, 600 chips and table heads, 650 quiet link, 700 Wisp's table cells.
- **Small** (Hanken, 0.85 to 0.92rem): fine print, captions, method notes, footer, chips.
- **Label / Moulded** (Anybody 700, width 150%, 0.72rem, tracking 0.14em, uppercase): markings on the object itself: navigation stamped on the shutter, the label's red stripe, the "HD" corner mark. Navigation links stay at 0.72rem at every width; on phones they give up width (100%) and tracking (0.05em), not size.
- **Figures** (Martian Mono, tabular numerals, plain zero; 0.98rem/700 for Wisp's cells, 0.9rem regular for the other column, 0.72rem in the media window).
- **Hand** (Covered By Your Grace, 1.75rem, rotated -5deg, cobalt): the single felt-tip note on the gauge.

### Named Rules
**The Width Is The Voice Rule.** Rank display lettering by the width axis: 150% moulded markings, 140% brand, 122% headlines, 116 to 118% titles and the figure, 112% buttons. Condensed width (78%) appears only in the media window. Width drops to 100% only for buttons and navigation at 44rem and below, where the line would otherwise not fit.

**The Mono Means Measured Rule.** Martian Mono is applied cell by cell, only where the cell holds a measured number. In the same table, a cell that holds words ("not published", "MIT", an engine's name) stays in the grotesque. Prose, headings and controls never use it.

**The One Note Rule.** There is exactly one handwritten note per page. A second one turns a human aside into a texture.

**The Markings Rule.** Uppercase moulded lettering labels the object (shutter, stripe, corner, the slide control). It is never used as a small heading above a section headline; sections open with their headline directly.

## Layout

A single centred column: `min(100% - 2 * gutter, 76rem)`, gutter `clamp(1rem, 4vw, 3.5rem)`. The front of the disk is a three-part top row (brand, shutter bay up to 35rem wide, insert arrow) above the label; the label holds the hero and the numbers section as one continuous sheet with an inset of `clamp(1.25rem, 4vw, 3.5rem)`. After it, full-bleed bands stack with vertical padding between `clamp(3rem, 7vw, 5.5rem)` and `clamp(3.5rem, 9vw, 7rem)`.

The first screen is bounded by height as well as width. The top row's minimum height (`clamp(7rem, min(16vw, 17vh), 11rem)`), the shutter bay's height, the hero's vertical padding (`min(4.5vw, 6vh)` and `min(4vw, 5vh)` middle terms) and the hero headline's size each take the smaller of a `vw` term and a `vh` term, so the shutter, headline, button and gauge stay in one view on a short, wide window. Anything added to the first screen follows the same pattern.

Section heads are a two-column grid (`1.1fr / 1fr`, gap `clamp(1rem, 4vw, 3.5rem)`, bottom-aligned): headline left, one paragraph right. Content follows after `clamp(1.5rem, 3.5vw, 2.75rem)` to `clamp(2rem, 5vw, 3.5rem)`. Lists that repeat use `repeat(auto-fit, minmax(min(100%, 19rem to 21rem), 1fr))` so they reflow without a breakpoint. The features band is a three-column composition with the hub in the centre (`clamp(16rem, 33vw, 27rem)`) and three notes each side.

Spacing is fluid, not stepped: nearly every gap is a `clamp()` with a `vw` middle term. There is no numeric spacing scale to extend; reuse the named values in the frontmatter.

Two breakpoints, both `max-width`:
- **62rem:** hero and section heads collapse to one column. The pinned features become two columns: the hub shrinks into a narrow left column (`clamp(4rem, 14vw, 6rem)`) and stays sticky there (`top: 1.25rem`) while the six notes scroll past in the right column, each tied to it by a short 1.5rem leader line with its dot on the left.
- **44rem:** the top row becomes brand and arrow, with the shutter bay on its own full-width row beneath (6.75rem tall); the table becomes stacked two-column rows with each cell labelled by `data-who`; the write-protect switch is hidden; the closing arrow shrinks to 5rem.

## Elevation & Depth

Flat. There is no `box-shadow`, `filter`, `backdrop-filter` or painted gradient in the system. Depth is conveyed three ways: overlap (the shutter plate slides over the media window; the label sits on the plastic), cut-outs (the plate's window is a CSS mask, the hub's holes are filled with the ground colour), and a hard change of material between bands. The only `linear-gradient` in the stylesheet is a solid mask layer for the shutter window, not paint.

### Named Rules
**The Overlap Rule.** If something needs to feel in front, put it in front and let it cover what is behind. Do not reach for a shadow.

## Shapes

Two families. Anything pressable or measurable is a full pill or a circle (999px / 50%): buttons and their caps, navigation links on hover, chips, the gauge track and fill, pin dots, the scrollbar thumb, the skip link. Parts of the object are rounded rectangles on a short descending scale: label 1.25rem, write-protect switch 0.75rem, shutter plate 0.6rem on its bottom corners only (it hangs from the top edge), highlighted table row 0.5rem, notch and tab 0.4rem, the tab's slider 0.25rem.

A frame around a picture takes the picture's own shape. The screenshot is clipped with a percentage radius (`1.625% / 2.6%`) that equals the captured window's 26px corners on a 1600 by 1000 image, so the clip follows the window at every size and no backing colour shows outside it. Do not give a capture a fixed radius from the scale above.

Lines are 2px and solid everywhere they appear: ruled lines, gauge track, chip outlines, leader lines, limit and footer rules. Text underlines are 0.09em at 0.2em offset, thickening to 0.16em on hover for the quiet link.

Nested shapes share a centre: the button's circular cap sits on the centre of the pill's left end cap (0.5rem inset in a 3.5rem pill), and the gauge fill is inset 2px inside its track.

Icons and drawings are inline SVG with `currentColor`: 18px line icons at 2.2 stroke with round caps and joins inside button caps, and solid single-path silhouettes (the insert arrow, the hub) for the object's own parts.

## Components

### Buttons
Heavy, compact and physical: an ink pill with a coloured circular cap holding the icon.
- **Shape:** full pill (999px), min-height 3.5rem, padding `0.5rem 1.6rem 0.5rem 0.6rem`, gap 0.75rem; cap is a 2.5rem circle.
- **Primary:** ink background, paper text, yellow cap with an ink icon. Anybody 750 at width 112%, 1.05rem.
- **On yellow ground:** same pill, cap turns paper.
- **Hover / Active:** background shifts to cobalt (to red on the yellow ground) over 360 ms; the cap drops 3px over 450 ms on the shared ease; active scales to 0.98.
- **Quiet link:** inline text link, weight 650, underline thickens on hover. Sits beside a button, never replaces it.
- **Narrow screens (44rem and below):** 0.95rem, lettering width 100%, no wrap, right padding 1.25rem.

### Chips
- **Style:** 2px cobalt-tint outline, no fill, pill, padding `0.45rem 1rem`, 0.92rem / 600. Static labels on the cobalt-deep band ("also on the disk"), not filters.

### Cards / Containers
The system has one container: the label. The 404 page is the same label alone on the plastic, with a one-column hero.
- **Corner Style:** 1.25rem, `overflow: hidden` so the stripe is clipped by it.
- **Background:** paper with ink text; selection inside turns cobalt on paper.
- **Stripe:** a red band across the top, padding `0.55rem` by the label inset, moulded lettering in paper, two items justified apart. Decorative and `aria-hidden`.
- **Shadow Strategy:** none; see Elevation & Depth.
- **Border:** none outside; inside, sections are separated by a 2px ruled-blue line.
- **Internal Padding:** label inset `clamp(1.25rem, 4vw, 3.5rem)`.
Do not wrap repeated items in cards. Features are pinned notes, limits are ruled list items.

### Ruled Table
The label's ruled lines are the table.
- **Style:** collapsed borders, 2px ruled-blue line under every row, cell padding `0.95rem 0.75rem 0.85rem 0`, baseline-aligned. Row heads 500 at 38% width; Wisp's cells 700 ink at 0.98rem; the other column 0.9rem soft ink. Column heads 0.85rem / 600, Wisp's in cobalt.
- **Mono per cell:** a cell is set in Martian Mono only when its row is numeric and, in the comparison column, only when the cell itself contains a digit. Word cells keep the grotesque at the same size and weight.
- **Honest row:** red-tint background with 0.5rem radius on its outer corners and 0.75rem left padding. Reserved for the row where the number is not flattering.
- **Narrow screens:** each row becomes a two-column grid with the row head spanning the top in 0.9rem soft ink, and each cell named above its value by a 0.72rem / 600 grotesque label.
- **Method notes:** three short paragraphs below, 0.9rem soft ink, each opening with an ink bold phrase.

### Navigation
Four links stamped on the steel shutter in moulded lettering (width 130%, tracking 0.1em in this context), ink on steel. They are a two-by-two grid at every width, aligned right and centred vertically on the plate, clear of the slide control (the grid starts 11.5rem from the plate's left edge; 6.4rem on phones). Link padding is `0.55rem 0.8rem`, and `0.65rem 0.4rem` on phones where the type stays 0.72rem at width 100% and tracking 0.05em. Hover fills a paper pill over 360 ms; focus ring is cobalt. No sticky header, no menu button at any width. The footer repeats plain underlined links in small body type above a 2px ink rule.

### Shutter (signature)
A steel plate with a window, hanging from the top edge, that slides sideways to line the window up with the opening in the plastic. Bay height `clamp(6.5rem, min(14vw, 15vh), 10rem)`, up to 35rem wide.
- **Control:** the plate's left 11rem is a real `button` with `aria-pressed` and cursor `ew-resize`. Beside the window it carries a double chevron and the word "Slide" stamped in moulded lettering, so the control says what it does; the chevron widens on hover. On phones the button is 6.25rem wide and the stamp is hidden.
- **Geometry:** window 6rem wide and 72% of the plate's height, inset 1.25rem; travel 6.75rem. The window is narrower than the travel, so the closed plate shows only plastic. Phones: window 4.9rem, inset 0.8rem, travel 5.4rem.
- **Readout:** behind the plate, the media-brown opening shows the exact byte count in condensed yellow Anybody (600, width 78%, 1.08rem) over the unit in mono (0.72rem); 0.95rem over 0.66rem on phones.
- **Behaviour:** it rests closed, so the page is complete without script. With motion enabled it opens once 380 ms after arrival over 900 ms on the long ease-out, and then belongs to the visitor. Without motion the toggle still works and the plate moves at once.

### Capacity Gauge (signature)
The figure in red display lettering, a 1.1rem pill track with a 2px ink outline and 2px inner padding, and a red fill whose width is the true share (zipped size over 1,440 KB). The fill scales in from the left over 1260 ms after a 420 ms delay and the number counts up on the same curve. A caption in soft ink states what is being measured. The felt-tip note sits above its right end.

### Pinned Notes (signature)
Feature notes sit either side of the hub. Each has a 0.5rem yellow dot on its inner edge and a 2px steel leader line running toward the hub. The line's length is not a fixed value: script measures each note against the hub and sets a `--lead` custom property so the line ends exactly on the hub's rim, re-measured on resize and once fonts have loaded; `clamp(1rem, 3.2vw, 3.2rem)` is the fallback without script. Left notes are right-aligned, right notes left-aligned. Title in paper, description in cobalt tint at 0.98rem, max 30rem. The hub is a steel disc whose rotor turns 300 degrees across its time in the viewport where scroll-driven animation is supported. At 62rem and below the hub is sticky in its own narrow column and every line is a fixed 1.5rem.

### Screenshot Frame
One real capture on the steel band, full column width, clipped to the captured window's own rounded shape (see Shapes) with no border, backing colour or shadow. A caption in ink-on-steel at 0.9rem says what is real and what is sample data.

### Limit Items
On the red band: a 2px paper rule above each item, 1rem padding-top, title then one paragraph in paper. The write-protect switch beside the head (ink body, paper slider) slides shut when the band is seen.

### Motion
One clock. `--slide` is 900 ms on `cubic-bezier(0.16, 1, 0.3, 1)`; state changes use 360 ms (`--slide / 2.5`) on the same curve; staggers step by 70 ms from a 140 ms base. Longer moves are multiples of the clock (label settle 1.25x, switch 1.1x, gauge 1.4x). Each kind of thing arrives its own way: text rises 12 to 16px, table rows come from the left 10px, the screenshot comes forward from 0.975 scale, notes slide out from the hub 22px while their leader lines draw. Every entrance starts at 0.25 to 0.5 opacity, never zero. Reveals fire once.

Nothing loops. The insert arrows nudge three times (3.2 s each on `cubic-bezier(0.65, 0, 0.35, 1)`) and then rest.

Motion is opt-in. Every entrance, reveal, ambient move and the shutter's slide is written under an `html.js` class, and an inline script in the head adds that class only when script runs, the visitor has not asked for reduced motion, and the browser is not automated (a `still` flag in the address also withholds it). Without the class the page is in its settled state: everything revealed, the gauge at its figure, the shutter closed. Hover and press transitions on buttons and links are not gated; a `prefers-reduced-motion: reduce` block collapses all durations and turns smooth scroll off as a backstop.

## Do's and Don'ts

### Do:
- **Do** give every new band one flat material ground from the palette and say which part of the disk it is.
- **Do** set display lettering in Anybody with an explicit width (122% for headlines, 150% with 0.14em tracking and uppercase for markings).
- **Do** make every pressable thing a pill or a circle and every ruled line and component outline 2px solid.
- **Do** time new motion as a fraction or multiple of the 900 ms slide on `cubic-bezier(0.16, 1, 0.3, 1)`, and start entrances part-visible.
- **Do** write new entrances and reveals under the `html.js` class, so automated browsers, reduced-motion visitors and script-off visitors get the settled page.
- **Do** bound anything in the first screen by height as well as width (`min()` of a `vw` term and a `vh` term).
- **Do** print a measured figure in Martian Mono with tabular numerals and put its method or source next to it.
- **Do** clip a capture to its own shape with a percentage radius.
- **Do** flip the focus ring to cobalt on paper, steel and yellow grounds.
- **Do** keep moulded navigation lettering at 0.72rem on phones; narrow its width and tracking instead.

### Don't:
- **Don't** add `box-shadow`, glows, blurs or painted gradients. Depth is overlap.
- **Don't** put a dark hero with a floating browser screenshot, or a grid of feature cards, on this site. The contract refuses both.
- **Don't** use moulded uppercase lettering as a small heading above a section headline. It marks the object only.
- **Don't** add a second handwritten note, or use the hand font for anything but an aside.
- **Don't** use Martian Mono for prose, headings or buttons, or for a table cell that holds words.
- **Don't** introduce a colour that is not a part of the disk, or tint table rows red for emphasis alone; the red-tint row is for the unflattering figure.
- **Don't** fade anything in from fully invisible, or leave anything looping. The insert arrow nudges three times and stops.
- **Don't** hide content behind motion. If the `html.js` class never arrives, nothing may be missing.
- **Don't** carry the browser shell's dark interface styling onto the site; it is a different system.
