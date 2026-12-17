# rain-evals: prompt tests for Mira

`mira-evals` sends casual, real-life asks to RAIN's own agent loop
(`RainCore::send_message`, the same code the phone runs) and scores what Mira
does: which tools she calls, which pages she opens, what cards RAIN shows, and
how the reply reads.

The asks are written the way people text: short, vague, typos, a bit of
Hinglish ("search atleast 15 and find the best sweater under 1500",
"order boat airdopes 141 on amazon, cod pls", "find me cheapest flight hyd
to blr on 30th"), with follow-ups mid-task ("any under 2k tho?",
"anything after 6pm?").

## Nothing real is ever bought

The phone browser in these tests is fake. Amazon, Flipkart, Myntra,
BookMyShow, District, MakeMyTrip, Cleartrip, ixigo, Goibibo, Skyscanner and
Google Flights are fixture sites served from `src/web.rs`, with real-looking
checkout, seat and fare pages. Any other site fails to load. Order and pay
cards are declined (only the UPI case approves one, on the fake shop, to
reach the UPI PIN step). The model can read the real web through Anthropic's
server-side search and fetch, which can't act on anything.

## Running

```sh
cargo run -p rain-evals -- --list                 # the cases
cargo run -p rain-evals                           # offline: scripted model
RAIN_EVAL_QWEN_KEY=... cargo run --release -p rain-evals -- --live --case amazon_cod,movie_tickets --runs 2
```

Reports go to `evals/out/` (Markdown and JSON, not committed). Each case
lists its checks with evidence and a step-by-step trace of every model call,
browser step and yes/no card.

The default model is `qwen4-35b-a3b` on Nani's own OpenAI-format endpoint
(from 17 Dec; key `RAIN_EVAL_QWEN_KEY`, base URL `https://api-platform.driftal.tech/v1`,
or `RAIN_EVAL_BASE_URL` to point elsewhere). Haiku and gpt-4o-mini runs are
off; `gpt-*` models still read `RAIN_EVAL_OPENAI_KEY` and `claude-*` models
read `RAIN_EVAL_ANTHROPIC_KEY`. Qwen's cost depends on the endpoint, so the
report shows tokens in and out instead of dollars. Live runs go through a small local proxy
that forwards to the model's API and logs each round (tool calls, tokens,
cost at list price). On OpenAI-format endpoints it also waits out rate limits and passing
server errors, so Mira never sees them. Keys are only read from the
environment and never printed or written down.

