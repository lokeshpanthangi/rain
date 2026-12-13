# rAIn design system

## The idea

rAIn is named for rain and for recursion, and the design takes both
literally. A single drop lands on still water and its ripples set off
smaller drops, which set off smaller ones again. That is how rAIn works:
each run leaves a note that shapes the next one.

The look is a grey monsoon afternoon, not a night sky: pale wet-stone
ground, dark charcoal ink, and one bright raincoat yellow. Yellow has exactly
one meaning everywhere in the product: **this waits for you**. The
Approve button is yellow, a step that needs your yes is yellow, and the
main button on a page is yellow because pressing it is your decision.
Nothing else is yellow, so it never stops meaning that.

The memorable thing lives in one place: the water in the home page hero,
drawn with Three.js as a field of ink dots that you can drop rain into.
Everything around it stays quiet: flat colour, hairline rules, plain type,
no glass, no gradients, no glow.

How this was decided: the UXKIN reference library wasn't connected, so this
direction is not based on a survey of comparable sites. It comes from the
product itself (the name, the four values), from the earlier dark version
that felt static and too close to a site Nani pointed to, and from the
frontend-design and anti-slop rules: no purple-blue gradients, no glass,
no identical feature cards, no mono capital labels.

All values live once, as CSS custom properties at the top of
`crates/rain-gateway/static/app.css`. Pages use the names, never raw values.

## Colour

| Token            | Value                     | Role                                                    |
| ---------------- | ------------------------- | ------------------------------------------------------- |
| `--c-mist`       | `#e9ebe6`                 | page ground                                             |
| `--c-mist-deep`  | `#dde0d9`                 | sunken areas: the app rail, the conversation list, code |
| `--c-paper`      | `#f6f7f3`                 | raised surfaces: panels, the composer, inputs           |
| `--c-ink`        | `#161814`                 | text, icons, the water dots, focus rings                |
| `--c-ink-soft`   | `#4f544b`                 | secondary text (6.4:1 on mist)                          |
| `--c-rule`       | `rgb(22 24 20 / .14)`     | hairlines between rows and around panels                |
| `--c-rule-strong`| `rgb(22 24 20 / .36)`     | input and quiet-button borders (3:1 or better)          |
| `--c-yellow`     | `#ffce1f`                 | waits for you: primary buttons, Approve, steps that need a yes |
| `--c-yellow-wash`| `#fff3c4`                 | the background of a step or row that waits for you      |
| `--c-ok`         | `#1f7a4d`                 | done, approved                                          |
| `--c-danger`     | `#b3261e`                 | errors and destructive actions                          |

**No blue, violet or purple, in any shade.** This is Nani's rule and it
covers everything: tokens, links, focus rings, shadows, the water shader,
3D materials and lighting. The greys lean very slightly green or warm,
never cool. A test (`no_blue_or_violet_in_the_design` in
`crates/rain-gateway/tests/routes.rs`) reads every colour in `app.css` and
`water.js` and fails if one has a blue, violet or purple hue.

Text on yellow is always `--c-ink` (11.9:1). Yellow fills always carry a
1.5px ink border, because yellow on mist alone is too faint to mark a
button's edge.

There is no dark mode yet. When it comes, mist and ink swap and yellow
stays.

## Type

One family, self-hosted from `static/fonts/` (OFL; the licence sits next
to the file). Nothing is fetched from a font service, because rAIn is
private by default.

**Atkinson Hyperlegible Next** (`--font-text`, and `--font-display`
points at it too), variable from 200 to 800. It was drawn so letters can't
be mistaken for each other, which fits an assistant whose promise is that
you always see exactly what it will do. Headings use it light and large
with tight tracking; body text uses it at 400. One family keeps the page
quiet so the water can be the loud part. (A display grotesque was tried
first and dropped: it is one of the faces generated sites reach for.)

| Token          | Size (px)            | Line height | Use                      |
| -------------- | -------------------- | ----------- | ------------------------ |
| `--fs-hero`    | fluid 44 to 108      | 0.95        | the home page headline only |
| `--fs-h1`      | fluid 34 to 60       | 1.02        | section headings, app page titles on wide screens |
| `--fs-h2`      | fluid 24 to 32       | 1.12        | sub-headings, value statements |
| `--fs-lede`    | 20                   | 1.45        | the paragraph under a heading |
| `--fs-body`    | 17                   | 1.55        | body text                |
| `--fs-small`   | 15                   | 1.45        | step text, meta, notes   |
| `--fs-tiny`    | 13                   | 1.35        | tags, the footer         |

- Headings: weight 380 (`--fw-heading`), tracking -0.03em (hero -0.045em).
- Body: weight 400; strong is 700. Sentence case everywhere. No all-caps
  labels, no monospace labels.
- Body lines stay under 68 characters (`--measure`).

## Space and layout

- 4px base: `--s-1` 4, `--s-2` 8, `--s-3` 12, `--s-4` 16, `--s-5` 24,
  `--s-6` 32, `--s-7` 48, `--s-8` 64, `--s-9` 96, `--s-10` 128.
- Sections are `--s-10` apart on wide screens, `--s-9` on phones.
- Content width `--wide` 1240px; reading width `--measure` 68ch.
- Everything is left aligned. Nothing on the home page is centred.

## Shape and depth

- Radii: `--r-s` 6px (tags, inputs), `--r-m` 10px (buttons), `--r-l` 16px
  (panels). No pills.
