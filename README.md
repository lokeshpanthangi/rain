# RAIN

**R**ecursive **A**rtificial **I**ntelligence by **N**ani — a personal
assistant written entirely in Rust.

RAIN is one Rust server (Tokio + Axum + SQLite) that holds the agent, memory,
routines and channels. The web app is rendered by that same server with
Askama templates and htmx, so there is no JavaScript build step. Phone apps
come later as thin native UIs over a shared Rust core.

> Crate and binary names stay lowercase (`rain-*`) because Cargo needs that.
> The product name is **RAIN**.

## Run it

Needs Rust 1.94 or newer (sqlx 0.9 needs it).

```sh
cp .env.example .env          # optional: local overrides
cargo run                     # builds and starts rain-server
```

Then open <http://127.0.0.1:3000/>. The health check is at
<http://127.0.0.1:3000/healthz>.

The database (`data/rain.db`) is created and migrated on first start.

The app pages need an account. On a new server, `rain-server` writes a
one-time setup code to its log (`no owner account yet: ... enter the setup
code ABCD-...`). Open <http://127.0.0.1:3000/setup>, enter the code and
make the owner account. The setup page closes once an account exists, and
only someone who can read the server's log can use it.

The sign-in cookie is `Secure`, which browsers accept over HTTPS and on
`localhost`/`127.0.0.1`. To try it over plain HTTP from another machine,
set `RAIN_SERVER__SECURE_COOKIES=false`.

## Check it

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Configuration

Read in this order, later layers winning:

1. Built-in defaults
2. `rain.toml` in the working directory, or the file named in `RAIN_CONFIG`
   (see `config/rain.example.toml`)
3. Environment variables prefixed `RAIN_`, with `__` between nested keys,
   e.g. `RAIN_SERVER__PORT=8080`

Secrets (API keys, the encryption key) only ever come from the environment or
a local `.env`, which git ignores. `.env.example` lists every variable.

## Layout

```
rain/
  Cargo.toml                 workspace; every dependency version lives here once
  crates/
    rain-types/              shared types; no I/O, so the phone core can reuse them
    rain-config/             layered config (defaults → rain.toml → RAIN_* env)
    rain-store/              SQLite pool, migrations/, all data access
    rain-gateway/            Axum routes, templates/ (Askama), static/ (CSS, htmx)
    rain-llm/                Provider trait, Anthropic + OpenAI-compatible clients, router, cost meter   [stub]
    rain-agent/              agent loop, prompt assembly, context compression                         [stub]
    rain-tools/              Tool trait, built-in tools, MCP client, WASM sandbox                     [stub]
    rain-memory/             MEMORY.md / USER.md / SOUL.md, search, skills store                      [stub]
    rain-scheduler/          jobs, cron, script-first routines                                       [stub]
    rain-channels/           Channel trait; WebSocket, Telegram, WhatsApp, email                     [stub]
    rain-connectors/         Gmail and Google Calendar over OAuth                                    [stub]
    rain-core/               phone-side Rust core exposed through UniFFI                             [stub]
    rain-local-llm/          llama.cpp backend for on-device models                                  [stub]
  apps/
    server/                  rain-server: the one server binary
    cli/                     rain: admin commands and terminal chat                                  [stub]
    android/                 Kotlin + Jetpack Compose app                                            [later]
    ios/                     SwiftUI app                                                             [later]
  config/                    example config file
  docs/PLAN.md               the web app build plan, task by task
  docs/DESIGN.md             design tokens, components and rules for new pages
  skills/                    bundled SKILL.md files                                                  [later]
  deploy/                    systemd, Caddy, backups                                                 [later]
```

`[stub]` crates compile but are empty; `docs/PLAN.md` says which task fills
each one.

## Design

The web app's look (colours, type, spacing, motion and components) is written
down in [`docs/DESIGN.md`](docs/DESIGN.md). Every page uses those tokens.

Two third-party files ship inside the binary, each with its licence beside it:
Three.js 0.187.0 (MIT) under `crates/rain-gateway/static/vendor/`, used only by
the home page's water, and the Atkinson Hyperlegible Next font (SIL OFL) under
`crates/rain-gateway/static/fonts/`.

## The sane.ai site

`site/` holds the static website for sane.ai, the company behind RAIN: the
company page (`site/index.html`), RAIN's product page (`site/rain/`) and a
404 page. Build it with:

```sh
sh site/build.sh
```

That copies the pages and the shared styles, scripts, font and Three.js into
`site/dist/`, which any static host can serve (for Cloudflare Pages: build
command `sh site/build.sh`, output directory `site/dist`). Nothing is deployed
from this repository yet.

## Plan

See [`docs/PLAN.md`](docs/PLAN.md) for the web app tasks (W0–W12) in build
order and how each will be handled.

## Author

RAIN is designed and built by Nani. The author is credited here and on
GitHub only; the web app itself carries no personal name.