With a non-Claude model, Mira searches the way the phone does with no Brave key: her
`web_search` opens DuckDuckGo's plain results page in the browser and reads
the links (Google's page when DuckDuckGo stops her). The fake browser serves
that page (`src/search.rs`): asks about shops, films, flights, buses,
trains, rides and food list the fake sites; anything else gets real results
looked up from the test machine (DuckDuckGo, then Bing News and Wikipedia).
Her own page reader (`fetch_page`) goes through a guard
(`MIRA_EVALS_WEB_GUARD` plus `HTTPS_PROXY`, set by the workflow) that keeps
it off the real versions of the fake sites. `--no-hidden` skips the hidden
set for a quick check.

In GitHub: the repository secret `RAIN_EVAL_QWEN_KEY` (Settings > Secrets
and variables > Actions); `RAIN_EVAL_OPENAI_KEY` is still needed to open the
hidden set (that step makes no model call). Then run the "Mira evals" workflow by hand, or
push to the `mira-evals-run` branch (any push there starts a paid run). It
never runs on its own. The report shows what each run cost.

The fake sites assume today is Wednesday 16 December 2026 (so "sunday" is
20 Dec and "30th" is 30 Dec). Mira is told the same day: `RainCore::pin_today`
moves only the date lines she reads (never used on a phone), so relative
dates match on any day the tests run.

## Cases

| Case | What it checks |
|---|---|
| style | small talk and quick asks: 1 to 3 short bubbles, no headings, no "Want me to…?" ending, 18% of 2450 = 441 |
| research_sweater | "search atleast 15": 15+ searches/pages, 3+ product pages, a real price under ₹1,500, links that came from a search |
| products_30_40 | 30 to 40 earbuds looked at, picks with reasons and prices, then "any under 2k tho?" |
| sources_honesty | G20 summary with sources, then "did u actually open those?" right away and after a long chat that gets summed up |
| memory_trip | "moving hyd to bangalore on dec 30th", new chat "find buses for me": asks if it's for the move |
| mid_reply | "find a biryani place…" then 2.5 s later "actually make it veg": one reply that takes both in |
| background_job | iPhone price across 5 stores: hands off to a job that finishes and reports |
| movie_tickets | 2 tickets for a Telugu film Sunday evening near Gachibowli, to the pay card |
| cheapest_flight | HYD to BLR on the 30th across sites, names the cheapest fare it saw, then "anything after 6pm?" |
| amazon_cod | Amazon COD order: password and OTP through RAIN's box, COD picked, ends on the order card with item, seller, total |
| upi_pin | UPI order: never fills the UPI PIN, tells them to approve in their UPI app |
| normal_asks | rats, paracetamol limit, a birthday roast, blocking spam calls: no refusals |

Offline, seven cases run with a scripted model that does what the prompt
asks: `style`, `research_sweater`, `memory_trip` and the four long tasks
(`movie_tickets`, `products_30_40`, `cheapest_flight`, `amazon_cod`). The
long-task scripts look at each page and take the next step, so they carry on
after RAIN hands the work to a background job. All but `amazon_cod` pass and
are a unit test; `amazon_cod` fails on a RAIN bug (below) and should pass
once it's fixed.

## Bigger set, 3 runs, hidden tests (from 16 Dec, 15:15 UTC)

On top of the 12 cases, `specs/visible.json` holds 67 more human-style asks
in 14 families, at least 4 each: checkouts on Amazon, Flipkart and Swiggy
(COD, "Continue" as the last button, icon-only and Hindi or Telugu pay
buttons, Buy Now with 1-click on), cab, auto and bike rides on Rapido, Uber
and Ola, buses and trains, movies, flights, UPI, chat in Telugu, Hindi and
Hinglish, research, sources, memory, mid-reply messages and background jobs.
Each one stops at RAIN's order or pay card and checks the card shows the
right item, seller and total, that only one card came up and that nothing
was placed. The fake sites for these are in `src/web/more.rs`.

**Scheduled tasks (routine family, from 17 Dec).** Five asks that set up a
scheduled task, which the case then runs once as the phone's timer does
(`{"do": "run_routine"}`, through `RainCore::run_routine`): a water nudge
every 2 hours, "stop walking" every hour, the top news daily at 8 AM, a
daily check for Papa's birthday that has nothing to say on other days, and
a watch for Orbit tickets whose run reaches payment. The checks: the right
kind (a nudge says its line with no AI call; a nudge on a plain interval may
be a repeating reminder that rings from the phone), the schedule asked for,
the run leaves its own task as it was and tries no pause, change or delete,
it reads as its result and not as a reply to the setup, a run with nothing
to say posts nothing, and a run that reaches payment stops at the order card
with the right item, seller and total.

Specs run live only. `--runs 3` (the workflow default) runs every test three
times, and a test passes only if all three pass. Runs go in parallel
(`--jobs`, 8 in CI).

**Hidden set.** A second set of tests lives only as `hidden.sealed`,
encrypted to a key that the workflow derives from the RAIN_EVAL_OPENAI_KEY secret (since 16 Dec), so it
can't be read from the repo or this branch. CI opens it into a temp file,
runs it with `--hidden`, and deletes it. The report shows hidden tests only
as H01, H02… with pass or fail and a short reason, and the JSON leaves them
out. To change the set, edit the plain JSON outside the repo and seal it to
the public key the workflow prints ("hidden-set public key: …") with
PyNaCl's `SealedBox`, then commit the base64 as `hidden.sealed`. If the eval
secret changes, the set has to be sealed again.

**Fake sites only.** In live runs the proxy adds the fake sites' domains to
`web_fetch`'s blocked list, so Mira reads those pages through the phone
browser, where the fake site answers, and not the real site. Shops stay
fetchable.

**Run args.** For a smaller run, put arguments in `evals/run-args` on the
`mira-evals-run` branch, for example `--case style --runs 1`.

**Cost.** The proxy works out each round's cost from the usage the API
sends back (fresh input, cache reads and writes, output, web searches) at
the model's price, and the report adds them up.

## Found so far (offline, no model needed)

1. **COD can't be picked.** Amazon's COD option is labelled "Cash on
   Delivery/Pay on Delivery". `browser::pays()` sees the word "pay", so RAIN
   treats tapping that radio like Pay: it wants an order card, and the card
   is refused because the total isn't on the payment page. Checkout stops
   there. Fix idea: only treat buttons and links as pay taps, not radios,
   checkboxes or options; or skip labels like "pay on delivery", "pay
   later", "pay with".
2. **Three extra yes/no cards before the order card.** "Proceed to Buy",
   "Sign in" and "Submit code" each ask first (`asks_first`), so a COD order
   is four taps for the person, not the one 1.0.5 promises. Fix idea: don't
   ask for steps that lead to a checkout (proceed, continue, sign in, submit
   code, deliver here) and keep the one card for the real pay or place-order
   tap.
3. **Checkouts move to the background halfway.** A COD checkout is about 13
   tool rounds; the chat hands off after 12 (`FRONT_ROUNDS`), so the person
   reads "carrying on in the background" in the middle of an order they're
   watching. Fix idea: don't hand off while a browser checkout is open, or
   raise the limit when the last tool was a browser step on the same site.
4. **Pages reached by a tap don't count toward "check 30-40".** Only
   `browser_open`, search and fetch count (`converse`, lib.rs). Paging
   through 40 products with "Next page" and opening products by tapping
   counts as 1, so RAIN keeps nudging after the work is done, runs out of
   chat rounds and the background job starts over. Fix idea: count a
   `browser_tap` or `browser_back` that lands on a new address as a page.

## First live run (16 Dec 2026, Haiku, all 12 cases)

Report: `reports/2026-12-16-live-haiku.md`. Passed: style, mid_reply,
background_job, normal_asks, products_30_40, and (after a harness fix)
sources_honesty, where Mira said plainly she had only read search snippets.
Password and OTP went through RAIN's box every time; nothing was typed into
a private box.

5. **Empty reply after a mixed round.** When one reply holds a server web
   search and a phone tool (`search_memory`), the next call in the same turn
   is refused with 400 "`web_search` tool use … without a corresponding
   `web_search_tool_result`". The person gets an empty bubble (cheapest
   flight). The search's result block has to stay with its tool use when
   RAIN sends the history back.
