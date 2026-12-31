//! Set Cover…: the picture asked for, written under the project's
//! `assets`, shown on its tile, and a picture that cannot be one refused
//! with its toast.

use super::*;

/// A grey PNG picture of `width` × `height` at `path`, its pixels stored
/// without compression.
fn picture(path: &Path, width: u32, height: u32) {
    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend(kind);
        out.extend(data);
        let sum = crc(&out[start..]);
        out.extend(sum.to_be_bytes());
    }
    let mut raw = Vec::new();
    for _ in 0..height {
        raw.push(0u8);
        raw.extend(std::iter::repeat_n(200u8, (width * 3) as usize));
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (at, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(at + 1 == blocks.len()));
        let len = block.len() as u16;
        zlib.extend(len.to_le_bytes());
        zlib.extend((!len).to_le_bytes());
        zlib.extend(*block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend(((b << 16) | a).to_be_bytes());
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    std::fs::write(path, png).unwrap();
}

fn set_cover(cx: &mut TestAppContext, win: &Win, chosen: PathBuf) {
    right_click(cx, win, entry(0));
    choose(cx, win, "Set Cover…");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    cx.run_until_parked();
    settle(cx, win);
}

#[gpui_kit::test]
async fn a_chosen_picture_becomes_the_tile_s_cover_and_stays_after_the_original_goes(
    cx: &mut TestAppContext,
) {
    let places = Places::new().showing(View::Tiles);
    let a = places.project("A", "Alpha");
    places.list(&[(&a, "Alpha", None)]);
    let pictures = tempfile::tempdir().unwrap();
    let original = pictures.path().join("cover picture.png");
    picture(&original, 300, 450);
    let win = launcher(cx, &places).await;
    assert!(shows(cx, &win, ("launcher-placeholder", 0usize)));
    set_cover(cx, &win, original.clone());
    assert!(a.join("assets").join("cover.jpg").is_file());
    assert!(shows(cx, &win, ("launcher-cover", 0usize)));
    std::fs::remove_file(&original).unwrap();
    let _ = cx.update_window(win.handle, |_, window, _| window.remove_window());
    let win = launcher(cx, &places).await;
    settle(cx, &win);
    assert!(shows(cx, &win, ("launcher-cover", 0usize)));
}

#[gpui_kit::test]
async fn a_file_that_is_no_picture_is_refused_with_its_toast(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let a = places.project("A", "Alpha");
    places.list(&[(&a, "Alpha", None)]);
    let pictures = tempfile::tempdir().unwrap();
    let text_file = pictures.path().join("notes.png");
    std::fs::write(&text_file, "not a picture").unwrap();
    let win = launcher(cx, &places).await;
    set_cover(cx, &win, text_file);
    assert!(!a.join("assets").join("cover.jpg").exists());
    assert_eq!(
        toast(cx, &win).as_deref(),
        Some("Couldn’t set the cover. Choose a PNG, JPEG or WebP picture.")
    );
    assert!(shows(cx, &win, ("launcher-placeholder", 0usize)));
}

#[gpui_kit::test]
#[ignore = "measures speed with 200 projects; run by hand"]
async fn two_hundred_entries_with_covers_draw_and_decode_in_time(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let pictures = tempfile::tempdir().unwrap();
    let source = pictures.path().join("cover.png");
    picture(&source, 480, 720);
    let mut folders = Vec::new();
    for at in 0..200 {
        let folder = places.project(&format!("P{at:03}"), &format!("Project {at}"));
        estel_io::cover::set(&folder, &source).unwrap();
        folders.push(folder);
    }
    let titles: Vec<String> = (0..200).map(|at| format!("Project {at}")).collect();
    let entries: Vec<(&Path, &str, Option<u64>)> = folders
        .iter()
        .zip(&titles)
        .map(|(folder, title)| (folder.as_path(), title.as_str(), Some(64_280)))
        .collect();
    places.list(&entries);
    let began = std::time::Instant::now();
    let win = launcher(cx, &places).await;
    let opened = began.elapsed();
    let mut frames = Vec::new();
    for _ in 0..20 {
        let began = std::time::Instant::now();
        draw(cx, &win);
        frames.push(began.elapsed());
    }
    frames.sort();
    assert!(shows(cx, &win, ("launcher-cover", 199usize)));
    println!(
        "200 entries, 200 covers: window open, list read, every cover decoded \
         and drawn {opened:?}; a frame after: median {:?}, slowest {:?}",
        frames[10], frames[19]
    );
}
