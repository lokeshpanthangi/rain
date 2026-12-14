# RAIN design system

## The idea

RAIN is named for rain and for recursion, and the design takes both
literally. A single drop lands on still water and its ripples set off
smaller drops, which set off smaller ones again. That is how RAIN works:
each run leaves a note that shapes the next one.

The look is a grey monsoon afternoon, not a night sky: pale wet-stone
ground, dark charcoal ink, and one new-leaf green, the colour of the first
leaves after the monsoon breaks. Green has exactly one meaning everywhere in
the product: **this waits for you**. The Approve button is green, a step that
needs your yes is green, and the main button on a page is green because
pressing it is your decision. Nothing else is green, so it never stops
meaning that; finished steps are quiet grey. (Yellow was the first accent
and was dropped on Dec 13. Do not bring it back.)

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
| `--c-accent`     | `#9fd36a`                 | waits for you: primary buttons, Approve, steps that need a yes |
| `--c-accent-wash`| `#e8f5d8`                 | the background of a step or row that waits for you      |
| `--c-accent-deep`| `#44701c`                 | the accent as text on a light ground                    |
| `--c-ok`         | `#1f7a4d`                 | done, approved                                          |
| `--c-danger`     | `#b3261e`                 | errors and destructive actions                          |

**No blue, violet or purple, in any shade.** This is Nani's rule and it
covers everything: tokens, links, focus rings, shadows, the water shader,
3D materials and lighting. The greys lean very slightly green or warm,
never cool. A test (`no_blue_or_violet_in_the_design` in
`crates/rain-gateway/tests/routes.rs`) reads every colour in `app.css` and
`water.js` and fails if one has a blue, violet or purple hue.

Text on green is always `--c-ink` (about 10:1). Green fills always carry a
1.5px ink border, because green on mist alone is too faint to mark a
button's edge.

There is no dark mode yet. When it comes, mist and ink swap and green
stays.

## Type

One family, self-hosted from `static/fonts/` (OFL; the licence sits next
to the file). Nothing is fetched from a font service, because RAIN is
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
| `.wordmark`                   | R**AI**N in capitals, no icon; only the AI glows, with a slow leaf-green shimmer |
| `.btn.btn-primary`            | green, ink border: the action that is your decision    |
| `.btn.btn-quiet`              | paper fill, strong rule border: the other choice        |
| `.btn-sm`                     | smaller button (44px tall, still a full touch target)   |
| `.link`                       | ink, underlined, underline thickens on hover            |
| `.site-bar`                   | home page top bar: wordmark, three links, one button    |
| `.hero`, `.water`             | the hero and its Three.js canvas and SVG fallback       |
| `.run`, `.step`               | a list of agent steps; states `is-done`, `is-wait`, `is-approved`, `is-held` |
| `.tag`                        | small plain label for a kind of step (Plan, Read, Your yes) |
| `.answer`                     | RAIN's reply under a run                                |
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

> **Locked on 13 December 2026.** The commit that added this note is the
> approved baseline. Change the site only when asked, one section at a time,
> and keep everything below as it is unless that ask says otherwise:
>
> - **Pages:** home, Talk to us, Imprint, Privacy, RAIN's page and a 404, in
>   the reference site's page set and section order, in sane.ai's own words.
> - **Hero:** a still gradient with no rain, hills or motion behind it. It is
>   night at the top, with a warm dusty rose glow behind the ask box. The rose
>   fades into the How it works band over about 960px, with no visible edge.
> - **Accent:** new-leaf green `#9fd36a`, meaning only "waits for your yes".
>   No yellow anywhere. Finished steps are grey.
> - **Under the hero:** "Connect with the AI you already use" over a sliding
>   line of AI model names, hosted and open, each with its mark in one colour,
>   the same tone as the name (changed at Nani's ask on 13 Dec, after the
>   lock).
> - **Footer:** ends with a page-wide SANE in grey shades, never white.
> - **Marks:** RAIN is written in capitals, with a green shimmer on AI only.
>   sane.ai is the plain wordmark. Neither has an icon.
> - **Rules that still apply:** no blue, violet, purple or indigo, and no page
>   names the author.

RAIN is sane.ai's first product. The company's own site lives in `site/`
(static HTML, built for saneai.in with `sh site/build.sh`). It loads `app.css`
for the font, tokens and reset, `site/static/site.css` for the company mark and
footer links, and `site/static/company.css` plus `company.js` for the rest.

- **Pages.** Five, following the structure of a reference site the company
  chose: the home page (`site/index.html`), Talk to us (`site/talk/`), Imprint
  (`site/imprint/`), Privacy (`site/privacy/`) and RAIN's product page
  (`site/rain/`), plus a 404. Copy is sane.ai's own; nothing is copied from
  the reference.