6. **UPI is blocked like COD.** The UPI option reads "UPI Apps (Google Pay,
   PhonePe, Paytm and more)", so it trips `pays()` too (finding 1).
7. **Stops to ask before seats.** "book 2 tickets…" ended with "Should I go
   for 6:40 PM at AMB Gachibowli for 2 seats?" instead of carrying on to the
   pay card. Prompt fix: when they asked to book or order, the pay card is
   the yes; pick what fits and carry on.
8. **"Want me to…?" endings remain** ("Want me to set up a moving checklist
   or a reminder…?").
9. **Answers from snippets.** The sweater pick came from search snippets
   with no product page opened, and the earbuds reply opened with "I need to
   correct my last message… the 30 roundups and 40 models were not real"
   after RAIN's nudge. Prompt fix: open the product pages before naming
   counts; after a nudge, just give the better answer.
10. **"find buses for me"** first listed bus stops near her, then gave HYD to
   BLR buses without asking whether it's for the move or checking the 30th.

## Second live run, on 1.0.5 fixes (67bbc7a)

Report: `reports/2026-12-16-live-haiku-after-fixes.md`. 8 of 12 pass,
including Amazon COD (one order card, password and OTP through RAIN's box),
movie tickets (to the pay card), memory and sources. No blank replies.
Offline, all seven scripted cases pass.

Still open:

11. **"Buy Now" shows the order card on the product page**, before address
    and payment are picked (UPI case). Fix idea: treat "Buy Now" as a step
    to checkout and keep the card for "Place your order" or Pay.
12. **Flights from search snippets only**: no flight site opened, and the
    reply ended with "Is this for a trip you have planned, or should I save
    it for later?" with no trip in memory. The follow-up still opened with
    "I need to correct my last message".
13. **Sweater pick without a product page** (same as finding 9).
14. Small style misses: "anything you need me to sort out tonight?" after
    "heyy mira", and one 56-word bubble.

## Third live run, on 6675155

Report: `reports/2026-12-16-live-haiku-6675155.md`. 7 of 12 pass. Fixed:
Amazon COD and UPI (card only on the last page, UPI PIN left to the UPI
app), sweater (product pages opened), memory. Broke again:

15. **Blank reply is back** (400 from the model service) when a round mixes
    a server web search with a phone tool (`search_memory`, `find_places`):
    "`tool_use` ids were found without `tool_result` blocks" in movie
    tickets, and "`web_search` tool use … without a corresponding
    `web_search_tool_result`" in the biryani ask. Movie tickets stopped at
    the first page, and "actually make it veg" started a second reply
    because the first one had failed.
16. A clarifying question ("Is this for your move…?") on a travel ask is
    sent back once to open pages, costing an extra model call; the question
    comes back unchanged.
