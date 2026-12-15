//! Files the assistant makes or changes for the person, on the phone.
//!
//! - `make_document`: a PDF, Word document, slide deck, spreadsheet or
//!   plain text file, written from Markdown or from slides and rows.
//! - `edit_pdf`: a new PDF from one the person shared or one made
//!   earlier: pages kept, removed, reordered or turned, files joined,
//!   words or page numbers added, form fields filled, words read out.
//!
//! Every result is a new file beside the database, attached to the reply,
//! so the app can show it, open it and share it. The original is never
//! changed. Nothing here touches the network.

mod edit;
pub(crate) mod image;
mod office;
mod pdf;
pub(crate) mod zip;

use std::path::{Path, PathBuf};

use rain_llm::Tool;
use serde_json::{Value, json};

use crate::attach::Attachment;

pub(crate) const MAKE: &str = "make_document";
pub(crate) const EDIT_PDF: &str = "edit_pdf";

/// Longest Markdown taken for one document.
const MAX_CONTENT: usize = 200_000;

pub(crate) fn make_tool() -> Tool {
    Tool {
        name: MAKE.into(),
        description: "Make a file for the person on their phone: a PDF, a Word document \
                      (docx), a slide deck (pptx), a spreadsheet (xlsx) or a text, Markdown \
                      or CSV file. The file is attached to your reply, where they can open \
                      and share it, so never say you can't make files. For pdf, docx, md \
                      and txt write `content` in Markdown: # headings, paragraphs, - or 1. \
                      lists, | tables |, > quotes, **bold**. For pptx give `slides`. For \
                      xlsx give `sheets` (a cell starting with = is a formula). For csv \
                      give one sheet. Write the real, finished content, not placeholders. \
                      To change a file made earlier, make it again with the changes."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "kind": { "type": "string", "enum": ["pdf", "docx", "pptx", "xlsx", "csv", "md", "txt"] },
                "title": { "type": "string", "description": "The document's title; also its file name" },
                "content": { "type": "string", "description": "pdf, docx, md, txt: the body in Markdown" },
                "slides": {
                    "type": "array",
                    "description": "pptx: the slides in order",
                    "items": {
                        "type": "object",
                        "properties": {
                            "layout": { "type": "string", "enum": ["title", "points", "two_columns", "section", "quote", "big_number"], "description": "title opens the deck; points is the usual slide" },
                            "title": { "type": "string" },
                            "subtitle": { "type": "string", "description": "title and section slides; who said it on a quote; the caption on big_number" },
                            "points": { "type": "array", "items": { "type": "string" }, "description": "Short lines; start a line with two spaces to indent it" },
                            "right": { "type": "array", "items": { "type": "string" }, "description": "two_columns: the right column's points" },
                            "number": { "type": "string", "description": "big_number: the figure, like 42% or ₹3.2L" }
                        }
                    }
                },
                "sheets": {
                    "type": "array",
                    "description": "xlsx and csv: the sheets; the first row is the header",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "rows": { "type": "array", "items": { "type": "array", "items": {} } }
                        },
                        "required": ["rows"]
                    }
                },
                "dark": { "type": "boolean", "description": "pptx: a dark deck" }
            },
            "required": ["kind", "title"]
        }),
    }
}

pub(crate) fn edit_tool() -> Tool {
    Tool {
        name: EDIT_PDF.into(),
        description: "Make a new PDF from one in this chat (one the person attached or one \
                      you made), never changing the original. Actions: keep_pages (keep \
                      and reorder, like \"3,1-2\"), delete_pages, rotate, merge (join \
                      `others` after it), add_text (a line on the pages, like a note, date \
                      or watermark), page_numbers, read_form (list its fields), fill_form \
                      (set fields by name), read_text. To change the words of a PDF, \
                      read_text it, then make_document a new one with the changes. Leave \
                      signatures and boxes that declare something for the person to do."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "file": { "type": "string", "description": "The PDF's file name as shown in the chat" },
                "action": { "type": "string", "enum": ["keep_pages", "delete_pages", "rotate", "merge", "add_text", "page_numbers", "read_form", "fill_form", "read_text"] },
                "pages": { "type": "string", "description": "Pages like \"1-3,5\"; all when left out" },
                "degrees": { "type": "integer", "enum": [90, 180, 270] },
                "others": { "type": "array", "items": { "type": "string" }, "description": "merge: the other PDFs, in order" },
                "text": { "type": "string", "description": "add_text: the words" },
                "position": { "type": "string", "enum": ["top", "bottom", "center", "top_left", "top_right", "bottom_left", "bottom_right"] },
                "size": { "type": "number", "description": "add_text: the letter size in points (default 11)" },
                "fields": { "type": "object", "description": "fill_form: field name to value; true or false for a checkbox", "additionalProperties": {} },
                "name": { "type": "string", "description": "The new file's name, if it should differ" }
            },
            "required": ["file", "action"]
        }),
    }
}

