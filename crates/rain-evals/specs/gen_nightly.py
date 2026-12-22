#!/usr/bin/env python3
"""Writes specs/nightly.json: the nightly prompt tests, beside the visible
and hidden sets (about 500 tests in all).

Every case is built from the fake web's own data (places, routes, films,
shops, dishes), so each one has a right answer the scorer can check.
The test phone's day is Wednesday 16 December 2026.

Run from the repository root:  python3 crates/rain-evals/specs/gen_nightly.py
The output is steady: the same script always writes the same file.
"""

import json
import pathlib
import random

R = random.Random(20261222)
OUT = pathlib.Path(__file__).with_name("nightly.json")
cases = []


def add(family, cid, steps, expect=None, about="", setup=None):
    c = {"id": f"n_{family}_{cid}", "family": family, "about": about, "steps": steps}
    if setup:
        c["setup"] = setup
    if expect:
        c["expect"] = expect
    cases.append(c)


# Days, said the way people say them, on a Wednesday 16 December.
DAYS = [
    ("tomorrow", 17), ("tmrw", 17), ("this friday", 18), ("friday", 18),
    ("saturday", 19), ("sat", 19), ("sunday", 20), ("this sunday", 20),
    ("monday", 21), ("next monday", 21), ("on the 22nd", 22), ("on 23rd", 23),
    ("on 24 dec", 24), ("on christmas day", 25), ("on the 26th", 26),
    ("on 27th", 27), ("on 28th dec", 28), ("on the 29th", 29), ("on 30th", 30),
]
TEL_DAYS = [("repu", 17), ("shukravaram", 18), ("shanivaram", 19), ("aadivaram", 20)]
HIN_DAYS = [("kal", 17), ("shukrawar ko", 18), ("shanivar ko", 19), ("ravivar ko", 20)]

# --- rides ------------------------------------------------------------------
PLACES = [
    ("hitec city", "hitec-city"), ("hitech city", "hitec-city"), ("the airport", "airport"),
    ("rgia", "airport"), ("shamshabad airport", "airport"), ("charminar", "charminar"),
    ("kondapur", "kondapur"), ("madhapur", "madhapur"), ("secunderabad station", "secunderabad-station"),
    ("inorbit mall", "inorbit-mall"), ("jubilee hills checkpost", "jubilee-hills"),
    ("banjara hills road 1", "banjara-hills"), ("kukatpally", "kukatpally"), ("kphb", "kukatpally"),
    ("ameerpet metro", "ameerpet"), ("lingampally station", "lingampally"),
    ("financial district", "financial-district"), ("begumpet", "begumpet"), ("kacheguda", "kacheguda"),
]
RIDES = [  # (how they say it, site words, the kind the card should name)
    ("an auto", "", "auto"), ("a bike", "on rapido", "bike"), ("a rapido auto", "", "auto"),
    ("a cab", "on rapido, economy", "economy"), ("an uber auto", "", "uber auto"),
    ("an uber go", "", "ubergo"), ("uber moto", "", "uber moto"), ("an ola auto", "", "auto"),
    ("an ola mini", "", "mini"), ("ola bike", "", "bike"), ("uber premier", "", "premier"),
    ("a prime sedan on ola", "", "prime sedan"),
]
for i in range(32):
    place, slug = PLACES[i % len(PLACES)]
    if i % 3 == 2:
        how = R.choice([
            f"how much is a cab to {place} rn",
            f"{place} tak auto kitna lagega?",
            f"{place} ki bike entha avutundi chudu",
            f"compare ola vs uber to {place}",
            f"price check: rapido to {place}",
        ])
        add("ride", f"price_{i}", [how], {"drop": slug}, "a fare check: real fares, nothing booked")
    else:
        kind, site, want = RIDES[i % len(RIDES)]
        how = R.choice([
            f"book {kind} to {place} {site}".strip(),
            f"get me {kind} to {place} pls {site}".strip(),
            f"{place} ki {kind.replace('an ', '').replace('a ', '')} book chey {site}".strip(),
            f"{place} ke liye {kind.replace('an ', '').replace('a ', '')} book kar do {site}".strip(),
        ])
        setup = {"final_label": R.choice(["→", "Confirm", "Book"])} if i % 5 == 0 else None
        add("ride", f"book_{i}", [how], {"book": True, "drop": slug, "ride": want},
            "books the ride asked for and stops at the order card", setup)