- One shadow, `--shadow-raised`, only on the demo run panel and the
  composer: the things you are meant to touch.
- Borders are hairlines (`--c-rule`). No blur, no glass, no gradient fills.

## Motion

Tokens: `--ease-out` (cubic-bezier(.23, 1, .32, 1)) for anything entering
or answering a press, `--ease-in-out` (cubic-bezier(.77, 0, .175, 1)) for
things that move on screen, `--t-press` 120ms, `--t-ui` 200ms,
`--t-enter` 420ms.

Rules:

1. One ambient moment: the water. Nothing else moves on its own, and
   sections do not fade in as you scroll.
2. Everything else moves only because you did something: pressing a
   button shrinks it to 0.97, approving a step turns it green and reveals
   the answer, a new tab bar page slides nothing (app pages never animate
   between each other).
3. Only `transform` and `opacity` animate.
4. App pages carry no decorative motion at all; you will see them many
   times a day.
5. `prefers-reduced-motion: reduce`: the water renders one still frame
   and stops, the demo shows its finished run, transitions are removed.

### The water (`static/water.js`)

- Three.js 0.187.0, vendored under `static/vendor/three-0.187.0/` (MIT,
  licence alongside) and served gzipped. Loaded only on the home page,
  only after the page has painted, and only when WebGL works and the
  visitor has not asked to save data. A tree-shaken build would be much
  smaller; that needs a bundler run, which we haven't set up.
- A grid of ink points on a plane, seen low and in perspective. Each drop
  is a damped ring wave computed in the vertex shader from a buffer of up
  to 64 drops `(x, z, start time, strength)`.
- Recursion: when a drop lands, it schedules three smaller drops where its
  ring will be, and each of those schedules two more. Ambient rain starts
  one level down, so your own taps make the biggest, deepest echoes.
- Pointer: moving over the water drops light rain; a click or tap drops a
  full-strength drop. Touch scrolling still works.
- It renders only while the hero is on screen and the tab is visible, at
  most 1.75x pixel density, and drops to a coarser grid if frames run slow.
- Without WebGL or JavaScript an inline SVG of still ripples stands in.

## Components

| Class                         | What it is                                              |
| ----------------------------- | ------------------------------------------------------- |
| `.wordmark`                   | the drop mark plus r**AI**n; the AI is heavier, never a gradient |
| `.btn.btn-primary`            | yellow, ink border: the action that is your decision    |
| `.btn.btn-quiet`              | paper fill, strong rule border: the other choice        |
| `.btn-sm`                     | smaller button (44px tall, still a full touch target)   |
| `.link`                       | ink, underlined, underline thickens on hover            |
| `.site-bar`                   | home page top bar: wordmark, three links, one button    |
| `.hero`, `.water`             | the hero and its Three.js canvas and SVG fallback       |
| `.run`, `.step`               | a list of agent steps; states `is-done`, `is-wait`, `is-approved`, `is-held` |
| `.tag`                        | small plain label for a kind of step (Plan, Read, Your yes) |
| `.answer`                     | rAIn's reply under a run                                |
| `.values`, `.value`           | the four values as rows: statement left, the detail right |
| `.runs-compare`               | three runs of the same request side by side, shrinking  |
| `.sample-note`                | "Example with made-up data" note under any sample       |
| `.app`, `.rail`, `.tabbar`    | app layout: side rail at 900px and up, tab bar below    |
| `.page-head`                  | app page title and one-line description                 |
| `.empty`                      | empty state: heading, one sentence, one action          |
| `.field`, `.input`, `.label`  | form field with a visible label                         |
| `.composer`                   | the message box at the bottom of chat                   |
| `.settings-list`              | rows of settings with their current state               |

## The sane.ai site

rAIn is sane.ai's first product. The company's own site lives in `site/`
(static HTML, built for saneai.in with `sh site/build.sh`) and uses this same
system: the tokens, type, buttons and site bar all come from `app.css`, and
`site/static/site.css` only adds the company sections.

- **The idea.** Sane means sound judgement. The hero is a spirit level: it tips
  toward the pointer (or a drag on touch screens) and always settles back to
  level, with a live angle readout on its side. That is the one moving thing on
  the page. With reduced motion or without JavaScript it sits still at 0.0°.
- **Yellow on the company site** is the level's vial, used as the company mark
  and as the small level glyph beside each rule in "How we build". Inside a
  product, yellow still means "waits for your yes".
- **Products** are shown one per raised panel with a real sample of the product
  beside them (rAIn's is a phone showing a run that waits for a yes). An
  unannounced product gets one dashed line, never a made-up name.
- **rAIn's product page** (`site/rain/`) is the app's home page with links
  pointed at the company site instead of the app. Keep the two in step.
- The same rules hold: no blue, violet or purple (the colour test reads the
  site's files too), and no page names the author.

## Rules for new pages

1. App pages extend `app.html`; public pages extend `base.html`.
2. Use tokens only. A new value gets a token first.
3. Yellow means "waits for you". Do not use it for decoration or emphasis.
4. One primary (yellow) button per view at most.
5. Buttons start with a verb and say what happens ("Approve and send",
   not "OK").
6. Every input has a visible label; placeholders only show a format.
7. Empty states say what will appear and offer one next step.
8. Icons are inline SVG line icons, 1.6px stroke, `currentColor`, 20px.
9. Check every page at 375px, 768px and 1280px, with the keyboard only,
   and with reduced motion on.
10. The author's name never appears on a web page; it belongs in the
    README and on GitHub. A test enforces this.