/// What a tool call did: the words for the model, and any file made.
#[derive(Debug)]
pub(crate) struct Done {
    pub(crate) text: String,
    pub(crate) file: Option<Attachment>,
}

/// Runs `make_document`.
pub(crate) fn make(input: &Value, dir: &Path) -> Result<Done, String> {
    let kind = input["kind"].as_str().unwrap_or("pdf").to_ascii_lowercase();
    let title = input["title"].as_str().map(str::trim).unwrap_or_default();
    let title = if title.is_empty() { "Document" } else { title };
    let content = input["content"].as_str().unwrap_or_default();
    if content.chars().count() > MAX_CONTENT {
        return Err(format!(
            "The content is too long; keep it under {MAX_CONTENT} characters."
        ));
    }
    let mut notes = Vec::new();
    let (bytes, mime, ext) = match kind.as_str() {
        "pdf" => {
            let blocks = parse(content);
            let (bytes, missing) = pdf::write(title, &blocks);
            if missing {
                notes.push(
                    "Some letters (outside the Latin alphabet) can't be drawn in this PDF and show as ?. \
                     A Word document (docx) keeps every script.",
                );
            }
            (bytes, "application/pdf", "pdf")
        }
        "docx" => (
            office::docx(title, &parse(content)),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "docx",
        ),
        "pptx" => {
            let slides = input["slides"].as_array().cloned().unwrap_or_default();
            let slides = if slides.is_empty() && !content.trim().is_empty() {
                slides_from_markdown(title, content)
            } else {
                slides
            };
            if slides.is_empty() {
                return Err("Give the deck's `slides`.".into());
            }
            if slides.len() > 80 {
                return Err("Keep the deck to 80 slides or fewer.".into());
            }
            (
                office::pptx(title, &slides, input["dark"].as_bool().unwrap_or(false)),
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                "pptx",
            )
        }
        "xlsx" | "csv" => {
            let sheets = sheets(input)?;
            if kind == "csv" {
                (csv(&sheets[0].1).into_bytes(), "text/csv", "csv")
            } else {
                (
                    office::xlsx(&sheets),
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                    "xlsx",
                )
            }
        }
        "md" => (content.as_bytes().to_vec(), "text/markdown", "md"),
        "txt" => (content.as_bytes().to_vec(), "text/plain", "txt"),
        other => {
            return Err(format!(
                "I can't make a {other} file; use pdf, docx, pptx, xlsx, csv, md or txt."
            ));
        }
    };
    let file = store(dir, title, ext, mime, &bytes)?;
    let mut text = format!(
        "Made {} ({}). It's attached to your reply, where they can open and share it. \
         Tell them in a line what's in it; don't paste it all again.",
        file.name,
        size(bytes.len())
    );
    for note in notes {
        text.push(' ');
        text.push_str(note);
    }
    Ok(Done {
        text,
        file: Some(file),
    })
}

