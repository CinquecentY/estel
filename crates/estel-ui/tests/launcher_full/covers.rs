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
    assert!(shows(cx, &win, ("launcher-cover", 0usize)));
    println!(
        "200 entries, 200 covers: window open, list read, the covers in view \
         decoded and drawn {opened:?}; a frame after: median {:?}, slowest {:?}",
        frames[10], frames[19]
    );
}

/// The entries whose covers the launcher holds now, in list order.
fn held(cx: &mut TestAppContext, win: &Win, folders: &[PathBuf]) -> Vec<usize> {
    win.view.read_with(cx, |main, _| {
        let covers = &main.launcher_recents().covers;
        (0..folders.len())
            .filter(|&at| covers.image(&folders[at]).is_some())
            .collect()
    })
}

/// The entries drawn inside the list's visible part.
fn in_view(cx: &mut TestAppContext, win: &Win, count: usize) -> Vec<usize> {
    let list = bounds(cx, win, "launcher-recents");
    (0..count)
        .filter(|&at| {
            let tile = bounds(cx, win, entry(at));
            tile.bottom() > list.top() && tile.top() < list.bottom()
        })
        .collect()
}

#[gpui_kit::test]
async fn only_the_covers_in_and_near_the_view_are_held(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let pictures = tempfile::tempdir().unwrap();
    let source = pictures.path().join("cover.png");
    picture(&source, 40, 60);
    let folders: Vec<PathBuf> = (0..200)
        .map(|at| {
            let folder = places.project(&format!("P{at:03}"), &format!("Project {at}"));
            estel_io::cover::set(&folder, &source).unwrap();
            folder
        })
        .collect();
    let entries: Vec<(&Path, &str, Option<u64>)> = folders
        .iter()
        .map(|folder| (folder.as_path(), "Story", Some(1_000)))
        .collect();
    places.list(&entries);
    let win = launcher(cx, &places).await;
    VisualTestContext::from_window(win.handle, cx)
        .simulate_resize(gpui_kit::size(gpui_kit::px(1024.0), gpui_kit::px(680.0)));
    settle(cx, &win);
    settle(cx, &win);
    focus_entry(cx, &win, 0);
    for (keys, first, last) in [("", 0, 199), ("end", 199, 0), ("home", 0, 199)] {
        if !keys.is_empty() {
            press(cx, &win, keys);
        }
        settle(cx, &win);
        settle(cx, &win);
        let (held, seen) = (held(cx, &win, &folders), in_view(cx, &win, 200));
        assert!(!seen.is_empty(), "{keys}: some tiles are in view");
        for at in &seen {
            assert!(held.contains(at), "{keys}: {at} is in view: {held:?}");
            assert!(shows(cx, &win, ("launcher-cover", *at)), "{keys}: {at}");
        }
        assert!(held.contains(&first), "{keys}: {first} is held");
        assert!(!held.contains(&last), "{keys}: {last} is let go: {held:?}");
        assert!(
            held.len() < 200 / 2,
            "{keys}: {} of 200 covers held",
            held.len()
        );
        assert_eq!(
            held.last().map(|end| end + 1 - held[0]),
            Some(held.len()),
            "{keys}: the held covers are one run: {held:?}"
        );
    }
}

#[gpui_kit::test]
async fn a_project_opened_from_the_launcher_lets_its_covers_go(cx: &mut TestAppContext) {
    let places = Places::new().showing(View::Tiles);
    let pictures = tempfile::tempdir().unwrap();
    let source = pictures.path().join("cover.png");
    picture(&source, 40, 60);
    let a = places.project("A", "Alpha");
    estel_io::cover::set(&a, &source).unwrap();
    places.list(&[(&a, "Alpha", None)]);
    let win = launcher(cx, &places).await;
    settle(cx, &win);
    assert!(shows(cx, &win, ("launcher-cover", 0usize)));
    click(cx, &win, entry(0));
    settle(cx, &win);
    assert!(!shows(cx, &win, "launcher-column"), "Alpha opened");
    assert_eq!(
        held(cx, &win, std::slice::from_ref(&a)),
        Vec::<usize>::new()
    );
}