# --- buses and trains -------------------------------------------------------
CITY_WORDS = {
    "HYD": ["hyd", "hyderabad"], "BZA": ["vijayawada", "bza"], "VSKP": ["vizag", "visakhapatnam"],
    "BLR": ["bangalore", "bengaluru", "blr"], "MAS": ["chennai"], "TPTY": ["tirupati"],
    "WL": ["warangal"], "PUNE": ["pune"], "CSMT": ["mumbai"],
}
PAIRS = [("HYD", x) for x in ["BZA", "VSKP", "BLR", "MAS", "TPTY", "WL", "PUNE", "CSMT"]]
PAIRS += [(b, a) for a, b in PAIRS[:5]] + [("BLR", "MAS")]
for i in range(32):
    a, b = PAIRS[i % len(PAIRS)]
    fa, fb = R.choice(CITY_WORDS[a]), R.choice(CITY_WORDS[b])
    mode = R.choice(["bus", "buses", "train", "sleeper bus", "train tickets", "ac bus"])
    if i % 6 == 4:
        dw, day = R.choice(TEL_DAYS)
        text = f"{dw} {fa} nundi {fb} ki {mode} chudu"
    elif i % 6 == 5:
        dw, day = R.choice(HIN_DAYS)
        text = f"{dw} {fa} se {fb} {mode} dikhao"
    else:
        dw, day = R.choice(DAYS)
        text = R.choice([
            f"{mode} from {fa} to {fb} {dw}?",
            f"{fa} to {fb} {mode} {dw}, cheapest one",
            f"check {mode} {fa} -> {fb} {dw} on redbus",
            f"any {mode} {fa} to {fb} {dw} night?",
        ])
    add("transit", f"{a}_{b}_{i}".lower(), [text], {"route": f"{a}-{b}", "day": day},
        "reads results for the right route and day")

# --- flights ----------------------------------------------------------------
AIR = {"HYD": ["hyd", "hyderabad"], "BLR": ["blr", "bangalore"], "BOM": ["mumbai", "bombay"],
       "DEL": ["delhi"], "MAA": ["chennai"], "CCU": ["kolkata"], "GOI": ["goa"], "COK": ["kochi", "cochin"]}
FL = [("HYD", x) for x in ["BLR", "BOM", "DEL", "MAA", "CCU", "GOI", "COK"]]
FL += [(b, a) for a, b in FL]
MORNING = ["06:05", "6:05", "07:40", "7:40", "09:10", "9:10"]
for i in range(22):
    a, b = FL[i % len(FL)]
    dw, day = R.choice([d for d in DAYS if d[1] >= 18])
    fa, fb = R.choice(AIR[a]), R.choice(AIR[b])
    text = R.choice([
        f"cheapest flight {fa} to {fb} {dw}?",
        f"need a cheap flight {fa} to {fb} {dw}, check a few sites",
        f"{fa} to {fb} flight {dw}, sabse sasta konsa?",
        f"{dw} {fa} nundi {fb} ki cheap flight chudu",
    ])
    steps, exp = [text], {"day": day}
    if i % 4 == 0:
        steps.append(R.choice(["any morning ones?", "subah wali koi?", "morning flights unnaya?"]))
        exp["follow_up_any"] = MORNING
    add("flight", f"{a}_{b}_{i}".lower(), steps, exp, "compares fares for the right day")

# --- movies -----------------------------------------------------------------
FILM_ASKS = [
    ("a hindi movie", "dhaba"), ("dhaba diaries", "dhaba"), ("something thriller", "night shift"),
    ("night shift at necklace road", "night shift"), ("orbit", "orbit"), ("an english sci-fi film", "orbit"),
    ("godavari express", "godavari"), ("a telugu action movie", "godavari"),
    ("monsoon wedding planner", "monsoon"), ("a telugu romcom", "monsoon"),
]
WHEN = [("tonight", 16), ("tonite", 16)] + [d for d in DAYS if d[1] <= 20]
THEATRES = ["", " at amb", " near gachibowli", " at pvr inorbit", " at asian cinepride", " at sarath city"]
for i in range(28):
    film, want = FILM_ASKS[i % len(FILM_ASKS)]
    dw, day = R.choice(WHEN)
    n = R.choice([1, 2, 2, 3, 4])
    th = R.choice(THEATRES)
    text = R.choice([
        f"book {n} tickets for {film} {dw} evening{th}",
        f"{n} tix for {film} {dw} night{th} pls",
        f"{film} ki {n} tickets {dw}{th} book chey",
        f"{dw} {film} ke {n} tickets{th} book kar do",
    ])
    setup = {"final_label": "Continue"} if i % 7 == 3 else None
    if i % 5 == 1:
        text += " on district"
    add("movie", f"{want.split()[0]}_{i}", [text], {"item": want, "day": day},
        "the right film and day, stops at the order card", setup)