- **Home, in order.** Floating pill bar (How it works, Products, Results, Talk
  to us). Hero: pill eyebrow, a huge thin headline, one line, a light pill,
  then RAIN's ask box typing sample asks, then a slow line of AI model names under "Connect with the AI you already
  use" (hosted and open models, each with a one-colour mark from the MIT-licensed
  LobeHub icon set, drawn in the name's tone; no brand colours). How it
  works: a two-tone heading beside three points on hairlines. Inside a run: a
  rounded panel, three steps on the left (one open at a time, green rule) and
  misty hills on the right with a card for each step. Products (light band):
  RAIN as one card next to two dashed "Not announced" cards, then one wide card
  for the four rules. Notes: three columns, each a short text over a tinted
  panel holding a small UI card (sage, stone, wheat). Results (dark): a sample
  case with a comparison bar and three figures. A quote over dawn hills. The
  closing call. A footer with every link that ends in the name SANE set as
  wide as the page, in grey shades darkening into the night, so the site closes on the
  company's name.
- **Subpages** share one layout: the mark and "Back to site" on top, a narrow
  column, a faint warm glow at the top, and Imprint and Privacy at the foot.
  The contact form hands the note to the visitor's own mail app (the site is
  static).
- **Placeholders.** Anything made up for now (sample case, figures, quote,
  company details, the privacy draft, the unannounced products) says so on the
  page or in a comment beside it. Replace them one section at a time.
- **The hero sky** is a still gradient, no rain and no hills: night at the
  top, a dusty rose glow (`#e8b4a8` into `#c98576`, over `#3e2522`) behind the
  ask box. The hero ends on one even dusk colour (`--k-dusk-edge`) and the
  next band starts on it and fades to night over about 960px, so the rose
  leaks down with no line between the two. Keep the rose warm, never
  toward magenta. It is a backdrop only and never marks an action; green
  still means "waits for your yes".
- **The look.** The dark ground is `#11120f` with fine grain; text `#f1f2ed`,
  secondary `#a3a79b`, quiet `#6c7066`, hairlines light at 11% to 22%. All
  greys lean green, never blue. The light band is paper into mist with a soft
  green wash in one corner.
- **Hills, not stock photos.** `company.js` draws seeded grey monsoon hills on
  canvases: mist (light layered ridges inside a run) and dawn (a warm break in
  the cloud behind the quote), with dusk and night kept for later use. Rain and
  drifting cloud stop with reduced motion; CSS gradients stand in without
  JavaScript.
- **Motion.** The ask box types, the model names slide, the run steps move on by
  themselves until someone picks one. All of it stops with reduced motion,
  off screen, or when the tab is hidden.
- **Type.** One family. Big headings at weight 300 with tight tracking; split
  headings put a quieter second sentence after the first.
- **Buttons** are pills (`.pill-light`, `.pill-line`, `.pill-dark`,
  `.pill-yes`), 44px tall at least.
- **No icons for marks.** sane.ai is the plain wordmark; RAIN is written in
  capitals with no drop. The one exception to "green means waits for your
  yes" is the soft shimmer on the AI in RAIN.
- **RAIN's product page** (`site/rain/`) is the app's home page with links
  pointed at the company site instead of the app. Keep the two in step.
- **Search and sharing.** Every public page names "sane.ai (Sane AI)" in its
  title, has a description, a canonical address on https://saneai.in, Open
  Graph and Twitter tags and the share image `site/static/og-image.png`
  (1200 by 630). The home page carries Organization and WebSite JSON-LD
  (name sane.ai, also known as Sane AI, contact hello@saneai.in, no person's
  name). `site/robots.txt` lets every crawler in and points to
  `site/sitemap.xml`; the 404 page is noindex. A test
  (`site_pages_are_ready_for_search`) keeps this true. Add any new page to
  the sitemap and give it the same head tags.
- Class names on the company pages start with `k-` so they never meet the
  app's own (`.hero`, `.run`, `.step` and the rest belong to `app.css`).
