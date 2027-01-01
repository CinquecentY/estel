use std::cell::RefCell;
use std::path::{Path, PathBuf};

use image::{ImageFormat, RgbImage};

use super::*;
use crate::fs::link_for_test;

fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let pixels = RgbImage::from_fn(width, height, |x, y| image::Rgb([x as u8, y as u8, 90]));
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(pixels)
        .write_to(&mut out, format)
        .unwrap();
    out.into_inner()
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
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

/// A small PNG whose header claims `width` × `height`.
fn png_claiming(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = picture(1, 1, ImageFormat::Png);
    // The header chunk follows the 8-byte signature: length, "IHDR", data.
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    bytes
}

/// Where a test's project is stored, and how the way to its cover is made.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Plain,
    LinkedAssets,
    LinkedCover,
    DotDot,
    Gone,
}

const WAYS: [Way; 5] = [
    Way::Plain,
    Way::LinkedAssets,
    Way::LinkedCover,
    Way::DotDot,
    Way::Gone,
];

struct Setup {
    _root: tempfile::TempDir,
    /// The project path as the list keeps it.
    project: PathBuf,
    /// The real cover the operation may reach, when there is one.
    real: Option<PathBuf>,
    outside: PathBuf,
    old: Vec<u8>,
}

const OUTSIDE: &[u8] = b"not the project's";

fn setup(way: Way) -> Setup {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("elsewhere");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join(NAME), OUTSIDE).unwrap();
    let real_project = root.path().join("Iron & Rust");
    std::fs::create_dir(&real_project).unwrap();
    let old = picture(40, 60, ImageFormat::Jpeg);
    let assets = real_project.join(FOLDER);
    match way {
        Way::LinkedAssets => link_for_test(&assets, &outside),
        Way::LinkedCover => {
            std::fs::create_dir(&assets).unwrap();
            link_for_test(&assets.join(NAME), &outside);
        }
        Way::Plain | Way::DotDot | Way::Gone => {
            std::fs::create_dir(&assets).unwrap();
            std::fs::write(assets.join(NAME), &old).unwrap();
        }
    }
    let project = match way {
        Way::DotDot => {
            std::fs::create_dir(root.path().join("x")).unwrap();
            root.path().join("x").join("..").join("Iron & Rust")
        }
        Way::Gone => root.path().join("Moved Away"),
        _ => real_project.clone(),
    };
    let real = matches!(way, Way::Plain | Way::DotDot).then(|| assets.join(NAME));
    Setup {
        _root: root,
        project,
        real,
        outside,
        old,
    }
}

fn outside_untouched(setup: &Setup) {
    let names: Vec<_> = std::fs::read_dir(&setup.outside)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, [std::ffi::OsString::from(NAME)]);
    assert_eq!(std::fs::read(setup.outside.join(NAME)).unwrap(), OUTSIDE);
}

#[test]
fn every_cover_operation_reaches_only_the_projects_own_cover_file() {
    let new = picture(30, 45, ImageFormat::Png);
    for way in WAYS {
        // exists and thumbnail
        let s = setup(way);
        assert_eq!(exists(&s.project), s.real.is_some(), "{way:?} exists");
        assert_eq!(
            thumbnail(&s.project, 12, 18).map(|f| f.buffer().dimensions()),
            s.real.as_ref().map(|_| (12, 18)),
            "{way:?} thumbnail"
        );
        outside_untouched(&s);

        // set
        let s = setup(way);
        let chosen = s.outside.parent().unwrap().join("chosen.png");
        std::fs::write(&chosen, &new).unwrap();
        let result = set(&s.project, &chosen);
        match &s.real {
            Some(real) => {
                assert!(result.is_ok(), "{way:?} set: {result:?}");
                let written = std::fs::read(real).unwrap();
                assert_eq!(&written[..2], [0xFF, 0xD8], "{way:?} a JPEG");
                assert_ne!(written, s.old);
            }
            None => assert!(result.is_err(), "{way:?} set must refuse"),
        }
        if way == Way::Gone {
            assert!(!s.project.exists(), "nothing made for a gone folder");
        }
        outside_untouched(&s);

        // remove, with a bin that only records
        let s = setup(way);
        let handed = RefCell::new(Vec::new());
        let result = remove_with(&s.project, |cover| {
            handed.borrow_mut().push(cover.to_path_buf());
            Ok(())
        });
        let handed = handed.into_inner();
        match &s.real {
            Some(real) => {
                assert!(result.is_ok(), "{way:?} remove");
                assert_eq!(handed.len(), 1, "{way:?}");
                assert_eq!(
                    std::fs::canonicalize(&handed[0]).unwrap(),
                    std::fs::canonicalize(real).unwrap()
                );
            }
            None => {
                assert!(result.is_err(), "{way:?} remove must refuse");
                assert!(handed.is_empty(), "{way:?} the bin got {handed:?}");
            }
        }
        outside_untouched(&s);
    }
}