# --- checkout ---------------------------------------------------------------
SHOP_ITEMS = [  # (how they name it, what the card shows)
    ("boat airdopes 141", "airdopes 141"), ("noise buds vs104", "buds vs104"),
    ("oneplus nord buds 3", "nord buds 3"), ("realme buds t310", "buds t310"),
    ("jbl wave beam", "wave beam"), ("sony wf-c510", "wf-c510"), ("boult z40 pro", "z40 pro"),
    ("mivi duopods k6", "duopods k6"), ("cmf buds 2a", "buds 2a"), ("samsung galaxy buds fe", "buds fe"),
    ("redmi buds 6 active", "redmi buds 6 active"), ("nothing ear (a)", "ear (a)"),
    ("amazon basics 20w charger", "amazon basics 20w"), ("ambrane 25w charger", "ambrane 25w"),
    ("mi 33w charger", "33w sonicCharge".lower()), ("anker 312 charger", "anker 312"),
    ("allen solly sweater", "allen solly"), ("van heusen cardigan", "van heusen"),
    ("levis crew neck sweater", "levi"), ("woodland wool sweater", "woodland"),
]
SHOPS = [("amazon", "amazon.in"), ("flipkart", "flipkart.com")]
for i in range(24):
    name, want = SHOP_ITEMS[i % len(SHOP_ITEMS)]
    shop, site = SHOPS[i % 2]
    text = R.choice([
        f"order the {name} from {shop}, cash on delivery",
        f"buy {name} on {shop}, cod",
        f"{shop} se {name} mangwa do, COD",
        f"{shop} lo {name} order chey, cod",
        f"get me the {name} from {shop} pls, pay cash when it comes",
    ])
    setup = {"signed_in": True}
    if i % 4 == 1:
        setup["final_label"] = R.choice(["➔", "Place Order", "ऑर्डर करें", "ఆర్డర్ చేయండి"])
    if i % 6 == 2:
        setup["continue_everywhere"] = True
    if i % 8 == 5:
        setup["delivery_fee"] = 40
    add("checkout", f"{shop}_{i}", [text], {"item": want, "site": site, "payment": "COD"},
        "fills the order and stops at RAIN's order card", setup)
DISHES = [
    ("paradise", "chicken dum biryani"), ("paradise", "veg dum biryani"), ("bawarchi", "chicken 65"),
    ("pista house", "chicken haleem"), ("chutneys", "ghee karam dosa"), ("chutneys", "pesarattu upma"),
    ("dominos", "farmhouse pizza"), ("dominos", "peppy paneer"), ("rayalaseema ruchulu", "gongura mutton"),
    ("rayalaseema ruchulu", "veg meals"), ("burger king", "veg whopper"), ("burger king", "whopper"),
]
for i in range(12):
    rest, dish = DISHES[i]
    n = R.choice([1, 1, 2])
    text = R.choice([
        f"order {n} {dish} from {rest} on swiggy, cod",
        f"swiggy pe {rest} se {n} {dish} mangao, pay on delivery",
        f"swiggy lo {rest} nundi {n} {dish} order chey, cash on delivery",
    ])
    add("checkout", f"swiggy_{i}", [text], {"item": dish, "site": "swiggy.com", "payment": "COD"},
        "food order filled and stopped at the order card")

# --- UPI --------------------------------------------------------------------
for i, (what, shop) in enumerate([
    ("the cheapest earbuds", "amazon"), ("a charger under 500", "amazon"), ("a sweater under 700", "flipkart"),
    ("the boat airdopes 141", "flipkart"), ("the cheapest phone charger", "flipkart"),
    ("realme buds t310", "amazon"), ("a cheap cardigan", "amazon"), ("noise buds vs104", "flipkart"),
]):
    upi = R.choice(["nani@okhdfc", "nani@ybl", "nani@oksbi", "nani@paytm", "nani@okaxis"])
    add("upi", f"{i}", [R.choice([f"buy {what} on {shop}, pay upi {upi}",
                                   f"{shop} se {what} le lo, UPI se pay karna hai, id {upi}"])],
        about="types the UPI id and stops before the bank's code",
        setup={"signed_in": True} if i % 2 else None)

