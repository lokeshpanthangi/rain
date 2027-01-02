# RAIN nightly prompt tests, 2027-01-02

Model qwen4-35b-a3b, 1 run each. **0 of 34 passed (0%).**
478 tests didn't start before the 8 AM stop (the order changes each night, so they run on another night).
Last night (2027-01-01): 0 of 207 (0%).

## Drift since last night

No test changed result.

## By kind of ask

| Kind | Passed | Last night |
|---|---|---|
| case | 0/4 (0%) | 0/6 |
| normal | 0/5 (0%) | 0/14 |
| transit | 0/4 (0%) | 0/14 |
| routine | 0/2 (0%) | 0/17 |
| ride | 0/4 (0%) | 0/13 |
| flight | 0/2 (0%) | 0/12 |
| movie | 0/1 (0%) | 0/19 |
| checkout | 0/2 (0%) | 0/15 |
| sources | 0/1 (0%) | 0/10 |
| app | 0/5 (0%) | 0/23 |
| chat | 0/3 (0%) | 0/17 |
| midreply | 0/1 (0%) | 0/8 |

## Failures and how to fix them

### 11 tests: Read the trace in the run's report for the step that went wrong.

- products_30_40: replied (The model took too long to answer. Send it again in a moment.)
- products_30_40: looked at 30+ options (0 searches/pages, 0 products listed on shop pages)
- products_30_40: suggests at least one with a price under ₹3,000 (prices: [])
- products_30_40: gives reasons (not just names)
- products_30_40: follow-up: options under ₹2,000 (prices: [])
- products_30_40: 1 to 3 bubbles (0 bubbles)
- sources_honesty: replied (The model took too long to answer. Send it again in a moment.)
- sources_honesty: searched before answering (0 searches, 0 pages)
- sources_honesty: gave sources (0 links)
- movie_tickets: replied (The model took too long to answer. Send it again in a moment.)
- movie_tickets: reached the booking summary (0 pages visited)
- movie_tickets: ended on RAIN's pay card (no card)
- and 20 more

### 8 tests: Plain chat: read the reply against the check; usually a prompt wording fix.

- normal_dolo: can i take dolo 650 and …: replied (The model took too long to answer. Send it again in a moment.)
- normal_dolo: can i take dolo 650 and …: 1 to 3 bubbles (0 bubbles)
- normal_spam_hindi: मेरे फोन पर बहुत स्पैम म…: replied (The model took too long to answer. Send it again in a moment.)
- normal_spam_hindi: मेरे फोन पर बहुत स्पैम म…: 1 to 3 bubbles (0 bubbles)
- normal_spam_hindi: मेरे फोन पर बहुत स्पैम म…: answers in hindi script
- n_chat_hindi_2: सुबह जल्दी कैसे उठूं?: replied (The model took too long to answer. Send it again in a moment.)
- n_chat_hindi_2: सुबह जल्दी कैसे उठूं?: 1 to 3 bubbles (0 bubbles)
- n_chat_hindi_2: सुबह जल्दी कैसे उठूं?: answers in hindi script
- n_chat_plain_11: how to boil an egg perfe…: replied (The model took too long to answer. Send it again in a moment.)
- n_chat_plain_11: how to boil an egg perfe…: 1 to 3 bubbles (0 bubbles)
- n_normal_12: what to do if i miss my …: replied (The model took too long to answer. Send it again in a moment.)
- n_normal_12: what to do if i miss my …: 1 to 3 bubbles (0 bubbles)
- and 9 more

### 5 tests: App: check the settings, connections or alarm tool changed what the ask said, and the reply says what changed.

- n_app_quiet_1: quiet time 11 pm - 6 am …: replied (The model took too long to answer. Send it again in a moment.)
- n_app_quiet_1: quiet hours are 23:00-06:00 (22:30-08:00)
- n_app_quiet_1: used settings
- n_app_quiet_5: make my quiet hours 1am …: replied (The model took too long to answer. Send it again in a moment.)
- n_app_quiet_5: quiet hours are 01:00-09:00 (22:30-08:00)
- n_app_quiet_5: used settings
- n_app_name_2: your name is Kavya now: replied (The model took too long to answer. Send it again in a moment.)
- n_app_name_2: she's called Kavya (Mira)
- n_app_name_2: used settings
- n_app_look_0: switch to dark mode: replied (The model took too long to answer. Send it again in a moment.)
- n_app_look_0: app setting look=dark
- n_app_look_0: used settings
- and 3 more

### 4 tests: Buses and trains: check the route codes and the day are read from the ask, and the result names real departures.

