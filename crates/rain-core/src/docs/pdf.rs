//! A PDF writer for documents made from Markdown: A4 pages, Helvetica,
//! headings, wrapped paragraphs, lists, quotes and tables, page numbers.
//!
//! It uses the fonts every PDF reader has, so files stay small; those
//! fonts cover Latin letters only, and anything else is drawn as `?`.

use super::{Block, Span};

const PAGE_W: f32 = 595.0;
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 56.0;
const TOP: f32 = PAGE_H - 64.0;
const BOTTOM: f32 = 64.0;
const WIDTH: f32 = PAGE_W - 2.0 * MARGIN;

const INK: &str = "0.086 0.094 0.078";
const SOFT: &str = "0.36 0.38 0.35";
const ACCENT: &str = "0.267 0.439 0.110";
const LINE: &str = "0.80 0.82 0.79";
const WASH: &str = "0.937 0.945 0.925";

/// Writes the document; also says whether any letter couldn't be drawn.
pub(crate) fn write(title: &str, blocks: &[Block]) -> (Vec<u8>, bool) {
    let mut page = Layout::new();
    page.title(title);
    for block in blocks {
        match block {
            Block::Heading(level, text) => page.heading(*level, text),
            Block::Para(spans) => page.para(spans, 0.0, None, 10.5, INK),
            Block::Item {
                spans,
                number,
                depth,
            } => {
                let marker = match number {
                    Some(n) => format!("{n}."),
                    None => "\u{2022}".into(),
                };
                page.para(
                    spans,
                    16.0 + 16.0 * f32::from(*depth),
                    Some(marker),
                    10.5,
                    INK,
                );
            }
            Block::Quote(spans) => page.quote(spans),
            Block::Table(rows) => page.table(rows),
            Block::Rule => page.rule(),
        }
    }
    page.finish()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Font {
    Regular,
    Bold,
}

impl Font {
    fn name(self) -> &'static str {
        match self {
            Font::Regular => "/F1",
            Font::Bold => "/F2",
        }
    }
}

struct Layout {
    pages: Vec<String>,
    page: String,
    y: f32,
    missing: bool,
    /// Space still owed above the next block.
    gap: f32,
}

impl Layout {
    fn new() -> Self {
        Self {
            pages: Vec::new(),
            page: String::new(),
            y: TOP,
            missing: false,
            gap: 0.0,
        }
    }

    fn new_page(&mut self) {
        self.pages.push(std::mem::take(&mut self.page));
        self.y = TOP;
        self.gap = 0.0;
    }

    /// Makes room for `height` below the gap, turning the page if needed.
    fn room(&mut self, height: f32) {
        if self.y - self.gap - height < BOTTOM && self.y < TOP {
            self.new_page();
        } else {
            self.y -= self.gap;
        }
        self.gap = 0.0;
    }

    fn text(&mut self, font: Font, size: f32, x: f32, y: f32, color: &str, text: &str) {
        let (bytes, missing) = encode(text);
        self.missing |= missing;
        self.page.push_str(&format!(
            "BT {} {size} Tf {color} rg {x:.2} {y:.2} Td ({}) Tj ET\n",
            font.name(),
            escape(&bytes)
        ));
    }

    fn title(&mut self, title: &str) {
        let size = 22.0;
        for line in wrap(
            &[Span {
                text: title.into(),
                bold: true,
            }],
            size,
            WIDTH,
        ) {
            self.room(size * 1.2);
            self.y -= size;
            self.draw_line(&line, MARGIN, size, INK);
            self.y -= size * 0.2;
        }
        self.y -= 10.0;
        self.page
            .push_str(&format!("{ACCENT} rg {MARGIN} {:.2} 40 3 re f\n", self.y));
        self.gap = 22.0;
    }

    fn heading(&mut self, level: u8, text: &str) {
        let size = match level {
            1 => 16.0,
            2 => 13.0,
            _ => 11.5,
        };
        self.gap = self.gap.max(if level == 1 { 18.0 } else { 14.0 });
        let lines = wrap(
            &[Span {
                text: text.into(),
                bold: true,
            }],
            size,
            WIDTH,
        );
        // Keep a heading with at least a line of what follows.
        self.room(lines.len() as f32 * size * 1.25 + 30.0);
        for line in lines {
            self.y -= size;
            self.draw_line(&line, MARGIN, size, INK);
            self.y -= size * 0.25;
        }
        self.gap = 6.0;
    }

