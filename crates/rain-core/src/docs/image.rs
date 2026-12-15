//! `make_image`: a PNG drawn from SVG the model writes, rendered on the
//! phone. Charts, cards, diagrams, simple pictures, labels with text.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use resvg::{tiny_skia, usvg};

use rain_llm::Tool;
use serde_json::{Value, json};

use super::{Done, store};

pub(crate) const MAKE_IMAGE: &str = "make_image";

/// Longest SVG taken for one picture.
const MAX_SVG: usize = 400_000;
/// The longest side of a picture, in pixels.
const MAX_SIDE: u32 = 4096;

pub(crate) fn tool() -> Tool {
    Tool {
        name: MAKE_IMAGE.into(),
        description: "Make a picture for the person as a PNG file on their phone: a chart, a \
                      card, a poster, a diagram, a label, an icon or a simple illustration. \
                      Write it as SVG with a viewBox; text, shapes, gradients and paths all \
                      work. The PNG is attached to your reply, where they can see, open and \
                      share it. Only say a picture is made or attached after this tool \
                      returns it."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "description": "The file name, without .png" },
                "svg": { "type": "string", "description": "The whole picture as SVG markup" },
                "width": { "type": "integer", "description": "Width in pixels; the SVG's own size if left out" }
            },
            "required": ["title", "svg"]
        }),
    }
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        // Android keeps its fonts here; fontdb doesn't look there itself.
        db.load_fonts_dir("/system/fonts");
        db.load_fonts_dir("/product/fonts");
        db.set_sans_serif_family("Roboto");
        Arc::new(db)
    })
    .clone()
}

/// Runs `make_image`.
pub(crate) fn make(input: &Value, dir: &Path) -> Result<Done, String> {
    let title = input["title"].as_str().map(str::trim).unwrap_or_default();
    let title = if title.is_empty() { "Picture" } else { title };
    let title = title.trim_end_matches(".png");
    let svg = input["svg"].as_str().unwrap_or_default().trim();
    if svg.is_empty() {
        return Err("Give the picture as SVG in `svg`.".into());
    }
    if svg.len() > MAX_SVG {
        return Err(format!(
            "The SVG is too long; keep it under {MAX_SVG} characters."
        ));
    }
    let png = render(svg, input["width"].as_u64())?;
    let file = store(dir, title, "png", "image/png", &png)?;
    let text = format!(
        "Made {} and attached it to your reply. Tell the person it's there.",
        file.name
    );
    Ok(Done {
        text,
        file: Some(file),
    })
}

pub(crate) fn render(svg: &str, width: Option<u64>) -> Result<Vec<u8>, String> {
    let options = usvg::Options {
        fontdb: fonts(),
        // Pictures are drawn from what's written, never from files or the web.
        resources_dir: None,
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &options)
        .map_err(|e| format!("That SVG couldn't be read ({e}). Fix it and try again."))?;
    let size = tree.size();
    let (w0, h0) = (size.width().max(1.0), size.height().max(1.0));
    let want = width
        .map(|w| w.clamp(16, u64::from(MAX_SIDE)) as f32)
        .unwrap_or(w0.max(512.0_f32.min(w0 * 2.0)));
    let mut scale = want / w0;
    if (h0 * scale) > MAX_SIDE as f32 {
        scale = MAX_SIDE as f32 / h0;
    }
    let (w, h) = (
        ((w0 * scale).round() as u32).clamp(1, MAX_SIDE),
        ((h0 * scale).round() as u32).clamp(1, MAX_SIDE),
    );
    let mut pixmap =
        tiny_skia::Pixmap::new(w, h).ok_or_else(|| "That picture is too large.".to_string())?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|e| format!("Couldn't save the picture: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_svg_to_a_png() {
        let dir = std::env::temp_dir().join(format!("rain-image-{}", std::process::id()));
        let input = json!({
            "title": "Test card",
            "svg": "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 240 120'>\
                    <rect width='240' height='120' fill='#9fd36a'/>\
                    <text x='20' y='70' font-size='28'>RAIN test</text></svg>"
        });
        let done = make(&input, &dir).expect("made");
        let file = done.file.expect("file");
        assert_eq!(file.name, "Test card.png");
        assert_eq!(file.mime, "image/png");
        let bytes = std::fs::read(&file.path).expect("read");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert!(make(&json!({"title": "x", "svg": "<nope"}), &dir).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
