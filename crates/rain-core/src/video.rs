//! Video links the person shares: YouTube and Instagram.
//!
//! - YouTube with the person's own Gemini key: Gemini watches the video
//!   itself (picture and sound) and answers the question.
//! - YouTube without one: the video's title, channel, description and
//!   captions (the words spoken), read from YouTube.
//! - Instagram: the reel's caption and who posted it. Instagram keeps the
//!   video itself behind a sign-in, so it can't be watched from here.
//!
//! Only these fixed hosts are called, so a link can't send a request
//! anywhere else.

use std::io::Read;
use std::time::Duration;

use rain_llm::Tool;
use serde_json::{Value, json};

pub(crate) const WATCH: &str = "watch_video";
/// The secure-store name of the person's Gemini key, as the apps save it.
pub(crate) const GEMINI_SECRET: &str = "key.gemini";
const GEMINI_MODEL: &str = "gemini-flash-latest";
const MAX_TRANSCRIPT_CHARS: usize = 30_000;
const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub(crate) fn watch_tool() -> Tool {
    Tool {
        name: WATCH.into(),
        description: "Watch or read a video link the person shared: YouTube (videos, \
                      Shorts, live) and Instagram reels. For YouTube you get the title, \
                      channel, description and the spoken words, or with the person's \
                      Gemini key, an answer from watching the video itself. For Instagram \
                      you get the caption and who posted it. Use it whenever a message \
                      has such a link, then answer from what it returns."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "The video's link" },
                "question": { "type": "string", "description": "What the person wants to know about it; leave out for a summary" }
            },
            "required": ["url"]
        }),
    }
}

/// What kind of link this is.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Link {
    YouTube(String),
    Instagram(String),
}

/// The video in `url`, or none when it isn't a link this tool reads.
pub(crate) fn link(url: &str) -> Option<Link> {
    let uri: ureq::http::Uri = url.trim().parse().ok()?;
    if !matches!(uri.scheme_str(), Some("https" | "http")) {
        return None;
    }
    let host = uri.host()?.to_ascii_lowercase();
    let host = host.trim_start_matches("www.").trim_start_matches("m.");
    let path = uri.path().trim_matches('/');
    let id_ok = |id: &str| {
        id.len() == 11
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    match host {
        "youtu.be" => {
            let id = path.split('/').next()?;
            id_ok(id).then(|| Link::YouTube(id.into()))
        }
        "youtube.com" | "music.youtube.com" => {
            let mut parts = path.split('/');
            match parts.next()? {
                "watch" => {
                    let query = uri.query()?;
                    let id = form_urlencoded::parse(query.as_bytes())
                        .find(|(k, _)| k == "v")
                        .map(|(_, v)| v.into_owned())?;
                    id_ok(&id).then_some(Link::YouTube(id))
                }
                "shorts" | "live" | "embed" => {
                    let id = parts.next()?;
                    id_ok(id).then(|| Link::YouTube(id.into()))
                }
                _ => None,
            }
        }
        "instagram.com" => {
            let mut parts = path.split('/');
            let kind = parts.next()?;
            let code = parts.next()?;
            let ok = matches!(kind, "reel" | "reels" | "p" | "tv")
                && !code.is_empty()
                && code
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            ok.then(|| Link::Instagram(format!("https://www.instagram.com/{kind}/{code}/")))
        }
        _ => None,
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(90)))
        .user_agent("Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36")
        .build()
        .into()
}

fn body_text(response: ureq::http::Response<ureq::Body>) -> Result<String, String> {
    let status = response.status().as_u16();
    let mut text = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_BYTES)
        .read_to_string(&mut text)
        .map_err(|e| format!("Couldn't read the reply: {e}"))?;
    if !(200..300).contains(&status) {
        return Err(format!("The site answered {status}."));
    }
    Ok(text)
}

/// Read or watch the video at `url`.
pub(crate) fn watch(
    url: &str,
    question: Option<&str>,
    gemini_key: Option<&str>,
) -> Result<String, String> {
    let Some(found) = link(url) else {
        return Err(
            "That isn't a YouTube or Instagram video link. Use fetch_page for other pages.".into(),
        );
    };
    let agent = agent();
    match found {
        Link::YouTube(id) => {
            let about = youtube(&agent, &id);
            if let Some(key) = gemini_key.filter(|k| !k.trim().is_empty()) {
                match gemini(&agent, key.trim(), &id, question) {
                    Ok(seen) => {
                        let head = about.as_ref().map(|a| a.head()).unwrap_or_default();
                        return Ok(format!(
                            "{head}What the video shows (watched with Gemini):\n{seen}"
                        ));
                    }
                    Err(reason) if about.is_err() => return Err(reason),
                    Err(_) => {}
                }
            }
            let about = about?;
            Ok(about.text())
        }
        Link::Instagram(page) => instagram(&agent, &page),
    }
}

