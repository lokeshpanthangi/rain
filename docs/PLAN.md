# RAIN web app: build plan

**RAIN** — **R**ecursive **A**rtificial **I**ntelligence by **N**ani.

This is the task-by-task plan for RAIN's web app, in build order. The web app
is the first front door to the assistant: one Rust server (Tokio + Axum +
SQLite) that renders its own pages with Askama templates and htmx. There is no
JavaScript build step and no frontend framework.

The wider product plan (phone apps, channels, cost model, milestones M0–M4)
lives in the "Rain: Rust personal assistant plan" doc. This file covers only
the web app and the crates it needs. Each task is one pull request (or a few),
and each ends with `cargo fmt`, `cargo clippy -D warnings` and `cargo test`
passing.

## Ground rules for every task

- **One binary.** Everything runs in `rain-server`. No Node, no Redis, no
  separate database server.
- **Crate boundaries are the architecture.** Handlers live in `rain-gateway`,
  SQL lives only in `rain-store`, model calls only in `rain-llm`, the loop only
  in `rain-agent`. A crate never reaches past its neighbour.
- **Server-rendered first.** A page must work as plain HTML forms; htmx then
  swaps fragments in place. Fragments are Askama templates under
  `templates/partials/`.
- **New schema = new migration file.** `crates/rain-store/migrations/NNNN_name.sql`.
  Never edit a migration that has been merged.
- **No paid API calls in tests.** Model replies are recorded and replayed with
  `wiremock`. HTML is checked with `insta` snapshots where it helps.
- **One look.** Every page follows `docs/DESIGN.md` and uses its CSS tokens.
- **Secrets only from the environment.** `.env` stays local; `.env.example`
  lists every variable with a fake value.
- **Anything that sends, pays, deletes or books waits for the user's yes** on
  the approvals page (W6).

## Task list (build order)

| #   | Task                                   | Main crates                     | Depends on |
| --- | -------------------------------------- | ------------------------------- | ---------- |
| W0  | Workspace skeleton (this PR)           | all                             | –          |
| W1  | Core schema: users, conversations, messages | rain-types, rain-store     | W0         |
| W2  | Sign-in for the owner, sessions, CSRF  | rain-gateway, rain-store        | W1         |
| W3  | Chat page (no model yet: echo)         | rain-gateway                    | W2         |
| W4  | Model access: Provider trait + two clients, cost log | rain-llm, rain-store | W1    |
| W5  | Streaming replies to the browser       | rain-gateway, rain-llm          | W3, W4     |
| W6  | Agent loop, tools and the approvals page | rain-agent, rain-tools, rain-gateway | W5 |
| W7  | Memory pages and search                | rain-memory, rain-gateway       | W6         |
| W8  | Routines page and scheduler            | rain-scheduler, rain-gateway    | W6         |
| W9  | Settings and connectors (Gmail, Calendar) | rain-connectors, rain-gateway | W6        |
| W10 | Usage and cost page, per-user budgets  | rain-llm, rain-gateway          | W4         |
| W11 | Admin CLI                              | apps/cli                        | W2         |
| W12 | Hardening and deploy                   | deploy/, rain-gateway           | all        |

---

### W0 — Workspace skeleton (done in this PR)

**What:** Cargo workspace with `crates/` and `apps/`, layered config, SQLite
pool with migrations, Axum router with a home page, `/healthz`, a 404 page and
compiled-in CSS. Stub crates for everything later tasks fill in.

**How it was handled:**
- `rain-config` loads defaults → `rain.toml` (or the file in `RAIN_CONFIG`) →
  `RAIN_*` env vars (`__` between nested keys) with figment.
- `rain-store::connect` opens SQLite in WAL mode with foreign keys and a busy
  timeout, creating the folder if needed; `rain-store::migrate` runs the
  migrations embedded with `sqlx::migrate!`.
- `rain-gateway::router(AppState)` merges one small router per area
  (`routes/pages.rs`, `routes/health.rs`, `routes/assets.rs`) and adds request
  tracing and a 30-second timeout.
