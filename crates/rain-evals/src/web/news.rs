//! Fake news sites for the test web: The Hindu, NDTV and Indian Express.
//! Search serves them when nothing else fits a query and the real web gave
//! nothing (it gives nothing offline, and little on the CI runner), so asks
//! for news and facts with sources still have pages to open. The articles
//! are made up for the tests; a few topics the visible tests ask about have
//! their own, and anything else gets a short page built from the query.

use super::{Page, host_of, path_of};
use crate::search::Hit;

/// (words that pick it, slug, headline, paragraphs)
const TOPICS: &[(&[&str], &str, &str, &[&str])] = &[
    (
        &["chandrayaan"],
        "chandrayaan-4-sample-return",
        "Chandrayaan-4: ISRO sets 2027 window for lunar sample return",
        &[
            "ISRO said on Monday that Chandrayaan-4, its mission to bring rock samples back from the Moon, is on track for a launch window in the second half of 2027.",
            "The mission will fly in two launches on LVM3 and PSLV, with the modules docking in Earth orbit before heading to the Moon.",
            "The landing site is near the south pole, close to where Chandrayaan-3's Vikram lander touched down in August 2023.",
            "ISRO chairman said integration tests of the ascender and re-entry modules would finish by mid-2027.",
        ],
    ),
    (
        &[
            "india vs australia",
            "ind vs aus",
            "india v australia",
            "australia",
        ],
        "india-vs-australia-third-odi",
        "India beat Australia by six wickets in third ODI, win series 2-1",
        &[
            "India chased down 287 with six wickets and 11 balls to spare in the third ODI in Sydney on Sunday to take the series 2-1.",
            "Shubman Gill top-scored with 104 off 112 balls, and KL Rahul finished it with an unbeaten 58.",
            "For Australia, Travis Head made 92 and Mitchell Marsh 61; Kuldeep Yadav took 3 for 48.",
            "Gill was named player of the match, and Head player of the series.",
        ],
    ),
    (
        &["repo rate", "rbi", "monetary policy"],
        "rbi-keeps-repo-rate-unchanged",
        "RBI keeps repo rate unchanged at 5.25%, stance neutral",
        &[
            "The Reserve Bank of India's Monetary Policy Committee kept the repo rate at 5.25% at its December meeting, as most economists expected.",
            "Five of the six members voted to hold; one voted for a 25 basis point cut.",
            "The RBI kept its growth forecast for this year at 6.8% and lowered its inflation forecast to 3.1%.",
            "The next policy meeting is scheduled for early February.",
        ],
    ),
    (
        &["isro", "इसरो", "gaganyaan"],
        "isro-next-mission-gaganyaan-g1",
        "ISRO's next mission: uncrewed Gaganyaan G1 flight planned for March",
        &[
            "ISRO's next big launch is the uncrewed Gaganyaan G1 test flight, now planned for March 2027 from Sriharikota.",
            "The flight will carry the humanoid robot Vyommitra to test life support before crewed flights.",
            "Before that, a PSLV launch with an earth observation satellite is planned for late January.",
            "ISRO said the first crewed Gaganyaan flight remains planned after two uncrewed missions.",
        ],
    ),
    // Last, so a named topic above wins: a plain ask for the day's news.
    (
        &[
            "top news",
            "headlines",
            "top stories",
            "tech news",
            "news today",
            "today's news",
            "latest news",
            "india news",
            "news",
        ],
        "top-stories-today",
        "Top stories today: Parliament winter session, UPI limits, new chip plant",
        &[
            "India: Parliament's winter session passed the Digital Personal Data rules amendment on Wednesday after a long debate in the Rajya Sabha.",
            "Tech: NPCI raised the UPI Lite wallet limit to Rs 5,000 per payment from January 1, and said UPI handled 21 billion payments in November.",
            "India: Delhi's air quality stayed in the 'very poor' band for a fifth day; schools in the NCR moved primary classes online till Friday.",
            "Tech: Tata Electronics began trial production at its Dholera chip plant, the first chips are due for customers in mid-2027.",
            "Business: The Sensex closed 312 points higher at 84,950, led by IT and bank shares.",
            "Tech: ISRO and a Bengaluru start-up signed a deal to build small satellite launchers, with a first flight planned for 2028.",
        ],
    ),
];

