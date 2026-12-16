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

/// The line that starts the next bubble.
pub(crate) const NEXT: &str = "[[next]]";
/// Sent while streaming when the words so far are dropped (a try RAIN
/// sent back to search first): the screen clears the live bubble.
pub(crate) const RESTART: &str = "[[restart]]";
/// Most bubbles in one reply; any more join the last.
const MAX_BUBBLES: usize = 3;
/// A reply with no breaks is split only past this many characters.
const SPLIT_PAST: usize = 280;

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
    let mut marked = false;
    for line in text.lines() {
        if is_break(line) {
            marked = true;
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
    if !marked && list.len() == 1 {
        list = split_plain(&list[0]);
    }
    cap(list)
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

/// A long reply with no breaks: its plain paragraphs become bubbles.
fn split_plain(text: &str) -> Vec<String> {
    if text.chars().count() <= SPLIT_PAST || structured(text) {
        return vec![text.to_owned()];
    }
    let paragraphs: Vec<String> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect();
    if paragraphs.len() < 2 {
        return vec![text.to_owned()];
    }
    paragraphs
}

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
