//! Reads a ZIP file's entries: stored or deflated, the kinds phones and
//! computers make. Sizes are capped so a small file can't unpack into a
//! huge one, and names that would leave the folder are dropped.

use std::io::Read;

/// Most bytes all entries may unpack to.
const MAX_TOTAL: usize = 40 * 1024 * 1024;
/// Most entries read.
const MAX_ENTRIES: usize = 400;

/// One file inside the ZIP: its path with forward slashes, and its bytes.
#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) bytes: Vec<u8>,
}

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// A safe relative path, or None for folders and names that climb out.
pub(crate) fn safe_name(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.ends_with('/') || name.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = name
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() || parts.iter().any(|p| *p == ".." || p.contains(':')) {
        return None;
    }
    // Mac archives add a shadow folder of metadata.
    if parts[0] == "__MACOSX" || parts.iter().any(|p| p.starts_with("._")) {
        return None;
    }
    Some(parts.join("/"))
}

/// Every file in the ZIP, or why it couldn't be read.
pub(crate) fn entries(zip: &[u8]) -> Result<Vec<Entry>, String> {
    // The end record sits in the last 64 KB.
    let low = zip.len().saturating_sub(22 + 65_535);
    let end = (low..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or("That isn't a ZIP file.")?;
    let count = u16_at(zip, end + 10).ok_or("The ZIP is damaged.")?;
    let mut at = u32_at(zip, end + 16).ok_or("The ZIP is damaged.")?;
    let mut out = Vec::new();
    let mut total = 0usize;
    for _ in 0..count.min(MAX_ENTRIES) {
        if !zip
            .get(at..)
            .is_some_and(|b| b.starts_with(&[0x50, 0x4b, 0x01, 0x02]))
        {
            return Err("The ZIP is damaged.".into());
        }
        let method = u16_at(zip, at + 10).ok_or("The ZIP is damaged.")?;
        let packed = u32_at(zip, at + 20).ok_or("The ZIP is damaged.")?;
        let size = u32_at(zip, at + 24).ok_or("The ZIP is damaged.")?;
        let name_len = u16_at(zip, at + 28).ok_or("The ZIP is damaged.")?;
        let extra = u16_at(zip, at + 30).ok_or("The ZIP is damaged.")?;
        let comment = u16_at(zip, at + 32).ok_or("The ZIP is damaged.")?;
        let local = u32_at(zip, at + 42).ok_or("The ZIP is damaged.")?;
        let raw_name = zip
            .get(at + 46..at + 46 + name_len)
            .ok_or("The ZIP is damaged.")?;
        let name = String::from_utf8_lossy(raw_name).into_owned();
        at += 46 + name_len + extra + comment;
        let Some(name) = safe_name(&name) else {
            continue;
        };
        total += size;
        if total > MAX_TOTAL {
            return Err("The ZIP holds more than RAIN takes (40 MB unpacked).".into());
        }
        let head = zip.get(local..local + 30).ok_or("The ZIP is damaged.")?;
        let start = local + 30 + u16_at(head, 26).unwrap_or(0) + u16_at(head, 28).unwrap_or(0);
        let data = zip
            .get(start..start + packed)
            .ok_or("The ZIP is damaged.")?;
        let bytes = match method {
            0 => data.to_vec(),
            8 => {
                let mut bytes = Vec::with_capacity(size.min(MAX_TOTAL));
                flate2::read::DeflateDecoder::new(data)
                    .take(size as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| "The ZIP is damaged.".to_owned())?;
                bytes
            }
            _ => continue,
        };
        out.push(Entry { name, bytes });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_climb_out_are_dropped() {
        assert_eq!(safe_name("a/b.txt").as_deref(), Some("a/b.txt"));
        assert_eq!(safe_name("./a//b.txt").as_deref(), Some("a/b.txt"));
        assert!(safe_name("../x").is_none());
        assert!(safe_name("/etc/passwd").is_none());
        assert!(safe_name("a/../../x").is_none());
        assert!(safe_name("folder/").is_none());
        assert!(safe_name("__MACOSX/a").is_none());
        assert!(safe_name("C:/x").is_none());
    }

    #[test]
    fn reads_what_rains_own_zip_writes() {
        let mut z = crate::docs::zip::Zip::new();
        z.add("skill/SKILL.md", b"---\nname: Trip\n---\nSteps");
        z.add("skill/data.csv", b"a,b\n1,2");
        let bytes = z.finish();
        let list = entries(&bytes).expect("zip");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "skill/SKILL.md");
        assert_eq!(list[1].bytes, b"a,b\n1,2");
    }
}
