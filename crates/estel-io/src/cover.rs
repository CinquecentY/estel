//! A project's cover for the launcher: `assets/cover.jpg`, a real JPEG at
//! most 480 × 720. A chosen picture is copied as it is when it is already
//! such a JPEG, and otherwise scaled to fit and saved as a JPEG.
//!
//! Every operation reaches exactly `<project>/assets/cover.jpg` through
//! [`reachable`], and never a place a link or a junction leads to.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, ImageReader, Limits, imageops::FilterType};
use thiserror::Error;

use crate::fs::{FileError, Reach, reach, write_atomic};

/// The folder and the file of the cover, under the project folder.
pub const FOLDER: &str = "assets";
pub const NAME: &str = "cover.jpg";

/// The largest cover kept; a larger picture is scaled to fit inside.
pub const MAX_WIDTH: u32 = 480;
pub const MAX_HEIGHT: u32 = 720;
/// The JPEG quality of a converted cover.
pub const QUALITY: u8 = 90;
/// What a picture may cost to decode: pixels a side, and memory.
pub const MAX_SIDE: u32 = 16_384;
pub const MAX_ALLOC: u64 = 256 * 1024 * 1024;

/// A cover could not be set or removed.
#[derive(Debug, Error)]
pub enum CoverError {
    /// The chosen file is no picture Estel reads, or too large to decode.
    #[error("{} is not a PNG, JPEG or WebP picture Estel can use", .0.display())]
    NotAPicture(PathBuf),
    /// A link or junction lies on the way, or the place is outside the
    /// project: nothing was touched.
    #[error("{} is not an ordinary file of the project", .0.display())]
    Outside(PathBuf),
    #[error(transparent)]
    File(#[from] FileError),
    /// The system's trash refused the file; it is still there.
    #[error("the trash refused {}: {reason}", path.display())]
    Bin { path: PathBuf, reason: String },
}

/// Where the cover of `project` is.
pub fn path(project: &Path) -> PathBuf {
    project.join(FOLDER).join(NAME)
}

/// The cover's path when both `assets` and `cover.jpg` are ordinary parts
/// of the project or not there yet; `None` when a link, a junction or a
/// place outside the project is on the way.
fn reachable(project: &Path) -> Option<PathBuf> {
    let cover = path(project);
    let ordinary = |at: &Path| matches!(reach(project, at), Reach::Inside | Reach::Missing);
    (ordinary(&project.join(FOLDER)) && ordinary(&cover)).then_some(cover)
}

/// Whether the project has a cover file of its own.
pub fn exists(project: &Path) -> bool {
    reachable(project).is_some_and(|cover| {
        std::fs::symlink_metadata(&cover).is_ok_and(|meta| meta.file_type().is_file())
    })
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    limits
}

fn decode(bytes: &[u8]) -> Option<(Option<ImageFormat>, DynamicImage)> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(limits());
    let format = reader.format();
    let picture = reader.decode().ok()?;
    (picture.width() > 0 && picture.height() > 0).then_some((format, picture))
}

/// The bytes of `file`; none when it cannot be read or is larger than a
/// picture may be, which is never read at all.
fn read_within_limit(file: &Path) -> Option<Vec<u8>> {
    let size = std::fs::metadata(file).ok()?.len();
    (size <= MAX_ALLOC)
        .then(|| std::fs::read(file).ok())
        .flatten()
}

/// The bytes `assets/cover.jpg` gets for the picture at `picture`.
fn cover_bytes(picture: &Path) -> Result<Vec<u8>, CoverError> {
    let refuse = || CoverError::NotAPicture(picture.to_path_buf());
    let bytes = read_within_limit(picture).ok_or_else(refuse)?;
    let (format, decoded) = decode(&bytes).ok_or_else(refuse)?;
    let fits = decoded.width() <= MAX_WIDTH && decoded.height() <= MAX_HEIGHT;
    if fits && format == Some(ImageFormat::Jpeg) {
        return Ok(bytes);
    }
    let decoded = if fits {
        decoded
    } else {
        decoded.resize(MAX_WIDTH, MAX_HEIGHT, FilterType::Triangle)
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(&decoded.to_rgb8())
        .map_err(|_| refuse())?;
    Ok(out)
}

/// Makes the picture at `picture` the cover of `project`. The old cover
/// stays as it was when the picture cannot be used or the write fails.
pub fn set(project: &Path, picture: &Path) -> Result<(), CoverError> {
    let bytes = cover_bytes(picture)?;
    let cover = reachable(project).ok_or_else(|| CoverError::Outside(path(project)))?;
    let folder = project.join(FOLDER);
    if reach(project, &folder) == Reach::Missing {
        std::fs::create_dir(&folder).map_err(|source| FileError::Write {
            path: folder.clone(),
            source,
        })?;
    }
    write_atomic(&cover, bytes)?;
    Ok(())
}

/// Moves `file` to the system's trash.
pub fn to_trash(file: &Path) -> Result<(), String> {
    trash::delete(file).map_err(|error| error.to_string())
}

/// Hands the cover of `project` to `bin`, and nothing else: only an
/// ordinary file at `<project>/assets/cover.jpg` is ever handed over.
pub fn remove_with(
    project: &Path,
    bin: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), CoverError> {
    if !exists(project) {
        return Err(CoverError::Outside(path(project)));
    }
    let cover = path(project);
    bin(&cover).map_err(|reason| CoverError::Bin {
        path: cover.clone(),
        reason,
    })
}

/// The cover of `project` cut to fill `width` × `height` pixels, in the
/// blue-green-red order the screen takes; `None` without a cover that
/// decodes.
pub fn thumbnail(project: &Path, width: u32, height: u32) -> Option<image::Frame> {
    if !exists(project) || width == 0 || height == 0 {
        return None;
    }
    let bytes = read_within_limit(&path(project))?;
    let (_, decoded) = decode(&bytes)?;
    let mut pixels = decoded
        .resize_to_fill(width, height, FilterType::Triangle)
        .into_rgba8();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(image::Frame::new(pixels))
}

#[cfg(test)]
mod tests;
