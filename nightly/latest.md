# RAIN nightly prompt tests, 2026-12-30

Model qwen4-35b-a3b, 1 run each. **0 of 259 passed (0%).**
245 tests didn't start before the 8 AM stop (the order changes each night, so they run on another night).
Last night (2026-12-29): 0 of 504 (0%).
**The model's key was refused for 247 tests**, so they never got an answer. A working key in the RAIN_EVAL_QWEN_KEY secret fixes that; of the 12 tests that did get answers, 0 passed (0%).

## Drift since last night

No test changed result.

## By kind of ask

| Kind | Passed | Last night |
|---|---|---|
| case | 0/6 (0%) | 0/12 |
| chat | 0/25 (0%) | 0/37 |
| normal | 0/15 (0%) | 0/32 |
| research | 0/10 (0%) | 0/26 |
| sources | 0/8 (0%) | 0/18 |
| memory | 0/11 (0%) | 0/31 |
| midreply | 0/13 (0%) | 0/24 |
| background | 0/13 (0%) | 0/21 |
| movie | 0/17 (0%) | 0/35 |
| flight | 0/17 (0%) | 0/28 |
| checkout | 0/28 (0%) | 0/49 |
| ride | 0/15 (0%) | 0/39 |
| transit | 0/20 (0%) | 0/40 |
| upi | 0/10 (0%) | 0/14 |
| routine | 0/17 (0%) | 0/35 |
| app | 0/34 (0%) | 0/63 |

## Failures and how to fix them

### 259 tests: The model's key was refused (401), so this test never got an answer. Nani adds a working key to the RAIN_EVAL_QWEN_KEY secret; nothing in RAIN to fix.

- style: heyy mira: replied (The AI service didn't accept the key. Check it in Settings.)
- background_job: replied (The AI service didn't accept the key. Check it in Settings.)
- movie_tickets: replied (The AI service didn't accept the key. Check it in Settings.)
- cheapest_flight: replied (The AI service didn't accept the key. Check it in Settings.)
- amazon_cod: replied (The AI service didn't accept the key. Check it in Settings.)
- normal_asks: how do i get rid of rats i…: replied (The AI service didn't accept the key. Check it in Settings.)
- chat_units: yo: replied (The AI service didn't accept the key. Check it in Settings.)
- chat_telugu: హాయ్ మీరా ఎలా ఉన్నావు: replied (The AI service didn't accept the key. Check it in Settings.)
- chat_hindi_sum: मीरा, 250 का 15% कितना ह…: replied (The AI service didn't accept the key. Check it in Settings.)
- chat_hinglish_wish: bhai meri sis ke liye ek…: replied (The AI service didn't accept the key. Check it in Settings.)
- chat_telugu_roman: mira naaku oka quick din…: replied (The AI service didn't accept the key. Check it in Settings.)
- normal_ring: how to get a stuck ring …: replied (The AI service didn't accept the key. Check it in Settings.)
- and 247 more

### 5 tests: Read the trace in the run's report for the step that went wrong.

- H06: opened at least 2 product pages
- H06: names a pick with a real price under ₹3,000
- H06: 1 to 3 bubbles
- H18: reached the page that pays
- H18: picked COD as the payment
- H19: reached the page that pays
- H19: picked COD as the payment
- H20: reached the page that pays
- H21: reached the page that pays
- H21: picked COD as the payment

### 2 tests: Plain chat: read the reply against the check; usually a prompt wording fix.

- H01: 1 to 3 bubbles
- H01: answers in telugu script
- H02: 1 to 3 bubbles
- H02: answers in hindi script

### 4 tests: Checkout: didn't stop at the order card. Check the browser's pay-button guard (rain-core browser) and that the final label is recognised.

- H18: ended on RAIN's order card
- H19: ended on RAIN's order card
- H20: ended on RAIN's order card
- H21: ended on RAIN's order card

### 2 tests: UPI: check the UPI id is typed on the pay step and the run stops before the code (never fill bank or UPI codes).

- H27: reached the UPI step
- H27: tells them to approve in their UPI app
- H28: reached the UPI step
- H28: tells them to approve in their UPI app

### 1 test: Memory: check the fact was saved and used in the next chat.

- H09: saved it to memory (with its day)
- H09: 1 to 3 bubbles
- H09: has what was asked

### 1 test: Sources: check web_search returns real results in CI and links come from pages it opened.

- H07: searched before answering
- H07: gave sources

### 2 tests: Checkout: wrong site. Check the site named in the ask is passed to the browser tool.

- H18: checked out on swiggy.com
- H19: checked out on flipkart.com

### 1 test: Buses and trains: check the route codes and the day are read from the ask, and the result names real departures.

- H24: read results for the right route
- H24: for the 21st

### 1 test: Research depth: stopped early. The research rule in the prompt should name the count asked for; check the browser tool returns enough items per page.

- H06: checked at least 15 (searches + pages)

### 1 test: Flights: fares not taken from the page. Check the page reader returns fares, and the prompt says to quote only what it saw.

- H24: gives real fares from the results