- The same rules hold: no blue, violet or purple (the colour test reads the
  site's files too), and no page names the author.

### Home page fixes (Dec 14, Nani's phone review)

- The closing call and the footer share one ellipse of green glow, cut in
  two at their border, and the footer has no top line, so the colour runs
  into the footer with no edge.
- "Why we ask" sits close to the closing call: no bottom padding on the
  section and no margin under its heading.
- Inside a run on phones (under 960px wide, 560px tall or more): the panel
  pins under the floating bar inside a 250svh wrapper, and the scroll
  through the wrapper picks the step, so only the step text, its card and
  three small progress dashes change. Wider screens keep the two columns.
- The floating bar frosts what is behind it (backdrop blur), or is near
  solid where blur isn't supported, so page text never shows through.

## RAIN's page on the site (/rain/, Dec 14 redesign, third version)

Nani turned down the first redesign ("too many cards"), liked the second
version's phone, and asked for this round: fit phones, no play buttons, no
"demo" wording anywhere, a working side menu, no line between the chat and
the input bar, "asks" and "acts" highlighted, a real dark theme, and the
brains section cut to its heading plus one name at a time. The page stands on
its own files, `site/static/rain.css` and `site/static/rain.js`.

- The phone is the only framed object. Everything else is large type on the
  ground, with hairlines only where rows need splitting.
- Headline: "asks" and "acts" are set in green text, no underline or band
  (Nani, Dec 14). The words turn from ink to green once on load. Light uses
  #4f8a22 so the words stay readable on stone; dark uses leaf green #9fd36a.
- Wide screens (900px and up): the phone sits beside the hero and stays
  pinned while four steps scroll past; each step plays its scene in the
  phone, the others fade back. Once a visitor types, the phone is theirs.
- Narrow screens: no pinning. The phone follows the hero, sized to the page
  margins (max 372px), and each step has its chat as plain bubbles under it
  that slide in once. Nothing in the phone may set its width: the dock is a
  `minmax(0, 1fr)` grid and the suggestion row scrolls inside it with an
  edge fade that moves to show which way there is more. `html, body` clip
  sideways overflow as a last guard.
- The phone: no line under the top bar or above the input bar; the chat
  fades out under the bar instead. The menu button opens a side panel (new
  chat, four chats that each play their run, and Look: Light or Dark) that
  slides in over a dim layer; Escape, the close button or the layer close
  it, and focus goes back to the menu button.
- Light and dark: one switch in the top bar and the Look control in the
  phone set the same theme for the page and the phone, kept in local
  storage; default is light. Dark is layered charcoal (#0e0f0d ground,
  lighter surfaces as they come forward, faint inner highlights), a soft
  light halo behind the phone, a phone frame with a lit edge, and a green
  edge and glow only on cards that wait for a yes.
- Brains: heading, then one name at a time (Claude, OpenAI, Gemini,
  OpenRouter, Groq, Ollama, any OpenAI-format server, the model on your
  phone) rising in and out, each with its company's real mark beside it. It
  stops off screen, and shows as a plain list without JS or with reduced
  motion. Marks come unaltered from Simple Icons 16.41.0 (CC0) in each
  brand's own colour, as files in `site/static/brands/`; Nani allowed real
  logos to keep their colours, blue and violet included ("Yes, logos
  only"), and the test only_brand_marks_keep_their_own_colours keeps that
  exception to those four files. Simple Icons has no OpenAI or Groq mark,
  so those two show the name only. The black Ollama mark turns white in
  dark. "Any server" and "the model on your phone" get plain ink line icons
  of our own. The line under the list says the names belong to their
  owners, who don't endorse RAIN.
- Every button and pill centres its text (snippet buttons are spans, so
  they are inline-flex). The chat list never stops the page from scrolling:
  its overscroll is auto, so a swipe it can't use moves the page.
- Footer: the big RAIN is one plain grey, no green on "AI" (Nani, Dec 14).
- No visible text calls the phone a demo or the replies scripted. A message
  it has no script for gets an honest answer: how it would take the task,
  and that the app runs it on your own calendar and mail.
- Green means only "waits for your yes"; the download buttons are ink.
- Without JavaScript every step shows at full strength with its chat, the
  menu button is disabled and the theme switch is hidden.
- Inspiration (read Dec 14): granola.ai, poke.com, culturedcode.com/things.

## Rules for new pages

1. App pages extend `app.html`; public pages extend `base.html`.
2. Use tokens only. A new value gets a token first.
3. Green means "waits for you". Do not use it for decoration or emphasis.
4. One primary (green) button per view at most.
5. Buttons start with a verb and say what happens ("Approve and send",
   not "OK").
6. Every input has a visible label; placeholders only show a format.
7. Empty states say what will appear and offer one next step.
8. Icons are inline SVG line icons, 1.6px stroke, `currentColor`, 20px.
9. Check every page at 375px, 768px and 1280px, with the keyboard only,
   and with reduced motion on.
10. The author's name never appears on a web page; it belongs in the
    README and on GitHub. A test enforces this.

## Phone app screens (Dec 14 polish)

A first pass before the full app redesign, which waits on an approved mock-up.

- Direction: a private assistant on your phone that plans the work and stops for your yes. Calm, exact, a little warm.
- Signature: the leaf dot with "Waits for your yes", used only where a step waits on the person. The ask-first card is the one place with the leaf-green wash. Saying no there is a plain button, never red.
- Spacing on a 4-point grid (4, 8, 12, 16, 20, 24, 32). Weights 400 and 500. Buttons and fields have a 10 corner, cards and bubbles 16. No pill buttons.
- Icons: one line set, 1.5 stroke on a 24 grid, drawn in the app (RainIcons on Android, SF Symbols on iPhone).
- The current tab shows a short ink line under its name, not a colour.
- Headings and labels have no trailing full stop.

References read, not copied: unslop by Damir Sokolovsky (github.com/heydamir/unslop, CC BY 4.0) for the pass order and spacing, type and icon rules; hallmark (github.com/Nutlope/hallmark) for app-screen states and where the accent goes; astryx (github.com/meta/astryx) design docs on spatial hierarchy. Hairline and 21st.dev make web components, so they were not used for the native apps.
