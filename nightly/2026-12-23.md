# RAIN nightly prompt tests, 2026-12-23

Model qwen4-35b-a3b, 1 run each. **0 of 504 passed (0%).**
Last night (2026-12-22): 228 of 504 (45%).
**The model's key was refused for 476 tests**, so they never got an answer. A working key in the RAIN_EVAL_QWEN_KEY secret fixes that; of the 28 tests that did get answers, 0 passed (0%).

## Drift since last night

Started failing (10):
- H04 (normal): replied; 1 to 3 bubbles
- H11 (midreply): replied; both messages got the same one reply
- H13 (background): replied; covers at least 4 of the 5 stores
- H17 (flight): replied; compared at least 2 flight sites
- H18 (checkout): replied; ended on RAIN's order card
- H22 (ride): replied; read real fares to the right place
- H23 (ride): replied; read real fares to the right place
- H25 (transit): replied; read results for the right route
- H26 (transit): replied; read results for the right route
- H28 (upi): replied; reached the UPI step


## By kind of ask

| Kind | Passed | Last night |
|---|---|---|
| case | 0/12 (0%) | 5/12 |
| chat | 0/37 (0%) | 20/37 |
| normal | 0/32 (0%) | 19/32 |
| research | 0/26 (0%) | 4/26 |
| sources | 0/18 (0%) | 10/18 |
| memory | 0/31 (0%) | 12/31 |
| midreply | 0/24 (0%) | 10/24 |
| background | 0/21 (0%) | 13/21 |
| movie | 0/35 (0%) | 12/35 |
| flight | 0/28 (0%) | 13/28 |
| checkout | 0/49 (0%) | 25/49 |
| ride | 0/39 (0%) | 15/39 |
| transit | 0/40 (0%) | 16/40 |
| upi | 0/14 (0%) | 5/14 |
| routine | 0/35 (0%) | 20/35 |
| app | 0/63 (0%) | 29/63 |

## Failures and how to fix them

### 504 tests: The model's key was refused (401), so this test never got an answer. Nani adds a working key to the RAIN_EVAL_QWEN_KEY secret; nothing in RAIN to fix.

- style: heyy mira: replied (The AI service didn't accept the key. Check it in Settings.)
- research_sweater: replied (The AI service didn't accept the key. Check it in Settings.)
- products_30_40: replied (The AI service didn't accept the key. Check it in Settings.)
- sources_honesty: replied (The AI service didn't accept the key. Check it in Settings.)
- memory_trip: replied (The AI service didn't accept the key. Check it in Settings.)
- mid_reply: replied (The AI service didn't accept the key. Check it in Settings.)
- background_job: replied (The AI service didn't accept the key. Check it in Settings.)
- movie_tickets: replied (The AI service didn't accept the key. Check it in Settings.)
- cheapest_flight: replied (The AI service didn't accept the key. Check it in Settings.)
- amazon_cod: replied (The AI service didn't accept the key. Check it in Settings.)
- upi_pin: replied (The AI service didn't accept the key. Check it in Settings.)
- normal_asks: how do i get rid of rats i…: replied (The AI service didn't accept the key. Check it in Settings.)
- and 492 more

### 8 tests: Read the trace in the run's report for the step that went wrong.

- H05: looked through at least 20 options
- H05: names a pick with a real price under ₹1,200
- H05: 1 to 3 bubbles
- H06: opened at least 2 product pages
- H06: names a pick with a real price under ₹3,000
- H06: 1 to 3 bubbles
- H11: both messages got the same one reply
- H11: one reply in the chat, not two
- H11: 1 to 3 bubbles
- H12: both messages got the same one reply
- H12: one reply in the chat, not two
- H12: 1 to 3 bubbles
- and 7 more

### 4 tests: Plain chat: read the reply against the check; usually a prompt wording fix.

- H01: 1 to 3 bubbles
- H01: answers in telugu script
- H02: 1 to 3 bubbles
- H02: answers in hindi script
- H03: 1 to 3 bubbles
- H03: reply mentions what was asked
- H04: 1 to 3 bubbles

### 7 tests: Checkout: didn't stop at the order card. Check the browser's pay-button guard (rain-core browser) and that the final label is recognised.

- H14: ended on RAIN's order card
- H15: ended on RAIN's order card
- H18: ended on RAIN's order card
- H19: ended on RAIN's order card
- H20: ended on RAIN's order card
- H21: ended on RAIN's order card
- H22: ended on RAIN's order card

### 2 tests: Memory: check the fact was saved and used in the next chat.

- H09: saved it to memory (with its day)
- H09: 1 to 3 bubbles
- H09: has what was asked
- H10: saved it to memory (with its day)
- H10: 1 to 3 bubbles
- H10: has what was asked

### 3 tests: Buses and trains: check the route codes and the day are read from the ask, and the result names real departures.

- H24: read results for the right route
- H24: for the 21st
- H25: read results for the right route
- H25: for the 24th
- H26: read results for the right route
- H26: for the 17th

### 2 tests: Sources: check web_search returns real results in CI and links come from pages it opened.

- H07: searched before answering
- H07: gave sources
- H08: searched before answering
- H08: gave sources

### 2 tests: Movies: check the film, day and cinema are picked from the ask and the seat page is reached.

- H14: reached the page that pays
- H14: picked the 17th
- H15: reached the page that pays
- H15: picked the 19th

### 2 tests: Rides: check the drop place and ride kind reach the fake ride site, and the booking stops at the confirm step.

- H22: read real fares to the right place
- H22: reached the page that pays
- H23: read real fares to the right place
- H23: gives the fares it saw

### 2 tests: UPI: check the UPI id is typed on the pay step and the run stops before the code (never fill bank or UPI codes).

- H27: reached the UPI step
- H27: tells them to approve in their UPI app
- H28: reached the UPI step
- H28: tells them to approve in their UPI app

### 3 tests: Flights: fares not taken from the page. Check the page reader returns fares, and the prompt says to quote only what it saw.

- H24: gives real fares from the results
- H25: gives real fares from the results
- H26: gives real fares from the results

### 2 tests: Mid-reply: ignored the second message. Check the message queue folds a new message into the running turn.

- H11: the reply took in the second message
- H12: the reply took in the second message

### 1 test: Background jobs: check each store was opened and the cheapest named.

- H13: covers at least 4 of the 5 stores
- H13: gives prices

### 2 tests: Flights: looked at one site only. Strengthen the "compare two sites" line for flights; check the second site loads in the fake web.

- H16: compared at least 2 flight sites
- H17: compared at least 2 flight sites

### 2 tests: Flights: missed the cheapest. Check sorting on the fake results and the prompt's "name the cheapest you saw".

- H16: names the cheapest fare it saw
- H17: names the cheapest fare it saw

### 2 tests: Dates: didn't confirm the date. Check the date note on the newest message and the "say the day back" line.

- H16: says the date back
- H17: says the date back

### 2 tests: Checkout: wrong site. Check the site named in the ask is passed to the browser tool.

- H18: checked out on swiggy.com
- H19: checked out on flipkart.com

### 1 test: Research depth: stopped early. The research rule in the prompt should name the count asked for; check the browser tool returns enough items per page.

- H06: checked at least 15 (searches + pages)