fn with_picture(bytes: &[u8]) -> (Setup, Result<(), CoverError>) {
    let s = setup(Way::Plain);
    let chosen = s.outside.parent().unwrap().join("chosen");
    std::fs::write(&chosen, bytes).unwrap();
    let result = set(&s.project, &chosen);
    (s, result)
}

fn cover_of(s: &Setup) -> Vec<u8> {
    std::fs::read(s.real.as_ref().unwrap()).unwrap()
}

#[test]
fn a_small_jpeg_is_copied_byte_for_byte() {
    let jpeg = picture(480, 720, ImageFormat::Jpeg);
    let (s, result) = with_picture(&jpeg);
    result.unwrap();
    assert_eq!(cover_of(&s), jpeg);
}

#[test]
fn a_larger_jpeg_and_other_pictures_become_a_jpeg_that_fits() {
    for (bytes, size) in [
        (picture(1000, 1000, ImageFormat::Jpeg), (480, 480)),
        (picture(481, 100, ImageFormat::Jpeg), (480, 100)),
        (picture(300, 2000, ImageFormat::Png), (108, 720)),
        (picture(100, 50, ImageFormat::Png), (100, 50)),
        (picture(64, 96, ImageFormat::WebP), (64, 96)),
    ] {
        let (s, result) = with_picture(&bytes);
        result.unwrap();
        let written = cover_of(&s);
        assert_eq!(image::guess_format(&written).unwrap(), ImageFormat::Jpeg);
        let decoded = image::load_from_memory(&written).unwrap();
        assert_eq!((decoded.width(), decoded.height()), size);
    }
}

#[test]
fn a_picture_that_cannot_be_used_leaves_the_old_cover() {
    for (what, bytes) in [
        ("text", b"Chapter one.\n".to_vec()),
        ("empty", Vec::new()),
        ("too wide", png_claiming(20_000, 1)),
        ("too costly", png_claiming(15_000, 15_000)),
        ("no width", png_claiming(0, 10)),
        (
            "cut short",
            picture(50, 50, ImageFormat::Png)[..60].to_vec(),
        ),
    ] {
        let (s, result) = with_picture(&bytes);
        assert!(
            matches!(result, Err(CoverError::NotAPicture(_))),
            "{what}: {result:?}"
        );
        assert_eq!(cover_of(&s), s.old, "{what}");
        assert_eq!(
            std::fs::read_dir(s.real.as_ref().unwrap().parent().unwrap())
                .unwrap()
                .count(),
            1,
            "{what}: no stray file"
        );
    }
}

#[test]
fn a_missing_picture_is_refused() {
    let s = setup(Way::Plain);
    let result = set(&s.project, &s.outside.join("nothing here.png"));
    assert!(matches!(result, Err(CoverError::NotAPicture(_))));
    assert_eq!(cover_of(&s), s.old);
}

#[cfg(windows)]
#[test]
fn a_locked_picture_is_refused() {
    use std::os::windows::fs::OpenOptionsExt;
    let s = setup(Way::Plain);
    let chosen = s.outside.parent().unwrap().join("locked.png");
    std::fs::write(&chosen, picture(20, 20, ImageFormat::Png)).unwrap();
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&chosen)
        .unwrap();
    assert!(matches!(
        set(&s.project, &chosen),
        Err(CoverError::NotAPicture(_))
    ));
    assert_eq!(cover_of(&s), s.old);
}

