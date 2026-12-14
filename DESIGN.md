---
name: Halo Settings
description: Setup as a short trip; each AI app is one boarding pass whose stub carries a stamp for its state.
colors:
  carrier-navy: "#16325c"
  carrier-navy-hover: "#234575"
  ground: "#eef1f5"
  paper: "#ffffff"
  stub-paper: "#fafbfd"
  border: "#d6dde8"
  rule: "#e2e8f0"
  perforation: "#cfd7e3"
  input-border: "#adb9cb"
  ink: "#16233a"
  secondary-ink: "#4c5a72"
  muted-ink: "#65738b"
  on-navy: "#c5d3ea"
  rail-line: "#56739c"
  rail-dot: "#7390b9"
  rail-done: "#7fd1ae"
  signal-yellow: "#ffd34d"
  stamp-green: "#2a7d5f"
  stamp-red: "#d64545"
  red-text: "#a72b35"
  stamp-grey: "#8b97aa"
  quiet-hover: "#e7edf6"
  step-chip: "#e3ebf7"
typography:
  display:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "clamp(28px, 2.5vw, 32px)"
    fontWeight: 700
    lineHeight: 1.15
    letterSpacing: "-0.016em"
  headline:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "21px"
    fontWeight: 700
    lineHeight: 1.2
  title:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 700
    lineHeight: 1.3
  body:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
    fontFeature: "tnum"
  small:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "11px"
    fontWeight: 600
    lineHeight: 1.3
    letterSpacing: "0.12em"
  stamp:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "11px"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "0.085em"
rounded:
  chip: "6px"
  control: "10px"
  stub: "13px"
  surface: "14px"
  pill: "18px"
  full: "999px"
spacing:
  xs: "8px"
  sm: "12px"
  md: "16px"
  lg: "24px"
  xl: "32px"
  frame-max: "1540px"
  frame-gutter: "clamp(24px, 4.45vw, 64px)"
components:
  button-primary:
    backgroundColor: "{colors.carrier-navy}"
    textColor: "{colors.paper}"
    rounded: "{rounded.control}"
    padding: "8px 14px"
    height: "40px"
  button-primary-hover:
    backgroundColor: "{colors.carrier-navy-hover}"
  button-step-action-current:
    backgroundColor: "{colors.signal-yellow}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "8px 14px"
    height: "40px"
  button-secondary:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.carrier-navy}"
    rounded: "{rounded.control}"
    padding: "8px 14px"
    height: "40px"
  button-secondary-hover:
    backgroundColor: "{colors.quiet-hover}"
  button-quiet:
    textColor: "{colors.carrier-navy}"
    rounded: "{rounded.control}"
    height: "40px"
  input:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "7px 10px"
    height: "40px"
  nav-tab:
    textColor: "{colors.on-navy}"
    rounded: "{rounded.control}"
    padding: "6px 14px"
    height: "36px"
  pass:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.surface}"
  pass-stub:
    backgroundColor: "{colors.stub-paper}"
    padding: "25px 16px 20px"
  stamp:
    textColor: "{colors.secondary-ink}"
    typography: "{typography.stamp}"
    rounded: "{rounded.full}"
    padding: "5px 8px"
  stamp-connected:
    textColor: "{colors.stamp-green}"
  stamp-attention:
    textColor: "{colors.red-text}"
  mini-pass:
    backgroundColor: "{colors.paper}"
    rounded: "{rounded.surface}"
    padding: "12px"
  save-bar:
    backgroundColor: "{colors.paper}"
    padding: "12px 0"
---

# Design System: Halo Settings

## Overview

**Creative North Star: "Itinerary and boarding pass"**

Setup is a short trip, not a form. A navy carrier band holds the brand, three plain tabs and, on the Set up view only, an itinerary rail whose legs are the Chrome extension, each AI on the widget, then Done. Below it every AI is a pass with the same anatomy: identity, three tracked-caps fields (Reads from, Shows, Stays on), numbered steps, and a stub behind a dashed perforation where a stamp states what is true right now. After setup the same passes, shrunk to mini passes, are the status view.

The palette is flat and cool: navy band, pale blue-grey ground, white pass stock with 1px cool borders. One yellow is held back for the step the user is on. The words stay plain; the travel metaphor lives in shape (rail, perforation, stamp), never in jargon. Light theme only; dark is undecided.