/// Runs `edit_pdf` on the files in this chat.
pub(crate) fn edit(input: &Value, files: &[Attachment], dir: &Path) -> Result<Done, String> {
    let name = input["file"].as_str().unwrap_or_default();
    let source = find(files, name)?;
    let action = input["action"].as_str().unwrap_or_default();
    let others = input["others"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(|n| find(files, n).map(|a| PathBuf::from(&a.path)))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    let out = edit::run(Path::new(&source.path), action, input, &others)?;
    match out {
        edit::Out::Text(text) => Ok(Done { text, file: None }),
        edit::Out::File { bytes, what } => {
            let stem = input["name"]
                .as_str()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(|n| n.trim_end_matches(".pdf").to_owned())
                .unwrap_or_else(|| format!("{} ({what})", stem(&source.name)));
            let file = store(dir, &stem, "pdf", "application/pdf", &bytes)?;
            Ok(Done {
                text: format!(
                    "Made {} from {}: {what}. It's attached to your reply; the original is unchanged.",
                    file.name, source.name
                ),
                file: Some(file),
            })
        }
    }
}

/// The PDF in this chat called `name`, newest first.
fn find<'a>(files: &'a [Attachment], name: &str) -> Result<&'a Attachment, String> {
    let wanted = name.trim().to_lowercase();
    let pdfs: Vec<&Attachment> = files
        .iter()
        .rev()
        .filter(|a| a.mime == "application/pdf" || a.name.to_lowercase().ends_with(".pdf"))
        .filter(|a| Path::new(&a.path).is_file())
        .collect();
    let hit = pdfs
        .iter()
        .find(|a| a.name.to_lowercase() == wanted)
        .or_else(|| {
            pdfs.iter()
                .find(|a| !wanted.is_empty() && a.name.to_lowercase().contains(&wanted))
        })
        .or_else(|| {
            let bare = wanted.trim_end_matches(".pdf");
            pdfs.iter()
                .find(|a| !bare.is_empty() && stem(&a.name).to_lowercase().contains(bare))
        });
    match hit {
        Some(a) => Ok(a),
        None if pdfs.is_empty() => Err(
            "There's no PDF in this chat yet. Ask the person to attach it with the + button."
                .into(),
        ),
        None => Err(format!(
            "No PDF here is called {name:?}. The PDFs in this chat: {}.",
            pdfs.iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn stem(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

/// Saves `bytes` under a folder of its own, with a readable name.
fn store(
    dir: &Path,
    title: &str,
    ext: &str,
    mime: &str,
    bytes: &[u8],
) -> Result<Attachment, String> {
    let name = format!("{}.{ext}", file_name(title));
    let folder = dir.join(ulid::Ulid::generate().to_string().to_lowercase());
    std::fs::create_dir_all(&folder).map_err(|e| format!("Couldn't save the file: {e}"))?;
    let path = folder.join(&name);
    std::fs::write(&path, bytes).map_err(|e| format!("Couldn't save the file: {e}"))?;
    Ok(Attachment {
        name,
        mime: mime.into(),
        path: path.to_string_lossy().into_owned(),
        text: None,
    })
}

/// A file name from a title: no slashes or odd characters, 60 at most.
fn file_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let mut name: String = words.join(" ").chars().take(60).collect();
    name = name.trim().trim_matches('.').trim().to_owned();
    if name.is_empty() {
        "Document".into()
    } else {
        name
    }
}

fn size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

// --- Sheets -------------------------------------------------------------------

/// A cell: words, a number or a formula.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cell {
    Text(String),
    Number(f64),
    Formula(String),
    Empty,
}

/// A sheet's name and its rows.
pub(crate) type Sheet = (String, Vec<Vec<Cell>>);

fn sheets(input: &Value) -> Result<Vec<Sheet>, String> {
    let list = input["sheets"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Err("Give the `sheets`, each with its `rows`.".into());
    }
    let mut out = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut total = 0;
    for (i, sheet) in list.iter().take(20).enumerate() {
        let rows: Vec<Vec<Cell>> = sheet["rows"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|row| match row {
                        Value::Array(cells) => cells.iter().take(200).map(cell).collect(),
                        other => vec![cell(other)],
                    })
                    .collect()
            })
            .unwrap_or_default();
        total += rows.len();
        if total > 50_000 {
            return Err("Keep it under 50,000 rows.".into());
        }
        let mut name: String = sheet["name"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
            .take(31)
            .collect();
        name = name.trim().trim_matches('\'').to_owned();
        if name.is_empty() || used.iter().any(|u| u.eq_ignore_ascii_case(&name)) {
            name = format!("Sheet{}", i + 1);
        }
        used.push(name.clone());
        out.push((name, rows));
    }
    Ok(out)
}

fn cell(v: &Value) -> Cell {
    match v {
        Value::Null => Cell::Empty,
        Value::Bool(b) => Cell::Text(if *b { "Yes" } else { "No" }.into()),
        Value::Number(n) => n.as_f64().map_or(Cell::Empty, Cell::Number),
        Value::String(s) if s.starts_with('=') && s.len() > 1 => Cell::Formula(s[1..].to_owned()),
        Value::String(s) if s.is_empty() => Cell::Empty,
        Value::String(s) => Cell::Text(s.clone()),
        other => Cell::Text(other.to_string()),
    }
}

fn csv(rows: &[Vec<Cell>]) -> String {
    let mut out = String::new();
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .map(|c| {
                let s = match c {
                    Cell::Text(t) => t.clone(),
                    Cell::Number(n) => number(*n),
                    Cell::Formula(f) => format!("={f}"),
                    Cell::Empty => String::new(),
                };
                if s.contains([',', '"', '\n', '\r']) {
                    format!("\"{}\"", s.replace('"', "\"\""))
                } else {
                    s
                }
            })
            .collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

pub(crate) fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Slides from Markdown, when a model sends `content` for a deck: each
/// heading starts a slide, and its lines are the points.
fn slides_from_markdown(title: &str, content: &str) -> Vec<Value> {
    let mut slides = vec![json!({ "layout": "title", "title": title })];
    for block in parse(content) {
        match block {
            Block::Heading(_, text) => {
                slides.push(json!({ "layout": "points", "title": text, "points": [] }))
            }
            Block::Para(spans) | Block::Item { spans, .. } | Block::Quote(spans) => {
                let line = plain(&spans);
                if let Some(last) = slides.last_mut().filter(|s| s["layout"] == "points")
                    && let Some(points) = last["points"].as_array_mut()
                {
                    points.push(Value::String(line));
                } else {
                    slides.push(json!({ "layout": "points", "title": "", "points": [line] }));
                }
            }
            _ => {}
        }
    }
    slides
}

// --- Markdown -----------------------------------------------------------------

/// A run of words, bold or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) text: String,
    pub(crate) bold: bool,
}

/// A part of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    Heading(u8, String),
    Para(Vec<Span>),
    /// A list line: its number when numbered, and how deep it sits.
    Item {
        spans: Vec<Span>,
        number: Option<u32>,
        depth: u8,
    },
    Quote(Vec<Span>),
    /// Rows of cells; the first row is the header.
    Table(Vec<Vec<String>>),
    Rule,
}