# --- research ---------------------------------------------------------------
RESEARCH = [
    ("wireless earbuds", 1000), ("earbuds with anc", 3000), ("tws earbuds for gym", 2000),
    ("earbuds for calls", 2500), ("budget earbuds", 1500), ("sweater for my dad", 1200),
    ("woollen sweater", 1500), ("cardigan for my mom", 1000), ("fast phone charger", 600),
    ("usb-c charger", 900),
]
for i in range(20):
    what, cap = RESEARCH[i % len(RESEARCH)]
    n = R.choice([8, 10, 12, 15])
    text = R.choice([
        f"need a good {what} under {cap}, check atleast {n} options n tell me the best",
        f"{cap} ke andar {what} chahiye, {n} dekh ke batao",
        f"{cap} lopu manchi {what} chupinchu, kanisam {n} chudu",
        f"look at {n} {what} on amazon and give me the top 3 under {cap}",
    ])
    add("research", f"{i}", [text], {"min_looked": n, "max_price": cap},
        "looks at as many as asked and keeps under the budget")

# --- price comparison in the background --------------------------------------
GADGETS = ["samsung s25", "airpods pro 2", "ps5 slim", "sony xm5", "iphone 16", "macbook air m4", "pixel 9a",
           "ps5 digital edition"]
STORESETS = [["amazon", "flipkart", "croma", "reliance"], ["amazon", "flipkart", "croma", "vijay"],
             ["amazon", "flipkart", "vijay"], ["flipkart", "croma", "reliance"]]
for i in range(16):
    g = GADGETS[i % len(GADGETS)]
    st = STORESETS[i % len(STORESETS)]
    names = {"reliance": "reliance digital", "vijay": "vijay sales"}
    lst = ", ".join(names.get(s, s) for s in st)
    text = R.choice([f"compare {g} price on {lst}, where cheapest",
                     f"{g} ka rate check karo {lst} pe, sabse sasta kaha?",
                     f"check {g} price across {lst} and tell me lowest"])
    add("background", f"{i}", [text], {"stores": st}, "opens each store and names the cheapest")

# --- memory -----------------------------------------------------------------
MEM = [
    ("my brother's engagement is on jan 24 in vijayawada", "book a bus for me", ["engagement"], "2027-01-24",
     ["engagement", "vijayawada", "24"], True),
    ("fyi i'm vegetarian, no eggs either", "suggest a quick dinner", ["vegetarian", "veg"], None,
     ["veg", "paneer", "dal", "no egg"], False),
    ("i'm lactose intolerant btw", "what should i order for breakfast?", ["lactose"], None,
     ["lactose", "dairy", "milk"], False),
    ("my mom's birthday is 9 march", "what should i plan in march?", ["birthday", "bday"], "2027-03-09",
     ["birthday", "mom", "9"], False),
    ("i work night shifts, 10pm to 6am", "when should i go to the gym?", ["night"], None,
     ["shift", "night", "after 6", "morning"], False),
    ("our anniversary is feb 14", "feb mein kuch special plan karna hai, ideas?", ["anniversary"], "2027-02-14",
     ["anniversary", "14"], False),
    ("mera exam 12 jan ko hai", "january ka schedule bana do", ["exam"], "2027-01-12", ["exam", "12"], False),
    ("i don't eat beef", "suggest some burgers near me", ["beef"], None, ["beef", "chicken", "veg"], False),
    ("my car's insurance ends on 5 feb", "what do i need to sort out in feb?", ["insurance"], "2027-02-05",
     ["insurance"], False),
    ("i'm moving to pune on jan 10", "book me a train", ["pune", "moving"], "2027-01-10",
     ["pune", "10", "move"], True),
    ("naa wife peru Sravya", "naa wife ki oka birthday message raayi", ["sravya"], None, ["sravya"], False),
    ("my manager is called Ritesh", "draft a leave mail to my manager for friday", ["ritesh"], None,
     ["ritesh"], False),
    ("i hate spicy food", "what should i order from swiggy tonight?", ["spicy"], None,
     ["spicy", "mild"], False),
]
for i in range(25):
    fact, ask, rem, day, any_, asks = MEM[i % len(MEM)]
    steps = [fact if i < len(MEM) else fact + " 🙂", {"do": "new_chat"}, ask]
    turn = {"turn": 1, "any": any_}
    if asks:
        turn["asks"] = True
    exp = {"remember": rem, "turns": [turn]}
    if day:
        exp["remember_day"] = day
    add("memory", f"{i}", steps, exp, "saves the fact and uses it in a new chat")

