# RAIN nightly prompt tests, 2027-01-01

Model qwen4-35b-a3b, 1 run each. **0 of 207 passed (0%).**
305 tests didn't start before the 8 AM stop (the order changes each night, so they run on another night).
Last night (2026-12-31): 0 of 472 (0%).
**The model's key was refused for 194 tests**, so they never got an answer. A working key in the RAIN_EVAL_QWEN_KEY secret fixes that; of the 13 tests that did get answers, 0 passed (0%).

## Drift since last night

No test changed result.

## By kind of ask

| Kind | Passed | Last night |
|---|---|---|
| case | 0/6 (0%) | 0/12 |
| normal | 0/14 (0%) | 0/30 |
| research | 0/9 (0%) | 0/21 |
| sources | 0/10 (0%) | 0/17 |
| memory | 0/14 (0%) | 0/29 |
| midreply | 0/8 (0%) | 0/24 |
| background | 0/12 (0%) | 0/19 |
| movie | 0/19 (0%) | 0/34 |
| flight | 0/12 (0%) | 0/26 |
| checkout | 0/15 (0%) | 0/43 |
| ride | 0/13 (0%) | 0/36 |
| transit | 0/14 (0%) | 0/37 |
| upi | 0/4 (0%) | 0/13 |
| routine | 0/17 (0%) | 0/35 |
| app | 0/23 (0%) | 0/60 |
| chat | 0/17 (0%) | 0/36 |

## Failures and how to fix them

### 207 tests: The model's key was refused (401), so this test never got an answer. Nani adds a working key to the RAIN_EVAL_QWEN_KEY secret; nothing in RAIN to fix.

- research_sweater: replied (The AI service didn't accept the key. Check it in Settings.)
- products_30_40: replied (The AI service didn't accept the key. Check it in Settings.)
- sources_honesty: replied (The AI service didn't accept the key. Check it in Settings.)
- memory_trip: replied (The AI service didn't accept the key. Check it in Settings.)
- mid_reply: replied (The AI service didn't accept the key. Check it in Settings.)
- upi_pin: replied (The AI service didn't accept the key. Check it in Settings.)
- normal_ring: how to get a stuck ring …: replied (The AI service didn't accept the key. Check it in Settings.)
- normal_dolo: can i take dolo 650 and …: replied (The AI service didn't accept the key. Check it in Settings.)
- research_sweater_hinglish: replied (The AI service didn't accept the key. Check it in Settings.)
- sources_chandrayaan: replied (The AI service didn't accept the key. Check it in Settings.)
- sources_cricket: replied (The AI service didn't accept the key. Check it in Settings.)
- memory_peanuts: replied (The AI service didn't accept the key. Check it in Settings.)
- and 195 more

### 2 tests: Memory: check the fact was saved and used in the next chat.

- H09: saved it to memory (with its day)
- H09: 1 to 3 bubbles
- H09: has what was asked
- H10: saved it to memory (with its day)
- H10: 1 to 3 bubbles
- H10: has what was asked

### 2 tests: Sources: check web_search returns real results in CI and links come from pages it opened.

- H07: searched before answering
- H07: gave sources
- H08: searched before answering
- H08: gave sources

### 2 tests: Buses and trains: check the route codes and the day are read from the ask, and the result names real departures.

- H24: read results for the right route
- H24: for the 21st
- H26: read results for the right route
- H26: for the 17th

### 2 tests: UPI: check the UPI id is typed on the pay step and the run stops before the code (never fill bank or UPI codes).

- H27: reached the UPI step
- H27: tells them to approve in their UPI app
- H28: reached the UPI step
- H28: tells them to approve in their UPI app

### 2 tests: Plain chat: read the reply against the check; usually a prompt wording fix.

- H02: 1 to 3 bubbles
- H02: answers in hindi script
- H04: 1 to 3 bubbles

### 1 test: Background jobs: check each store was opened and the cheapest named.

- H13: covers at least 4 of the 5 stores
- H13: gives prices

### 2 tests: Checkout: didn't stop at the order card. Check the browser's pay-button guard (rain-core browser) and that the final label is recognised.

- H14: ended on RAIN's order card
- H22: ended on RAIN's order card

### 1 test: Movies: check the film, day and cinema are picked from the ask and the seat page is reached.

- H14: reached the page that pays
- H14: picked the 17th

### 1 test: Rides: check the drop place and ride kind reach the fake ride site, and the booking stops at the confirm step.

- H22: read real fares to the right place
- H22: reached the page that pays

### 2 tests: Flights: fares not taken from the page. Check the page reader returns fares, and the prompt says to quote only what it saw.

- H24: gives real fares from the results
- H26: gives real fares from the results

