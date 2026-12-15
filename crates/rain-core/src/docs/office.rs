//! Word documents, slide decks and spreadsheets, written as Office Open
//! XML from scratch. Each file carries only the parts Office needs.

use serde_json::Value;

use super::zip::Zip;
use super::{Block, Cell, Span, inline, number};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const DOC_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CORE_TYPE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const CORE_REL: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";

fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML 1.0 takes no other control characters.
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

fn core(title: &str) -> String {
    format!(
        r#"{HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:creator>RAIN</dc:creator></cp:coreProperties>"#,
        esc(title)
    )
}

fn types(overrides: &[(String, &str)]) -> String {
    let mut out = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#
    );
    for (part, kind) in overrides {
        out.push_str(&format!(
            r#"<Override PartName="{part}" ContentType="{kind}"/>"#
        ));
    }
    out.push_str(&format!(
        r#"<Override PartName="/docProps/core.xml" ContentType="{CORE_TYPE}"/></Types>"#
    ));
    out
}

fn rels(list: &[(String, &str, String)]) -> String {
    let mut out = format!(r#"{HEAD}<Relationships xmlns="{RELS}">"#);
    for (id, kind, target) in list {
        out.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"/>"#
        ));
    }
    out.push_str("</Relationships>");
    out
}

fn root_rels(main_kind: &str, main: &str) -> String {
    rels(&[
        ("rId1".into(), main_kind, main.into()),
        ("rId2".into(), CORE_REL, "docProps/core.xml".into()),
    ])
}

// --- Word -----------------------------------------------------------------------

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub(crate) fn docx(title: &str, blocks: &[Block]) -> Vec<u8> {
    let mut body = String::new();
    body.push_str(&format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr>{}</w:p>"#,
        runs(&[Span {
            text: title.into(),
            bold: false
        }])
    ));
    // Each numbered list counts from its own start.
    let mut numbers: Vec<u32> = Vec::new();
    let mut in_numbered = false;
    for block in blocks {
        let numbered_item = matches!(
            block,
            Block::Item {
                number: Some(_),
                ..
            }
        );
        match block {
            Block::Heading(level, text) => body.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Heading{level}"/></w:pPr>{}</w:p>"#,
                runs(&[Span { text: text.clone(), bold: false }])
            )),
            Block::Para(spans) => body.push_str(&format!("<w:p>{}</w:p>", runs(spans))),
            Block::Item {
                spans,
                number,
                depth,
            } => {
                let num = match number {
                    Some(n) => {
                        if !in_numbered {
                            numbers.push(*n);
                        }
                        numbers.len() as u32 + 1
                    }
                    None => 1,
                };
                body.push_str(&format!(
                    r#"<w:p><w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="{depth}"/><w:numId w:val="{num}"/></w:numPr></w:pPr>{}</w:p>"#,
                    runs(spans)
                ));
            }
            Block::Quote(spans) => body.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr>{}</w:p>"#,
                runs(spans)
            )),
            Block::Table(rows) => body.push_str(&table(rows)),
            Block::Rule => body.push_str(
                r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="CCD1C9"/></w:pBdr></w:pPr></w:p>"#,
            ),
        }
        if !matches!(block, Block::Item { .. }) || numbered_item {
            in_numbered = numbered_item;
        }
    }
    let document = format!(
        r#"{HEAD}<w:document xmlns:w="{W}" xmlns:r="{DOC_REL}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1304" w:bottom="1440" w:left="1304" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut zip = Zip::new();
    zip.add(
        "[Content_Types].xml",
        types(&[
            (
                "/word/document.xml".into(),
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            ),
            (
                "/word/styles.xml".into(),
                "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml",
            ),
            (
                "/word/numbering.xml".into(),
                "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml",
            ),
        ])
        .as_bytes(),
    );
    zip.add(
        "_rels/.rels",
        root_rels(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
            "word/document.xml",
        )
        .as_bytes(),
    );
    zip.add("docProps/core.xml", core(title).as_bytes());
    zip.add(
        "word/_rels/document.xml.rels",
        rels(&[
            (
                "rId1".into(),
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles",
                "styles.xml".into(),
            ),
            (
                "rId2".into(),
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering",
                "numbering.xml".into(),
            ),
        ])
        .as_bytes(),
    );
    zip.add("word/document.xml", document.as_bytes());
    zip.add("word/styles.xml", word_styles().as_bytes());
    zip.add("word/numbering.xml", numbering(&numbers).as_bytes());
    zip.finish()
}