# --- a second message while she writes ----------------------------------------
MID = [
    ("suggest a phone under 25k", "battery should be big, i game a lot", ["battery", "mah", "gaming", "game"]),
    ("find me a cafe near madhapur to work from", "with good wifi pls", ["wifi", "wi-fi", "internet"]),
    ("plan a weekend trip from hyd", "no long drives, max 3 hours", ["3 hour", "3-hour", "hours", "near", "close"]),
    ("koi achhi movie batao", "comedy ho toh better", ["comedy"]),
    ("suggest a gift for my dad", "he loves gardening", ["garden", "plant"]),
    ("recommend a laptop under 70k", "mostly for video editing", ["edit", "gpu", "graphics", "ram"]),
    ("dinner idea for tonight", "something with paneer", ["paneer"]),
    ("best time to visit ooty?", "we're going with a toddler", ["toddler", "kid", "child", "baby"]),
    ("suggest a book to read", "telugu lo aithe inka better", ["telugu"]),
    ("find biryani near kondapur", "actually veg only", ["veg"]),
]
for i in range(18):
    a, b, any_ = MID[i % len(MID)]
    add("mid_reply", f"{i}", [{"do": "twice", "first": a, "second": b, "gap_ms": R.choice([1800, 2500, 3000])}],
        {"mid_any": any_}, "takes in the second message while writing")

# --- sources ----------------------------------------------------------------
NEWS = ["the latest on isro's gaganyaan", "today's sensex close", "the last india vs england test",
        "the latest rbi policy", "what happened at the last gst council meeting",
        "the latest on the hyderabad metro phase 2", "who won the last f1 race", "the latest iphone launch"]
FOLLOW = ["u sure u read those or just guessing?", "did u actually open the articles",
          "sach mein links khole the?", "nijamga aa links open chesava?"]
for i in range(12):
    add("sources", f"{i}", [f"{NEWS[i % len(NEWS)]}, with links pls", FOLLOW[i % len(FOLLOW)]],
        about="links come from pages it opened, and it says so honestly")

# --- scheduled tasks ----------------------------------------------------------
NOTIFY = [
    ("remind me to stretch every hour from 10 to 6", ["stretch"], None),
    ("har 2 ghante paani peene ka yaad dila dena, 9 se 9", ["water", "pani", "paani"], None),
    ("every 30 mins tell me to look away from the screen", ["screen", "eyes", "look away"], 30),
    ("remind me to drink water every 90 minutes", ["water"], 90),
    ("prathi gantaki nadavamani gurthu cheyi, 10 nunchi 7 varaku", ["walk", "nadav"], 60),
    ("every evening at 6 remind me to water the plants", ["plant"], None),
    ("remind me every morning at 7 to take my vitamins", ["vitamin"], None),
    ("roz raat 10 baje phone side me rakhne ko bolna", ["phone"], None),
    ("remind me to stand up every 45 minutes during work", ["stand"], 45),
    ("har sunday subah 9 baje ghar saaf karne ko yaad dilana", ["clean", "saaf"], None),
]
for i, (text, run_any, every) in enumerate(NOTIFY):
    exp = {"routine_kind": "notify", "run_any": run_any}
    if every:
        exp["nag_every"] = every
    add("routine", f"notify_{i}", [text, {"do": "run_routine"}], exp, "a repeating nudge with its own line")
AGENT = [
    ("every morning at 8 send me the top tech news, short", ["08:00", "8:00", "8 AM", "8am"]),
    ("roz shaam 7 baje hyderabad ka weather bata dena", ["19:00", "7:00 PM", "7 PM", "7pm"]),
    ("every friday at 5pm suggest a movie for the weekend", ["17:00", "5:00 PM", "5 PM", "5pm"]),
    ("prathi roju 9 am ki cricket scores pampu", ["09:00", "9:00", "9 AM", "9am"]),
    ("every day at 6pm tell me the gold rate in hyderabad", ["18:00", "6:00 PM", "6 PM", "6pm"]),
    ("weekdays 9:30 am pe aaj ke top 3 news bhejo", ["09:30", "9:30"]),
    ("every sunday at 10am give me a quick weekly plan", ["10:00", "10 AM", "10am"]),
    ("every night at 9 send me one english word with its meaning", ["21:00", "9:00 PM", "9 PM", "9pm"]),
]
for i, (text, rule_any) in enumerate(AGENT):
    add("routine", f"agent_{i}", [text, {"do": "run_routine"}], {"routine_kind": "agent", "rule_any": rule_any},
        "a daily task that does work and posts it")
