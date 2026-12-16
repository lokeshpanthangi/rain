//! Places near the person: finding them, a route through the to-dos that need
//! them, and a nudge when the person passes one.
//!
//! What goes online: the kind of place being looked for ("supermarket") with a
//! point near the person, to OpenStreetMap's free search services, and the
//! stops' points, to the free OSRM road router. To-dos, their titles and the
//! person's lists never leave the phone.

use rain_llm::Tool;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;

use crate::assist::tool;
use crate::{RainCore, RainError, ToolHost, now};

/// A point on the map.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
}

/// One stop on a route.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteStop {
    /// The place's own name, like "More Supermarket".
    pub name: String,
    /// What it is, like "supermarket" or "gym".
    pub what: String,
    pub lat: f64,
    pub lon: f64,
    /// The to-do this stop is for, if any.
    pub task_id: Option<String>,
    pub task_title: Option<String>,
}

/// A route the assistant planned, as the map shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RoutePlan {
    pub start: GeoPoint,
    /// In the order to visit them.
    pub stops: Vec<RouteStop>,
    /// Where the route ends after the last stop, if not there.
    pub end: Option<GeoPoint>,
    /// "Home", "Back to the start", or empty.
    pub end_name: String,
    /// "car", "bike" or "foot".
    pub mode: String,
    /// The line to draw: along the roads, or straight lines when the road
    /// service couldn't be reached.
    pub line: Vec<GeoPoint>,
    pub on_roads: bool,
    pub meters: u32,
    pub minutes: u32,
    pub made_at: i64,
}

/// A circle round a place that one open to-do needs, for the phone to watch.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PlaceFence {
    pub id: String,
    pub task_id: String,
    pub task_title: String,
    pub place_name: String,
    pub lat: f64,
    pub lon: f64,
    pub radius_m: u32,
}

pub(crate) const FIND_PLACES: &str = "find_places";
pub(crate) const PLAN_ROUTE: &str = "plan_route";
pub(crate) const SAVE_PLACE: &str = "save_place";

/// "on" when the person turned on nudges near places (off until they do).
pub const PLACE_NUDGES: &str = "place.nudges";
const ROUTE: &str = "map.route";
/// Test hooks: other addresses for the services.
const OVERPASS_URL: &str = "map.overpass_url";
pub(crate) const NOMINATIM_URL: &str = "map.nominatim_url";
const ROUTER_URL: &str = "map.router_url";

const OVERPASS: &[&str] = &[
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
];
pub(crate) const NOMINATIM: &str = "https://nominatim.openstreetmap.org";
const ROUTER: &str = "https://routing.openstreetmap.de";

/// The circle the phone watches round each place.
const FENCE_RADIUS: u32 = 200;
/// Android watches at most 100 circles for an app.
const MOST_FENCES: usize = 90;
/// Places per to-do the phone watches.
const FENCES_PER_TASK: usize = 3;
/// Places found for a to-do are looked up again after this long, or once the
/// person is this far from where they were found.
const FENCE_KEEP: i64 = 7 * 24 * 3600;
const FENCE_MOVE: f64 = 3_000.0;
const MOST_STOPS: usize = 8;

/// A kind of place the person names in many ways.
struct Kind {
    words: &'static [&'static str],
    label: &'static str,
    /// Overpass tag filters, one statement each.
    filters: &'static [&'static str],
    /// Nominatim's word for it, used when Overpass can't be reached.
    phrase: &'static str,
}