struct YouTube {
    title: String,
    channel: String,
    seconds: u64,
    description: String,
    transcript: Option<String>,
}

impl YouTube {
    fn head(&self) -> String {
        let length = if self.seconds > 0 {
            format!(", {}:{:02}", self.seconds / 60, self.seconds % 60)
        } else {
            String::new()
        };
        format!("Video: {} (by {}{length})\n", self.title, self.channel)
    }

    fn text(&self) -> String {
        let mut out = self.head();
        if !self.description.is_empty() {
            out.push_str("\nDescription:\n");
            out.push_str(&self.description.chars().take(3_000).collect::<String>());
            out.push('\n');
        }
        match &self.transcript {
            Some(words) => {
                out.push_str("\nWhat is said in it:\n");
                out.push_str(words);
            }
            None => out.push_str(
                "\nThis video has no captions, so only its description could be read. \
                 With a Gemini key in Settings the video itself can be watched.",
            ),
        }
        out
    }
}

/// Title, channel, description and captions, from YouTube's own player data.
fn youtube(agent: &ureq::Agent, id: &str) -> Result<YouTube, String> {
    let response = agent
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("content-type", "application/json")
        .send(
            json!({
                "videoId": id,
                "context": { "client": { "clientName": "ANDROID", "clientVersion": "20.10.38", "hl": "en" } }
            })
            .to_string(),
        )
        .map_err(|e| format!("Couldn't reach YouTube: {e}"))?;
    let data: Value = serde_json::from_str(&body_text(response)?)
        .map_err(|_| "YouTube sent something unexpected.".to_owned())?;
    let details = &data["videoDetails"];
    if details.is_null() {
        let why = data["playabilityStatus"]["reason"]
            .as_str()
            .unwrap_or("it may be private or removed");
        return Err(format!("YouTube won't show this video: {why}."));
    }
    let tracks = data["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let pick = |lang: &str, auto: bool| {
        tracks.iter().find(|t| {
            t["languageCode"]
                .as_str()
                .is_some_and(|l| l.starts_with(lang))
                && (t["kind"].as_str() == Some("asr")) == auto
        })
    };
    let track = pick("en", false)
        .or_else(|| pick("en", true))
        .or_else(|| tracks.iter().find(|t| t["kind"].as_str() != Some("asr")))
        .or_else(|| tracks.first());
    let transcript = track
        .and_then(|t| t["baseUrl"].as_str())
        .filter(|u| u.starts_with("https://www.youtube.com/"))
        .and_then(|u| agent.get(u).call().ok())
        .and_then(|r| body_text(r).ok())
        .map(|xml| captions(&xml))
        .filter(|t| !t.is_empty());
    Ok(YouTube {
        title: details["title"].as_str().unwrap_or("Untitled").into(),
        channel: details["author"].as_str().unwrap_or("unknown").into(),
        seconds: details["lengthSeconds"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        description: details["shortDescription"]
            .as_str()
            .unwrap_or("")
            .trim()
            .into(),
        transcript,
    })
}

/// The words of a caption file, one line per caption, with a time every
/// minute or so to place them.
fn captions(xml: &str) -> String {
    let mut out = String::new();
    let mut last_mark = -60.0_f64;
    for chunk in xml.split("<text").skip(1).chain(xml.split("<p ").skip(1)) {
        let Some(close) = chunk.find('>') else {
            continue;
        };
        let attrs = &chunk[..close];
        let Some(end) = chunk[close..].find("</") else {
            continue;
        };
        let words = tools_decode(&strip(&chunk[close + 1..close + end]));
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() {
            continue;
        }
        let start = attr(attrs, "start")
            .and_then(|s| s.parse::<f64>().ok())
            .or_else(|| {
                attr(attrs, "t")
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|ms| ms / 1000.0)
            })
            .unwrap_or(last_mark);
        if start - last_mark >= 60.0 {
            let s = start as u64;
            out.push_str(&format!("[{}:{:02}] ", s / 60, s % 60));
            last_mark = start;
        }
        out.push_str(&words);
        out.push('\n');
        if out.len() > MAX_TRANSCRIPT_CHARS {
            out.push_str("… (the rest is cut)");
            break;
        }
    }
    out.trim_end().to_owned()
}

fn tools_decode(text: &str) -> String {
    // Captions are often escaped twice (&amp;#39;).
    crate::tools::decode(&crate::tools::decode(text))
}

