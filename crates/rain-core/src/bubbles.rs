//! Replies read like texts from a friend: one to three short bubbles.
//!
//! The model puts a line with only [`NEXT`] between the messages of one
//! reply. The reply is saved with those lines, so the model sees its own
//! style in the chat's history, and every reader outside the model gets
//! the clean words: [`parts`] for bubbles, [`clean`] for copying, reading
//! aloud, previews and summaries.
//!
//! When a model writes one long reply with no breaks (the phone's own
//! models often do), [`parts`] splits plain paragraphs, never a list, code
//! or a table, so a list the person asked for always stays whole.

/// Sent alone to the app while a reply streams: forget what came so far,
/// the reply starts again (after a check found it skipped a search).
pub const RESTART: &str = "[[restart]]";

/// The line that starts the next bubble.
pub(crate) const NEXT: &str = "[[next]]";
/// Most bubbles in one reply; any more join the last.
const MAX_BUBBLES: usize = 3;

/// Whether `line` is a break, written any way a model tends to.
fn is_break(line: &str) -> bool {
    let t: String = line
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    t == NEXT || t == "[next]" || t == "[[next]]."
}

/// Where "[[next]]" starts in `text`, in any letter case.
fn find_next(text: &str) -> Option<usize> {
    text.as_bytes()
        .windows(NEXT.len())
        .position(|w| w.eq_ignore_ascii_case(NEXT.as_bytes()))
}

/// Breaks written inside a line, like "Sure![[next]]It's at 9".
fn inline_breaks(text: &str) -> String {
    // ASCII-only lowercasing keeps byte offsets the same as `text`.
    if find_next(text).is_none() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut rest = text;
    while let Some(i) = find_next(rest) {
        out.push_str(&rest[..i]);
        out.push('\n');
        out.push_str(NEXT);
        out.push('\n');
        rest = &rest[i + NEXT.len()..];
    }
    out.push_str(rest);
    out
}

/// The bubbles of a reply, in order. Never empty for a non-empty reply.
pub fn parts(text: &str) -> Vec<String> {
    let text = inline_breaks(text);
    let mut list: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        if is_break(line) {
            let piece = current.trim();
            if !piece.is_empty() {
                list.push(piece.to_owned());
            }
            current.clear();
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    let piece = current.trim();
    if !piece.is_empty() {
        list.push(piece.to_owned());
    }
    cap(short(list))
}

/// The reply as one text: the bubbles with a blank line between them.
pub fn clean(text: &str) -> String {
    if !text.to_lowercase().contains("next]") {
        return text.to_owned();
    }
    parts(text).join("\n\n")
}

/// Keep at most [`MAX_BUBBLES`]: the rest join the last one.
fn cap(mut list: Vec<String>) -> Vec<String> {
    if list.len() > MAX_BUBBLES {
        let rest = list.split_off(MAX_BUBBLES - 1).join("\n\n");
        list.push(rest);
    }
    list
}

/// Whether a block is a list, a table, a quote or code: those stay whole.
fn structured(block: &str) -> bool {
    block.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("• ")
            || t.starts_with('|')
            || t.starts_with('>')
            || t.starts_with("```")
            || t.split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            || t.split_once(") ")
                .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    })
}

/// A bubble reads like a text: two short sentences at most.
const SENTENCES: usize = 2;
const BUBBLE_CHARS: usize = 220;

/// Long bubbles of plain words are split at sentence ends, the longest
/// first, until there are [`MAX_BUBBLES`]. Lists, tables and code stay
/// whole, so a list the person asked for is never cut.
fn short(mut list: Vec<String>) -> Vec<String> {
    while list.len() < MAX_BUBBLES {
        let longest = list
            .iter()
            .enumerate()
            .filter(|(_, b)| !structured(b) && too_long(b))
            .max_by_key(|(_, b)| b.chars().count())
            .map(|(i, _)| i);
        let Some(i) = longest else { break };
        let Some((a, b)) = halve(&list[i]) else { break };
        list[i] = a;
        list.insert(i + 1, b);
    }
    list
}

fn too_long(bubble: &str) -> bool {
    bubble.chars().count() > BUBBLE_CHARS || sentences(bubble).len() > SENTENCES
}