    fn para(
        &mut self,
        spans: &[Span],
        indent: f32,
        marker: Option<String>,
        size: f32,
        color: &str,
    ) {
        let leading = size * 1.45;
        if marker.is_none() {
            self.gap = self.gap.max(8.0);
        } else {
            self.gap = self.gap.max(3.0);
        }
        let lines = wrap(spans, size, WIDTH - indent);
        for (i, line) in lines.iter().enumerate() {
            self.room(leading);
            self.y -= size;
            if i == 0
                && let Some(marker) = &marker
            {
                let w = width(marker, Font::Regular, size);
                self.text(
                    Font::Regular,
                    size,
                    MARGIN + indent - w - 6.0,
                    self.y,
                    SOFT,
                    marker,
                );
            }
            self.draw_line(line, MARGIN + indent, size, color);
            self.y -= leading - size;
        }
        self.gap = 0.0;
    }

    fn quote(&mut self, spans: &[Span]) {
        self.gap = self.gap.max(8.0);
        let size = 10.5;
        let leading = size * 1.45;
        let lines = wrap(spans, size, WIDTH - 18.0);
        for line in lines {
            self.room(leading);
            let top = self.y;
            self.y -= size;
            self.draw_line(&line, MARGIN + 18.0, size, SOFT);
            self.y -= leading - size;
            self.page.push_str(&format!(
                "{ACCENT} rg {MARGIN} {:.2} 2.5 {:.2} re f\n",
                self.y,
                top - self.y
            ));
        }
    }

    fn rule(&mut self) {
        self.gap = self.gap.max(10.0);
        self.room(1.0);
        self.page.push_str(&format!(
            "{LINE} RG 0.6 w {MARGIN} {y:.2} m {} {y:.2} l S\n",
            MARGIN + WIDTH,
            y = self.y
        ));
        self.gap = 10.0;
    }

    fn table(&mut self, rows: &[Vec<String>]) {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let size = 9.5;
        let pad = 5.0;
        let leading = size * 1.35;
        // Each column's natural width, then shared out to fit the page.
        let mut natural = vec![30.0f32; cols];
        for (r, row) in rows.iter().enumerate() {
            let font = if r == 0 { Font::Bold } else { Font::Regular };
            for (c, cell) in row.iter().enumerate() {
                let w = width(cell, font, size) + 2.0 * pad + 1.0;
                natural[c] = natural[c].max(w.min(WIDTH * 0.6));
            }
        }
        let total: f32 = natural.iter().sum();
        let widths: Vec<f32> = if total <= WIDTH {
            natural
        } else {
            natural.iter().map(|w| w / total * WIDTH).collect()
        };
        self.gap = self.gap.max(10.0);
        let full: f32 = widths.iter().sum();
        let measure = |row: &[String], header: bool| {
            let cells: Vec<Vec<Vec<Span>>> = (0..cols)
                .map(|c| {
                    let text = row.get(c).cloned().unwrap_or_default();
                    wrap(&[Span { text, bold: header }], size, widths[c] - 2.0 * pad)
                })
                .collect();
            let lines = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let height = (lines - 1) as f32 * leading + size + 2.0 * pad + 2.0;
            (cells, height)
        };
        let header = measure(&rows[0], true);
        for (r, row) in rows.iter().enumerate() {
            let (cells, height) = if r == 0 {
                header.clone()
            } else {
                measure(row, false)
            };
            let before = self.pages.len();
            self.room(height);
            // A table that runs onto a new page gets its header again.
            if r > 0 && self.pages.len() > before {
                self.paint_row(&header.0, header.1, &widths, full, true, size, pad, leading);
            }
            self.paint_row(&cells, height, &widths, full, r == 0, size, pad, leading);
        }
        self.gap = 10.0;
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(
        &mut self,
        cells: &[Vec<Vec<Span>>],
        height: f32,
        widths: &[f32],
        full: f32,
        header: bool,
        size: f32,
        pad: f32,
        leading: f32,
    ) {
        let top = self.y;
        if header {
            self.page.push_str(&format!(
                "{WASH} rg {MARGIN} {:.2} {full:.2} {height:.2} re f\n",
                top - height
            ));
        }
        let mut x = MARGIN;
        for (c, lines) in cells.iter().enumerate() {
            let mut y = top - pad - size;
            for line in lines {
                self.draw_line_at(line, x + pad, y, size, INK);
                y -= leading;
            }
            x += widths[c];
        }
        self.page.push_str(&format!(
            "{LINE} RG 0.6 w {MARGIN} {y:.2} m {:.2} {y:.2} l S\n",
            MARGIN + full,
            y = top - height
        ));
        self.y = top - height;
    }

    fn draw_line(&mut self, line: &[Span], x: f32, size: f32, color: &str) {
        let y = self.y;
        self.draw_line_at(line, x, y, size, color);
    }

    fn draw_line_at(&mut self, line: &[Span], x: f32, y: f32, size: f32, color: &str) {
        let mut x = x;
        for span in line {
            let font = if span.bold { Font::Bold } else { Font::Regular };
            self.text(font, size, x, y, color, &span.text);
            x += width(&span.text, font, size);
        }
    }

    fn finish(mut self) -> (Vec<u8>, bool) {
        if !self.page.is_empty() || self.pages.is_empty() {
            self.pages.push(std::mem::take(&mut self.page));
        }
        let total = self.pages.len();
        let pages: Vec<String> = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, body)| {
                if total < 2 {
                    return body.clone();
                }
                let label = format!("{} / {total}", i + 1);
                let w = width(&label, Font::Regular, 8.5);
                format!(
                    "{body}BT /F1 8.5 Tf {SOFT} rg {:.2} 36 Td ({label}) Tj ET\n",
                    (PAGE_W - w) / 2.0
                )
            })
            .collect();
        (assemble(&pages), self.missing)
    }
}

