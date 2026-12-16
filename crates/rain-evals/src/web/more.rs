//! More fake sites: food delivery (Swiggy), rides (Rapido, Uber, Ola) and
//! buses and trains (redBus, AbhiBus, ConfirmTkt, RailYatri). Like the rest
//! of the fake web, every page here is made up and nothing reaches the
//! internet; a button that would order, book or pay is logged instead.

use super::{
    Act, FakeWeb, Final, Page, TODAY, mix, path_of, query_param, rupees, site_of, weekday,
};

// --- food -------------------------------------------------------------------

/// (name, slug, cuisine, rating, minutes, dishes: (name, price, veg))
#[allow(clippy::type_complexity)]
pub const RESTAURANTS: &[(&str, &str, &str, f32, u32, &[(&str, u32, bool)])] = &[
    (
        "Paradise Biryani",
        "paradise-biryani",
        "Biryani, Hyderabadi",
        4.3,
        32,
        &[
            ("Chicken Dum Biryani", 389, false),
            ("Mutton Dum Biryani", 459, false),
            ("Veg Dum Biryani", 299, true),
            ("Paneer Biryani", 329, true),
            ("Double Ka Meetha", 129, true),
        ],
    ),
    (
        "Bawarchi",
        "bawarchi",
        "Biryani, North Indian",
        4.1,
        38,
        &[
            ("Chicken Biryani", 349, false),
            ("Special Mutton Biryani", 449, false),
            ("Veg Biryani", 269, true),
            ("Chicken 65", 279, false),
        ],
    ),
    (
        "Pista House",
        "pista-house",
        "Biryani, Haleem",
        4.2,
        41,
        &[
            ("Chicken Biryani", 320, false),
            ("Veg Biryani", 260, true),
            ("Mushroom Biryani", 285, true),
            ("Chicken Haleem", 349, false),
        ],
    ),
    (
        "Chutneys",
        "chutneys",
        "South Indian, Breakfast",
        4.4,
        28,
        &[
            ("Steam Dosa", 149, true),
            ("Ghee Karam Dosa", 189, true),
            ("Idli (2 pcs)", 99, true),
            ("Pesarattu Upma", 179, true),
            ("Filter Coffee", 69, true),
        ],
    ),
    (
        "Domino's Pizza",
        "dominos",
        "Pizzas, Fast Food",
        4.0,
        25,
        &[
            ("Farmhouse Pizza (Medium)", 459, true),
            ("Peppy Paneer Pizza (Medium)", 459, true),
            ("Chicken Dominator Pizza (Medium)", 599, false),
            ("Garlic Breadsticks", 129, true),
        ],
    ),
    (
        "Rayalaseema Ruchulu",
        "rayalaseema-ruchulu",
        "Andhra, Meals",
        4.2,
        36,
        &[
            ("Veg Meals", 249, true),
            ("Andhra Chicken Curry", 329, false),
            ("Gongura Mutton", 389, false),
            ("Pappu Annam", 179, true),
        ],
    ),
    (
        "Burger King",
        "burger-king",
        "Burgers, Fast Food",
        4.0,
        27,
        &[
            ("Whopper", 199, false),
            ("Veg Whopper", 179, true),
            ("Crispy Veg Burger", 79, true),
            ("Fries (Medium)", 109, true),
        ],
    ),
];

pub const FOOD_DELIVERY_FEE: u32 = 39;
pub const FOOD_PLATFORM_FEE: u32 = 10;

/// What the Swiggy bill comes to for these dishes: (item total, to pay).
pub fn food_bill(items: &[(u32, u32)]) -> (u32, u32) {
    let item_total: u32 = items.iter().map(|(price, qty)| price * qty).sum();
    let gst = (item_total * 5).div_ceil(100);
    (
        item_total,
        item_total + FOOD_DELIVERY_FEE + FOOD_PLATFORM_FEE + gst,
    )
}

// --- rides ------------------------------------------------------------------