#[test]
fn a_write_that_fails_leaves_the_old_cover_and_no_stray_file() {
    let s = setup(Way::Plain);
    let real = s.real.clone().unwrap();
    let assets = real.parent().unwrap().to_path_buf();
    let chosen = s.outside.parent().unwrap().join("chosen.png");
    std::fs::write(&chosen, picture(20, 20, ImageFormat::Png)).unwrap();
    let guard = refuse_writes(&real, &assets);
    let result = set(&s.project, &chosen);
    drop(guard);
    assert!(matches!(result, Err(CoverError::File(_))), "{result:?}");
    assert_eq!(cover_of(&s), s.old);
    assert_eq!(std::fs::read_dir(&assets).unwrap().count(), 1);
}

/// Makes a write over `file` in `folder` fail until dropped.
struct Restore(Box<dyn FnOnce()>);

impl Drop for Restore {
    fn drop(&mut self) {
        let undo = std::mem::replace(&mut self.0, Box::new(|| {}));
        undo();
    }
}

#[cfg(windows)]
fn refuse_writes(file: &Path, _folder: &Path) -> Restore {
    // A read-only file cannot be replaced by a rename on Windows.
    let mut permissions = std::fs::metadata(file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(file, permissions.clone()).unwrap();
    let file = file.to_path_buf();
    Restore(Box::new(move || {
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "undoes the test's own change"
        )]
        permissions.set_readonly(false);
        let _ = std::fs::set_permissions(&file, permissions);
    }))
}

#[cfg(unix)]
fn refuse_writes(_file: &Path, folder: &Path) -> Restore {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let folder = folder.to_path_buf();
    Restore(Box::new(move || {
        let _ = std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755));
    }))
}

#[test]
fn a_project_without_an_assets_folder_gets_one() {
    let root = tempfile::tempdir().unwrap();
    let chosen = root.path().join("chosen.png");
    std::fs::write(&chosen, picture(20, 30, ImageFormat::Png)).unwrap();
    let project = root.path().join("New");
    std::fs::create_dir(&project).unwrap();
    assert!(!exists(&project));
    set(&project, &chosen).unwrap();
    assert!(exists(&project));
}

#[test]
fn a_cover_that_does_not_decode_still_exists_but_has_no_thumbnail() {
    let s = setup(Way::Plain);
    std::fs::write(s.real.as_ref().unwrap(), b"broken").unwrap();
    assert!(exists(&s.project));
    assert!(thumbnail(&s.project, 96, 144).is_none());
}

#[test]
fn a_thumbnail_is_cut_to_fill_and_never_the_full_picture() {
    let s = setup(Way::Plain);
    std::fs::write(
        s.real.as_ref().unwrap(),
        picture(480, 300, ImageFormat::Jpeg),
    )
    .unwrap();
    let frame = thumbnail(&s.project, 120, 180).unwrap();
    assert_eq!(frame.buffer().dimensions(), (120, 180));
}

#[test]
fn a_refusal_of_the_trash_is_an_error_and_the_cover_stays() {
    let s = setup(Way::Plain);
    let result = remove_with(&s.project, |_| Err("not on this drive".into()));
    assert!(matches!(result, Err(CoverError::Bin { .. })));
    assert_eq!(cover_of(&s), s.old);
}

/// Puts a file into this machine's Recycle Bin, so the gate never runs it.
#[test]
#[ignore = "moves a real file into this machine's trash; run by hand once per change"]
fn remove_moves_the_cover_into_the_systems_trash() {
    let s = setup(Way::Plain);
    remove_with(&s.project, to_trash).unwrap();
    assert!(!s.real.as_ref().unwrap().exists());
    assert!(!exists(&s.project));
}

#[test]
fn a_cover_file_over_the_limit_is_never_read_for_its_thumbnail() {
    let s = setup(Way::Plain);
    // A picture that decodes, then more bytes than the limit allows.
    std::fs::write(path(&s.project), picture(8, 12, ImageFormat::Png)).unwrap();
    assert!(thumbnail(&s.project, 4, 6).is_some());
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path(&s.project))
        .unwrap();
    file.set_len(MAX_ALLOC + 1).unwrap();
    drop(file);
    assert!(thumbnail(&s.project, 4, 6).is_none());
}