/// Splits spans into lines no wider than `max`.
fn wrap(spans: &[Span], size: f32, max: f32) -> Vec<Vec<Span>> {
    // Words with the space after them, keeping their weight.
    let mut words: Vec<(String, bool)> = Vec::new();
    for span in spans {
        let mut current = String::new();
        for c in span.text.chars() {
            if c == '\n' {
                if !current.is_empty() {
                    words.push((std::mem::take(&mut current), span.bold));
                }
                words.push(("\n".into(), span.bold));
                continue;
            }
            current.push(c);
            if c == ' ' {
                words.push((std::mem::take(&mut current), span.bold));
            }
        }
        if !current.is_empty() {
            words.push((current, span.bold));
        }
    }
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut line: Vec<Span> = Vec::new();
    let mut used = 0.0;
    let push = |line: &mut Vec<Span>, text: &str, bold: bool| match line.last_mut() {
        Some(last) if last.bold == bold => last.text.push_str(text),
        _ => line.push(Span {
            text: text.into(),
            bold,
        }),
    };
    for (word, bold) in words {
        if word == "\n" {
            lines.push(std::mem::take(&mut line));
            used = 0.0;
            continue;
        }
        let font = if bold { Font::Bold } else { Font::Regular };
        let w = width(word.trim_end(), font, size);
        if used + w > max && used > 0.0 {
            lines.push(std::mem::take(&mut line));
            used = 0.0;
        }
        if w > max {
            // A word longer than the line is broken where it must be.
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if width(&piece, font, size) > max {
                    piece.pop();
                    push(&mut line, &piece, bold);
                    lines.push(std::mem::take(&mut line));
                    piece = c.to_string();
                }
            }
            used = width(&piece, font, size);
            push(&mut line, &piece, bold);
            continue;
        }
        if used == 0.0 && word.trim().is_empty() {
            continue;
        }
        push(&mut line, &word, bold);
        used += width(&word, font, size);
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    for line in &mut lines {
        if let Some(last) = line.last_mut() {
            let kept = last.text.trim_end().len();
            last.text.truncate(kept);
        }
    }
    lines
}

fn width(text: &str, font: Font, size: f32) -> f32 {
    let table = match font {
        Font::Regular => &REGULAR,
        Font::Bold => &BOLD,
    };
    let (bytes, _) = encode(text);
    let units: u32 = bytes
        .iter()
        .map(|&b| {
            if b >= 32 {
                u32::from(table[usize::from(b - 32)].max(250))
            } else {
                0
            }
        })
        .sum();
    units as f32 * size / 1000.0
}