/// Split a bubble in two near its middle: between paragraphs if it has
/// them, else between sentences.
fn halve(bubble: &str) -> Option<(String, String)> {
    let paragraphs: Vec<&str> = bubble
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let pieces: Vec<String> = if paragraphs.len() > 1 {
        paragraphs.iter().map(|p| (*p).to_owned()).collect()
    } else {
        sentences(bubble)
    };
    if pieces.len() < 2 {
        return None;
    }
    let total: usize = pieces.iter().map(|p| p.chars().count()).sum();
    let mut sum = 0;
    let mut cut = 1;
    for (i, p) in pieces.iter().enumerate() {
        sum += p.chars().count();
        if sum * 2 >= total {
            cut = (i + 1).clamp(1, pieces.len() - 1);
            break;
        }
    }
    let join = if paragraphs.len() > 1 { "\n\n" } else { " " };
    Some((pieces[..cut].join(join), pieces[cut..].join(join)))
}

/// The sentences of plain text. A full stop after a short word that is a
/// common abbreviation, a number or a single letter doesn't end one.
pub(crate) fn sentences(text: &str) -> Vec<String> {
    const ABBREV: &[&str] = &[
        "dr", "mr", "mrs", "ms", "st", "vs", "eg", "e.g", "ie", "i.e", "etc", "no", "approx",
        "a.m", "p.m", "rs", "inc", "ltd", "jr", "sr",
    ];
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        current.push(c);
        let ends = matches!(c, '.' | '!' | '?');
        let next_space = chars.get(i + 1).is_some_and(|n| n.is_whitespace());
        if ends && next_space {
            // Closing quotes or brackets stay with the sentence.
            let word: String = current
                .trim_end_matches(['.', '!', '?'])
                .rsplit(|ch: char| ch.is_whitespace() || ch == '(')
                .next()
                .unwrap_or("")
                .to_lowercase();
            let after = chars[i + 1..].iter().find(|ch| !ch.is_whitespace());
            let starts_new = after.is_some_and(|ch| {
                ch.is_uppercase() || ch.is_ascii_digit() || matches!(ch, '"' | '“' | '(' | '*')
            });
            let abbrev = c == '.'
                && (ABBREV.contains(&word.as_str())
                    || (word.chars().count() == 1 && word.chars().all(char::is_alphabetic))
                    || (word.chars().all(|ch| ch.is_ascii_digit())
                        && current.trim().trim_end_matches('.') == word));
            if starts_new && !abbrev {
                out.push(current.trim().to_owned());
                current.clear();
            }
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_owned());
    }
    out
}