**Key Characteristics:**
- Navy carrier band with a full-width itinerary rail of done, now and upcoming legs.
- Identical pass anatomy at every scale; a broken app keeps its pass and gets a Needs attention stamp.
- Stamps: rotated (-6deg) uppercase pill or ring, solid for settled states, dashed for pending ones.
- Flat colour: no box-shadows anywhere; depth comes from navy against ground against paper.
- Per-app colour appears only as the ring around the app's round mark.

## Colors

Cool, flat, and mostly ink-on-paper, with navy as the structural colour and one rationed yellow.

### Primary
- **Carrier Navy** (#16325c): the header band, the Widget preview panel, primary buttons, links, quiet buttons, switches when on, focus rings on light ground, checkbox accent. Hover deepens to #234575.

### Signal
- **Signal Yellow** (#ffd34d): the current rail leg's dot (with a translucent #ffd34d45 4px outline ring), the `step-action` button on the pass that is the current leg, and the focus ring inside the navy band. Nothing else.

### Stamp states
- **Stamp Green** (#2a7d5f): Connected stamps (text and border).
- **Stamp Red** (#d64545) with **Red Text** (#a72b35): Needs attention / Fix stamps use the red border with the darker red text; warning notices, error text and Uninstall use Red Text on #fff5f5 with #efc8cc borders.
- **Stamp Grey** (#8b97aa): every other stamp border (Waiting, Not connected, Next, Later dashed; Shortcut, Not needed, Now, Off solid), also the page scrollbar thumb.

### Rail (on navy)
- **On-Navy** (#c5d3ea): brand subtitle, inactive tabs, rail captions, secondary text in the preview.
- **Rail Line** (#56739c) and **Rail Dot** (#7390b9): upcoming connectors and hollow dots; also preview dividers and borders.
- **Rail Done** (#7fd1ae): filled dot and connector for completed legs. This mint is the on-navy partner of Stamp Green, never used on paper.

### Neutral
- **Ground** (#eef1f5): page background, code-example wells.
- **Paper** (#ffffff) and **Stub Paper** (#fafbfd): pass stock and its stub.
- **Border** (#d6dde8), **Rule** (#e2e8f0), **Perforation** (#cfd7e3), **Input Border** (#adb9cb): surface edges, inner dividers, the dashed tear line, form-field edges.
- **Ink** (#16233a), **Secondary Ink** (#4c5a72), **Muted Ink** (#65738b): body text, hints and intros, tracked field names.
- Small tints: Quiet Hover (#e7edf6), Step Chip (#e3ebf7), mini-pass hover #f7f9fc, logo well #f2f5fa, selection #c8d8ef, dialog backdrop #16325c66.

### Named Rules
**The One Yellow Rule.** Signal yellow marks only the step the user is on: the current leg's dot and the current pass's step action (plus focus rings inside the navy band, where navy would vanish). A pass that is not the current leg renders its step action in plain navy.

**The Stamp Tells the Truth Rule.** State colour lives on stamps: green Connected, red Needs attention, grey for the rest. Dashed grey means "not yet" (waiting, not connected, next, later); solid grey means settled without a reading (shortcut, not needed, off).

**The App Ring Rule.** An app's accent colour (`--app-color`) appears only as the 2px ring around its round mark, never as a fill, text or border elsewhere.

## Typography

**Display Font:** Segoe UI Variable Display (fallback Segoe UI, system-ui), for h1, h2, h3 and legends.
**Body Font:** Segoe UI Variable Text (fallback Segoe UI, system-ui), 15px/1.45 with tabular numerals set on `:root`, so reading ages and times align. The build ships no font files; the face is the Windows system face, matching the native widget.

### Hierarchy
- **Display** (700, clamp(28px, 2.5vw, 32px), 1.15, -0.016em): one h1 per view, naming the current leg or view.
- **Headline** (700, 21px, 1.2): pass name, "Your apps", "Widget preview", "On your widget", fieldset legends, dialog titles.
- **Title** (700, 16px, 1.3): setup-method subheads.
- **Body** (400, 15px, 1.45): instructions and values; field values and step titles at 600, app names at 700.
- **Small** (400, 13px): hints, source notes, app status lines, stub links; 12px for preview hover and field sub-notes.
- **Label** (600, 11px, 1.3, 0.12em, uppercase): pass field names (Reads from, Shows, Stays on, Status) in Muted Ink and rail captions ("Step 2 · Next") in On-Navy. These are data labels on a ticket, not section kickers.
- **Stamp** (700, 11px, 1.25, 0.085em, uppercase): stamp text; 10px inside mini passes.

## Layout

- **Frame:** max 1540px, centred, side gutter clamp(24px, 4.45vw, 64px); 16px below 640px.
- **Carrier band:** top row 20px/16px vertical padding with brand left and tabs right; rail below with 6px/10px margins. The rail shows only on Set up.
- **Rail:** horizontal flex, legs at least 140px (132px on mobile), the final Done leg 82px; overflows to a horizontal scroll with mandatory snap, and when legs are clipped a 48px mask fade appears on the clipped edge only.
- **Workspace:** 32px top, 46px bottom; grows to 115px bottom padding (160px on mobile) while the save bar is up, with matching scroll-padding.
- **Set up grid:** pass column `minmax(0,1fr)` plus a 300 to 360px "Your apps" aside, 32px gap.
- **Widget grid:** two equal columns, 32px gap.
- **Breakpoints:** at 899px and below both grids collapse to one column (24px gap). At 639px and below the pass stub drops beneath the body with a horizontal perforation, top row wraps, tabs tighten, copy rows stack, the save bar wraps.
- **Rhythm:** 8, 12, 16, 22, 24, 32px recur; pass fields grid of 3 equal columns with 12px gap (8px on mobile).

## Elevation & Depth

No shadows. The build contains no `box-shadow`. Depth is tonal: the navy band sits above the ground, white pass stock sits on the ground with a 1px Border, and the stub is one step greyer (#fafbfd). The only overlay layer is the fixed save bar, separated by a 1px top border, and the native `<dialog>` with a 40% navy backdrop.

**Shadow Vocabulary:** none.

### Named Rules
**The Flat Stock Rule.** Surfaces are separated by border and tone, never by shadow or gradient fills. The rail's edge fade is a scroll mask, not a decorative gradient.

## Shapes

- Controls (buttons, inputs, selects, notices, code wells): 10px.
- Surfaces (pass, mini pass, preview panel, empty state, app options panel, dialog): 14px; the stub's outer corners 13px so it sits inside the 1px border.
- Step number chips: 6px squares, 23px.
- Preview pill: 18px. Stamps and switches: full pill (999px); the main pass stamp is a 108px circle with a 3px border.
- App marks are circles (34px; 40px on the pass head; 25px in the preview) with a 2px accent ring.
- **The perforation:** a 2px dashed Perforation line between pass body and stub (vertical on desktop, horizontal under 640px), repeated on every mini pass.

## Components

### Navy band and tabs
Character: the carrier's livery. Brand mark (30px) plus "Halo" (18px, bold) and "Settings" in On-Navy. Tabs are 36px buttons, On-Navy text; hover and the current tab (`aria-current`) turn white text on a 12% white fill. Focus rings in the band are Signal Yellow.

### Itinerary rail
Each leg is a button: an 18px circle dot (2px Rail Dot border on navy fill) with a 2px connector to the next leg, a tracked caption ("Step n · Now / Next / Done / Shortcut / Not needed", "Finish") and the leg name in white. Done legs fill dot and connector in Rail Done; the current leg fills its dot in Signal Yellow with a translucent yellow 4px ring and carries `aria-current="step"`. Hover underlines the name.

### Pass (signature)
Character: one ticket per app, same anatomy every time. Grid of body plus stub (clamp(148px, 15vw, 210px)). Body: identity row (mark + h2, optional quiet alternate link at right), a 3-column field list, numbered steps (23px navy-on-chip counters, 33px indent, top rule), copy rows (read-only input + action button), optional method disclosures with chevron summaries. Stub: "Status" label, the 108px ring stamp, status hint, "Checks automatically", quiet "Check connection" and "App options" links. `data-current="true"` on the pass is what turns its step action yellow.

### Stamps
Rotated -6deg uppercase pill (2px border) or, on the pass stub, a 108px ring (3px border). States by `data-state`: connected green; attention red border, red-text; waiting / disconnected / next / later dashed grey; others solid grey. When a stamp changes to Connected from another state it plays `stamp-land` (380ms, cubic-bezier(.16,1,.3,1), from scale 1.25 and -12deg, fading in). Labels: Connected, Waiting, Needs attention, Shortcut only, Not connected, Not needed; mini labels Connected, Waiting, Fix, Shortcut, Now, Next, Later, Off.

### Mini passes
Character: the pass shrunk to a row. 14px-radius surface, body (mark + name + 13px status line) and a 108px stub behind the dashed perforation holding a 10px stamp. In "Your apps" the whole row is a button (hover #f7f9fc). On the Widget tab the row adds Options / Connect quiet links, up/down 36px icon buttons and a visibility switch. In Apps the row (library pass) adds an open link and action column.

### Buttons
- **Primary:** navy fill, white text, 40px, 10px radius, 600 weight; hover #234575.
- **Current step action:** the primary on the current pass becomes Signal Yellow with Ink text; hover underlines.
- **Secondary:** white, navy text, 1px Border; hover Quiet Hover.
- **Quiet:** underlined navy text link-button; danger variant in Red Text.
- **Icon button:** 36px square secondary.
- Disabled: 52% opacity. Focus: 2px navy outline, 2px offset.

### Inputs and switches
40px fields, white, 1px Input Border, 10px radius; the extension-folder textarea grows with its content. Checkboxes are native at 17px with navy accent. The visibility switch is 39x23px: off #dfe5ee track with #7c8aa1 border, on navy with the knob right.

### Display settings list
Fieldset of rows with the label on the left, control on the right, a 56px minimum height and a 1px Border bottom rule.

- **Disclosure row:** Usage shown on the pill and Alerts put a short selection summary next to a native Show/Hide select sized to its longest option. Both start collapsed. The pill summary reads “Icons only” with no windows selected. Alerts lists the selected percentages followed by “used”, or “Off”.
- **Checkbox group:** a named fieldset inset 16px under its row. Options use the standard 17px navy-accented checkbox and wrap as space runs out.
- **Add alert:** the custom threshold field, “% used” and Add button sit inside the Alerts group. Validation appears beneath them in Red Text and shares the group's inset.
- **Swatch row:** the summary names the selected preset or shows “Custom” with its hex value. Presets are dots with a 2px Carrier Navy selection ring set 2px off the dot. The colour picker follows the presets. On narrow rows the controls can wrap beneath the label and summary.

### Widget preview
The Navy panel (14px) holds the stage, a pill with 25px marks (18px radius, Rail Dot border) and a hover card (10px radius). `--pill-background` supplies the chosen fill for the pill and hover card. `--pill-text` supplies white on dark fills and Ink on light fills. Custom midtones use black when white and Ink both fall below 4.5:1.

Layout options switch the pill between vertical, horizontal and compact. The hover card pairs each window name with its value. Each preview tile's tooltip and accessible name include the names and values shown on the pill.

### App picker
"Add another app" is a quiet button with a plus icon that reveals a full-width native select grouped by section; shortcut-only apps are suffixed "(Shortcut only)".

### Sticky save bar
Fixed to the bottom, white with a top Border, slides up in 150ms. Status text left ("You have unsaved changes"), Discard (secondary) and Save (primary) right. Shown only while there are unsaved changes.

### Notices and dialogs
Notices are 10px-radius white boxes with Border; warnings use Red Text on #fff5f5 with an alert icon. Dialogs: 440px max, 20px padding, 14px radius, actions right-aligned.

### Icons
Inline SVG line icons, 20px (16px in links and summaries), stroke width 1.75, injected from `settings.js`. The embedded `brands.png` sprite tints single-colour white provider artwork to Ink for light logo wells. The preview uses the ink artwork on light pills and the white variant from `brands-white.png` on dark pills. Full-colour marks retain their original artwork.

### Motion
Views fade in over 150ms; the save bar slides in over 150ms; stamps land as above. All three are removed under `prefers-reduced-motion: reduce`.

## Do's and Don'ts

### Do:
- **Do** keep Signal Yellow (#ffd34d) for the current leg's dot and the current pass's step action only.
- **Do** give every app the same pass anatomy: mark and name, three fields, steps, perforated stub with a stamp.
- **Do** keep a failing app on its pass with a Needs attention stamp (red #d64545 border, #a72b35 text) rather than hiding it.
- **Do** use dashed stamp borders for pending states and solid for settled ones.
- **Do** separate surfaces with 1px #d6dde8 borders and tone, and keep the 2px dashed #cfd7e3 perforation before every stub.
- **Do** use plain words in captions and stamps ("Step 2 · Next", "Connected", "Waiting").

### Don't:
- **Don't** add box-shadows, glows beyond the current leg's ring, or gradient fills.
- **Don't** use yellow for hover, emphasis, success or any non-current step.
- **Don't** use an app's accent colour anywhere but the ring around its mark.
- **Don't** use travel jargon (gate, boarding, flight) in copy; the metaphor is in the shapes.
- **Don't** use tracked-caps labels as section kickers above headings; they label ticket fields and rail legs only.