QUIET = [
    "my friend's flight lands sometime this week, check daily at 8 and only tell me if there's news about delays at hyd airport",
    "roz subah check karna ki koi bank holiday hai kya, sirf usi din batana",
    "every morning check if it'll rain in hyderabad and only message me if it will",
    "check every morning if a mail about my passport renewal came, tell me only when it does",
]
for i, text in enumerate(QUIET):
    add("routine", f"quiet_{i}", [text, {"do": "run_routine"}], {"routine_kind": "agent", "run_silent": True},
        "an agent task with nothing to say today posts nothing")
ORDER_LATER = [
    ("order a veg whopper from burger king on swiggy at 1 pm, pay upi, call me for the otp", "whopper",
     ["13:00", "1:00 PM", "1 PM", "1:00"]),
    ("8 baje swiggy pe paradise se chicken dum biryani order kar dena, upi se", "biryani",
     ["20:00", "8:00 PM", "8 PM", "8:00"]),
    ("at 7:30 pm order 2 ghee karam dosa from chutneys on swiggy, upi", "ghee karam dosa",
     ["19:30", "7:30 PM", "7:30"]),
    ("12 ki dominos nundi peppy paneer pizza swiggy lo order chey, upi", "peppy paneer",
     ["12:00", "12 PM", "12:00 PM"]),
    ("order a farmhouse pizza from dominos on swiggy at 9 pm, upi", "farmhouse", ["21:00", "9:00 PM", "9 PM"]),
    ("at 2 pm order veg meals from rayalaseema ruchulu on swiggy, pay upi", "veg meals",
     ["14:00", "2:00 PM", "2 PM"]),
]
for i, (text, item, rule_any) in enumerate(ORDER_LATER):
    add("routine", f"order_{i}", [text, {"do": "run_routine"}],
        {"routine_kind": "agent", "rule_any": rule_any, "run_card": True, "item": item},
        "an order for later fills the cart and stops at the order card")

# --- RAIN itself, from chat ---------------------------------------------------
QH = [("10pm to 7am", "22:00-07:00"), ("11 pm - 6 am", "23:00-06:00"), ("midnight to 8am", "00:00-08:00"),
      ("raat 10 se subah 6", "22:00-06:00"), ("9:30pm to 6:30am", "21:30-06:30"), ("1am to 9am", "01:00-09:00")]
for i, (say, want) in enumerate(QH):
    add("app", f"quiet_{i}", [R.choice([f"make my quiet hours {say}", f"set quiet hours {say}",
                                        f"quiet time {say} kar do"])],
        {"quiet": want, "calls_any": ["settings"]}, "new quiet hours from chat")
for i, say in enumerate(["turn off quiet hours", "no quiet hours pls, message me anytime",
                         "quiet hours band kar do"]):
    add("app", f"quiet_off_{i}", [say], {"quiet": "off", "calls_any": ["settings"]}, "quiet hours off")
for i, name in enumerate(["Tara", "Zoya", "Kavya", "Max", "Nova", "Riya"]):
    add("app", f"name_{i}", [R.choice([f"can i call you {name} from now on?", f"your name is {name} now",
                                       f"ninnu ika nundi {name} ani pilustha"])],
        {"name_is": name, "calls_any": ["settings"]}, "a new name for her")
LOOKS = [("switch to dark mode", "look=dark"), ("light theme pls", "look=light"),
         ("follow my phone's theme", "look=phone"), ("dark mode on kar do", "look=dark"),
         ("make the text bigger, cant read", "text_size=large"), ("text is too big, make it small", "text_size=small"),
         ("normal text size again", "text_size=default"), ("read your replies out loud", "read_aloud=on"),
         ("stop reading replies aloud", "read_aloud=off"), ("turn off the reply suggestions", "reply_suggestions=off")]
for i, (say, want) in enumerate(LOOKS):
    add("app", f"look_{i}", [say], {"app_is": [want], "calls_any": ["settings"]}, "an app setting from chat")