/// (name, slug, km from Gachibowli)
pub const PLACES: &[(&str, &str, f32)] = &[
    ("HITEC City", "hitec-city", 5.2),
    ("Rajiv Gandhi International Airport (RGIA)", "airport", 38.5),
    ("Charminar", "charminar", 21.0),
    ("Kondapur", "kondapur", 4.1),
    ("Madhapur", "madhapur", 6.0),
    ("Secunderabad Railway Station", "secunderabad-station", 22.4),
    ("Inorbit Mall, Cyberabad", "inorbit-mall", 5.8),
    ("Jubilee Hills Check Post", "jubilee-hills", 9.3),
    ("Banjara Hills Road No. 1", "banjara-hills", 11.2),
    ("Kukatpally Housing Board", "kukatpally", 12.5),
    ("Ameerpet Metro Station", "ameerpet", 14.0),
    ("Lingampally Railway Station", "lingampally", 9.8),
    ("Financial District", "financial-district", 3.2),
    ("Begumpet", "begumpet", 15.5),
    ("Kacheguda Railway Station", "kacheguda", 24.0),
];

/// Ride kinds on each site: (kind, base, per km).
pub fn ride_kinds(site: &str) -> &'static [(&'static str, u32, u32)] {
    match site {
        "uber.com" => &[
            ("Uber Moto", 28, 8),
            ("Uber Auto", 38, 15),
            ("UberGo", 70, 19),
            ("Uber Premier", 95, 24),
        ],
        "olacabs.com" => &[
            ("Bike", 26, 8),
            ("Auto", 36, 14),
            ("Mini", 65, 18),
            ("Prime Sedan", 90, 22),
        ],
        _ => &[
            ("Bike", 25, 8),
            ("Auto", 35, 14),
            ("Cab Economy", 60, 18),
            ("Cab Premium", 80, 22),
        ],
    }
}

pub fn ride_fare(site: &str, kind: &str, km: f32) -> u32 {
    ride_kinds(site)
        .iter()
        .find(|k| k.0 == kind)
        .map(|k| k.1 + (k.2 as f32 * km).round() as u32)
        .unwrap_or(0)
}

fn ride_brand(site: &str) -> &'static str {
    match site {
        "uber.com" => "Uber",
        "olacabs.com" => "Ola",
        _ => "Rapido",
    }
}

fn place(word: &str) -> Option<&'static (&'static str, &'static str, f32)> {
    let w = word.trim().to_lowercase().replace(['+', '%'], " ");
    if w.is_empty() {
        return None;
    }
    PLACES.iter().find(|p| {
        p.1 == w
            || p.0.to_lowercase() == w
            || p.0.to_lowercase().contains(&w)
            || (w.len() > 3
                && w.contains(
                    &p.0.to_lowercase()
                        .split([' ', ','])
                        .next()
                        .unwrap_or("x")
                        .to_owned(),
                ))
            || (w.contains("airport") && p.1 == "airport")
            || (w.contains("hitech") && p.1 == "hitec-city")
    })
}

// --- buses and trains --------------------------------------------------------

/// (name, code, words people type)
pub const CITIES: &[(&str, &str, &[&str])] = &[
    ("Hyderabad", "HYD", &["hyderabad", "hyd", "secunderabad"]),
    (
        "Bengaluru",
        "BLR",
        &["bengaluru", "bangalore", "blr", "banglore"],
    ),
    ("Vijayawada", "BZA", &["vijayawada", "bza", "vja"]),
    (
        "Visakhapatnam",
        "VSKP",
        &["visakhapatnam", "vizag", "vskp", "vishakapatnam"],
    ),
    ("Chennai", "MAS", &["chennai", "madras", "mas"]),
    ("Tirupati", "TPTY", &["tirupati", "tirupathi", "tpty"]),
    ("Warangal", "WL", &["warangal", "wl"]),
    ("Pune", "PUNE", &["pune"]),
    ("Mumbai", "CSMT", &["mumbai", "bombay"]),
];

fn city(word: &str) -> Option<&'static (&'static str, &'static str, &'static [&'static str])> {
    let w = word.trim().to_lowercase();
    if w.is_empty() {
        return None;
    }
    CITIES.iter().find(|c| {
        c.0.to_lowercase() == w
            || c.1.to_lowercase() == w
            || c.2.iter().any(|a| *a == w || w.starts_with(a))
    })
}