pub(crate) fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// Reads the Markdown a model writes into blocks.
pub(crate) fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut table: Vec<Vec<String>> = Vec::new();
    let flush = |para: &mut Vec<String>, blocks: &mut Vec<Block>| {
        if !para.is_empty() {
            blocks.push(Block::Para(inline(&para.join(" "))));
            para.clear();
        }
    };
    let flush_table = |table: &mut Vec<Vec<String>>, blocks: &mut Vec<Block>| {
        if !table.is_empty() {
            blocks.push(Block::Table(std::mem::take(table)));
        }
    };
    for raw in text.replace("\r\n", "\n").lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.starts_with('|') {
            flush(&mut para, &mut blocks);
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|c| plain(&inline(c.trim())))
                .collect();
            let divider = cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
            if !divider {
                table.push(cells);
            }
            continue;
        }
        flush_table(&mut table, &mut blocks);
        if trimmed.is_empty() {
            flush(&mut para, &mut blocks);
            continue;
        }
        if let Some((level, rest)) = heading(trimmed) {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Heading(level, plain(&inline(rest))));
            continue;
        }
        if matches!(trimmed, "---" | "***" | "___") {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Rule);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Quote(inline(rest.trim())));
            continue;
        }
        let indent = line.len() - trimmed.len();
        let depth = (indent / 2).min(2) as u8;
        if let Some(rest) = ["- ", "* ", "• ", "+ "]
            .iter()
            .find_map(|m| trimmed.strip_prefix(m))
        {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Item {
                spans: check(rest),
                number: None,
                depth,
            });
            continue;
        }
        if let Some((n, rest)) = numbered(trimmed) {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Item {
                spans: inline(rest),
                number: Some(n),
                depth,
            });
            continue;
        }
        para.push(trimmed.to_owned());
    }
    flush(&mut para, &mut blocks);
    flush_table(&mut table, &mut blocks);
    blocks
}

/// A task-list line, `[ ]` or `[x]`, keeps its box as a mark.
fn check(rest: &str) -> Vec<Span> {
    let r = rest.trim_start();
    if let Some(after) = r.strip_prefix("[ ]") {
        return inline(&format!("☐ {}", after.trim_start()));
    }
    if let Some(after) = r.strip_prefix("[x]").or_else(|| r.strip_prefix("[X]")) {
        return inline(&format!("☑ {}", after.trim_start()));
    }
    inline(rest)
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        Some(((hashes as u8).min(3), line[hashes..].trim()))
    } else {
        None
    }
}