const KINDS: &[Kind] = &[
    Kind {
        words: &[
            "grocer",
            "supermarket",
            "vegetable",
            "kirana",
            "provision",
            "milk",
            "fruit",
            "mart",
        ],
        label: "supermarket",
        filters: &[r#"["shop"~"^(supermarket|convenience|greengrocer)$"]"#],
        phrase: "[supermarket]",
    },
    Kind {
        words: &["gym", "fitness", "workout"],
        label: "gym",
        filters: &[r#"["leisure"="fitness_centre"]"#, r#"["amenity"="gym"]"#],
        phrase: "[gym]",
    },
    Kind {
        words: &["pharmac", "medicine", "chemist", "medical store", "drug"],
        label: "pharmacy",
        filters: &[r#"["amenity"="pharmacy"]"#, r#"["shop"="chemist"]"#],
        phrase: "[pharmacy]",
    },
    Kind {
        words: &["atm", "cash"],
        label: "ATM",
        filters: &[r#"["amenity"="atm"]"#],
        phrase: "[atm]",
    },
    Kind {
        words: &["bank"],
        label: "bank",
        filters: &[r#"["amenity"="bank"]"#],
        phrase: "[bank]",
    },
    Kind {
        words: &["post office", "courier", "parcel"],
        label: "post office",
        filters: &[r#"["amenity"="post_office"]"#],
        phrase: "[post office]",
    },
    Kind {
        words: &["hospital", "clinic", "doctor"],
        label: "clinic",
        filters: &[r#"["amenity"~"^(hospital|clinic|doctors)$"]"#],
        phrase: "[clinic]",
    },
    Kind {
        words: &["cafe", "coffee", "tea"],
        label: "cafe",
        filters: &[r#"["amenity"="cafe"]"#],
        phrase: "[cafe]",
    },
    Kind {
        words: &["restaurant", "lunch", "dinner"],
        label: "restaurant",
        filters: &[r#"["amenity"="restaurant"]"#],
        phrase: "[restaurant]",
    },
    Kind {
        words: &["bakery", "cake", "bread"],
        label: "bakery",
        filters: &[r#"["shop"="bakery"]"#],
        phrase: "[bakery]",
    },
    Kind {
        words: &["salon", "haircut", "barber", "hair"],
        label: "salon",
        filters: &[r#"["shop"~"^(hairdresser|beauty)$"]"#],
        phrase: "[hairdresser]",
    },
    Kind {
        words: &["petrol", "fuel", "diesel", "gas station"],
        label: "fuel station",
        filters: &[r#"["amenity"="fuel"]"#],
        phrase: "[fuel]",
    },
    Kind {
        words: &["park", "walk"],
        label: "park",
        filters: &[r#"["leisure"="park"]"#],
        phrase: "[park]",
    },
    Kind {
        words: &["library", "book"],
        label: "library",
        filters: &[r#"["amenity"="library"]"#, r#"["shop"="books"]"#],
        phrase: "[library]",
    },
    Kind {
        words: &["laundry", "dry clean", "ironing"],
        label: "laundry",
        filters: &[r#"["shop"~"^(laundry|dry_cleaning)$"]"#],
        phrase: "[laundry]",
    },
    Kind {
        words: &["hardware", "tools", "paint"],
        label: "hardware shop",
        filters: &[r#"["shop"~"^(hardware|doityourself)$"]"#],
        phrase: "[hardware]",
    },
    Kind {
        words: &["stationer", "pen", "printout", "xerox", "photocopy"],
        label: "stationery shop",
        filters: &[r#"["shop"~"^(stationery|copyshop)$"]"#],
        phrase: "[stationery]",
    },
    Kind {
        words: &["electronic", "charger", "phone shop", "mobile shop"],
        label: "electronics shop",
        filters: &[r#"["shop"~"^(electronics|mobile_phone)$"]"#],
        phrase: "[electronics]",
    },
    Kind {
        words: &["cloth", "shirt", "tailor"],
        label: "clothes shop",
        filters: &[r#"["shop"~"^(clothes|tailor)$"]"#],
        phrase: "[clothes]",
    },
];

fn kind_of(text: &str) -> Option<&'static Kind> {
    let text = text.to_lowercase();
    KINDS
        .iter()
        .find(|k| k.words.iter().any(|w| text.contains(w)))
}

/// A place found near the person.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
    pub name: String,
    pub what: String,
    pub at: GeoPoint,
}

/// Metres between two points, along the earth.
pub(crate) fn meters(a: GeoPoint, b: GeoPoint) -> f64 {
    let r = 6_371_000.0_f64;
    let (la1, la2) = (a.lat.to_radians(), b.lat.to_radians());
    let dla = la2 - la1;
    let dlo = (b.lon - a.lon).to_radians();
    let h = (dla / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlo / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().asin()
}

/// "200 m" or "1.4 km".
pub(crate) fn distance_words(m: f64) -> String {
    if m < 950.0 {
        format!("{} m", ((m / 50.0).round() * 50.0).max(50.0) as u32)
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(25)))
        // The free services ask every app to name itself.
        .user_agent(concat!(
            "RAIN/",
            env!("CARGO_PKG_VERSION"),
            " (+https://saneai.in)"
        ))
        .build()
        .into()
}

pub(crate) fn get_json(agent: &ureq::Agent, url: &str) -> Option<Value> {
    let response = agent.get(url).call().ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let mut raw = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(4 * 1024 * 1024)
        .read_to_end(&mut raw)
        .ok()?;
    serde_json::from_slice(&raw).ok()
}

fn enc(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// A named place for an Overpass regex: letters, digits and spaces only.
fn plain_name(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .trim()
        .to_owned()
}

fn read_elements(body: &Value, what: &str) -> Option<Vec<Found>> {
    let elements = body["elements"].as_array()?;
    Some(
        elements
            .iter()
            .filter_map(|e| {
                let lat = e["lat"].as_f64().or_else(|| e["center"]["lat"].as_f64())?;
                let lon = e["lon"].as_f64().or_else(|| e["center"]["lon"].as_f64())?;
                let tags = &e["tags"];
                let name = tags["name"]
                    .as_str()
                    .or_else(|| tags["name:en"].as_str())
                    .or_else(|| tags["brand"].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| capital(what));
                Some(Found {
                    name: name.split(';').next().unwrap_or(&name).trim().to_owned(),
                    what: what.to_owned(),
                    at: GeoPoint { lat, lon },
                })
            })
            .collect(),
    )
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The same shop mapped twice: one name within 80 m.
fn dedup(mut found: Vec<Found>, near: GeoPoint) -> Vec<Found> {
    found.sort_by(|a, b| meters(near, a.at).total_cmp(&meters(near, b.at)));
    let mut out: Vec<Found> = Vec::new();
    for f in found {
        if !out
            .iter()
            .any(|o| o.name.eq_ignore_ascii_case(&f.name) && meters(o.at, f.at) < 80.0)
        {
            out.push(f);
        }
    }
    out
}

impl RainCore {
    fn map_url(&self, key: &str) -> Option<String> {
        self.setting(key.into())
            .ok()
            .flatten()
            .filter(|u| !u.is_empty())
    }

    /// Places of a kind ("groceries", "gym") or with a name, nearest first.
    pub(crate) fn find_places(&self, what: &str, near: GeoPoint) -> Result<Vec<Found>, String> {
        let what = what.trim();
        if what.is_empty() {
            return Err("Say what kind of place to look for.".into());
        }
        let agent = agent();
        let kind = kind_of(what);
        let label = kind.map_or(what, |k| k.label);
        let statements: Vec<String> = match kind {
            Some(k) => k.filters.iter().map(|f| (*f).to_owned()).collect(),
            None => {
                let name = plain_name(what);
                if name.is_empty() {
                    return Err("Say what kind of place to look for.".into());
                }
                vec![format!(r#"["name"~"{name}",i]"#)]
            }
        };
        let overpass: Vec<String> = match self.map_url(OVERPASS_URL) {
            Some(u) => vec![u],
            None => OVERPASS.iter().map(|u| (*u).to_owned()).collect(),
        };
        let mut answered = false;
        for radius in [3_000, 8_000] {
            let query = format!(
                "[out:json][timeout:15];({});out center 40;",
                statements
                    .iter()
                    .map(|s| format!("nwr{s}(around:{radius},{},{});", near.lat, near.lon))
                    .collect::<String>()
            );
            for url in &overpass {
                let Some(body) = get_json(&agent, &format!("{url}?data={}", enc(&query))) else {
                    continue;
                };
                let Some(found) = read_elements(&body, label) else {
                    continue;
                };
                answered = true;
                if !found.is_empty() {
                    return Ok(dedup(found, near));
                }
                break;
            }
            if !answered {
                break;
            }
        }
        // Overpass is down or busy: OpenStreetMap's own search, in a box round the person.
        let base = self
            .map_url(NOMINATIM_URL)
            .unwrap_or_else(|| NOMINATIM.into());
        let d = 0.07;
        let q = kind.map_or(what, |k| k.phrase);
        let url = format!(
            "{base}/search?q={}&format=jsonv2&limit=15&viewbox={},{},{},{}&bounded=1",
            enc(q),
            near.lon - d,
            near.lat + d,
            near.lon + d,
            near.lat - d
        );
        match get_json(&agent, &url).and_then(|v| v.as_array().cloned()) {
            Some(rows) => {
                let found = rows
                    .iter()
                    .filter_map(|r| {
                        let lat = r["lat"].as_str()?.parse().ok()?;
                        let lon = r["lon"].as_str()?.parse().ok()?;
                        let name = r["name"]
                            .as_str()
                            .filter(|n| !n.is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| capital(label));
                        Some(Found {
                            name,
                            what: label.to_owned(),
                            at: GeoPoint { lat, lon },
                        })
                    })
                    .collect();
                Ok(dedup(found, near))
            }
            None if answered => Ok(Vec::new()),
            None => Err("The map's place search couldn't be reached just now.".into()),
        }
    }

    /// Where an address is, by OpenStreetMap's search.
    fn geocode(&self, address: &str, near: Option<GeoPoint>) -> Result<GeoPoint, String> {
        let base = self
            .map_url(NOMINATIM_URL)
            .unwrap_or_else(|| NOMINATIM.into());
        let mut url = format!("{base}/search?q={}&format=jsonv2&limit=1", enc(address));
        if let Some(n) = near {
            url.push_str(&format!(
                "&viewbox={},{},{},{}",
                n.lon - 0.5,
                n.lat + 0.5,
                n.lon + 0.5,
                n.lat - 0.5
            ));
        }
        let rows = get_json(&agent(), &url)
            .and_then(|v| v.as_array().cloned())
            .ok_or("The map's search couldn't be reached just now.")?;
        let first = rows
            .first()
            .ok_or_else(|| format!("The map doesn't know \"{address}\"."))?;
        let lat = first["lat"].as_str().and_then(|s| s.parse().ok());
        let lon = first["lon"].as_str().and_then(|s| s.parse().ok());
        match (lat, lon) {
            (Some(lat), Some(lon)) => Ok(GeoPoint { lat, lon }),
            _ => Err(format!("The map doesn't know \"{address}\".")),
        }
    }

    fn saved_place(&self, name: &str) -> Result<Option<(String, GeoPoint)>, RainError> {
        Ok(self.saved_place_full(name)?.map(|(n, at, _)| (n, at)))
    }

    /// A saved place with its address, if one is known.
    fn saved_place_full(
        &self,
        name: &str,
    ) -> Result<Option<(String, GeoPoint, String)>, RainError> {
        Ok(self
            .db()
            .query_row(
                "SELECT name, lat, lon, address FROM saved_place WHERE name = ?1",
                params![name.trim()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        GeoPoint {
                            lat: r.get(1)?,
                            lon: r.get(2)?,
                        },
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?)
    }

    /// The street and area at a point, by OpenStreetMap's reverse search.
    fn address_at(&self, at: GeoPoint) -> Option<String> {
        let base = self
            .map_url(NOMINATIM_URL)
            .unwrap_or_else(|| NOMINATIM.into());
        let url = format!(
            "{base}/reverse?lat={}&lon={}&format=jsonv2&zoom=18&addressdetails=1",
            at.lat, at.lon
        );
        short_address(&get_json(&agent(), &url)?)
    }

    /// A saved place's address, looked up and kept when it was saved without one.
    fn saved_address(&self, name: &str, at: GeoPoint, known: String) -> String {
        if !known.is_empty() {
            return known;
        }
        let Some(found) = self.address_at(at) else {
            return String::new();
        };
        let _ = self.db().execute(
            "UPDATE saved_place SET address = ?2 WHERE name = ?1",
            params![name, found],
        );
        found
    }

    fn saved_places_line(&self) -> Result<String, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached("SELECT name FROM saved_place ORDER BY name")?;
        let names = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(names.join(", "))
    }

    /// The kind of place an open to-do needs, if one was given.
    pub(crate) fn task_place(&self, task_id: &str) -> Result<Option<String>, RainError> {
        Ok(self
            .db()
            .query_row(
                "SELECT place FROM task_place WHERE task_id = ?1",
                params![task_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub(crate) fn set_task_place(&self, task_id: &str, place: &str) -> Result<(), RainError> {
        let place = place.trim();
        let db = self.db();
        if place.is_empty() {
            db.execute(
                "DELETE FROM task_place WHERE task_id = ?1",
                params![task_id],
            )?;
        } else {
            db.execute(
                "INSERT INTO task_place (task_id, place) VALUES (?1, ?2)
                 ON CONFLICT (task_id) DO UPDATE SET place = excluded.place",
                params![task_id, place],
            )?;
            // Look the places up again for the new kind.
            db.execute(
                "DELETE FROM place_fence WHERE task_id = ?1",
                params![task_id],
            )?;
        }
        Ok(())
    }

    /// Open to-dos with a place: (id, title, place).
    fn place_tasks(&self) -> Result<Vec<(String, String, String)>, RainError> {
        let db = self.db();
        let mut stmt = db.prepare_cached(
            "SELECT task.id, task.title, task_place.place FROM task
             JOIN task_place ON task_place.task_id = task.id
             WHERE task.done_at IS NULL ORDER BY task.created_at",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn save_route(&self, plan: &RoutePlan) -> Result<(), RainError> {
        let point = |p: &GeoPoint| json!([p.lat, p.lon]);
        let value = json!({
            "start": point(&plan.start),
            "stops": plan.stops.iter().map(|s| json!({
                "name": s.name, "what": s.what, "lat": s.lat, "lon": s.lon,
                "task_id": s.task_id, "task_title": s.task_title,
            })).collect::<Vec<_>>(),
            "end": plan.end.as_ref().map(point),
            "end_name": plan.end_name,
            "mode": plan.mode,
            "line": plan.line.iter().map(point).collect::<Vec<_>>(),
            "on_roads": plan.on_roads,
            "meters": plan.meters,
            "minutes": plan.minutes,
            "made_at": plan.made_at,
        });
        self.set_setting(ROUTE.into(), value.to_string())
    }

    /// Lay the stops along the roads (or straight lines if the router is out).
    fn finish_route(
        &self,
        start: GeoPoint,
        stops: Vec<RouteStop>,
        end: Option<GeoPoint>,
        end_name: String,
        mode: &str,
    ) -> RoutePlan {
        let mut points = vec![start];
        points.extend(stops.iter().map(|s| GeoPoint {
            lat: s.lat,
            lon: s.lon,
        }));
        points.extend(end);
        let profile = match mode {
            "bike" => "routed-bike",
            "foot" => "routed-foot",
            _ => "routed-car",
        };
        let base = self.map_url(ROUTER_URL).unwrap_or_else(|| ROUTER.into());
        let coords = points
            .iter()
            .map(|p| format!("{:.6},{:.6}", p.lon, p.lat))
            .collect::<Vec<_>>()
            .join(";");
        let url =
            format!("{base}/{profile}/route/v1/driving/{coords}?overview=full&geometries=geojson");
        let roads = get_json(&agent(), &url).and_then(|v| {
            let route = v["routes"].get(0)?.clone();
            let line: Vec<GeoPoint> = route["geometry"]["coordinates"]
                .as_array()?
                .iter()
                .filter_map(|c| {
                    Some(GeoPoint {
                        lon: c.get(0)?.as_f64()?,
                        lat: c.get(1)?.as_f64()?,
                    })
                })
                .collect();
            (line.len() >= 2).then(|| {
                (
                    thin(line, 1500),
                    route["distance"].as_f64().unwrap_or(0.0),
                    route["duration"].as_f64().unwrap_or(0.0),
                )
            })
        });
        let (line, on_roads, metres, seconds) = match roads {
            Some((line, m, s)) => (line, true, m, s),
            None => {
                let m: f64 = points.windows(2).map(|w| meters(w[0], w[1])).sum();
                // Roads wind: about a third more than the straight line.
                let speed = match mode {
                    "foot" => 1.3,
                    "bike" => 4.0,
                    _ => 6.5,
                };
                (points.clone(), false, m * 1.3, m * 1.3 / speed)
            }
        };
        RoutePlan {
            start,
            stops,
            end,
            end_name,
            mode: mode.to_owned(),
            line,
            on_roads,
            meters: metres.round() as u32,
            minutes: (seconds / 60.0).ceil() as u32,
            made_at: now(),
        }
    }

    fn route_words(&self, plan: &RoutePlan) -> String {
        let stops = plan
            .stops
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let task = s
                    .task_title
                    .as_deref()
                    .map(|t| format!(" for \"{t}\""))
                    .unwrap_or_default();
                format!("{}. {} ({}){task}", i + 1, s.name, s.what)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let end = if plan.end_name.is_empty() {
            String::new()
        } else {
            format!(", then {}", plan.end_name.to_lowercase())
        };
        let how = if plan.on_roads {
            ""
        } else {
            " The road service couldn't be reached, so the map shows straight lines and a rough time."
        };
        format!(
            "Route ready on the map: {} by {}, about {} min{end}.\n{stops}\n{how}\
             The person can tap a stop on the map to drop it, or ask you to change the stops.",
            distance_words(f64::from(plan.meters)),
            plan.mode,
            plan.minutes,
        )
        .trim_end()
        .to_owned()
    }

    /// The model's `plan_route`.
    pub(crate) fn route_from_model(
        &self,
        input: &Value,
        host: &dyn ToolHost,
    ) -> Result<String, String> {
        let wanted = input["stops"]
            .as_array()
            .ok_or("Give `stops`: a list of places, each with `place` and maybe `task_id`.")?;
        if wanted.is_empty() {
            return Err("Give at least one stop.".into());
        }
        if wanted.len() > MOST_STOPS {
            return Err(format!("A route takes at most {MOST_STOPS} stops."));
        }
        let start = host.location().ok_or(
            "The phone can't tell where the person is: location is off or not allowed for RAIN. \
             Ask them to allow location in Settings, then try again.",
        )?;
        let mode = match input["mode"].as_str().unwrap_or("car") {
            "bike" => "bike",
            "foot" | "walk" | "walking" => "foot",
            _ => "car",
        };
        let failed = |e: RainError| e.to_string();
        // Up to three choices for each stop; a saved or named place has one.
        let mut options: Vec<Vec<RouteStop>> = Vec::new();
        for w in wanted {
            let place = w["place"]
                .as_str()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .ok_or("Each stop needs `place`.")?;
            let task = match w["task_id"].as_str().filter(|t| !t.is_empty()) {
                Some(id) => {
                    let title: Option<String> = self
                        .db()
                        .query_row("SELECT title FROM task WHERE id = ?1", params![id], |r| {
                            r.get(0)
                        })
                        .optional()
                        .map_err(|e| e.to_string())?;
                    Some((
                        id.to_owned(),
                        title.ok_or_else(|| format!("There is no task with id {id}."))?,
                    ))
                }
                None => None,
            };
            let stop = |f: &Found| RouteStop {
                name: f.name.clone(),
                what: f.what.clone(),
                lat: f.at.lat,
                lon: f.at.lon,
                task_id: task.as_ref().map(|t| t.0.clone()),
                task_title: task.as_ref().map(|t| t.1.clone()),
            };
            if let Some((name, at, address)) = self.saved_place_full(place).map_err(failed)? {
                // The second line says where it is, never the name again.
                let address = self.saved_address(&name, at, address);
                options.push(vec![stop(&Found {
                    what: saved_detail(&address),
                    name,
                    at,
                })]);
                continue;
            }
            let found = self.find_places(place, start)?;
            if found.is_empty() {
                return Err(format!(
                    "No {place} turned up within 8 km of the person. Tell them, and offer the \
                     route without it."
                ));
            }
            options.push(found.iter().take(3).map(stop).collect());
        }
        let home = self.saved_place("home").map_err(failed)?;
        let (end, end_name) = match input["end"].as_str().unwrap_or("home") {
            "none" => (None, String::new()),
            "start" => (Some(start), "Back to the start".to_owned()),
            _ => match home {
                Some((_, at)) if meters(at, start) > 150.0 => (Some(at), "Home".to_owned()),
                _ => (None, String::new()),
            },
        };
        let mut stops = best_order(start, end, &options);
        // A place asked for by its own name ("Chai Buster") says where it is
        // on the second line, not its name again.
        for s in &mut stops {
            if same_words(&s.what, &s.name) {
                let at = GeoPoint {
                    lat: s.lat,
                    lon: s.lon,
                };
                s.what = self.address_at(at).unwrap_or_default();
            }
        }
        let plan = self.finish_route(start, stops, end, end_name, mode);
        self.save_route(&plan).map_err(failed)?;
        host.route_ready();
        Ok(self.route_words(&plan))
    }

    /// The model's `find_places`.
    pub(crate) fn places_for_model(
        &self,
        input: &Value,
        host: &dyn ToolHost,
    ) -> Result<String, String> {
        let what = input["what"].as_str().unwrap_or("").trim();
        let here = host.location().ok_or(
            "The phone can't tell where the person is: location is off or not allowed for RAIN.",
        )?;
        let found = self.find_places(what, here)?;
        if found.is_empty() {
            return Ok(format!("No {what} within 8 km on the map."));
        }
        let limit = input["limit"].as_u64().unwrap_or(5).clamp(1, 10) as usize;
        Ok(found
            .iter()
            .take(limit)
            .map(|f| {
                format!(
                    "- {} ({}), {} away",
                    f.name,
                    f.what,
                    distance_words(meters(here, f.at))
                )
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }

    /// The model's `save_place`.
    pub(crate) fn place_from_model(
        &self,
        input: &Value,
        host: &dyn ToolHost,
    ) -> Result<String, String> {
        let name = input["name"].as_str().unwrap_or("").trim();
        if name.is_empty() {
            return Err("Give `name`, like home or work.".into());
        }
        let here = host.location();
        let (at, address) = match input["address"].as_str().map(str::trim) {
            Some(a) if !a.is_empty() => (self.geocode(a, here)?, a.to_owned()),
            _ => {
                let at = here
                    .ok_or("The phone can't tell where the person is, so ask for the address.")?;
                // Where they stand now, with the street it's on, so the map can say where.
                (at, self.address_at(at).unwrap_or_default())
            }
        };
        let said = input["address"].as_str().map(str::trim).unwrap_or("");
        self.db()
            .execute(
                "INSERT INTO saved_place (name, lat, lon, address) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (name) DO UPDATE SET lat = excluded.lat, lon = excluded.lon,
                                                  address = excluded.address",
                params![name.to_lowercase(), at.lat, at.lon, address],
            )
            .map_err(|e| e.to_string())?;
        Ok(if said.is_empty() && address.is_empty() {
            format!("Saved where they are now as \"{name}\".")
        } else if said.is_empty() {
            format!("Saved where they are now as \"{name}\" ({address}).")
        } else {
            format!("Saved \"{name}\" at {address}.")
        })
    }
}

/// The second line under a saved place on the map: its address, or that it's saved.
/// Whether two labels say the same thing, like a stop's name and what was asked for.
pub(crate) fn same_words(a: &str, b: &str) -> bool {
    let tidy = |t: &str| {
        t.split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ")
    };
    tidy(a) == tidy(b)
}

pub(crate) fn saved_detail(address: &str) -> String {
    if address.trim().is_empty() {
        "A place you saved".into()
    } else {
        address.trim().to_owned()
    }
}

/// "12, Road No. 2, Gowlidoddy, Hyderabad" from a reverse search's answer:
/// the street, the area and the town, as people say an address.
pub(crate) fn short_address(body: &Value) -> Option<String> {
    let a = &body["address"];
    let pick = |keys: &[&str]| keys.iter().find_map(|k| a[*k].as_str()).map(str::to_owned);
    let street = pick(&["road", "pedestrian", "footway", "street"]).map(|road| {
        match a["house_number"].as_str() {
            Some(n) => format!("{n}, {road}"),
            None => road,
        }
    });
    let parts: Vec<String> = [
        street,
        pick(&["neighbourhood", "suburb", "quarter", "hamlet"]),
        pick(&["city", "town", "village", "city_district", "county"]),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut out: Vec<String> = Vec::new();
    for p in parts {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
            out.push(p);
        }
    }
    if out.is_empty() {
        body["display_name"]
            .as_str()
            .map(|d| d.split(", ").take(3).collect::<Vec<_>>().join(", "))
            .filter(|d| !d.is_empty())
    } else {
        Some(out.join(", "))
    }
}

/// The order and choice of places that make the shortest trip.
pub(crate) fn best_order(
    start: GeoPoint,
    end: Option<GeoPoint>,
    options: &[Vec<RouteStop>],
) -> Vec<RouteStop> {
    let at = |s: &RouteStop| GeoPoint {
        lat: s.lat,
        lon: s.lon,
    };
    let n = options.len();
    if n == 0 {
        return Vec::new();
    }
    if n <= 6 {
        let mut best: Option<(f64, Vec<RouteStop>)> = None;
        let mut order: Vec<usize> = (0..n).collect();
        permute(&mut order, 0, &mut |order| {
            // Each choice of place for each stop.
            let combos: usize = order.iter().map(|&i| options[i].len()).product();
            for mut c in 0..combos {
                let mut picked = Vec::with_capacity(n);
                for &i in order.iter() {
                    let k = options[i].len();
                    picked.push(&options[i][c % k]);
                    c /= k;
                }
                let mut length = 0.0;
                let mut from = start;
                for s in &picked {
                    length += meters(from, at(s));
                    from = at(s);
                }
                if let Some(e) = end {
                    length += meters(from, e);
                }
                if best.as_ref().is_none_or(|(b, _)| length < *b) {
                    best = Some((length, picked.into_iter().cloned().collect()));
                }
            }
        });
        return best.map(|b| b.1).unwrap_or_default();
    }
    // Many stops: always the nearest next.
    let mut left: Vec<usize> = (0..n).collect();
    let mut from = start;
    let mut out = Vec::new();
    while !left.is_empty() {
        let (pos, stop) = left
            .iter()
            .enumerate()
            .flat_map(|(pos, &i)| options[i].iter().map(move |s| (pos, s)))
            .min_by(|a, b| meters(from, at(a.1)).total_cmp(&meters(from, at(b.1))))
            .map(|(pos, s)| (pos, s.clone()))
            .unwrap_or_else(|| (0, options[left[0]][0].clone()));
        from = at(&stop);
        out.push(stop);
        left.remove(pos);
    }
    out
}

fn permute(items: &mut Vec<usize>, k: usize, visit: &mut dyn FnMut(&[usize])) {
    if k == items.len() {
        visit(items);
        return;
    }
    for i in k..items.len() {
        items.swap(k, i);
        permute(items, k + 1, visit);
        items.swap(k, i);
    }
}

/// At most `most` points, keeping the first and last.
fn thin(line: Vec<GeoPoint>, most: usize) -> Vec<GeoPoint> {
    if line.len() <= most {
        return line;
    }
    let step = line.len() as f64 / (most - 1) as f64;
    let mut out: Vec<GeoPoint> = (0..most - 1)
        .map(|i| line[(i as f64 * step) as usize])
        .collect();
    out.extend(line.last().copied());
    out
}

fn read_route(text: &str) -> Option<RoutePlan> {
    let v: Value = serde_json::from_str(text).ok()?;
    let point = |p: &Value| -> Option<GeoPoint> {
        Some(GeoPoint {
            lat: p.get(0)?.as_f64()?,
            lon: p.get(1)?.as_f64()?,
        })
    };
    Some(RoutePlan {
        start: point(&v["start"])?,
        stops: v["stops"]
            .as_array()?
            .iter()
            .filter_map(|s| {
                Some(RouteStop {
                    name: s["name"].as_str()?.to_owned(),
                    what: s["what"].as_str().unwrap_or("").to_owned(),
                    lat: s["lat"].as_f64()?,
                    lon: s["lon"].as_f64()?,
                    task_id: s["task_id"].as_str().map(str::to_owned),
                    task_title: s["task_title"].as_str().map(str::to_owned),
                })
            })
            .collect(),
        end: point(&v["end"]),
        end_name: v["end_name"].as_str().unwrap_or("").to_owned(),
        mode: v["mode"].as_str().unwrap_or("car").to_owned(),
        line: v["line"].as_array()?.iter().filter_map(point).collect(),
        on_roads: v["on_roads"].as_bool().unwrap_or(false),
        meters: v["meters"].as_u64().unwrap_or(0) as u32,
        minutes: v["minutes"].as_u64().unwrap_or(0) as u32,
        made_at: v["made_at"].as_i64().unwrap_or(0),
    })
}

#[uniffi::export]
impl RainCore {
    /// The route the assistant last planned, for the map.
    pub fn route(&self) -> Result<Option<RoutePlan>, RainError> {
        Ok(self.setting(ROUTE.into())?.as_deref().and_then(read_route))
    }

    /// Drop one stop (by its place in the list) and lay the route again.
    /// Reaches the road service, so call it off the main thread.
    pub fn drop_route_stop(&self, index: u32) -> Result<Option<RoutePlan>, RainError> {
        let Some(plan) = self.route()? else {
            return Ok(None);
        };
        let mut stops = plan.stops;
        if (index as usize) < stops.len() {
            stops.remove(index as usize);
        }
        if stops.is_empty() {
            self.clear_route()?;
            return Ok(None);
        }
        let next = self.finish_route(plan.start, stops, plan.end, plan.end_name, &plan.mode);
        self.save_route(&next)?;
        Ok(Some(next))
    }

    pub fn clear_route(&self) -> Result<(), RainError> {
        self.db()
            .execute("DELETE FROM setting WHERE key = ?1", params![ROUTE])?;
        Ok(())
    }

    /// The circles the phone should watch: the nearest places each open
    /// to-do with a place needs. Looks places up online when the saved ones
    /// are old or far, so call it off the main thread.
    pub fn place_fences(&self, here: GeoPoint) -> Result<Vec<PlaceFence>, RainError> {
        let mut out = Vec::new();
        for (task_id, title, place) in self.place_tasks()? {
            let kept: Option<(i64, f64, f64)> = self
                .db()
                .query_row(
                    "SELECT MIN(found_at), MIN(near_lat), MIN(near_lon) FROM place_fence
                     WHERE task_id = ?1 HAVING COUNT(*) > 0",
                    params![task_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let fresh = kept.is_some_and(|(at, lat, lon)| {
                now() - at < FENCE_KEEP && meters(here, GeoPoint { lat, lon }) < FENCE_MOVE
            });
            if !fresh {
                // A lookup that fails keeps the old circles.
                let found = match self.saved_place(&place)? {
                    Some((name, at)) => Ok(vec![Found {
                        name,
                        what: place.clone(),
                        at,
                    }]),
                    None => self.find_places(&place, here),
                };
                if let Ok(found) = found {
                    let db = self.db();
                    db.execute(
                        "DELETE FROM place_fence WHERE task_id = ?1",
                        params![task_id],
                    )?;
                    for (i, f) in found.iter().take(FENCES_PER_TASK).enumerate() {
                        db.execute(
                            "INSERT INTO place_fence (id, task_id, place_name, lat, lon,
                                                      near_lat, near_lon, found_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                            params![
                                format!("{task_id}.{i}"),
                                task_id,
                                f.name,
                                f.at.lat,
                                f.at.lon,
                                here.lat,
                                here.lon,
                                now()
                            ],
                        )?;
                    }
                }
            }
            let db = self.db();
            let mut stmt = db.prepare_cached(
                "SELECT id, place_name, lat, lon FROM place_fence WHERE task_id = ?1 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![task_id], |r| {
                Ok(PlaceFence {
                    id: r.get(0)?,
                    task_id: task_id.clone(),
                    task_title: title.clone(),
                    place_name: r.get(1)?,
                    lat: r.get(2)?,
                    lon: r.get(3)?,
                    radius_m: FENCE_RADIUS,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        out.sort_by(|a, b| {
            meters(
                here,
                GeoPoint {
                    lat: a.lat,
                    lon: a.lon,
                },
            )
            .total_cmp(&meters(
                here,
                GeoPoint {
                    lat: b.lat,
                    lon: b.lon,
                },
            ))
        });
        out.truncate(MOST_FENCES);
        Ok(out)
    }

    /// The phone entered a circle from `place_fences`. The nudge to show, or
    /// none: nudges off, quiet hours, the to-do done, or already nudged today.
    pub fn fence_entered(&self, fence_id: String) -> Result<Option<String>, RainError> {
        if self.setting(PLACE_NUDGES.into())?.as_deref() != Some("on") {
            return Ok(None);
        }
        let row: Option<(String, String)> = self
            .db()
            .query_row(
                "SELECT task_id, place_name FROM place_fence WHERE id = ?1",
                params![fence_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((task_id, place)) = row else {
            return Ok(None);
        };
        let open: Option<String> = self
            .db()
            .query_row(
                "SELECT title FROM task WHERE id = ?1 AND done_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(title) = open else {
            return Ok(None);
        };
        let at = now();
        let clock = self.clock();
        if crate::nudge::quiet_now(self, &clock, at)? {
            return Ok(None);
        }
        let today = clock.day(at);
        let inserted = self.db().execute(
            "INSERT INTO place_nudge (task_id, day) VALUES (?1, ?2)
             ON CONFLICT (task_id) DO UPDATE SET day = excluded.day WHERE day <> excluded.day",
            params![task_id, today],
        )?;
        if inserted == 0 {
            return Ok(None);
        }
        Ok(Some(format!(
            "{place} is about {} away, and \"{title}\" is on your list.",
            distance_words(f64::from(FENCE_RADIUS))
        )))
    }

    /// Places the person saved ("home", "work"), for Settings.
    pub fn saved_place_names(&self) -> Result<Vec<String>, RainError> {
        Ok(self
            .saved_places_line()?
            .split(", ")
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect())
    }

    pub fn forget_saved_place(&self, name: String) -> Result<(), RainError> {
        self.db().execute(
            "DELETE FROM saved_place WHERE name = ?1",
            params![name.trim()],
        )?;
        Ok(())
    }
}

/// The map tools, for a chat with the person there.
pub(crate) fn place_tools() -> Vec<Tool> {
    vec![
        tool(
            FIND_PLACES,
            "Find places of a kind (supermarket, gym, pharmacy, ATM, cafe...) or with a name near \
             where the person is now, nearest first, from OpenStreetMap.",
            json!({
                "type": "object",
                "properties": {
                    "what": { "type": "string", "description": "A kind of place, like groceries or gym, or a place's name" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 10 }
                },
                "required": ["what"]
            }),
        ),
        tool(
            PLAN_ROUTE,
            "Plan a route from where the person is through places and show it on RAIN's map, for \
             errands or when they ask for a route or map. RAIN picks the nearest place of each \
             kind and the shortest order. Pass to-dos that need a place (list_tasks shows it) as \
             stops with their task_id. When they change their mind, call it again. Ends at their \
             saved home by default.",
            json!({
                "type": "object",
                "properties": {
                    "stops": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "place": { "type": "string", "description": "A kind of place, a place's name, or a saved place like home or work" },
                                "task_id": { "type": "string", "description": "The to-do this stop is for" }
                            },
                            "required": ["place"]
                        }
                    },
                    "end": { "type": "string", "enum": ["home", "start", "none"], "description": "home (default), back to the start, or end at the last stop" },
                    "mode": { "type": "string", "enum": ["car", "bike", "foot"] }
                },
                "required": ["stops"]
            }),
        ),
        tool(
            SAVE_PLACE,
            "Save a place the person names, like home or work, for routes. With no address, \
             saves where they are now.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "address": { "type": "string" }
                },
                "required": ["name"]
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(name: &str, lat: f64, lon: f64) -> RouteStop {
        RouteStop {
            name: name.into(),
            what: "x".into(),
            lat,
            lon,
            task_id: None,
            task_title: None,
        }
    }

    #[test]
    fn distances_read_like_people_say_them() {
        let a = GeoPoint {
            lat: 17.3850,
            lon: 78.4867,
        };
        let b = GeoPoint {
            lat: 17.3850,
            lon: 78.4967,
        };
        let m = meters(a, b);
        assert!((1_000.0..1_100.0).contains(&m), "{m}");
        assert_eq!(distance_words(m), "1.1 km");
        assert_eq!(distance_words(210.0), "200 m");
        assert_eq!(distance_words(10.0), "50 m");
    }

    #[test]
    fn kinds_match_everyday_words() {
        assert_eq!(kind_of("Groceries").map(|k| k.label), Some("supermarket"));
        assert_eq!(kind_of("the gym").map(|k| k.label), Some("gym"));
        assert_eq!(kind_of("buy medicines").map(|k| k.label), Some("pharmacy"));
        assert!(kind_of("Charminar").is_none());
        assert_eq!(plain_name("Food \"World\"; DROP"), "Food World DROP");
    }

    #[test]
    fn the_shortest_trip_picks_near_places_in_a_sensible_order() {
        let start = GeoPoint { lat: 0.0, lon: 0.0 };
        // A gym far east or near east; a shop on the way.
        let options = vec![
            vec![stop("Far gym", 0.0, 0.05), stop("Near gym", 0.0, 0.02)],
            vec![stop("Shop", 0.0, 0.01)],
        ];
        let order = best_order(start, None, &options);
        let names: Vec<&str> = order.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Shop", "Near gym"]);
        // Many stops still visit each once.
        let many: Vec<Vec<RouteStop>> = (0..8)
            .map(|i| vec![stop(&format!("s{i}"), 0.0, f64::from(8 - i) / 100.0)])
            .collect();
        let order = best_order(start, None, &many);
        assert_eq!(order.len(), 8);
        assert_eq!(order[0].name, "s7");
    }

    #[test]
    fn overpass_elements_become_named_places() {
        let body = json!({"elements": [
            {"type": "node", "lat": 17.40, "lon": 78.48, "tags": {"name": "More", "shop": "supermarket"}},
            {"type": "way", "center": {"lat": 17.41, "lon": 78.49}, "tags": {"shop": "supermarket"}},
            {"type": "node", "lat": 17.4001, "lon": 78.4801, "tags": {"name": "more"}}
        ]});
        let found = read_elements(&body, "supermarket").expect("elements");
        assert_eq!(found[1].name, "Supermarket");
        let near = GeoPoint {
            lat: 17.40,
            lon: 78.48,
        };
        assert_eq!(dedup(found, near).len(), 2);
        assert!(read_elements(&json!({"remark": "error"}), "x").is_none());
    }

    #[test]
    fn a_saved_place_shows_its_street_not_its_name_twice() {
        let body = serde_json::json!({
            "display_name": "Road No. 2, Gowlidoddy, Serilingampalle, Hyderabad, Telangana, 500032, India",
            "address": {"road": "Road No. 2", "neighbourhood": "Gowlidoddy", "city": "Hyderabad",
                        "state": "Telangana", "postcode": "500032"}
        });
        assert_eq!(
            short_address(&body).as_deref(),
            Some("Road No. 2, Gowlidoddy, Hyderabad")
        );
        let only = serde_json::json!({"display_name": "Gachibowli, Hyderabad, Telangana, India", "address": {}});
        assert_eq!(
            short_address(&only).as_deref(),
            Some("Gachibowli, Hyderabad, Telangana")
        );
        assert_eq!(saved_detail(""), "A place you saved");
        assert_eq!(saved_detail(" Road No. 2 "), "Road No. 2");
        assert!(same_words("Chai Buster", " chai  buster"));
        assert!(!same_words("Chai Buster", "tea"));
    }

    #[test]
    fn long_lines_are_thinned() {
        let line: Vec<GeoPoint> = (0..5000)
            .map(|i| GeoPoint {
                lat: f64::from(i),
                lon: 0.0,
            })
            .collect();
        let thin = thin(line, 1500);
        assert_eq!(thin.len(), 1500);
        assert_eq!(thin.last().map(|p| p.lat), Some(4999.0));
    }
}