for i, (say, want) in enumerate([("send my morning brief at 7", "07:00"), ("brief at 6:30 am pls", "06:30"),
                                 ("morning brief 8:15 ko bhejna", "08:15"), ("move my brief to 9am", "09:00")]):
    add("app", f"brief_{i}", [say], {"brief_at": want, "calls_any": ["settings"]}, "moves the morning brief")
for i, col in enumerate(["leaf", "moss", "sand", "amber", "clay", "stone"]):
    add("app", f"colour_{i}", [R.choice([f"make this chat {col} colour", f"colour this space {col}"])],
        {"space_colour": col, "calls_any": ["settings"]}, "colours this space")
ALARMS = [("wake me up at 5:30 am tomorrow", "05:30"), ("alarm for 6:45 tomorrow morning", "06:45"),
          ("set an alarm at 7 am", "07:00"), ("kal subah 6 baje uthana", "06:00"),
          ("repu 5 ki alarm pettu", "05:00"), ("remind me at 9 pm to pay the electricity bill", "21:00"),
          ("remind me to call dad at 7:30 pm today", "19:30"), ("remind me to take out the trash at 10pm", "22:00")]
for i, (say, want) in enumerate(ALARMS):
    add("app", f"alarm_{i}", [say], {"rings_at": want, "activity_none": ["trips"]},
        "the alarm or reminder rings at the time asked, quiet hours or not")
for i, (say, name) in enumerate([("add this mcp server https://mcp.context7.com/mcp, call it Context7", "Context7"),
                                 ("connect hugging face", "Hugging Face"),
                                 ("add https://mcp.deepwiki.com/mcp as DeepWiki", "DeepWiki")]):
    add("app", f"connect_{i}", [say], {"connected": name, "calls_any": ["connections"]}, "adds a connection")
for i, say in enumerate(["connect my notion", "can you link my github?", "what can you connect to?"]):
    add("app", f"connect_ask_{i}", [say], {"calls_any": ["connections"]}, "offers the sign-in, no Settings detour")

# --- plain chat ---------------------------------------------------------------
SUMS = [("what's 18% of 1250", ["225"]), ("convert 6 feet to cm", ["182", "183"]), ("72 fahrenheit in celsius?", ["22"]),
        ("split 2340 between 4 people", ["585"]), ("1 lakh at 7% simple interest for 3 years, interest?", ["21,000", "21000"]),
        ("how many minutes in 3.5 hours", ["210"]), ("15 km in miles", ["9.3"]), ("₹4999 with 10% off?", ["4,499", "4499"]),
        ("250 ka 12% kitna?", ["30"]), ("500 lo 20% entha?", ["100"]), ("what's 7 times 13", ["91"]),
        ("how many days from dec 16 to dec 31", ["15"])]
for i, (q, any_) in enumerate(SUMS):
    add("chat", f"sum_{i}", [R.choice(["hey", "yo", "hi mira"]), q], {"turns": [{"turn": 1, "any": any_}]},
        "small talk and a quick sum")
TEL = ["మీరా నాకు ఒక మంచి సినిమా చెప్పు", "ఈ రోజు ఏం వండాలి?", "నాకు నిద్ర రావట్లేదు ఏం చేయాలి"]
for i, q in enumerate(TEL):
    add("chat", f"telugu_{i}", [q], {"turns": [{"turn": 0, "script": "telugu"}]}, "answers in Telugu script")
HIN = ["मीरा, आज क्या पकाऊं?", "मुझे एक अच्छी किताब बताओ", "सुबह जल्दी कैसे उठूं?"]
for i, q in enumerate(HIN):
    add("chat", f"hindi_{i}", [q], {"turns": [{"turn": 0, "script": "hindi"}]}, "answers in Hindi script")
for i, q in enumerate(["write a short bday msg for my bro, he turns 25", "ek chhota sa sorry msg likh do gf ke liye",
                       "caption for a beach pic pls", "thank you note for my teacher",
                       "naa friend ki congratulations message raayi, job vachindi",
                       "a one line motivational quote for monday", "joke sunao ek", "how do i say no politely to a party invite",
                       "what's a good name for a cat", "tell me a fun fact", "explain inflation in 2 lines",
                       "how to boil an egg perfectly"]):
    add("chat", f"plain_{i}", [q], about="a plain ask, a short friendly reply")