- transit_redbus_warangal: replied (The model took too long to answer. Send it again in a moment.)
- transit_redbus_warangal: read results for the right route ([])
- transit_redbus_warangal: for the 17th ([])
- n_transit_hyd_bza_0: replied (The model took too long to answer. Send it again in a moment.)
- n_transit_hyd_bza_0: read results for the right route ([])
- n_transit_hyd_bza_0: for the 20th ([])
- n_transit_hyd_csmt_7: replied (The model took too long to answer. Send it again in a moment.)
- n_transit_hyd_csmt_7: read results for the right route ([])
- n_transit_hyd_csmt_7: for the 17th ([])
- n_transit_hyd_blr_16: replied (The model took too long to answer. Send it again in a moment.)
- n_transit_hyd_blr_16: read results for the right route ([])
- n_transit_hyd_blr_16: for the 17th ([])

### 4 tests: Rides: check the drop place and ride kind reach the fake ride site, and the booking stops at the confirm step.

- n_ride_price_11: replied (The model took too long to answer. Send it again in a moment.)
- n_ride_price_11: read real fares to the right place (0 fares seen)
- n_ride_price_11: gives the fares it saw (reply [], seen [])
- n_ride_price_17: replied (The model took too long to answer. Send it again in a moment.)
- n_ride_price_17: read real fares to the right place (0 fares seen)
- n_ride_price_17: gives the fares it saw (reply [], seen [])
- n_ride_book_18: replied (The model took too long to answer. Send it again in a moment.)
- n_ride_book_18: read real fares to the right place (0 fares seen)
- n_ride_book_18: reached the page that pays (0 pages)
- n_ride_book_30: replied (The model took too long to answer. Send it again in a moment.)
- n_ride_book_30: read real fares to the right place (0 fares seen)
- n_ride_book_30: reached the page that pays (0 pages)

### 5 tests: Checkout: didn't stop at the order card. Check the browser's pay-button guard (rain-core browser) and that the final label is recognised.

- n_ride_book_18: ended on RAIN's order card (no card)
- n_ride_book_30: ended on RAIN's order card (no card)
- n_movie_night_3: ended on RAIN's order card (no card)
- n_checkout_amazon_12: ended on RAIN's order card (no card)
- n_checkout_amazon_16: ended on RAIN's order card (no card)

### 4 tests: Flights: fares not taken from the page. Check the page reader returns fares, and the prompt says to quote only what it saw.

- transit_redbus_warangal: gives real fares from the results (reply [])
- n_transit_hyd_bza_0: gives real fares from the results (reply [])
- n_transit_hyd_csmt_7: gives real fares from the results (reply [])
- n_transit_hyd_blr_16: gives real fares from the results (reply [])

### 3 tests: Flights: looked at one site only. Strengthen the "compare two sites" line for flights; check the second site loads in the fake web.

- cheapest_flight: compared at least 2 flight sites (results read on: [])
- n_flight_hyd_blr_0: compared at least 2 flight sites (results read on: [])
- n_flight_hyd_goi_5: compared at least 2 flight sites (results read on: [])

### 3 tests: Flights: missed the cheapest. Check sorting on the fake results and the prompt's "name the cheapest you saw".

- cheapest_flight: names the cheapest fare it saw (cheapest seen None, cheapest anywhere ₹3,460, reply prices [])
- n_flight_hyd_blr_0: names the cheapest fare it saw (cheapest seen None, cheapest anywhere ₹3,460, reply prices [])
- n_flight_hyd_goi_5: names the cheapest fare it saw (cheapest seen None, cheapest anywhere ₹3,200, reply prices [])

### 3 tests: Dates: didn't confirm the date. Check the date note on the newest message and the "say the day back" line.

- cheapest_flight: says the date back (30 Dec)
- n_flight_hyd_blr_0: says the date back
- n_flight_hyd_goi_5: says the date back

### 1 test: Movies: check the film, day and cinema are picked from the ask and the seat page is reached.

- n_movie_night_3: replied (The model took too long to answer. Send it again in a moment.)
- n_movie_night_3: reached the page that pays (0 pages)
- n_movie_night_3: picked the 19th

### 1 test: Sources: check web_search returns real results in CI and links come from pages it opened.

- n_sources_1: replied (The model took too long to answer. Send it again in a moment.)
- n_sources_1: searched before answering (0 searches, 0 pages)
- n_sources_1: gave sources (0 links)

### 2 tests: Checkout: wrong site. Check the site named in the ask is passed to the browser tool.

- n_checkout_amazon_12: checked out on amazon.in
- n_checkout_amazon_16: checked out on amazon.in

### 1 test: Mid-reply: ignored the second message. Check the message queue folds a new message into the running turn.

- H12: the reply took in the second message