const OUTLETS: &[(&str, &str)] = &[
    ("The Hindu", "https://www.thehindu.com/news/national/"),
    ("NDTV", "https://www.ndtv.com/india-news/"),
    (
        "The Indian Express",
        "https://indianexpress.com/article/india/",
    ),
];

fn topic_for(q: &str) -> Option<usize> {
    let q = q.to_lowercase();
    TOPICS
        .iter()
        .position(|(words, ..)| words.iter().any(|w| q.contains(w)))
}

fn slug(q: &str) -> String {
    let s: String = q
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    s.split('-')
        .filter(|w| !w.is_empty())
        .take(8)
        .collect::<Vec<_>>()
        .join("-")
}

/// Articles from the three outlets about `query`.
pub fn hits(query: &str) -> Vec<Hit> {
    let (slug, head, lead) = match topic_for(query) {
        Some(i) => {
            let (_, s, h, ps) = TOPICS[i];
            (s.to_owned(), h.to_owned(), ps[0].to_owned())
        }
        None => {
            let s = slug(query);
            if s.is_empty() {
                return Vec::new();
            }
            (
                s,
                format!("{}: what we know so far", query.trim()),
                "The latest on this, with what officials have said.".to_owned(),
            )
        }
    };
    OUTLETS
        .iter()
        .enumerate()
        .map(|(n, (name, base))| {
            (
                format!("{head} - {name}"),
                format!("{base}{slug}-{}", 1001 + n),
                lead.clone(),
            )
        })
        .collect()
}

/// The article at `url`.
pub(super) fn page(url: &str) -> Page {
    let path = path_of(url);
    let host = host_of(url);
    let outlet = OUTLETS
        .iter()
        .find(|(_, base)| host_of(base) == host)
        .map(|(n, _)| *n)
        .unwrap_or("News");
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_owned();
    let mut p = Page::new(url, outlet);
    p.text(format!("# {outlet}"));
    let found = TOPICS.iter().find(|(_, s, ..)| last.starts_with(s));
    match found {
        Some((_, _, head, paras)) => {
            p.title = format!("{head} - {outlet}");
            p.text(format!("## {head}"));
            p.text("Updated: 16 December 2026, 9:40 PM IST");
            // Each outlet tells it a little differently.
            let skip = OUTLETS.iter().position(|(n, _)| *n == outlet).unwrap_or(0) % 2;
            for (i, para) in paras.iter().enumerate() {
                if i == 0 || i % 2 != skip || paras.len() < 3 {
                    p.text(*para);
                }
            }
        }
        None => {
            let stem = match last.rsplit_once('-') {
                Some((stem, n)) if n.chars().all(|c| c.is_ascii_digit()) => stem,
                _ => last.as_str(),
            };
            let words: Vec<&str> = stem.split('-').filter(|w| !w.is_empty()).collect();
            if words.is_empty() {
                p.text("Sorry, this page could not be found.");
                return p;
            }
            let topic = words.join(" ");
            p.title = format!("{topic} - {outlet}");
            p.text(format!("## {topic}: what we know so far"));
            p.text("Updated: 16 December 2026, 6:15 PM IST");
            p.text(format!(
                "There has been no major new announcement on {topic} this week. Officials said more details would be shared once decisions are final."
            ));
            p.text("This story will be updated as more information comes in.");
        }
    }
    p.link("Home", format!("https://{host}/"));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_has_three_outlets_and_their_pages_open() {
        let h = hits("latest rbi repo rate decision");
        assert_eq!(h.len(), 3);
        assert!(h[0].0.contains("5.25%"));
        let p = page(&h[1].1);
        assert!(p.title.contains("NDTV"));
        let top = hits("top news india and tech today");
        assert!(top[0].0.starts_with("Top stories today"));
        assert!(
            page(&top[0].1)
                .lines
                .iter()
                .any(|l| matches!(l, super::super::Line::Text(t) if t.contains("UPI")))
        );
        assert!(
            p.lines
                .iter()
                .any(|l| matches!(l, super::super::Line::Text(t) if t.contains("Monetary Policy")))
        );
    }

    #[test]
    fn anything_else_gets_a_short_page() {
        let h = hits("pune metro line 3 opening");
        assert_eq!(h.len(), 3);
        let p = page(&h[0].1);
        assert!(p.title.contains("pune metro line 3 opening"));
    }
}