- `apps/server` wires it together and shuts down cleanly on Ctrl-C or SIGTERM.
- Tests: config layering (figment `Jail`), migrations on a fresh database,
  every route against an in-memory database.

**Done when:** `cargo run` serves `http://127.0.0.1:3000/` and `/healthz`
returns `{"status":"ok",...}`.

### W1 — Core schema

**What:** the tables everything else hangs off.

**How:**
- Migration `0002_core.sql`: `users` (id, display name, created_at),
  `conversations` (id, user_id, title, created_at, updated_at), `messages`
  (id, conversation_id, role `user|assistant|tool|system`, content, token
  counts, created_at). IDs are ULID text so they sort by time and are safe in
  URLs.
- `rain-types`: `UserId`, `ConversationId`, `MessageId` newtypes, `Role`
  enum, `Message` struct. No I/O, so `rain-core` can reuse them on the phone.
- `rain-store`: `users.rs`, `conversations.rs`, `messages.rs` modules with
  plain async functions (`create_conversation`, `list_conversations`,
  `append_message`, `recent_messages`).
- An FTS5 virtual table over `messages.content` with triggers, ready for W7.

**Tests:** round-trip each function on an in-memory database; deleting a
conversation removes its messages (foreign keys).

**How it was handled (done):**
- Ids are typed ULIDs (`ulid` crate). One process-wide monotonic generator
  means ids made in the same millisecond still sort in order.
- `messages` has an explicit `seq INTEGER PRIMARY KEY` next to its ULID `id`.
  It keeps write order and is the rowid the FTS5 index points at; a hidden
  rowid could be renumbered by `VACUUM` and break the index.
- The FTS5 table is external-content (no second copy of the text), folds
  accents (`remove_diacritics 2`) and follows inserts, deletes and edits by
  trigger, including cascade deletes.
- Every conversation read or change takes the owner's `UserId`, so a
  handler that forgets an ownership check still can't reach another user's
  chat. `append_message` also moves the conversation's `updated_at` forward
  in the same transaction.
- Times are RFC 3339 UTC text from SQLite, kept as `String` in `rain-types`
  so that crate needs no date library.
- sqlx 0.9 refuses SQL built at run time, so shared column lists are
  `concat!` macros.

### W2 — Sign-in, sessions and CSRF

**What:** only the owner (and later invited users) can open the app.

**How:**
- Owner account created from the CLI (`rain user add`, W11) or, on first run,
  a one-time setup page that only works while `users` is empty.
- Passwords hashed with `argon2`. Sessions are random 32-byte tokens stored
  hashed in a `sessions` table, sent as an `HttpOnly; Secure; SameSite=Lax`
  cookie. Sessions expire after 30 days idle.
- An Axum extractor `CurrentUser` that redirects to `/login` when missing.
- CSRF: a per-session token in a hidden form field and an `hx-headers`
  attribute on `<body>`, checked by middleware on every non-GET request.
- Rate limit on `/login` (in-memory, per IP) to slow down guessing.

**Tests:** login success and failure, protected route redirects, POST without
a CSRF token is rejected.

**How it was handled (done):**
- First-run setup needs a one-time code (16 Crockford base32 characters)
  that `rain-server` writes to its log while no account exists. Without it,
  anyone who reached a freshly deployed server first could claim it. The
  owner insert is a single `INSERT ... WHERE NOT EXISTS (SELECT 1 FROM
  users)`, so two people racing the page can't both become owner.
- Migration `0003_auth.sql`: `logins` (username, case-insensitive, and the
  Argon2id PHC string) kept apart from `users`, and `sessions` (SHA-256 of
  the token, per-session CSRF token, `last_seen_at`). A session ends after
  30 idle days; `last_seen_at` is bumped at most once an hour. Setting a new
  password ends every session for that user. Idle sessions are swept on
  start.
- Cookie: `__Host-rain_session`, `HttpOnly; Secure; SameSite=Lax; Path=/`.
  `server.secure_cookies = false` drops `Secure` (and the `__Host-` prefix)
  for testing over plain HTTP.
