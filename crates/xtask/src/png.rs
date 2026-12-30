//! A PNG writer for square RGBA images, with no package behind it.
//!
//! The pixels are stored without compression, so the same pixels always give
//! the same bytes and any PNG reader opens the file.

/// The largest block of stored data that deflate allows.
const STORED_BLOCK: usize = 65_535;

/// The PNG file of a `side` × `side` image given as rows of RGBA from the top.
pub fn encode(side: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    assert_eq!(pixels.len(), (side * side) as usize, "a square image");
    let mut raw = Vec::with_capacity(pixels.len() * 4 + side as usize);
    for row in pixels.chunks(side as usize) {
        // Filter type 0: the row as it is.
        raw.push(0);
        raw.extend(row.iter().flatten());
    }

    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&side.to_be_bytes());
    // 8 bits a channel, RGBA, deflate, no interlace.
    header.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// `data` as a zlib stream of stored deflate blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(STORED_BLOCK).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        let last = u8::from(blocks.peek().is_none());
        let length = block.len() as u16;
        out.push(last);
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

/// Reads back a file written by `encode`: its side and its pixels. Checks
/// every length and checksum on the way.
#[cfg(test)]
pub fn decode(file: &[u8]) -> (u32, Vec<[u8; 4]>) {
    assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n", "the PNG signature");
    let mut at = 8;
    let mut side = 0;
    let mut stream = Vec::new();
    while at < file.len() {
        let length = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let kind = &file[at + 4..at + 8];
        let data = &file[at + 8..at + 8 + length];
        let crc = u32::from_be_bytes(file[at + 8 + length..at + 12 + length].try_into().unwrap());
        assert_eq!(crc, crc32(&file[at + 4..at + 8 + length]), "chunk checksum");
        match kind {
            b"IHDR" => {
                side = u32::from_be_bytes(data[..4].try_into().unwrap());
                assert_eq!(&data[4..8], &side.to_be_bytes(), "square");
                assert_eq!(&data[8..], &[8, 6, 0, 0, 0], "8-bit RGBA");
            }
            b"IDAT" => stream.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    assert_eq!(&stream[..2], &[0x78, 0x01], "zlib header");
    let mut raw = Vec::new();
    let mut at = 2;
    loop {
        let last = stream[at] & 1 == 1;
        assert_eq!(stream[at] >> 1, 0, "stored blocks only");
        let length = u16::from_le_bytes([stream[at + 1], stream[at + 2]]);
        let check = u16::from_le_bytes([stream[at + 3], stream[at + 4]]);
        assert_eq!(length, !check);
        raw.extend_from_slice(&stream[at + 5..at + 5 + usize::from(length)]);
        at += 5 + usize::from(length);
        if last {
            break;
        }
    }
    let adler = u32::from_be_bytes(stream[at..at + 4].try_into().unwrap());
    assert_eq!(adler, adler32(&raw), "zlib checksum");
    let row = 1 + 4 * side as usize;
    assert_eq!(raw.len(), row * side as usize);
    let pixels = raw
        .chunks(row)
        .flat_map(|line| {
            assert_eq!(line[0], 0, "filter type 0");
            line[1..].chunks(4).map(|p| [p[0], p[1], p[2], p[3]])
        })
        .collect();
    (side, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksums_match_their_published_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        // Large enough for several stored blocks.
        let side = 200;
        let pixels: Vec<[u8; 4]> = (0..side * side)
            .map(|i| [(i % 251) as u8, (i % 7) as u8, (i / 200) as u8, 255])
            .collect();
        let file = encode(side, &pixels);
        assert_eq!(decode(&file), (side, pixels));
    }
}
