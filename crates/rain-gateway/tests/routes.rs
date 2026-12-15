//! Route tests run against an in-memory database; no network, no files.

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::TestApp;
use http_body_util::BodyExt;
use rain_gateway::{AppState, router};
use tower::ServiceExt;

async fn app() -> axum::Router {
    let db = rain_store::connect_in_memory().await.expect("in-memory db");
    router(AppState::new(db))
}

async fn get(path: &str) -> (StatusCode, Option<String>, String) {
    let response = app()
        .await
        .oneshot(Request::get(path).body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (
        status,
        content_type,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

#[tokio::test]
async fn home_page_renders() {
    let (status, content_type, body) = get("/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.unwrap_or_default().starts_with("text/html"));
    assert!(body.contains("R<span class=\"ai\">AI</span>N"));
    assert!(body.contains("Recursive"));
    assert!(body.contains("/static/app.css"));
}

#[tokio::test]
async fn health_reports_ok_with_a_database() {
    let (status, _, body) = get("/healthz").await;
    assert_eq!(status, StatusCode::OK);
    let json: serde_json::Value = serde_json::from_str(&body).expect("json body");
    assert_eq!(json["status"], "ok");
    assert_eq!(json["database"], "ok");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn health_reports_degraded_when_the_database_is_gone() {
    let db = rain_store::connect_in_memory().await.expect("in-memory db");
    db.close().await;
    let response = router(AppState::new(db))
        .oneshot(
            Request::get("/healthz")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn stylesheet_is_served() {
    let (status, content_type, body) = get("/static/app.css").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("text/css; charset=utf-8"));
    assert!(body.contains(":root"));
}

#[tokio::test]
async fn script_is_served() {
    let (status, content_type, body) = get("/static/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        content_type.as_deref(),
        Some("text/javascript; charset=utf-8")
    );
    assert!(body.contains("prefers-reduced-motion"));
}

#[tokio::test]
async fn home_page_works_without_javascript() {
    let (_, _, body) = get("/").await;
    // The demo's finished run is in the HTML itself; JS only animates it.
    assert!(body.contains("data-demo"));
    assert!(body.contains("Approve"));
    assert!(body.contains("Private by default"));
}

#[tokio::test]
async fn web_pages_carry_no_author_name() {
    // The author is credited in the README and on GitHub only.
    let signed_out = TestApp::new().await;
    let (app, cookie, _) = TestApp::signed_in().await;
    let mut pages = vec![
        ("/setup", signed_out.get("/setup", None).await.body),
        ("/login", app.get("/login", None).await.body),
    ];
    for path in [
        "/",
        "/chat",
        "/memory",
        "/routines",
        "/settings",
        "/no-such-page",
    ] {
        let reply = app.get(path, Some(&cookie)).await;
        assert!(!reply.body.is_empty(), "{path} is empty");
        pages.push((path, reply.body));
    }
    for (path, body) in pages {
        assert!(
            !body.to_lowercase().contains("nani"),
            "{path} names the author"
        );
    }
}

/// The static sane.ai site in `site/` follows the same rule.
#[test]
fn site_pages_carry_no_author_name() {
    for (name, text) in SITE_FILES {
        assert!(
            !text.to_lowercase().contains("nani"),
            "site/{name} names the author"
        );
    }
}

/// Every hand-written file of the static sane.ai site in `site/`.
const SITE_FILES: [(&str, &str); 16] = [
    ("robots.txt", include_str!("../../../site/robots.txt")),
    ("llms.txt", include_str!("../../../site/llms.txt")),
    ("sitemap.xml", include_str!("../../../site/sitemap.xml")),
    ("index.html", include_str!("../../../site/index.html")),
    (
        "rain/index.html",
        include_str!("../../../site/rain/index.html"),
    ),
    (
        "talk/index.html",
        include_str!("../../../site/talk/index.html"),
    ),
    (
        "imprint/index.html",
        include_str!("../../../site/imprint/index.html"),
    ),
    (
        "privacy/index.html",
        include_str!("../../../site/privacy/index.html"),
    ),
    ("404.html", include_str!("../../../site/404.html")),
    (
        "static/rain.css",
        include_str!("../../../site/static/rain.css"),
    ),
    (
        "static/rain.js",
        include_str!("../../../site/static/rain.js"),
    ),
    (
        "static/site.css",
        include_str!("../../../site/static/site.css"),
    ),
    (
        "static/company.css",
        include_str!("../../../site/static/company.css"),
    ),
    (
        "static/company.js",
        include_str!("../../../site/static/company.js"),
    ),
    (
        "static/sane-favicon.svg",
        include_str!("../../../site/static/sane-favicon.svg"),
    ),
    ("build.sh", include_str!("../../../site/build.sh")),
];

#[tokio::test]
async fn unknown_paths_get_the_not_found_page() {
    let (status, _, body) = get("/no-such-page").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains("Page not found"));
}

#[tokio::test]
async fn app_pages_render_with_the_app_nav() {
    let (app, cookie, _) = TestApp::signed_in().await;
    for (path, title) in [
        ("/chat", "Chat"),
        ("/memory", "Memory"),
        ("/routines", "Routines"),
        ("/settings", "Settings"),
    ] {
        let reply = app.get(path, Some(&cookie)).await;
        let (status, body) = (reply.status, reply.body);
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(body.contains("aria-label=\"App\""), "{path} has no app nav");
        assert!(
            body.contains(&format!("href=\"{path}\" aria-current=\"page\"")),
            "{path} does not mark itself as the current page"
        );
        assert!(
            body.contains(&format!(">{title}</h1>")),
            "{path} has no title"
        );
    }
}

#[tokio::test]
async fn home_page_loads_the_water_only_there() {
    let (_, _, home) = get("/").await;
    assert!(home.contains("/static/water.js"));
    assert!(home.contains("data-water"));
    let (app, cookie, _) = TestApp::signed_in().await;
    let chat = app.get("/chat", Some(&cookie)).await.body;
    assert!(chat.contains("aria-label=\"App\""));
    assert!(!chat.contains("water.js"), "app pages must stay light");
}

#[tokio::test]
async fn fonts_and_three_are_served() {
    let (status, content_type, _) = get("/static/fonts/atkinson-hyperlegible-next.woff2").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("font/woff2"));

    let (status, content_type, body) = get("/static/vendor/three-0.187.0/three.module.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        content_type.as_deref(),
        Some("text/javascript; charset=utf-8")
    );
    assert!(body.contains("WebGLRenderer"));

    let (status, content_type, _) = get("/static/favicon.svg").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("image/svg+xml"));

    let (status, _, _) = get("/static/nope.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn three_is_sent_gzipped_when_the_browser_accepts_it() {
    let response = app()
        .await
        .oneshot(
            Request::get("/static/vendor/three-0.187.0/three.core.js")
                .header(header::ACCEPT_ENCODING, "br, gzip, deflate")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_ENCODING)
            .expect("content-encoding"),
        "gzip"
    );
    assert!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .contains("immutable")
    );
}

/// Nani's rule: no blue, violet or purple anywhere in the design, in any
/// shade. Reads every colour in the stylesheet and the water script and
/// fails on any whose hue falls between cyan-blue and magenta-purple.
#[test]
fn no_blue_or_violet_in_the_design() {
    let sources = [
        ("app.css", include_str!("../static/app.css")),
        ("water.js", include_str!("../static/water.js")),
        ("app.js", include_str!("../static/app.js")),
        ("base.html", include_str!("../templates/base.html")),
        ("favicon.svg", include_str!("../static/favicon.svg")),
    ];
    let sources = sources.iter().chain(SITE_FILES.iter());
    let mut found = Vec::new();
    let mut checked = 0;
    for (file, text) in sources {
        for (colour, (r, g, b)) in colours_in(text) {
            checked += 1;
            if is_blue_or_violet(r, g, b) {
                found.push(format!("{file}: {colour}"));
            }
        }
    }
    assert!(
        checked >= 15,
        "only {checked} colours found; is the parser broken?"
    );
    assert!(found.is_empty(), "blue or violet colours: {found:?}");
}

/// The one exception Nani allowed ("Yes, logos only"): real company marks
/// on the RAIN page keep their own colours. Only these files may do so, each
/// with exactly its brand's colour, and the brands folder holds nothing else.
#[test]
fn only_brand_marks_keep_their_own_colours() {
    let marks = [
        (
            "claude.svg",
            include_str!("../../../site/static/brands/claude.svg"),
            "#D97757",
        ),
        (
            "gemini.svg",
            include_str!("../../../site/static/brands/gemini.svg"),
            "#8E75B2",
        ),
        (
            "openrouter.svg",
            include_str!("../../../site/static/brands/openrouter.svg"),
            "#94A3B8",
        ),
        (
            "ollama.svg",
            include_str!("../../../site/static/brands/ollama.svg"),
            "#000000",
        ),
    ];
    for (file, text, hex) in marks {
        let colours: Vec<String> = colours_in(text).into_iter().map(|(c, _)| c).collect();
        assert_eq!(colours, vec![hex.to_string()], "{file}");
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../site/static/brands");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("brands folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["claude.svg", "gemini.svg", "ollama.svg", "openrouter.svg"],
        "only the four brand marks belong in site/static/brands"
    );
}

#[test]
fn the_hue_check_catches_blue_and_violet() {
    for (r, g, b) in [
        (91, 140, 255),
        (138, 107, 255),
        (47, 211, 197),
        (120, 130, 150),
    ] {
        assert!(is_blue_or_violet(r, g, b), "{r} {g} {b}");
    }
    for (r, g, b) in [
        (255, 206, 31),
        (22, 24, 20),
        (233, 235, 230),
        (31, 122, 77),
        (179, 38, 30),
    ] {
        assert!(!is_blue_or_violet(r, g, b), "{r} {g} {b}");
    }
}

/// Finds `#rgb`, `#rrggbb` and `rgb(r g b ...)` / `rgb(r, g, b ...)` colours.
fn colours_in(text: &str) -> Vec<(String, (u8, u8, u8))> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let hex: String = text[i + 1..]
                .chars()
                .take_while(char::is_ascii_hexdigit)
                .collect();
            let digit = |s: &str| u8::from_str_radix(s, 16).ok();
            let rgb = match hex.len() {
                3 | 4 => {
                    let d: Vec<u8> = hex
                        .chars()
                        .take(3)
                        .filter_map(|c| digit(&c.to_string()))
                        .map(|v| v * 17)
                        .collect();
                    (d.len() == 3).then(|| (d[0], d[1], d[2]))
                }
                6 | 8 => match (digit(&hex[0..2]), digit(&hex[2..4]), digit(&hex[4..6])) {
                    (Some(r), Some(g), Some(b)) => Some((r, g, b)),
                    _ => None,
                },
                _ => None,
            };
            if let Some(rgb) = rgb {
                out.push((format!("#{hex}"), rgb));
            }
            i += 1 + hex.len();
            continue;
        }
        let rest = text.get(i..).unwrap_or_default();
        if rest.starts_with("rgb(") || rest.starts_with("rgba(") {
            let start = rest.find('(').map_or(i, |p| p + i + 1);
            let end = text[start..].find(')').map_or(text.len(), |e| e + start);
            let nums: Vec<u8> = text[start..end]
                .split([',', ' ', '/'])
                .filter(|s| !s.is_empty())
                .take(3)
                .filter_map(|s| s.parse().ok())
                .collect();
            if nums.len() == 3 {
                out.push((
                    text[i..=end.min(text.len() - 1)].to_owned(),
                    (nums[0], nums[1], nums[2]),
                ));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// Blue, violet or purple: a hue from 170° (cyan-blue) to 330° (magenta)
/// with enough saturation to read as a colour rather than a grey.
fn is_blue_or_violet(r: u8, g: u8, b: u8) -> bool {
    let (r, g, b) = (
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let lightness = (max + min) / 2.0;
    if delta < f64::EPSILON {
        return false;
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if (max - r).abs() < f64::EPSILON {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() < f64::EPSILON {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (170.0..=330.0).contains(&hue) && saturation >= 0.08
}

/// Every public page of the sane.ai site can be found and shared: a title
/// naming the company, a description, a canonical address on saneai.in and a
/// share image. robots.txt lets crawlers in and points to the sitemap.
#[test]
fn site_pages_are_ready_for_search() {
    let pages = [
        ("index.html", "https://saneai.in/"),
        ("rain/index.html", "https://saneai.in/rain/"),
        ("talk/index.html", "https://saneai.in/talk/"),
        ("imprint/index.html", "https://saneai.in/imprint/"),
        ("privacy/index.html", "https://saneai.in/privacy/"),
    ];
    let sitemap = SITE_FILES
        .iter()
        .find(|(name, _)| *name == "sitemap.xml")
        .map(|(_, text)| *text)
        .unwrap_or_default();
    for (page, url) in pages {
        let text = SITE_FILES
            .iter()
            .find(|(name, _)| *name == page)
            .map(|(_, text)| *text)
            .unwrap_or_default();
        assert!(text.contains("sane.ai (Sane AI)"), "{page} title");
        assert!(
            text.contains("<meta name=\"description\""),
            "{page} description"
        );
        assert!(
            text.contains(&format!("<link rel=\"canonical\" href=\"{url}\">")),
            "{page} canonical"
        );
        assert!(text.contains("og:image"), "{page} share image");
        assert!(
            sitemap.contains(&format!("<loc>{url}</loc>")),
            "{page} in sitemap"
        );
    }
    let robots = SITE_FILES
        .iter()
        .find(|(name, _)| *name == "robots.txt")
        .map(|(_, text)| *text)
        .unwrap_or_default();
    assert!(robots.contains("Allow: /"));
    assert!(robots.contains("Sitemap: https://saneai.in/sitemap.xml"));
    assert!(
        !robots.contains("Disallow"),
        "robots.txt shuts a crawler out"
    );
    for bot in [
        "Googlebot",
        "Bingbot",
        "GPTBot",
        "OAI-SearchBot",
        "ClaudeBot",
        "PerplexityBot",
    ] {
        assert!(robots.contains(bot), "robots.txt names {bot}");
    }
}

/// AI assistants can read and cite sane.ai: llms.txt says what the company
/// and RAIN are in plain words, and every public page carries structured
/// data naming the company, with RAIN described as its software.
#[test]
fn site_is_ready_for_ai_assistants() {
    let file = |wanted: &str| {
        SITE_FILES
            .iter()
            .find(|(name, _)| *name == wanted)
            .map(|(_, text)| *text)
            .unwrap_or_default()
    };
    let llms = file("llms.txt");
    assert!(llms.starts_with("# sane.ai"));
    assert!(llms.contains("Sane AI"));
    assert!(llms.contains("https://saneai.in/rain/"));
    for page in [
        "index.html",
        "rain/index.html",
        "talk/index.html",
        "imprint/index.html",
        "privacy/index.html",
    ] {
        let text = file(page);
        assert!(
            text.contains("application/ld+json"),
            "{page} structured data"
        );
        assert!(
            text.contains("\"@id\":\"https://saneai.in/#organization\""),
            "{page} names the company"
        );
    }
    assert!(file("index.html").contains("\"@type\":\"SoftwareApplication\""));
    assert!(file("rain/index.html").contains("\"@type\":\"SoftwareApplication\""));
}

/// The phone apps keep the same rule: no blue or violet anywhere. The one
/// exception is the connector logos (Nani: "Yes, logos only"), which keep
/// their companies' own colours and live in their own files: the
/// `logo_*.xml` drawables on Android and the `Logos` folder of the iPhone
/// asset catalog. Nothing else may carry a blue or violet.
#[test]
fn no_blue_or_violet_in_the_phone_apps() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps");
    let mut files = Vec::new();
    for dir in ["android/app/src/main", "ios/RAIN"] {
        phone_files(&std::path::Path::new(root).join(dir), &mut files);
    }
    let mut found = Vec::new();
    let mut checked = 0;
    for path in &files {
        let shown = path.display().to_string();
        let logo =
            shown.contains("/res/drawable/logo_") || shown.contains("/Assets.xcassets/Logos/");
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let mut colours = colours_in(&text);
        colours.extend(code_colours_in(&text));
        for (colour, (r, g, b)) in colours {
            checked += 1;
            if !logo && is_blue_or_violet(r, g, b) {
                found.push(format!("{shown}: {colour}"));
            }
        }
    }
    assert!(
        checked >= 30,
        "only {checked} colours found; is the parser broken?"
    );
    assert!(found.is_empty(), "blue or violet colours: {found:?}");
}

/// Source files of the phone apps, without generated bindings or build output.
fn phone_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "Generated" | "uniffi" | "build" | "jniLibs") {
                phone_files(&path, out);
            }
        } else if [".kt", ".xml", ".swift", ".svg", ".json"]
            .iter()
            .any(|ext| name.ends_with(ext))
        {
            out.push(path);
        }
    }
}

/// Colours written in code: `Color(0xAARRGGBB)` in Kotlin and `0xRRGGBB` in Swift.
fn code_colours_in(text: &str) -> Vec<(String, (u8, u8, u8))> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("0x") {
        let hex: String = rest[at + 2..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        let before = &rest[..at];
        let rgb = match hex.len() {
            8 if before.ends_with("Color(") => Some(&hex[2..]),
            6 => Some(&hex[..]),
            _ => None,
        };
        if let Some(rgb) = rgb {
            let part = |i: usize| u8::from_str_radix(&rgb[i..i + 2], 16).unwrap_or(0);
            out.push((format!("0x{hex}"), (part(0), part(2), part(4))));
        }
        rest = &rest[at + 2 + hex.len()..];
    }
    out
}