/// Plain words in a reply, without lists, tables or code: what the
/// person reads as chat.
fn prose(text: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || is_break(line) || structured(line) || t.starts_with('#') {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Whether a reply is too long for a chat: more plain words than three
/// short bubbles hold. Lists, tables and code don't count.
pub(crate) fn wordy(text: &str) -> bool {
    let p = prose(text);
    let count = p
        .split("\n\n")
        .map(sentences)
        .map(|s| s.len())
        .sum::<usize>();
    count > MAX_BUBBLES * SENTENCES || p.trim().chars().count() > MAX_BUBBLES * BUBBLE_CHARS
}

/// Whether the person asked for something long: a plan, a list, steps,
/// a draft, a full explanation. Then a long reply is what they want.
pub(crate) fn asked_for_length(asked: &str) -> bool {
    let lower = asked.to_lowercase();
    const LONG: &[&str] = &[
        "detail",
        "explain",
        "essay",
        "in depth",
        "full ",
        "everything",
        "list",
        "steps",
        "step by step",
        "plan",
        "write",
        "draft",
        "story",
        "letter",
        "email",
        "mail",
        "document",
        "pdf",
        "report",
        "summar",
        "itinerary",
        "compare",
        "translate",
        "code",
        "poem",
        "script",
        "long",
        "elaborate",
        "all the",
    ];
    LONG.iter().any(|w| lower.contains(w))
}

/// What the model is told when its reply reads like an essay.
pub(crate) const SHORTEN: &str = "Rewrite your reply below as texts to a friend: 1 to 3 short \
messages, each one or two short sentences, with a line holding only [[next]] between messages. \
Keep every fact, name, time, number and link that matters, and drop the rest. No headings. Reply \
with the new texts only.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_next_to_letters_that_change_size_when_lowercased() {
        let p = parts("İstanbul is lovely[[NEXT]]Go in May");
        assert_eq!(
            p,
            vec!["İstanbul is lovely".to_owned(), "Go in May".to_owned()]
        );
    }

    #[test]
    fn breaks_make_bubbles_and_never_show() {
        let text =
            "Yes, plenty!\n[[next]]\nCheapest is 9:40 PM.\n\n[[next]]\nWant me to look closer?";
        assert_eq!(
            parts(text),
            vec![
                "Yes, plenty!",
                "Cheapest is 9:40 PM.",
                "Want me to look closer?"
            ]
        );
        assert_eq!(
            clean(text),
            "Yes, plenty!\n\nCheapest is 9:40 PM.\n\nWant me to look closer?"
        );
    }

    #[test]
    fn breaks_written_inside_a_line_or_in_capitals_count() {
        assert_eq!(parts("Done![[next]]It's set."), vec!["Done!", "It's set."]);
        assert_eq!(
            parts("Done!\n[[NEXT]]\nIt's set."),
            vec!["Done!", "It's set."]
        );
        assert_eq!(
            parts("Done!\n[ [next] ]\nIt's set."),
            vec!["Done!", "It's set."]
        );
    }

    #[test]
    fn more_than_three_join_the_last() {
        let p = parts("a\n[[next]]\nb\n[[next]]\nc\n[[next]]\nd");
        assert_eq!(p, vec!["a", "b", "c\n\nd"]);
    }

    #[test]
    fn a_short_reply_stays_one_bubble() {
        assert_eq!(
            parts("Alarm set for 6:00 AM."),
            vec!["Alarm set for 6:00 AM."]
        );
        assert_eq!(clean("Alarm set."), "Alarm set.");
    }

    #[test]
    fn long_bubbles_split_at_sentence_ends() {
        let text = "I need to correct my last message. I said I had searched before writing the PDF, but only the PDF tool ran. The four links in it haven't been opened by me. Please don't rely on them yet.\n[[next]]\nWant me to search now?";
        let p = parts(text);
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(p.iter().all(|b| sentences(b).len() <= 2), "{p:?}");
        assert_eq!(p[2], "Want me to search now?");
        // Abbreviations and times don't end a sentence.
        assert_eq!(sentences("Meet Dr. Rao at 9. Tomorrow works too.").len(), 2);
        assert_eq!(sentences("Lunch is at 1 p.m. on Friday. Book it.").len(), 2);
    }

    #[test]
    fn wordy_replies_are_noticed_but_lists_are_not() {
        let essay = "One thing here. ".repeat(9);
        assert!(wordy(&essay));
        assert!(!wordy("Done. It's set for 6 AM.\n[[next]]\nAnything else?"));
        let list = format!(
            "Here you go:\n{}",
            "- an item that is long enough to matter\n".repeat(20)
        );
        assert!(!wordy(&list));
        assert!(asked_for_length("Make a detailed plan for Goa"));
        assert!(!asked_for_length("buses?"));
    }

    #[test]
    fn long_plain_paragraphs_split_but_lists_and_code_stay_whole() {
        let long = "x".repeat(200);
        let plain = format!("{long}\n\n{long}");
        assert_eq!(parts(&plain).len(), 2);
        let list = format!("{long}\n\n- one\n- two\n\n{long}");
        assert_eq!(parts(&list).len(), 1);
        let numbered = format!("{long}\n\n1. one\n2. two");
        assert_eq!(parts(&numbered).len(), 1);
        let code = format!("{long}\n\n```\nlet a = 1;\n```");
        assert_eq!(parts(&code).len(), 1);
    }

    #[test]
    fn empty_breaks_leave_no_empty_bubbles() {
        assert_eq!(parts("[[next]]\nHi\n[[next]]\n[[next]]"), vec!["Hi"]);
        assert!(parts("").is_empty());
    }
}