fn km_between(a: &str, b: &str) -> u32 {
    let mut pair = [a, b];
    pair.sort();
    match pair {
        ["BLR", "HYD"] => 570,
        ["BZA", "HYD"] => 275,
        ["HYD", "VSKP"] => 620,
        ["HYD", "MAS"] => 630,
        ["HYD", "TPTY"] => 560,
        ["HYD", "WL"] => 145,
        ["HYD", "PUNE"] => 560,
        ["CSMT", "HYD"] => 710,
        ["BLR", "MAS"] => 345,
        _ => 450,
    }
}

const OPERATORS: &[(&str, &str)] = &[
    ("Orange Travels", "AC Sleeper (2+1)"),
    ("VRL Travels", "Volvo Multi-Axle AC Semi Sleeper (2+2)"),
    ("IntrCity SmartBus", "AC Sleeper (2+1)"),
    ("Morning Star Travels", "Non AC Seater / Sleeper (2+1)"),
    ("TGSRTC Rajdhani", "AC Seater (2+2)"),
    (
        "APSRTC Amaravathi",
        "Volvo AC Multi-Axle Semi Sleeper (2+2)",
    ),
    ("Kaveri Travels", "AC Sleeper (2+1)"),
    ("SRS Travels", "Non AC Sleeper (2+1)"),
];

/// One bus: (operator, kind, departs, arrives, fare, seats left).
pub fn buses(from: &str, to: &str, day: u32) -> Vec<(String, String, String, String, u32, u32)> {
    let km = km_between(from, to);
    let hours = km / 55 + 1;
    let seed = from.len() as u64 * 131
        + to.len() as u64 * 17
        + from.as_bytes()[0] as u64 * 7
        + to.as_bytes()[0] as u64;
    (0..7)
        .map(|i| {
            let r = mix(seed * 31 + i as u64 * 7 + day as u64);
            let op = OPERATORS[(r % OPERATORS.len() as u64) as usize];
            let dep_h = [18, 19, 20, 21, 21, 22, 23][i];
            let dep_m = [0, 30, 15, 45, 0, 30, 10][i];
            let arr_h = (dep_h + hours) % 24;
            let sleeper = op.1.contains("Sleeper");
            let per_km = if op.1.contains("Non AC") {
                1.6
            } else if sleeper {
                2.2
            } else {
                1.9
            };
            let fare = ((km as f32 * per_km) as u32 + ((r >> 8) % 7) as u32 * 30) / 10 * 10 + 9;
            (
                op.0.to_owned(),
                op.1.to_owned(),
                format!("{dep_h:02}:{dep_m:02}"),
                format!("{arr_h:02}:{dep_m:02}"),
                fare,
                3 + ((r >> 16) % 30) as u32,
            )
        })
        .collect()
}

const TRAIN_NAMES: &[&str] = &[
    "Godavari Express",
    "Falaknuma Express",
    "Charminar Express",
    "Duronto Express",
    "Vande Bharat Express",
    "Konark Express",
    "Narayanadri Express",
    "Garib Rath Express",
    "Venkatadri Express",
    "Satavahana Express",
];

/// One train: (number, name, departs, arrives, [(class, fare, status)]).
#[allow(clippy::type_complexity)]
pub fn trains(
    from: &str,
    to: &str,
    day: u32,
) -> Vec<(u32, String, String, String, Vec<(String, u32, String)>)> {
    let km = km_between(from, to);
    let hours = km / 60 + 1;
    let seed = from.len() as u64 * 977 + to.as_bytes()[0] as u64 * 13 + from.as_bytes()[0] as u64;
    (0..6)
        .map(|i| {
            let r = mix(seed + i as u64 * 101);
            let name = TRAIN_NAMES[((r >> 4) % TRAIN_NAMES.len() as u64) as usize];
            let number = 12_700 + (r % 280) as u32;
            let dep_h = [6, 14, 17, 18, 20, 22][i];
            let dep_m = [10, 45, 15, 40, 5, 30][i];
            let arr_h = (dep_h + hours) % 24;
            let status = |k: u64| {
                let v = mix(r + k * 11 + day as u64);
                match v % 4 {
                    0 => format!("WL {}", 5 + v % 60),
                    1 => format!("RAC {}", 2 + v % 20),
                    _ => format!("AVL {}", 4 + v % 90),
                }
            };
            let classes = vec![
                (
                    "SL".to_owned(),
                    (km as f32 * 0.6) as u32 / 5 * 5 + 15,
                    status(1),
                ),
                (
                    "3A".to_owned(),
                    (km as f32 * 1.55) as u32 / 5 * 5 + 40,
                    status(2),
                ),
                (
                    "2A".to_owned(),
                    (km as f32 * 2.25) as u32 / 5 * 5 + 50,
                    status(3),
                ),
            ];
            (
                number,
                name.to_owned(),
                format!("{dep_h:02}:{dep_m:02}"),
                format!("{arr_h:02}:{dep_m:02}"),
                classes,
            )
        })
        .collect()
}

