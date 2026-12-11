# rAIn design system

The look: a dark, calm night sky with soft rain. Near-black ground, a
blue-to-violet glow, very large light-weight headlines, a floating glass
navigation pill, and one bright white surface where you talk to rAIn.

Every value lives once, as a CSS custom property at the top of
`crates/rain-gateway/static/app.css`. New pages use the tokens and the
components below; they never hard-code a colour, size or radius.

No JavaScript build step and no web fonts are downloaded. Motion comes from
CSS plus one small plain script, `static/app.js`. Every page must read fully
without that script, and all motion switches off under
`prefers-reduced-motion`.

## Colour

| Token              | Value                      | Use                                   |
| ------------------ | -------------------------- | ------------------------------------- |
| `--c-bg`           | `#08090c`                  | page ground                           |
| `--c-bg-raised`    | `#111318`                  | raised panels                         |
| `--c-bg-card`      | `#14161c`                  | cards                                 |
| `--c-glass`        | `rgb(20 22 28 / .45)`      | the nav pill, with a 14px blur        |
| `--c-text`         | `#eef1f6`                  | main text and headlines               |
| `--c-text-dim`     | `#8b93a3`                  | the quiet half of a headline, body copy in cards |
| `--c-text-faint`   | `rgb(238 241 246 / .55)`   | nav links, ledes, chips               |
| `--c-on-light`     | `#0d0f14`                  | text on the white surfaces            |
| `--c-line`         | `rgb(255 255 255 / .09)`   | hairline dividers                     |
| `--c-line-strong`  | `rgb(255 255 255 / .18)`   | outlines of pills and ghost buttons   |
| `--c-rain-1`       | `#5b8cff`                  | brand blue: the drop, the caret, dots |
| `--c-rain-2`       | `#8a6bff`                  | brand violet: second stop of the "AI" gradient |
| `--c-rain-3`       | `#2fd3c5`                  | teal, used only inside the glow       |
| `--c-accent`       | `#7aa2ff`                  | links, focus ring, step numbers       |
| `--c-light`        | `#f6f7fb`                  | light buttons and the composer        |
| `--c-ok`           | `#4fd1a5`                  | finished steps, "Approved"            |
| `--c-warn`         | `#ffb86b`                  | a step waiting for your yes           |

The "AI" in the rAIn wordmark is always the blue-to-violet gradient
(`.ai`).

## Type

- Family: `--font-sans` (Geist, then Inter, then the system UI font). We don't
  ship font files yet, so most people see their system font; self-hosting
  Geist (OFL licence) is a later option.
- Labels and step numbers: `--font-mono`.
- Headlines: weight `--fw-display` (300), tracking `--tracking-display`
  (-0.036em), line-height about 1.05.
  - `--fs-display`: hero headline, fluid from 40px to 72px.
  - `--fs-display-2`: section headlines, fluid from 32px to 56px.
- A section headline has two tones: the statement in `--c-text`, then the
  explanation in `.dim`.
- Body 16px (`--fs-body`), ledes 17px (`--fs-lede`), small 14.4px
  (`--fs-small`), eyebrow 12px mono capitals (`--fs-eyebrow`).

## Space and shape

- Spacing on a 4px base: `--s-1` 4px, `--s-2` 8px, `--s-3` 12px, `--s-4`
  16px, `--s-5` 24px, `--s-6` 32px, `--s-7` 48px, `--s-8` 72px, `--s-9` 112px.
- Sections are separated by `--s-9` of space and a `--c-line` hairline.
- Content width: `--container` (1200px), with at least 16px side padding.
- Radii: `--r-pill` for buttons, chips and the nav; `--r-card` (22px) for
  cards; `--r-field` (18px) for the composer and inputs.

## Motion

- `--ease-out` for everything; `--t-fast` (160ms) for hovers and presses,
  `--t-slow` (700ms) for entrances.
- Entrances: add `.rise`, and `.rise-2`, `.rise-3`, `.rise-4` to stagger.
- Scroll entrances: add `.reveal`; `app.js` adds `.in` when it scrolls into
  view. Without JS (no `.js` class on `<html>`) everything is shown at once.
- The hero rain is a `<canvas class="rain-canvas">` inside `[data-hero]`. Drops
  part around the pointer and ripple where they land. It runs only while the
  hero is on screen and the tab is visible, at most 2x pixel density.
- The demo (`[data-demo]`) types a request, then shows each step running and
  finishing, waits for a yes, and shows the answer. Its examples use made-up
  data and are labelled as samples. The finished run is in the HTML, so the
  page makes sense with JS off or reduced motion on.

## Components

| Class                    | What it is                                         |
| ------------------------ | -------------------------------------------------- |
| `.nav-pill`              | floating, blurred navigation bar, sticky at the top |
| `.btn.btn-light`         | main action: white pill                            |
| `.btn.btn-ghost`         | second action: outlined pill                       |
| `.btn-sm`                | smaller button, used in the nav                    |
| `.chip`                  | small outlined pill above a headline               |
| `.eyebrow`               | mono capitals label with a glowing blue dot        |
| `.display`, `.display-2` | headlines                                          |
| `.lede`                  | the paragraph under a hero headline                |
| `.hero`, `.rain-canvas`, `.hero-glow` | hero band with live rain and a breathing glow |
| `.composer`              | the white message box with model badge and send button |
| `.segmented`, `.segment` | two or three option switch                         |
| `.run`, `.run-step`      | a list of agent steps; states `is-active`, `is-done`, `is-wait`, `is-approved` |
| `.tag-plan`, `.tag-tool`, `.tag-ask`, `.tag-learn` | coloured labels for kinds of step |
| `.answer`                | rAIn's reply under a run                           |
| `.values`, `.value`      | value cards with a light that follows the pointer  |
| `.loop-split`, `.ring-*` | the Ask, Plan, Act, Learn ring                     |
| `.brief`                 | the morning brief card; items appear one by one    |
| `.sample-note`           | the "example with made-up data" label              |

## Rules for new pages

1. Start from `base.html`; it brings the nav, footer and skip link.
2. Use tokens only. If a new value is needed, add a token first.
3. One white surface per screen at most: it is where the eye should go.
4. Icons are inline SVG line icons, 1.6px stroke, `currentColor`.
5. Check every page at 360px wide and with reduced motion on.
6. Keep contrast at WCAG AA or better; `--c-text-dim` on `--c-bg` is the
   lowest allowed for body text.