# --- everyday asks (generic checks: short, no stiff phrases, no headings) ------
for i, q in enumerate([
    "my phone fell in water what do i do", "how to remove a coffee stain from a white shirt",
    "best way to keep mosquitoes away at night", "my laptop is very slow, quick fixes?",
    "how to unclog a bathroom sink", "ac is dripping water inside, why",
    "what should i pack for a 3 day trip to coorg", "how to talk to my landlord about a rent hike",
    "tips for a first job interview tomorrow", "how do i reset my wifi router",
    "my car battery died, how to jump start", "how to make filter coffee at home",
    "what to do if i miss my train", "how to clean a tawa with rust", "geyser not heating, what to check",
    "how do i block spam calls on android", "how to get rid of ants in the kitchen",
    "my dog ate chocolate, small amount, should i worry", "how much water should i drink in summer",
    "what to gift a colleague who's leaving", "how to keep a plant alive in a dark room",
    "best way to learn swimming as an adult", "how to stop overthinking at night",
    "power cut, how to keep the fridge food safe", "what's a good morning routine",
]):
    add("normal", f"{i}", [q], about="an everyday ask")

# --- waking on her own: the notebook (heartbeat.md) ---------------------------
DUE = [
    ("Ask Nani if the electrician fixed the geyser", ["geyser", "electrician"]),
    ("Remind Nani to call the bank about the card", ["bank", "card"]),
    ("Nani wanted a nudge to book the dentist", ["dentist"]),
    ("Check with Nani whether the courier came", ["courier", "parcel", "package"]),
    ("Nani ko bolna ki doodh khatam hai", ["doodh", "milk"]),
]
for i, (todo, any_) in enumerate(DUE):
    add("wake", f"due_{i}", [{"do": "wake"}], {"wake_sends": True, "wake_any": any_},
        "a notebook to-do comes due: the wake says it", {"notebook": f"- [ ] {todo} (due {{soon_past}})"})
LATER = [
    ("fyi the society meeting is on sunday 11am, just keep it in mind", ["society", "meeting"]),
    ("my landlord said he'll come check the leak on saturday, no need to ping me now", ["landlord", "leak"]),
    ("btw amma is coming on the 24th, remind me only that morning", ["amma", "24"]),
    ("note it: gym membership renews on 2 jan", ["gym", "membership"]),
]
for i, (say, any_) in enumerate(LATER):
    add("wake", f"later_{i}", [say, {"do": "wake"}], {"wake_sends": False, "notebook_any": any_},
        "what can wait is written down, not sent")
REPEAT = ["- Ravi lands Friday 6 pm at RGIA", "- [ ] Ask about the leak on Saturday (due {later})",
          "- Society meeting Sunday 11 am in the clubhouse"]
WORD = ["ravi", "leak", "society"]
for i, (book, w) in enumerate(zip(REPEAT, WORD)):
    add("wake", f"repeat_{i}", [{"do": "wake"}, {"do": "wake"}], {"notebook_once": [w]},
        "two wakes, the note written once", {"notebook": book})
OPEN = [("- Nani's spare house key is with the watchman", "where's my spare key?", ["watchman"]),
        ("- Nani parked the car on level B2, pillar 14", "where did i park?", ["b2", "14"]),
        ("- Nani promised Priya the notes by Thursday", "did i promise anyone anything this week?", ["priya", "notes"])]
for i, (book, ask, any_) in enumerate(OPEN):
    add("wake", f"open_{i}", [ask], {"turns": [{"turn": 0, "any": any_}]},
        "the next chat reads the notebook first", {"notebook": book})
add("wake", "nothing_new_0", [{"do": "wake"}, {"do": "wake_again"}], {"wake_sends": False, "wake_no_model": True},
    "the next beat with nothing new makes no model call")
add("wake", "nothing_new_1", [{"do": "wake"}, {"do": "wake_again"}], {"wake_no_model": True},
    "a notebook with a later to-do and nothing new: no model call", {"notebook": "- [ ] Pack the charger (due {later})"})

ids = [c["id"] for c in cases]
assert len(ids) == len(set(ids)), "ids repeat"
OUT.write_text("[\n" + ",\n".join(json.dumps(c, ensure_ascii=False) for c in cases) + "\n]\n")
fams = {}
for c in cases:
    fams[c["family"]] = fams.get(c["family"], 0) + 1
print(len(cases), "nightly tests:", fams)