fn runs(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|s| {
            let bold = if s.bold { "<w:rPr><w:b/></w:rPr>" } else { "" };
            format!(
                r#"<w:r>{bold}<w:t xml:space="preserve">{}</w:t></w:r>"#,
                esc(&s.text)
            )
        })
        .collect()
}

fn table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let grid = 9298 / cols;
    let mut out = format!(
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="5000" w:type="pct"/><w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr><w:tblGrid>{}</w:tblGrid>"#,
        format!(r#"<w:gridCol w:w="{grid}"/>"#).repeat(cols)
    );
    for (r, row) in rows.iter().enumerate() {
        out.push_str("<w:tr>");
        if r == 0 {
            out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        for c in 0..cols {
            let text = row.get(c).map(String::as_str).unwrap_or("");
            let shade = if r == 0 {
                r#"<w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="EFF1EC"/></w:tcPr>"#
            } else {
                ""
            };
            out.push_str(&format!(
                "<w:tc>{shade}<w:p>{}</w:p></w:tc>",
                runs(&[Span {
                    text: text.into(),
                    bold: r == 0
                }])
            ));
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl><w:p/>");
    out
}

fn word_styles() -> String {
    let heading = |n: u8, size: u16, before: u16| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:uiPriority w:val="9"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{before}" w:after="120"/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:color w:val="161814"/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:style>"#,
            n - 1
        )
    };
    format!(
        r#"{HEAD}<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="Arial" w:cs="Arial"/><w:color w:val="161814"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="en-IN"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="288" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="18" w:space="6" w:color="44701C"/></w:pBdr><w:spacing w:after="360"/></w:pPr><w:rPr><w:b/><w:sz w:val="48"/><w:szCs w:val="48"/></w:rPr></w:style>{}{}{}<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:ind w:left="720"/><w:contextualSpacing/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="44701C"/></w:pBdr><w:ind w:left="360"/></w:pPr><w:rPr><w:i/><w:color w:val="5C6158"/></w:rPr></w:style><w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style><w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:pPr><w:spacing w:before="40" w:after="40" w:line="240" w:lineRule="auto"/></w:pPr><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="CCD1C9"/><w:left w:val="single" w:sz="4" w:space="0" w:color="CCD1C9"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="CCD1C9"/><w:right w:val="single" w:sz="4" w:space="0" w:color="CCD1C9"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="CCD1C9"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="CCD1C9"/></w:tblBorders></w:tblPr></w:style></w:styles>"#,
        heading(1, 32, 360),
        heading(2, 26, 280),
        heading(3, 23, 220)
    )
}

fn numbering(starts: &[u32]) -> String {
    let bullets = ["•", "◦", "▪"];
    let mut bullet = String::from(
        r#"<w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>"#,
    );
    let mut decimal = String::from(
        r#"<w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="hybridMultilevel"/>"#,
    );
    for lvl in 0..3u32 {
        let left = 720 * (lvl + 1);
        bullet.push_str(&format!(
            r#"<w:lvl w:ilvl="{lvl}"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="{}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr></w:lvl>"#,
            bullets[lvl as usize]
        ));
        let (fmt, text) = match lvl {
            0 => ("decimal", "%1."),
            1 => ("lowerLetter", "%2."),
            _ => ("lowerRoman", "%3."),
        };
        decimal.push_str(&format!(
            r#"<w:lvl w:ilvl="{lvl}"><w:start w:val="1"/><w:numFmt w:val="{fmt}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr></w:lvl>"#
        ));
    }
    bullet.push_str("</w:abstractNum>");
    decimal.push_str("</w:abstractNum>");
    let mut nums = String::from(r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    for (i, start) in starts.iter().enumerate() {
        nums.push_str(&format!(
            r#"<w:num w:numId="{}"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#,
            i + 2
        ));
    }
    format!(r#"{HEAD}<w:numbering xmlns:w="{W}">{bullet}{decimal}{nums}</w:numbering>"#)
}

// --- Slides ---------------------------------------------------------------------

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const SLIDE_W: i64 = 12_192_000;
const SLIDE_H: i64 = 6_858_000;
const EDGE: i64 = 731_520;

struct Look {
    bg: &'static str,
    ink: &'static str,
    soft: &'static str,
    accent: &'static str,
    /// The section slide's ground and its words.
    band: &'static str,
    band_ink: &'static str,
}

const LIGHT: Look = Look {
    bg: "F7F8F5",
    ink: "161814",
    soft: "5C6158",
    accent: "44701C",
    band: "44701C",
    band_ink: "F7F8F5",
};

const DARK: Look = Look {
    bg: "161814",
    ink: "EEF0EA",
    soft: "A3A89E",
    accent: "9FD36A",
    band: "9FD36A",
    band_ink: "161814",
};

pub(crate) fn pptx(title: &str, slides: &[Value], dark: bool) -> Vec<u8> {
    let look = if dark { &DARK } else { &LIGHT };
    let mut zip = Zip::new();
    let n = slides.len();
    let mut overrides: Vec<(String, &str)> = vec![
        (
            "/ppt/presentation.xml".into(),
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        ),
        (
            "/ppt/slideMasters/slideMaster1.xml".into(),
            "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml",
        ),
        (
            "/ppt/slideLayouts/slideLayout1.xml".into(),
            "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml",
        ),
        (
            "/ppt/theme/theme1.xml".into(),
            "application/vnd.openxmlformats-officedocument.theme+xml",
        ),
        (
            "/ppt/presProps.xml".into(),
            "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml",
        ),
        (
            "/ppt/viewProps.xml".into(),
            "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml",
        ),
        (
            "/ppt/tableStyles.xml".into(),
            "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml",
        ),
    ];
    for i in 1..=n {
        overrides.push((
            format!("/ppt/slides/slide{i}.xml"),
            "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
        ));
    }
    zip.add("[Content_Types].xml", types(&overrides).as_bytes());
    zip.add(
        "_rels/.rels",
        root_rels(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
            "ppt/presentation.xml",
        )
        .as_bytes(),
    );
    zip.add("docProps/core.xml", core(title).as_bytes());

    let mut pres_rels: Vec<(String, &str, String)> = vec![
        (
            "rId1".into(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster",
            "slideMasters/slideMaster1.xml".into(),
        ),
        (
            "rId2".into(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme",
            "theme/theme1.xml".into(),
        ),
        (
            "rId3".into(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps",
            "presProps.xml".into(),
        ),
        (
            "rId4".into(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps",
            "viewProps.xml".into(),
        ),
        (
            "rId5".into(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles",
            "tableStyles.xml".into(),
        ),
    ];
    let mut ids = String::new();
    for i in 1..=n {
        let rid = format!("rId{}", i + 5);
        ids.push_str(&format!(r#"<p:sldId id="{}" r:id="{rid}"/>"#, 255 + i));
        pres_rels.push((
            rid,
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide",
            format!("slides/slide{i}.xml"),
        ));
    }
    let ns = format!(r#"xmlns:a="{A}" xmlns:r="{DOC_REL}" xmlns:p="{P}""#);
    zip.add(
        "ppt/presentation.xml",
        format!(
            r#"{HEAD}<p:presentation {ns} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{SLIDE_W}" cy="{SLIDE_H}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
        )
        .as_bytes(),
    );
    zip.add(
        "ppt/_rels/presentation.xml.rels",
        rels(&pres_rels).as_bytes(),
    );
    zip.add(
        "ppt/presProps.xml",
        format!(r#"{HEAD}<p:presentationPr {ns}/>"#).as_bytes(),
    );
    zip.add(
        "ppt/viewProps.xml",
        format!(r#"{HEAD}<p:viewPr {ns}><p:gridSpacing cx="76200" cy="76200"/></p:viewPr>"#)
            .as_bytes(),
    );
    zip.add(
        "ppt/tableStyles.xml",
        format!(
            r#"{HEAD}<a:tblStyleLst xmlns:a="{A}" def="{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}"/>"#
        )
        .as_bytes(),
    );
    let tree = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
    zip.add(
        "ppt/slideMasters/slideMaster1.xml",
        format!(
            r#"{HEAD}<p:sldMaster {ns}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>{tree}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="4400"/></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr sz="2400"/></a:lvl1pPr></p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"/></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>"#
        )
        .as_bytes(),
    );
    zip.add(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        rels(&[
            (
                "rId1".into(),
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout",
                "../slideLayouts/slideLayout1.xml".into(),
            ),
            (
                "rId2".into(),
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme",
                "../theme/theme1.xml".into(),
            ),
        ])
        .as_bytes(),
    );
    zip.add(
        "ppt/slideLayouts/slideLayout1.xml",
        format!(
            r#"{HEAD}<p:sldLayout {ns} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{tree}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#
        )
        .as_bytes(),
    );
    zip.add(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        rels(&[(
            "rId1".into(),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster",
            "../slideMasters/slideMaster1.xml".into(),
        )])
        .as_bytes(),
    );
    zip.add("ppt/theme/theme1.xml", theme().as_bytes());
    for (i, slide) in slides.iter().enumerate() {
        let shapes = slide_shapes(slide, look);
        let bg = if slide["layout"].as_str() == Some("section") {
            look.band
        } else {
            look.bg
        };
        zip.add(
            &format!("ppt/slides/slide{}.xml", i + 1),
            format!(
                r#"{HEAD}<p:sld {ns}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="{bg}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{tree}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
            )
            .as_bytes(),
        );
        zip.add(
            &format!("ppt/slides/_rels/slide{}.xml.rels", i + 1),
            rels(&[(
                "rId1".into(),
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout",
                "../slideLayouts/slideLayout1.xml".into(),
            )])
            .as_bytes(),
        );
    }
    zip.finish()
}

fn theme() -> String {
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let line = r#"<a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#;
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    let font = r#"<a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    let colours = [
        ("dk1", "161814"),
        ("lt1", "FFFFFF"),
        ("dk2", "2B2E27"),
        ("lt2", "E9EBE6"),
        ("accent1", "44701C"),
        ("accent2", "9FD36A"),
        ("accent3", "C98B2B"),
        ("accent4", "B5553C"),
        ("accent5", "7A8073"),
        ("accent6", "D9A6A0"),
        ("hlink", "44701C"),
        ("folHlink", "5C6158"),
    ];
    let scheme: String = colours
        .iter()
        .map(|(k, v)| format!(r#"<a:{k}><a:srgbClr val="{v}"/></a:{k}>"#))
        .collect();
    format!(
        r#"{HEAD}<a:theme xmlns:a="{A}" name="RAIN"><a:themeElements><a:clrScheme name="RAIN">{scheme}</a:clrScheme><a:fontScheme name="RAIN"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="RAIN"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{line}{line}{line}</a:lnStyleLst><a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#
    )
}

/// One paragraph of a slide.
struct Para<'a> {
    text: &'a str,
    size: i64,
    color: &'a str,
    bold: bool,
    bullet: Option<u8>,
    align: &'a str,
    before: i64,
}

impl<'a> Para<'a> {
    fn new(text: &'a str, size: i64, color: &'a str) -> Self {
        Self {
            text,
            size,
            color,
            bold: false,
            bullet: None,
            align: "l",
            before: 0,
        }
    }
    fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
}

fn para_xml(p: &Para) -> String {
    let (indent, bullet) = match p.bullet {
        Some(depth) => (
            format!(
                r#" marL="{}" indent="-{}""#,
                342_900 + i64::from(depth) * 457_200,
                342_900
            ),
            format!(
                r#"<a:buClr><a:srgbClr val="{}"/></a:buClr><a:buFont typeface="Arial"/><a:buChar char="{}"/>"#,
                p.color,
                if depth == 0 { "•" } else { "–" }
            ),
        ),
        None => (String::new(), "<a:buNone/>".into()),
    };
    let before = if p.before > 0 {
        format!(
            r#"<a:spcBef><a:spcPts val="{}"/></a:spcBef>"#,
            p.before * 100
        )
    } else {
        String::new()
    };
    let mut runs = String::new();
    for span in inline(p.text) {
        let b = if span.bold || p.bold { r#" b="1""# } else { "" };
        runs.push_str(&format!(
            r#"<a:r><a:rPr lang="en-US" sz="{}"{b} dirty="0"><a:solidFill><a:srgbClr val="{}"/></a:solidFill><a:latin typeface="Arial"/><a:cs typeface="Arial"/></a:rPr><a:t>{}</a:t></a:r>"#,
            p.size * 100,
            p.color,
            esc(&span.text)
        ));
    }
    format!(
        r#"<a:p><a:pPr algn="{}"{indent}><a:lnSpc><a:spcPct val="108000"/></a:lnSpc>{before}{bullet}</a:pPr>{runs}<a:endParaRPr lang="en-US" sz="{}" dirty="0"/></a:p>"#,
        p.align,
        p.size * 100
    )
}

struct Shapes {
    xml: String,
    next: u32,
}

impl Shapes {
    fn text(&mut self, x: i64, y: i64, w: i64, h: i64, anchor: &str, paras: &[Para]) {
        let id = self.next;
        self.next += 1;
        let body: String = paras.iter().map(para_xml).collect();
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Text {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="{anchor}"><a:normAutofit/></a:bodyPr><a:lstStyle/>{body}</p:txBody></p:sp>"#
        ));
    }

    fn bar(&mut self, x: i64, y: i64, w: i64, h: i64, color: &str) {
        let id = self.next;
        self.next += 1;
        self.xml.push_str(&format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Bar {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#
        ));
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    x.as_str()
                        .map(str::to_owned)
                        .or_else(|| (!x.is_null()).then(|| x.to_string()))
                })
                .take(16)
                .collect()
        })
        .unwrap_or_default()
}

/// A letter size that lets the points fit their box.
fn fit(points: &[String], wide: bool) -> i64 {
    let chars: usize = points.iter().map(|p| p.chars().count()).sum();
    let lines = points.len();
    let room = if wide { 1.0 } else { 0.5 };
    let chars = (chars as f64 / room) as usize;
    let lines = if wide { lines } else { lines + lines / 2 };
    match (lines, chars) {
        (0..=4, 0..=220) => 28,
        (0..=6, 0..=420) => 24,
        (0..=8, 0..=650) => 20,
        (0..=11, 0..=900) => 18,
        _ => 15,
    }
}

fn points_paras<'a>(points: &'a [String], size: i64, look: &'a Look) -> Vec<Para<'a>> {
    points
        .iter()
        .map(|p| {
            let depth = u8::from(p.starts_with("  ") || p.starts_with('\t'));
            let text = p.trim_start();
            let text = text
                .strip_prefix("- ")
                .or_else(|| text.strip_prefix("• "))
                .unwrap_or(text);
            Para {
                bullet: Some(depth),
                before: size * 2 / 5,
                color: if depth == 0 { look.ink } else { look.soft },
                size: if depth == 0 { size } else { size - 2 },
                ..Para::new(text, size, look.ink)
            }
        })
        .collect()
}

fn slide_shapes(slide: &Value, look: &Look) -> String {
    let mut s = Shapes {
        xml: String::new(),
        next: 2,
    };
    let title = slide["title"].as_str().unwrap_or_default();
    let subtitle = slide["subtitle"].as_str().unwrap_or_default();
    let width = SLIDE_W - 2 * EDGE;
    let layout = slide["layout"].as_str().unwrap_or("points");
    match layout {
        "title" => {
            s.bar(EDGE, 2_103_120, 1_097_280, 91_440, look.accent);
            let size = if title.chars().count() > 40 { 44 } else { 54 };
            s.text(
                EDGE,
                2_377_440,
                width,
                1_828_800,
                "t",
                &[Para::new(title, size, look.ink).bold()],
            );
            if !subtitle.is_empty() {
                s.text(
                    EDGE,
                    4_389_120,
                    width,
                    1_097_280,
                    "t",
                    &[Para::new(subtitle, 24, look.soft)],
                );
            }
        }
        "section" => {
            s.text(
                EDGE,
                2_286_000,
                width,
                1_554_480,
                "b",
                &[Para::new(title, 48, look.band_ink).bold()],
            );
            if !subtitle.is_empty() {
                s.text(
                    EDGE,
                    4_023_360,
                    width,
                    1_005_840,
                    "t",
                    &[Para::new(subtitle, 22, look.band_ink)],
                );
            }
        }
        "quote" => {
            s.text(
                EDGE,
                1_005_840,
                1_828_800,
                1_371_600,
                "t",
                &[Para::new("“", 120, look.accent).bold()],
            );
            let quote = if title.is_empty() {
                strings(&slide["points"]).join(" ")
            } else {
                title.to_owned()
            };
            let size = if quote.chars().count() > 160 { 26 } else { 34 };
            s.text(
                EDGE,
                2_103_120,
                width,
                2_651_760,
                "t",
                &[Para::new(&quote, size, look.ink)],
            );
            if !subtitle.is_empty() {
                s.text(
                    EDGE,
                    5_029_200,
                    width,
                    640_080,
                    "t",
                    &[Para::new(subtitle, 20, look.soft)],
                );
            }
        }
        "big_number" => {
            if !title.is_empty() {
                s.text(
                    EDGE,
                    822_960,
                    width,
                    731_520,
                    "t",
                    &[Para::new(title, 22, look.soft)],
                );
            }
            let number = slide["number"].as_str().unwrap_or_default();
            s.text(
                EDGE,
                1_645_920,
                width,
                2_560_320,
                "ctr",
                &[Para::new(number, 138, look.accent).bold()],
            );
            let caption = if subtitle.is_empty() {
                strings(&slide["points"]).join(" ")
            } else {
                subtitle.to_owned()
            };
            s.text(
                EDGE,
                4_389_120,
                width,
                1_371_600,
                "t",
                &[Para::new(&caption, 28, look.ink)],
            );
        }
        _ => {
            if !title.is_empty() {
                s.text(
                    EDGE,
                    548_640,
                    width,
                    1_005_840,
                    "b",
                    &[Para::new(title, 36, look.ink).bold()],
                );
                s.bar(EDGE, 1_691_640, 640_080, 54_864, look.accent);
            }
            let top = 2_011_680;
            let height = SLIDE_H - top - 548_640;
            let left = strings(&slide["points"]);
            if layout == "two_columns" {
                let right = strings(&slide["right"]);
                let gap = 548_640;
                let half = (width - gap) / 2;
                let size = fit(&left, false).min(fit(&right, false));
                s.text(
                    EDGE,
                    top,
                    half,
                    height,
                    "t",
                    &points_paras(&left, size, look),
                );
                s.text(
                    EDGE + half + gap,
                    top,
                    half,
                    height,
                    "t",
                    &points_paras(&right, size, look),
                );
            } else if !left.is_empty() {
                let size = fit(&left, true);
                s.text(
                    EDGE,
                    top,
                    width,
                    height,
                    "t",
                    &points_paras(&left, size, look),
                );
            } else if !subtitle.is_empty() {
                s.text(
                    EDGE,
                    top,
                    width,
                    height,
                    "t",
                    &[Para::new(subtitle, 24, look.soft)],
                );
            }
        }
    }
    s.xml
}

// --- Sheets ---------------------------------------------------------------------

const S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

pub(crate) fn xlsx(sheets: &[super::Sheet]) -> Vec<u8> {
    let mut zip = Zip::new();
    let mut overrides: Vec<(String, &str)> = vec![
        (
            "/xl/workbook.xml".into(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        ),
        (
            "/xl/styles.xml".into(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml",
        ),
    ];
    for i in 1..=sheets.len() {
        overrides.push((
            format!("/xl/worksheets/sheet{i}.xml"),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
        ));
    }
    zip.add("[Content_Types].xml", types(&overrides).as_bytes());
    zip.add(
        "_rels/.rels",
        root_rels(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
            "xl/workbook.xml",
        )
        .as_bytes(),
    );
    zip.add(
        "docProps/core.xml",
        core(sheets.first().map(|s| s.0.as_str()).unwrap_or("Sheet")).as_bytes(),
    );
    let mut list = String::new();
    let mut book_rels: Vec<(String, &str, String)> = Vec::new();
    for (i, (name, _)) in sheets.iter().enumerate() {
        list.push_str(&format!(
            r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
            esc(name),
            i + 1,
            i + 1
        ));
        book_rels.push((
            format!("rId{}", i + 1),
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet",
            format!("worksheets/sheet{}.xml", i + 1),
        ));
    }
    book_rels.push((
        format!("rId{}", sheets.len() + 1),
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles",
        "styles.xml".into(),
    ));
    zip.add(
        "xl/workbook.xml",
        format!(
            r#"{HEAD}<workbook xmlns="{S}" xmlns:r="{DOC_REL}"><sheets>{list}</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>"#
        )
        .as_bytes(),
    );
    zip.add("xl/_rels/workbook.xml.rels", rels(&book_rels).as_bytes());
    zip.add(
        "xl/styles.xml",
        format!(
            r#"{HEAD}<styleSheet xmlns="{S}"><fonts count="2"><font><sz val="11"/><name val="Arial"/></font><font><b/><sz val="11"/><name val="Arial"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFE8F5D8"/><bgColor indexed="64"/></patternFill></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#
        )
        .as_bytes(),
    );
    for (i, (_, rows)) in sheets.iter().enumerate() {
        zip.add(
            &format!("xl/worksheets/sheet{}.xml", i + 1),
            sheet(rows).as_bytes(),
        );
    }
    zip.finish()
}

fn column(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

fn sheet(rows: &[Vec<Cell>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![8usize; cols];
    for row in rows.iter().take(500) {
        for (c, cell) in row.iter().enumerate() {
            let len = match cell {
                Cell::Text(t) => t.chars().count(),
                Cell::Number(n) => number(*n).len(),
                Cell::Formula(_) => 10,
                Cell::Empty => 0,
            };
            widths[c] = widths[c].max(len.min(60) + 2);
        }
    }
    let mut out = format!(r#"{HEAD}<worksheet xmlns="{S}" xmlns:r="{DOC_REL}">"#);
    if rows.len() > 1 {
        out.push_str(r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#);
    }
    out.push_str(r#"<sheetFormatPr defaultRowHeight="15"/>"#);
    if cols > 0 {
        out.push_str("<cols>");
        for (c, w) in widths.iter().enumerate() {
            out.push_str(&format!(
                r#"<col min="{n}" max="{n}" width="{w}" customWidth="1"/>"#,
                n = c + 1
            ));
        }
        out.push_str("</cols>");
    }
    out.push_str("<sheetData>");
    for (r, row) in rows.iter().enumerate() {
        out.push_str(&format!(r#"<row r="{}">"#, r + 1));
        let style = if r == 0 && rows.len() > 1 {
            r#" s="1""#
        } else {
            ""
        };
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}{}", column(c), r + 1);
            match cell {
                Cell::Text(t) => out.push_str(&format!(
                    r#"<c r="{at}" t="inlineStr"{style}><is><t xml:space="preserve">{}</t></is></c>"#,
                    esc(t)
                )),
                Cell::Number(n) => out.push_str(&format!(r#"<c r="{at}"{style}><v>{}</v></c>"#, number(*n))),
                Cell::Formula(f) => out.push_str(&format!(r#"<c r="{at}"{style}><f>{}</f></c>"#, esc(f))),
                Cell::Empty => {}
            }
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData></worksheet>");
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn columns() {
        assert_eq!(super::column(0), "A");
        assert_eq!(super::column(25), "Z");
        assert_eq!(super::column(26), "AA");
        assert_eq!(super::column(701), "ZZ");
        assert_eq!(super::column(702), "AAA");
    }
}