/// The text in Windows-1252, the fonts' encoding; says if any letter was lost.
fn encode(text: &str) -> (Vec<u8>, bool) {
    let mut out = Vec::with_capacity(text.len());
    let mut missing = false;
    for c in text.chars() {
        let code = c as u32;
        let byte = match c {
            '\u{20}'..='\u{7e}' => Some(code as u8),
            '\u{a0}'..='\u{ff}' => Some(code as u8),
            '€' => Some(0x80),
            '‚' => Some(0x82),
            'ƒ' => Some(0x83),
            '„' => Some(0x84),
            '…' => Some(0x85),
            '†' => Some(0x86),
            '‡' => Some(0x87),
            'ˆ' => Some(0x88),
            '‰' => Some(0x89),
            'Š' => Some(0x8a),
            '‹' => Some(0x8b),
            'Œ' => Some(0x8c),
            'Ž' => Some(0x8e),
            '‘' => Some(0x91),
            '’' => Some(0x92),
            '“' => Some(0x93),
            '”' => Some(0x94),
            '•' => Some(0x95),
            '–' => Some(0x96),
            '—' => Some(0x97),
            '˜' => Some(0x98),
            '™' => Some(0x99),
            'š' => Some(0x9a),
            '›' => Some(0x9b),
            'œ' => Some(0x9c),
            'ž' => Some(0x9e),
            'Ÿ' => Some(0x9f),
            '\t' => Some(b' '),
            _ => None,
        };
        match byte {
            Some(b) => out.push(b),
            None => match c {
                '₹' => out.extend_from_slice(b"Rs "),
                '→' => out.extend_from_slice(b"->"),
                '←' => out.extend_from_slice(b"<-"),
                '✓' | '✔' | '☑' => out.extend_from_slice(b"[x]"),
                '☐' => out.extend_from_slice(b"[ ]"),
                '\u{2212}' => out.push(b'-'),
                '\u{200b}' | '\u{feff}' => {}
                c if c.is_control() => {}
                _ => {
                    missing = true;
                    out.push(b'?');
                }
            },
        }
    }
    (out, missing)
}

fn escape(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            b'\\' => out.push_str("\\\\"),
            32..=126 => out.push(b as char),
            _ => out.push_str(&format!("\\{b:03o}")),
        }
    }
    out
}

/// Puts the pages together into a PDF file.
fn assemble(pages: &[String]) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    // 1 catalog, 2 pages, 3 and 4 fonts, then a page and its contents each.
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 5 + 2 * i))
        .collect();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .into_bytes(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    for (i, body) in pages.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] \
                 /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                6 + 2 * i
            )
            .into_bytes(),
        );
        let mut stream = format!("<< /Length {} >>\nstream\n", body.len()).into_bytes();
        stream.extend_from_slice(body.as_bytes());
        stream.extend_from_slice(b"\nendstream");
        objects.push(stream);
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// Helvetica's widths, in thousandths of the letter size, for 32 to 255.
const REGULAR: [u16; 224] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, //
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, //
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, //
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, //
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, //
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 761, //
    556, 0, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, //
    0, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 0, 500, 667, //
    278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333, //
    400, 584, 333, 333, 333, 556, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611, //
    667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, //
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, //
    556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278, //
    556, 556, 556, 556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500, //
];

/// Helvetica-Bold's widths, as above.
const BOLD: [u16; 224] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, //
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, //
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, //
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, //
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, //
    611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584, 761, //
    556, 0, 278, 556, 500, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, //
    0, 278, 278, 500, 500, 350, 556, 1000, 333, 1000, 556, 333, 944, 0, 500, 667, //
    278, 333, 556, 556, 556, 556, 280, 556, 333, 737, 370, 556, 584, 333, 737, 333, //
    400, 584, 333, 333, 333, 611, 556, 278, 333, 333, 365, 556, 834, 834, 834, 611, //
    722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, //
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, //
    556, 556, 556, 556, 556, 556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278, //
    611, 611, 611, 611, 611, 611, 611, 584, 611, 611, 611, 611, 611, 556, 611, 556, //
];

/// The width of a line in Helvetica, for writing on other PDFs.
pub(super) fn text_width(text: &str, size: f32) -> f32 {
    width(text, Font::Regular, size)
}

/// A line ready to go between ( and ) in a content stream.
pub(super) fn literal(text: &str) -> String {
    escape(&encode(text).0)
}

/// Plain text split into lines no wider than `max`.
pub(super) fn wrap_plain(text: &str, size: f32, max: f32) -> Vec<String> {
    wrap(
        &[Span {
            text: text.into(),
            bold: false,
        }],
        size,
        max,
    )
    .into_iter()
    .map(|line| line.into_iter().map(|s| s.text).collect())
    .collect()
}