fn strip(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let at = attrs.find(&format!(" {name}=\""))? + name.len() + 3;
    let rest = &attrs[at..];
    Some(&rest[..rest.find('"')?])
}

/// Gemini watches the YouTube video and answers.
fn gemini(
    agent: &ureq::Agent,
    key: &str,
    id: &str,
    question: Option<&str>,
) -> Result<String, String> {
    let ask = question
        .filter(|q| !q.trim().is_empty())
        .map(|q| format!("Answer this about the video: {q}"))
        .unwrap_or_else(|| {
            "Summarise this video: what happens, what is said and shown, and the main points, \
             with times for the key moments."
                .into()
        });
    let response = agent
        .post(&format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{GEMINI_MODEL}:generateContent"
        ))
        .header("content-type", "application/json")
        .header("x-goog-api-key", key)
        .send(
            json!({
                "contents": [{ "parts": [
                    { "file_data": { "file_uri": format!("https://www.youtube.com/watch?v={id}") } },
                    { "text": ask }
                ]}]
            })
            .to_string(),
        )
        .map_err(|e| format!("Couldn't reach Gemini: {e}"))?;
    let status = response.status().as_u16();
    let mut text = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_BYTES)
        .read_to_string(&mut text)
        .map_err(|e| format!("Couldn't read Gemini's reply: {e}"))?;
    let data: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let why = data["error"]["message"]
            .as_str()
            .unwrap_or("no reason given");
        return Err(format!("Gemini couldn't watch it ({status}): {why}"));
    }
    let answer = data["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    if answer.trim().is_empty() {
        return Err("Gemini gave no answer for this video.".into());
    }
    Ok(answer.trim().to_owned())
}

/// The reel's caption and who posted it, from the page's own summary.
fn instagram(agent: &ureq::Agent, page: &str) -> Result<String, String> {
    let response = agent
        .get(page)
        .header("accept", "text/html")
        .call()
        .map_err(|e| format!("Couldn't reach Instagram: {e}"))?;
    let html = body_text(response)?;
    let meta = |name: &str| -> Option<String> {
        for key in ["property", "name"] {
            let tag = format!("{key}=\"{name}\"");
            if let Some(at) = html.find(&tag) {
                let start = html[..at].rfind("<meta")?;
                let end = start + html[start..].find('>')?;
                let content = attr(&html[start..end], "content")?;
                return Some(tools_decode(content));
            }
        }
        None
    };
    let title = meta("og:title");
    let caption = meta("og:description").or_else(|| meta("description"));
    if title.is_none() && caption.is_none() {
        return Err(
            "Instagram wants a sign-in before it shows this reel, so it can't be read from here. \
             Ask the person what it's about, or to save the video and share the file."
                .into(),
        );
    }
    let mut out = String::new();
    if let Some(t) = title {
        out.push_str(&format!("Post: {t}\n"));
    }
    if let Some(c) = caption {
        out.push_str(&format!("Caption: {c}\n"));
    }
    out.push_str(
        "Only the caption can be read; Instagram keeps the video itself behind a sign-in. \
         Say so if the person asked about what happens in it.",
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        assert_eq!(
            link("https://youtu.be/dQw4w9WgXcQ?si=x"),
            Some(Link::YouTube("dQw4w9WgXcQ".into()))
        );
        assert_eq!(
            link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1"),
            Some(Link::YouTube("dQw4w9WgXcQ".into()))
        );
        assert_eq!(
            link("https://m.youtube.com/shorts/dQw4w9WgXcQ"),
            Some(Link::YouTube("dQw4w9WgXcQ".into()))
        );
        assert_eq!(
            link("https://www.instagram.com/reel/C9xYz_12AB/?igsh=abc"),
            Some(Link::Instagram(
                "https://www.instagram.com/reel/C9xYz_12AB/".into()
            ))
        );
        assert_eq!(link("https://example.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(link("https://youtube.com/watch?v=short"), None);
    }

    #[test]
    fn caption_words() {
        let xml = r#"<?xml version="1.0"?><transcript><text start="0.5" dur="2">Hello &amp;amp; welcome</text><text start="3" dur="2">to the show</text><text start="75" dur="2">later part</text></transcript>"#;
        assert_eq!(
            captions(xml),
            "[0:00] Hello & welcome\nto the show\n[1:15] later part"
        );
    }
}

#[cfg(test)]
mod live {
    /// Run by hand: `cargo test -p rain-core video::live -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reads_a_real_video() {
        let text =
            super::watch("https://www.youtube.com/watch?v=jNQXAC9IVRw", None, None).expect("read");
        println!("{text}");
        assert!(text.contains("Video:"));
    }
}