- CSRF middleware (`csrf.rs`) on every non-GET request: the `Origin` must
  name this host (or, without `Origin`, `Sec-Fetch-Site` may not be
  `cross-site`); with a live session, the token must match from the
  `X-CSRF-Token` header (htmx, via `hx-headers` on `<body>`) or the `csrf`
  form field. The middleware stores the session it found so the
  `CurrentUser` extractor doesn't look it up twice.
- `CurrentUser` redirects to `/login?next=...` (or answers htmx with
  `HX-Redirect`). `next` is only ever a path on this site.
- Sign-in rate limit (`limiter.rs`): 10 failures per address per 15 minutes,
  in memory. The address is the TCP peer, or the last `X-Forwarded-For`
  entry when `server.trust_forwarded_for` is on (only behind Caddy). An
  unknown username still runs one Argon2 check, so timing doesn't reveal
  which usernames exist.
- Argon2 runs on a blocking thread; dev builds optimise `argon2` and
  `blake2` so tests stay fast.

### W3 — Chat page (echo first)

**What:** the main screen: conversation list on the left, messages on the
right, a message box at the bottom.

**How:**
- Vendor htmx 2.x into `crates/rain-gateway/static/htmx.min.js` (pinned
  version, served from our own origin so the CSP stays strict).
- Routes: `GET /chat` (list), `GET /chat/{id}` (one conversation),
  `POST /chat/{id}/messages` (send). The form works without JavaScript; with
  htmx it posts via `hx-post` and appends the returned fragment
  (`partials/message.html`).
- Until W4 the "assistant" echoes the message back, so the whole page flow is
  testable with no model.

**Tests:** send a message, see it stored and rendered; snapshot the fragment
with `insta`.

**How it was handled (done):**
- htmx 2.0.11 is vendored at `static/vendor/htmx-2.0.11/htmx.min.js` (with a
  pre-gzipped copy and its licence), taken from the npm registry and checked
  against npm's sha512. The versioned folder lets it be cached for a year.
- `POST /chat` starts a conversation with its first message, titled from that
  message. `GET /chat/{id}` and `POST /chat/{id}/messages` as planned. An id
  that is malformed or belongs to someone else is a 404, never a 403.
- Without JS the form posts and redirects to `/chat/{id}#latest`. With htmx the
  reply is just the two new `<li>` items, appended to the list. An empty or
  over-long message is a 422 with a plain reason (shown under the box by
  `static/chat.js`, which also adds Ctrl/Cmd+Enter to send).
- The CSRF token rides in an `hx-headers` attribute on `<body>` for htmx and
  in a hidden field for plain forms.
- Tests are plain asserts in `tests/chat.rs` rather than `insta` snapshots, to
  keep the dependency list short; they cover storing, rendering, escaping,
  the fragment, the redirect, 404s across users, 422s and list order.

### W4 — Model access (`rain-llm`)

**What:** call cheap cloud models first, stronger ones on escalation, and
record what every call costs.

**How:**
- `Provider` trait: `async fn complete(&self, req) -> Result<Completion>` and
  `fn stream(&self, req) -> impl Stream<Item = Result<Delta>>`.
- Two implementations over `reqwest`: Anthropic Messages and
  OpenAI-compatible chat (covers OpenAI, Gemini, DeepSeek, OpenRouter, Groq,
  Ollama, llama.cpp). A small SSE parser shared by both.
- Prompt caching: the request type keeps a stable prefix (system prompt, tool
  list, memory snapshot) and puts the cache marker after it.
- `Router`: picks the cheap default model unless the task is flagged as
  planning, long writing or many tool steps.
- Cost meter: a `usage` table (migration `0004_usage.sql`) with model, input,
  cached and output tokens and cost in micro-dollars per call. Prices come
  from config, not code.
- Keys from env only: `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`,
  `OPENAI_BASE_URL`, `GEMINI_API_KEY`.

**Tests:** `wiremock` replays recorded responses for both formats, including
streamed ones and error cases (429, 5xx, cut-off stream).

### W5 — Streaming replies to the browser

**What:** the assistant's reply appears word by word.

**How:**
- One WebSocket endpoint, `GET /ws`, shared later with the phone app. Messages
  are small JSON events from `rain-types` (`token`, `tool_call`,
  `approval_needed`, `done`, `error`).
