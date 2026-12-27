//! Cutting the HTML out of what a program puts on the clipboard.
//!
//! Windows programs wrap the HTML in a small header whose byte offsets say
//! where the copied part starts and ends; Linux programs usually put the bare
//! HTML, sometimes as UTF-16. The clipboard crate can slice by a bad offset
//! and panic, so the bytes are read here, with every offset checked before it
//! is used. Nothing in this module panics, whatever the bytes are.

/// Clipboard HTML larger than this is not read; the plain text is pasted.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;

const START_FRAGMENT: &str = "<!--StartFragment-->";
const END_FRAGMENT: &str = "<!--EndFragment-->";

/// The HTML to read from the bytes of a clipboard flavour, or none when the
/// plain text should be used instead.
pub fn fragment(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let text = decode(bytes)?;
    let header = Header::read(&text);
    let found = between_markers(&text)
        .or_else(|| from_offsets(&text, &header, header.fragment))
        .or_else(|| from_offsets(&text, &header, header.html))
        .or_else(|| (!header.present).then_some(text.as_str()))?;
    found
        .chars()
        .any(|c| !c.is_whitespace())
        .then(|| found.to_owned())
}

/// UTF-16 when the bytes start with a byte order mark, else UTF-8; trailing
/// NUL characters are not part of the text.
fn decode(bytes: &[u8]) -> Option<String> {
    let mut text = match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes)?,
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes)?,
        _ => String::from_utf8(bytes.to_vec()).ok()?,
    };
    while text.ends_with('\0') {
        text.pop();
    }
    // A NUL inside the text is how UTF-16 without a mark looks when read as
    // UTF-8: not HTML.
    (!text.contains('\0')).then_some(text)
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
    String::from_utf16(&units).ok()
}

/// The numbers of the header lines the program knows.
struct Header {
    present: bool,
    /// The byte length of the header lines; no offset may point inside them.
    len: usize,
    html: Option<(usize, usize)>,
    fragment: Option<(usize, usize)>,
}

impl Header {
    fn read(text: &str) -> Self {
        let mut found: [Option<usize>; 4] = [None; 4];
        let mut present = false;
        let mut len = 0;
        for raw in text.split_inclusive('\n') {
            let line = raw.trim_end_matches(['\r', '\n']);
            let Some((name, value)) = line.split_once(':') else {
                break;
            };
            let slot = match name {
                "StartHTML" => 0,
                "EndHTML" => 1,
                "StartFragment" => 2,
                "EndFragment" => 3,
                "Version" | "SourceURL" => {
                    present = true;
                    len += raw.len();
                    continue;
                }
                _ => break,
            };
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                break;
            }
            present = true;
            len += raw.len();
            found[slot] = value.parse().ok();
        }
        let pair = |a: Option<usize>, b: Option<usize>| Some((a?, b?));
        Self {
            present,
            len,
            html: pair(found[0], found[1]),
            fragment: pair(found[2], found[3]),
        }
    }
}

/// The text between two byte offsets, when both are inside the text, on
/// character boundaries and in order, and the start is after the header.
fn from_offsets<'a>(
    text: &'a str,
    header: &Header,
    range: Option<(usize, usize)>,
) -> Option<&'a str> {
    let (start, end) = range?;
    if start < header.len {
        return None;
    }
    text.get(start..end)
}

fn between_markers(text: &str) -> Option<&str> {
    let start = text.find(START_FRAGMENT)? + START_FRAGMENT.len();
    let end = start + text.get(start..)?.find(END_FRAGMENT)?;
    text.get(start..end)
}