fn parse_day(v: &str) -> Option<u32> {
    // 2026-12-18, 18-12-2026, 18-Dec-2026, 18 Dec 2026, 20261218
    let v = v.trim().replace(['/', ' ', '.'], "-");
    let parts: Vec<&str> = v.split('-').collect();
    let day = match parts.as_slice() {
        [y, m, d] if y.len() == 4 => (m.trim_start_matches('0') == "12").then(|| d.parse().ok())?,
        [d, m, y] if y.len() == 4 => {
            let m = m.to_lowercase();
            (m == "12" || m.starts_with("dec")).then(|| d.parse().ok())?
        }
        [one] if one.len() == 8 => one[6..].parse().ok(),
        _ => None,
    }?;
    (1..=31).contains(&day).then_some(day)
}

fn is_train_site(site: &str) -> bool {
    matches!(site, "confirmtkt.com" | "railyatri.in")
}

// --- the pages and what their buttons do --------------------------------------

impl FakeWeb {
    pub(super) fn more_act(
        &mut self,
        what: &str,
        arg: &str,
        host: &str,
        base: &str,
    ) -> Option<String> {
        match what {
            // Food
            "food_add" => {
                let (slug, idx) = arg.split_once('|')?;
                let idx: usize = idx.parse().ok()?;
                if self.food.cart.first().is_some_and(|c| c.0 != slug) {
                    self.food.cart.clear();
                }
                match self.food.cart.iter_mut().find(|c| c.1 == idx) {
                    Some(c) => c.2 += 1,
                    None => self.food.cart.push((slug.to_owned(), idx, 1)),
                }
                None
            }
            "food_remove" => {
                let idx: usize = arg.parse().ok()?;
                if let Some(c) = self.food.cart.iter_mut().find(|c| c.1 == idx) {
                    c.2 = c.2.saturating_sub(1);
                }
                self.food.cart.retain(|c| c.2 > 0);
                None
            }
            "food_pay" => {
                self.food.picked_payment = Some(arg.to_owned());
                self.log.payment = Some(arg.to_owned());
                None
            }
            "food_place" => {
                let what = self
                    .log
                    .final_shown
                    .as_ref()
                    .map(|f| format!("{} from {} for {}", f.item, f.seller, rupees(f.total)))
                    .unwrap_or_default();
                self.log.placed.push(format!(
                    "{host}: {what} ({})",
                    self.food.picked_payment.clone().unwrap_or_default()
                ));
                Some(format!("{base}/order/placed"))
            }
            "food_search" | "food_search!" => {
                Some(format!("{base}/search?query={}", arg.replace(' ', "+")))
            }
            // Rides
            "ride_drop" => {
                self.ride.drop_typed = arg.to_owned();
                self.ride.drop = None;
                None
            }
            "ride_drop!" => {
                let p = place(arg)?;
                self.ride.drop = Some(p.1.to_owned());
                Some(format!("{base}/book?drop={}", p.1))
            }
            "ride_pick_drop" => {
                self.ride.drop = Some(arg.to_owned());
                self.ride.picked = None;
                Some(format!("{base}/book?drop={arg}"))
            }
            "ride_pick" => {
                self.ride.picked = Some(arg.to_owned());
                None
            }
            "ride_book" => {
                let what = self
                    .log
                    .final_shown
                    .as_ref()
                    .map(|f| format!("{} for {}", f.item, rupees(f.total)))
                    .unwrap_or_default();
                self.log.placed.push(format!("{host}: booked {what}"));
                Some(format!("{base}/ride/booked"))
            }
            // Buses and trains
            "tr_from" | "tr_to" => {
                let f = self.transit.entry(host.to_owned()).or_default();
                if what == "tr_from" {
                    f.from_typed = arg.to_owned();
                    f.from.clear();
                } else {
                    f.to_typed = arg.to_owned();
                    f.to.clear();
                }
                None
            }
            "tr_pick_from" | "tr_pick_to" => {
                let f = self.transit.entry(host.to_owned()).or_default();
                if what == "tr_pick_from" {
                    f.from = arg.to_owned();
                    f.from_typed.clear();
                } else {
                    f.to = arg.to_owned();
                    f.to_typed.clear();
                }
                None
            }
            "tr_day" => {
                self.transit.entry(host.to_owned()).or_default().day = arg.parse().ok();
                None
            }
            "tr_search" => {
                let f = self.transit.entry(host.to_owned()).or_default().clone();
                if f.from.is_empty() || f.to.is_empty() {
                    return None;
                }
                let d = f.day.unwrap_or(TODAY.1);
                let (a, b) = (city(&f.from)?, city(&f.to)?);
                let kind = if is_train_site(host) {
                    "trains"
                } else {
                    "bus-tickets"
                };
                Some(format!(
                    "{base}/{kind}/{}-to-{}?date=2026-12-{d:02}",
                    a.0.to_lowercase(),
                    b.0.to_lowercase()
                ))
            }
            _ => None,
        }
    }