- The web page uses the htmx WebSocket extension; the server sends HTML
  fragments for the browser (`hx-swap-oob`) and JSON for other clients,
  chosen at connect time.
- Sending a message stores it, starts the model call on a Tokio task, and
  streams deltas; the finished reply is stored once, with its usage row.
- Cancel button closes the stream and stores what arrived so far.

**Tests:** a WebSocket test client against the router with a fake provider
that yields scripted deltas.

### W6 — Agent loop, tools and approvals

**What:** the assistant can use tools; risky ones wait for a yes.

**How:**
- `rain-tools`: `Tool` trait (name, description, JSON Schema via `schemars`
  from the argument struct, `risk: Safe | NeedsApproval`, `async fn run`).
  Start with safe built-ins: current time, web fetch (read only), memory read.
- `rain-agent`: builds the prompt in a fixed order (system, tools, memory
  snapshot, skill names, history), runs the model, executes tool calls, loops
  until a final answer or a step limit.
- Approvals: a `NeedsApproval` tool call is stored in an `approvals` table
  (migration) and the turn pauses. `/approvals` lists pending items with
  Approve / Decline buttons (htmx); the decision resumes the turn.

**Tests:** scripted provider asks for a tool, the tool runs, the loop ends;
an approval-required tool pauses until approved, and a decline is reported to
the model.

### W7 — Memory pages and search

**What:** see and edit what RAIN remembers, and search past chats.

**How:**
- `rain-memory`: `MEMORY.md`, `USER.md` and `SOUL.md` stored as rows of
  markdown per user, with version history.
- `/memory`: view and edit each file (plain `<textarea>`, saved with htmx).
- `/search?q=`: FTS5 over messages (from W1), results link to the
  conversation. Vector search (sqlite-vec + fastembed) comes later behind a
  Cargo feature.

### W8 — Routines page and scheduler

**What:** recurring jobs such as a morning brief.

**How:**
- `rain-scheduler`: `jobs` table, cron parsing with `croner`, a Tokio worker
  that wakes for due jobs. Each job runs a plain-code check first and calls a
  model only when something changed.
- `/routines`: list, create (cron or presets like "every weekday at 8"),
  pause, delete, and see recent runs.
- Results land in a conversation and, later, as push notifications.

### W9 — Settings and connectors

**What:** account settings, model choices and connected accounts.

**How:**
- `/settings`: display name, time zone, default model, daily budget.
- `rain-connectors`: Google OAuth for Gmail and Calendar (read only first).
  Tokens encrypted at rest with `chacha20poly1305`, key from
  `RAIN_SECRET_KEY`. Each connector behind its own Cargo feature.

### W10 — Usage and cost page, budgets

**What:** see what the assistant costs, and cap it.

**How:** `/usage` shows tokens and cost per day and per model from the
`usage` table (plain HTML table plus a small inline SVG bar chart rendered on
the server). Per-user daily budget: past it, the router drops to the cheap
model, then pauses with a clear message.

### W11 — Admin CLI

**What:** `rain` command for the server owner.

**How:** `clap` subcommands sharing `rain-config` and `rain-store`:
`rain migrate`, `rain user add`, `rain user reset-password`,
`rain chat` (terminal chat through the same agent loop).

### W12 — Hardening and deploy

**What:** safe to put on the internet.

**How:**
- Security headers (CSP allowing only our own scripts, HSTS,
  `X-Content-Type-Options`, `Referrer-Policy`), request body size limits.
- `deploy/`: systemd unit, Caddy reverse proxy with automatic HTTPS, nightly
  SQLite backup with `VACUUM INTO`, log rotation.
- CI: release build artefact for Linux x86_64; `cargo-deny` for licences and
  advisories.

## What is deliberately not in the web app yet

Phone apps (`rain-core`, `rain-local-llm`, `apps/android`, `apps/ios`),
Telegram/WhatsApp/email channels, the MCP client, the WASM sandbox and
sub-agents. Their crates exist as stubs so the layout is settled, and the
milestone plan says when each arrives.