fn numbered(line: &str) -> Option<(u32, &str)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let rest = &line[digits..];
    let rest = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((line[..digits].parse().ok()?, rest))
}

/// `**bold**` becomes bold; other marks (`*`, `_`, backticks, links) are
/// taken off, keeping the words.
pub(crate) fn inline(text: &str) -> Vec<Span> {
    let text = links(text);
    let mut spans: Vec<Span> = Vec::new();
    let mut bold = false;
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let next = rest.find("**").or_else(|| rest.find("__"));
        let (piece, after) = match next {
            Some(i) => (&rest[..i], Some(&rest[i + 2..])),
            None => (rest, None),
        };
        let piece = strip_marks(piece);
        if !piece.is_empty() {
            match spans.last_mut() {
                Some(last) if last.bold == bold => last.text.push_str(&piece),
                _ => spans.push(Span { text: piece, bold }),
            }
        }
        match after {
            Some(a) => {
                bold = !bold;
                rest = a;
            }
            None => break,
        }
    }
    spans
}

/// `[words](address)` keeps the words and the address after them.
fn links(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(end) = rest[close..].find(')').map(|i| close + i) else {
            break;
        };
        out.push_str(&rest[..open]);
        let words = &rest[open + 1..close];
        let url = &rest[close + 2..end];
        out.push_str(words);
        if !url.is_empty() && words != url {
            out.push_str(&format!(" ({url})"));
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn strip_marks(piece: &str) -> String {
    let mut out = String::with_capacity(piece.len());
    let chars: Vec<char> = piece.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next = chars.get(i + 1).copied();
        // An emphasis mark hugs a word on one side and a space or edge on the other.
        let mark = matches!(c, '*' | '_' | '`')
            && (prev.is_none_or(|p| !p.is_alphanumeric())
                != next.is_none_or(|n| !n.is_alphanumeric()));
        if !mark {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown() {
        let blocks = parse(
            "# Plan\n\nWe **ship** on *Friday*.\nSecond line.\n\n- one\n  - two\n1. first\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n> said\n---",
        );
        assert_eq!(blocks[0], Block::Heading(1, "Plan".into()));
        assert_eq!(
            blocks[1],
            Block::Para(vec![
                Span {
                    text: "We ".into(),
                    bold: false
                },
                Span {
                    text: "ship".into(),
                    bold: true
                },
                Span {
                    text: " on Friday. Second line.".into(),
                    bold: false
                },
            ])
        );
        assert!(matches!(
            &blocks[3],
            Block::Item {
                depth: 1,
                number: None,
                ..
            }
        ));
        assert!(matches!(
            &blocks[4],
            Block::Item {
                number: Some(1),
                ..
            }
        ));
        assert_eq!(
            blocks[5],
            Block::Table(vec![
                vec!["A".into(), "B".into()],
                vec!["1".into(), "2".into()]
            ])
        );
        assert_eq!(
            blocks[6],
            Block::Quote(vec![Span {
                text: "said".into(),
                bold: false
            }])
        );
        assert_eq!(blocks[7], Block::Rule);
        assert_eq!(
            plain(&inline("snake_case and file_name.txt")),
            "snake_case and file_name.txt"
        );
        assert_eq!(
            plain(&inline("see [the site](https://saneai.in)")),
            "see the site (https://saneai.in)"
        );
    }

    fn sample() -> Value {
        json!({
            "kind": "pdf",
            "title": "Trip plan: Goa, March",
            "content": "# Days\n\nWe fly on **Friday** at 07:10 and land at 09:35. Café stop: crème brûlée, ₹450.\n\n- Pack sunscreen\n  - SPF 50\n- Book the cab\n1. Day one: beach\n2. Day two: fort\n\n## Costs\n\n| Item | Cost |\n|---|---|\n| Flights | 12,400 |\n| Hotel | 9,800 |\n\n> Keep it slow.\n\n---\n\n".to_owned() + &"A long paragraph that keeps going so the page has to turn. ".repeat(220) + "\n\nతెలుగు words",
            "slides": [
                { "layout": "title", "title": "RAIN in 2027", "subtitle": "What we ship next" },
                { "layout": "points", "title": "Why", "points": ["People drown in **tabs**", "  Even the careful ones", "Phones should act"] },
                { "layout": "two_columns", "title": "Then and now", "points": ["Apps", "Forms"], "right": ["One chat", "One yes"] },
                { "layout": "section", "title": "Part two" },
                { "layout": "quote", "title": "It asked before it acted.", "subtitle": "A tester" },
                { "layout": "big_number", "title": "Time saved", "number": "42%", "subtitle": "of a week's admin" }
            ],
            "sheets": [
                { "name": "Budget", "rows": [["Item", "Cost"], ["Flights", 12400], ["Hotel", 9800.5], ["Total", "=SUM(B2:B3)"]] },
                { "name": "Notes", "rows": [["a, b", "say \"hi\""]] }
            ]
        })
    }

    #[test]
    fn makes_each_kind() {
        let dir = std::env::var("RAIN_DOCS_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("rain-docs-test"));
        let mut input = sample();
        let mut made = Vec::new();
        for kind in ["pdf", "docx", "pptx", "xlsx", "csv", "md", "txt"] {
            input["kind"] = json!(kind);
            let done = make(&input, &dir).expect(kind);
            let file = done.file.expect("a file");
            let bytes = std::fs::read(&file.path).expect("saved");
            match kind {
                "pdf" => {
                    assert!(bytes.starts_with(b"%PDF-1.4"));
                    assert!(done.text.contains("Latin"), "{}", done.text);
                }
                "docx" | "pptx" | "xlsx" => assert!(bytes.starts_with(b"PK\x03\x04")),
                _ => {}
            }
            assert_eq!(file.name, format!("Trip plan Goa, March.{kind}"));
            made.push(file);
        }
        // Edits read the PDF just made and write new ones.
        let pdf = &made[0];
        let pages = lopdf::Document::load(&pdf.path)
            .expect("loads")
            .get_pages()
            .len();
        assert!(pages >= 3, "{pages}");
        let run = |extra: Value| {
            let mut input = json!({ "file": "trip plan" });
            for (k, v) in extra.as_object().expect("object") {
                input[k] = v.clone();
            }
            edit(&input, &made, &dir)
        };
        let kept = run(json!({ "action": "keep_pages", "pages": "2,1" })).expect("keep");
        let kept = kept.file.expect("file");
        assert_eq!(
            lopdf::Document::load(&kept.path)
                .expect("loads")
                .get_pages()
                .len(),
            2
        );
        let fewer = run(json!({ "action": "delete_pages", "pages": "1" })).expect("delete");
        assert_eq!(
            lopdf::Document::load(&fewer.file.expect("file").path)
                .expect("loads")
                .get_pages()
                .len(),
            pages - 1
        );
        let mut more = made.clone();
        more.push(kept.clone());
        let joined = edit(
            &json!({ "file": pdf.name, "action": "merge", "others": [kept.name] }),
            &more,
            &dir,
        )
        .expect("merge");
        assert_eq!(
            lopdf::Document::load(&joined.file.expect("file").path)
                .expect("loads")
                .get_pages()
                .len(),
            pages + 2
        );
        for extra in [
            json!({ "action": "rotate", "degrees": 90 }),
            json!({ "action": "add_text", "text": "Draft, page {page}", "position": "top_right" }),
            json!({ "action": "page_numbers" }),
        ] {
            let done = run(extra.clone()).expect("edit");
            let path = done.file.expect("file").path;
            let doc = lopdf::Document::load(&path).expect("loads");
            assert_eq!(doc.get_pages().len(), pages, "{extra}");
        }
        let text = run(json!({ "action": "read_text", "pages": "1" })).expect("text");
        assert!(text.text.contains("Friday"), "{}", text.text);
        let form = run(json!({ "action": "read_form" })).expect("form");
        assert!(form.text.contains("no form fields"));
        assert!(run(json!({ "action": "keep_pages", "pages": "99" })).is_err());
        assert!(
            edit(
                &json!({ "file": "nope.pdf", "action": "read_text" }),
                &made,
                &dir
            )
            .is_err_and(|e| e.contains("Trip plan"))
        );
    }

    #[test]
    fn names() {
        assert_eq!(file_name("Q3: plan / v2?"), "Q3 plan v2");
        assert_eq!(file_name("   "), "Document");
    }
}