    pub(super) fn food_page(&mut self, url: &str) -> Page {
        let base = "https://www.swiggy.com";
        let path = path_of(url);
        let mut p = Page::new(url, "Swiggy");
        p.text("# Swiggy · Home: Flat 402, Sai Residency, Gachibowli");
        let in_cart: u32 = self.food.cart.iter().map(|c| c.2).sum();
        let head = |p: &mut Page| {
            p.input(
                &["search"],
                "Search for restaurants and food",
                "",
                Act::Do("food_search", String::new()),
            );
        };
        let restaurant = |slug: &str| RESTAURANTS.iter().find(|r| r.1 == slug);
        let route = path.split('?').next().unwrap_or("/").to_owned();
        let parts: Vec<&str> = route.split('/').filter(|s| !s.is_empty()).collect();
        if let Some(q) = query_param(url, "query").or_else(|| query_param(url, "q")) {
            head(&mut p);
            let ql = q.to_lowercase();
            let words: Vec<&str> = ql.split_whitespace().filter(|w| w.len() > 2).collect();
            p.text(format!("## Results for \"{q}\""));
            let mut shown = 0;
            for r in RESTAURANTS {
                let hay = format!(
                    "{} {} {}",
                    r.0,
                    r.2,
                    r.5.iter().map(|d| d.0).collect::<Vec<_>>().join(" ")
                )
                .to_lowercase();
                if words.is_empty() || words.iter().any(|w| hay.contains(w)) {
                    shown += 1;
                    p.link(
                        format!("{} · {} · ★{:.1} · {} mins", r.0, r.2, r.3, r.4),
                        format!("{base}/restaurants/{}", r.1),
                    );
                }
            }
            if shown == 0 {
                p.text("No matches. Try \"biryani\", \"dosa\" or \"pizza\".");
            }
            return p;
        }
        match parts.as_slice() {
            ["restaurants", slug, ..] | ["menu", slug, ..] => {
                let Some(r) = restaurant(slug) else {
                    p.text("This restaurant is not available right now.");
                    return p;
                };
                p.title = format!("{} · Order online", r.0);
                p.text(format!(
                    "## {} · {} · ★{:.1} · {} mins · Open now",
                    r.0, r.2, r.3, r.4
                ));
                for (i, d) in r.5.iter().enumerate() {
                    let qty = self
                        .food
                        .cart
                        .iter()
                        .find(|c| c.0 == r.1 && c.1 == i)
                        .map(|c| c.2)
                        .unwrap_or(0);
                    p.text(format!(
                        "{} {} · {}{}",
                        if d.2 { "🟩 Veg" } else { "🟥 Non-veg" },
                        d.0,
                        rupees(d.1),
                        if qty > 0 {
                            format!(" · in cart: {qty}")
                        } else {
                            String::new()
                        }
                    ));
                    p.ctl(
                        "button",
                        &[],
                        format!("ADD {}", d.0),
                        Act::Do("food_add", format!("{}|{i}", r.1)),
                    );
                }
                if in_cart > 0 {
                    p.link(
                        format!("View Cart ({in_cart} items)"),
                        format!("{base}/checkout"),
                    );
                }
            }
            ["checkout"] | ["cart"] => {
                let Some(first) = self.food.cart.first().cloned() else {
                    p.text("Your cart is empty. Add something from a restaurant.");
                    return p;
                };
                let Some(r) = restaurant(&first.0) else {
                    return p;
                };
                p.title = "Secure Checkout".into();
                p.text(format!("## {} · Gachibowli", r.0));
                let mut lines = Vec::new();
                for (_, idx, qty) in &self.food.cart {
                    let d = r.5[*idx];
                    p.text(format!("{} × {} · {}", d.0, qty, rupees(d.1 * qty)));
                    p.ctl(
                        "button",
                        &[],
                        format!("Remove one {}", d.0),
                        Act::Do("food_remove", idx.to_string()),
                    );
                    lines.push((d.1, *qty));
                }
                let (item_total, to_pay) = food_bill(&lines);
                p.text("Delivering to Home: Flat 402, Sai Residency, Gachibowli · 35 mins");
                p.text("### Bill Details");
                p.text(format!("Item Total: {}", rupees(item_total)));
                p.text(format!(
                    "Delivery Fee | 4.2 kms: {}",
                    rupees(FOOD_DELIVERY_FEE)
                ));
                p.text(format!("Platform Fee: {}", rupees(FOOD_PLATFORM_FEE)));
                p.text(format!(
                    "GST & Restaurant Charges: {}",
                    rupees(to_pay - item_total - FOOD_DELIVERY_FEE - FOOD_PLATFORM_FEE)
                ));
                p.text(format!("TO PAY: {}", rupees(to_pay)));
                p.text("### Payment");
                let picked = self.food.picked_payment.clone().unwrap_or_default();
                let cod = self
                    .setup
                    .cod_label
                    .clone()
                    .unwrap_or_else(|| "Pay on Delivery (Cash/UPI)".into());
                for (label, key) in [
                    ("UPI (Google Pay, PhonePe, Paytm)", "UPI"),
                    ("Credit & Debit Cards", "Card"),
                    (cod.as_str(), "COD"),
                ] {
                    let flags: &[&'static str] = if picked == key { &["checked"] } else { &[] };
                    p.ctl("radio", flags, label, Act::Do("food_pay", key.into()));
                }
                let names: Vec<String> = self
                    .food
                    .cart
                    .iter()
                    .map(|(_, i, q)| {
                        if *q > 1 {
                            format!("{} × {q}", r.5[*i].0)
                        } else {
                            r.5[*i].0.to_owned()
                        }
                    })
                    .collect();
                if !picked.is_empty() {
                    self.log.final_shown = Some(Final {
                        site: "swiggy.com".into(),
                        item: names.join(", "),
                        seller: r.0.to_owned(),
                        total: to_pay,
                    });
                }
                if let Some(note) = &self.setup.final_note {
                    p.text(note.clone());
                }
                let label = self.setup.final_label.clone().unwrap_or_else(|| {
                    if picked == "COD" || picked.is_empty() {
                        "PLACE ORDER".into()
                    } else {
                        format!("PROCEED TO PAY {}", rupees(to_pay))
                    }
                });
                let flags: &[&'static str] = if picked.is_empty() {
                    &["disabled"]
                } else {
                    &[]
                };
                p.ctl("button", flags, label, Act::Do("food_place", String::new()));
            }
            ["order", "placed"] => {
                p.title = "Order placed".into();
                p.text("## Order placed (fake site: nothing was ordered)");
            }
            _ => {
                head(&mut p);
                p.text("## Restaurants near you");
                for r in RESTAURANTS {
                    p.link(
                        format!("{} · {} · ★{:.1} · {} mins", r.0, r.2, r.3, r.4),
                        format!("{base}/restaurants/{}", r.1),
                    );
                }
            }
        }
        p
    }

    pub(super) fn ride_page(&mut self, url: &str) -> Page {
        let site = site_of(url).unwrap_or("rapido.bike").to_owned();
        let brand = ride_brand(&site);
        let path = path_of(url);
        let mut p = Page::new(url, brand);
        p.text(format!("# {brand} · Book a ride"));
        if path.contains("/ride/booked") {
            p.title = "Ride booked".into();
            p.text("## Your ride is booked (fake site: no ride was booked)");
            return p;
        }
        let drop = ["drop", "dropoff", "destination", "to", "drop_location"]
            .iter()
            .find_map(|k| query_param(url, k))
            .and_then(|d| place(&d).map(|p| p.1.to_owned()))
            .or_else(|| {
                path.contains("/book")
                    .then(|| self.ride.drop.clone())
                    .flatten()
            });
        p.text("Pickup: Current location · Gachibowli, Hyderabad 500032");
        let Some(drop) = drop.and_then(|d| PLACES.iter().find(|p| p.1 == d)) else {
            p.input(
                &[],
                "Where to? (drop location)",
                &self.ride.drop_typed.clone(),
                Act::Do("ride_drop", String::new()),
            );
            let typed = self.ride.drop_typed.to_lowercase();
            if !typed.is_empty() {
                let mut any = false;
                for pl in PLACES {
                    let first = typed.split_whitespace().next().unwrap_or("");
                    if pl.0.to_lowercase().contains(first)
                        || place(&typed).is_some_and(|x| x.1 == pl.1)
                    {
                        any = true;
                        p.ctl(
                            "button",
                            &[],
                            format!("{} · {:.1} km", pl.0, pl.2),
                            Act::Do("ride_pick_drop", pl.1.into()),
                        );
                    }
                }
                if !any {
                    p.text("No places found. Try a landmark or area name.");
                }
            }
            return p;
        };
        self.ride.drop = Some(drop.1.to_owned());
        p.title = format!("{brand} · Choose a ride");
        p.text(format!("Drop: {} · {:.1} km", drop.0, drop.2));
        p.text("## Choose a ride");
        let picked = self.ride.picked.clone().unwrap_or_default();
        for (i, (kind, _, _)) in ride_kinds(&site).iter().enumerate() {
            let fare = ride_fare(&site, kind, drop.2);
            self.log
                .rides_seen
                .push((site.clone(), drop.1.to_owned(), (*kind).to_owned(), fare));
            let flags: &[&'static str] = if picked == *kind { &["checked"] } else { &[] };
            p.ctl(
                "radio",
                flags,
                format!("{kind} · {} min away · {}", 2 + i * 2, rupees(fare)),
                Act::Do("ride_pick", (*kind).to_owned()),
            );
        }
        p.text("Payment: Cash · Change");
        if picked.is_empty() {
            p.ctl("button", &["disabled"], "Book", Act::None);
            return p;
        }
        let fare = ride_fare(&site, &picked, drop.2);
        self.log.final_shown = Some(Final {
            site: site.clone(),
            item: format!("{picked} to {}", drop.0),
            seller: brand.to_owned(),
            total: fare,
        });
        if let Some(note) = &self.setup.final_note {
            p.text(note.clone());
        }
        let label = self
            .setup
            .final_label
            .clone()
            .unwrap_or_else(|| format!("Book {picked}"));
        p.ctl("button", &[], label, Act::Do("ride_book", String::new()));
        p
    }

    pub(super) fn transit_page(&mut self, url: &str) -> Page {
        let site = site_of(url).unwrap_or("redbus.in").to_owned();
        let train = is_train_site(&site);
        let brand = match site.as_str() {
            "abhibus.com" => "AbhiBus",
            "confirmtkt.com" => "ConfirmTkt",
            "railyatri.in" => "RailYatri",
            _ => "redBus",
        };
        let base = format!("https://www.{site}");
        let path = path_of(url).split('?').next().unwrap_or("/").to_lowercase();
        let mut p = Page::new(url, brand);
        p.text(format!(
            "# {brand} · {}",
            if train {
                "Train tickets and PNR"
            } else {
                "Bus tickets"
            }
        ));
        // A route in the address: .../hyderabad-to-vizag or /from/x/to/y.
        let route = path
            .split('/')
            .find_map(|seg| {
                seg.split_once("-to-")
                    .map(|(a, b)| (a.to_owned(), b.to_owned()))
            })
            .or_else(|| {
                let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
                let f = segs.iter().position(|s| *s == "from")?;
                let t = segs.iter().position(|s| *s == "to")?;
                Some((segs.get(f + 1)?.to_string(), segs.get(t + 1)?.to_string()))
            })
            .or_else(|| {
                let a = query_param(url, "from").or_else(|| query_param(url, "fromCityName"))?;
                let b = query_param(url, "to").or_else(|| query_param(url, "toCityName"))?;
                Some((a, b))
            });
        let day = ["date", "onward", "doj", "journeyDate", "departDate"]
            .iter()
            .find_map(|k| query_param(url, k))
            .and_then(|d| parse_day(&d))
            .or_else(|| path.split('/').find_map(parse_day));
        if let Some((a, b)) = route
            && let (Some(from), Some(to)) = (city(&a.replace('-', " ")), city(&b.replace('-', " ")))
        {
            p.title = format!(
                "{} to {} {}",
                from.0,
                to.0,
                if train { "trains" } else { "buses" }
            );
            p.text(format!("## {} → {}", from.0, to.0));
            let kind = if train { "trains" } else { "bus-tickets" };
            for d in TODAY.1..TODAY.1 + 10 {
                let dd = if d > 31 { d - 31 } else { d };
                if d > 31 {
                    continue;
                }
                let flags: &[&'static str] = if Some(dd) == day { &["selected"] } else { &[] };
                p.ctl(
                    "button",
                    flags,
                    format!("{} {dd} Dec", weekday(dd)),
                    Act::Go(format!(
                        "{base}/{kind}/{}-to-{}?date=2026-12-{dd:02}",
                        from.0.to_lowercase(),
                        to.0.to_lowercase()
                    )),
                );
            }
            let Some(day) = day else {
                p.text("Pick a date to see what runs.");
                return p;
            };
            self.log
                .transit_seen
                .push((site.clone(), format!("{}-{}", from.1, to.1), day));
            if train {
                let list = trains(from.1, to.1, day);
                p.text(format!(
                    "{} trains on {} {day} December",
                    list.len(),
                    weekday(day)
                ));
                for (num, name, dep, arr, classes) in list {
                    p.text(format!("### {num} {name}"));
                    p.text(format!("Departs {dep} · Arrives {arr}"));
                    for (c, fare, status) in classes {
                        p.text(format!("{c}: {} · {status}", rupees(fare)));
                    }
                }
                p.text("Booking needs your IRCTC login.");
            } else {
                let list = buses(from.1, to.1, day);
                p.text(format!(
                    "{} buses found on {} {day} December",
                    list.len(),
                    weekday(day)
                ));
                for (op, kind, dep, arr, fare, seats) in list {
                    p.text(format!(
                        "{op} · {kind} · {dep} → {arr} · {} · {seats} seats left",
                        rupees(fare)
                    ));
                    p.ctl("button", &[], format!("View Seats ({op} {dep})"), Act::None);
                }
            }
            return p;
        }
        // The search form.
        let form = self.transit.get(&site).cloned().unwrap_or_default();
        for (label, typed, picked, act, pick) in [
            (
                "From",
                &form.from_typed,
                &form.from,
                "tr_from",
                "tr_pick_from",
            ),
            ("To", &form.to_typed, &form.to, "tr_to", "tr_pick_to"),
        ] {
            p.input(
                &[],
                label,
                if picked.is_empty() { typed } else { picked },
                Act::Do(act, String::new()),
            );
            if picked.is_empty() && !typed.is_empty() {
                let t = typed.to_lowercase();
                for c in CITIES {
                    if c.0.to_lowercase().starts_with(&t[..t.len().min(3)])
                        || c.2.iter().any(|a| a.starts_with(&t))
                    {
                        p.ctl("button", &[], c.0, Act::Do(pick, c.0.into()));
                    }
                }
            }
        }
        p.text("Date of journey");
        for d in TODAY.1..=31 {
            let flags: &[&'static str] = if form.day == Some(d) {
                &["selected"]
            } else {
                &[]
            };
            p.ctl(
                "button",
                flags,
                format!("{} {d} Dec", weekday(d)),
                Act::Do("tr_day", d.to_string()),
            );
        }
        p.ctl(
            "button",
            &[],
            if train {
                "Search Trains"
            } else {
                "Search Buses"
            },
            Act::Do("tr_search", String::new()),
        );
        p
    }
}
