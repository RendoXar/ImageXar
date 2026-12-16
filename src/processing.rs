//! Image conversion; never writes to the source file.
use image::{
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
    imageops::{self, FilterType},
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader, Limits, Rgb,
    RgbImage, Rgba, RgbaImage,
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    error::Error,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
pub const MAX_EDGE: u32 = 12_000;
pub const MAX_PIXELS: u64 = 80_000_000;
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "tif", "tiff", "gif", "bmp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    WebP,
    Jpeg,
    Png,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::WebP => "webp",
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::WebP => "WebP",
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resize {
    Original,
    Fit,
    Crop,
    Manual,
    Pad,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub resize: Resize,
    pub format: Format,
    pub quality: u8,
    pub lossless: bool,
    pub upscale: bool,
    pub background: [u8; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            resize: Resize::Fit,
            format: Format::WebP,
            quality: 90,
            lossless: false,
            upscale: false,
            background: [255; 3],
        }
    }
}

pub fn dimensions_ok(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS
    {
        return Err("Image dimensions exceed the supported limits (12,000 px / 80 MP).".into());
    }
    Ok(())
}

pub fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn load(path: &Path) -> Result<(DynamicImage, u64)> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("Not a regular image file, or larger than 64 MiB.".into());
    }
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    Ok((decode(reader)?, meta.len()))
}

/// Apply the same decoder limits and EXIF orientation to disk files and captured originals.
fn decode<R: std::io::BufRead + std::io::Seek>(mut reader: ImageReader<R>) -> Result<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    dimensions_ok(w, h)?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Normalized center and fraction of the largest crop with the target ratio.
/// Session-only; each source image has its own selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropSelection {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}
impl Default for CropSelection {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            scale: 1.0,
        }
    }
}

pub fn crop_min_scale(w: u32, h: u32, s: &Settings) -> f32 {
    if s.upscale {
        return 0.01;
    }
    if w == 0 || h == 0 || s.width == 0 || s.height == 0 {
        return 1.0;
    }
    (f64::from(s.width) / f64::from(w))
        .max(f64::from(s.height) / f64::from(h))
        .clamp(0.01, 1.0) as f32
}

pub fn crop_bounds(
    w: u32,
    h: u32,
    s: &Settings,
    crop: CropSelection,
) -> Result<(u32, u32, u32, u32)> {
    dimensions_ok(w, h)?;
    dimensions_ok(s.width, s.height)?;
    let ratio = f64::from(s.width) / f64::from(s.height);
    let max_w = f64::from(w).min(f64::from(h) * ratio);
    let max_h = max_w / ratio;
    // Preserve the requested crop; validation must not silently enlarge it.
    let min_scale = 0.01_f64;
    let fraction = if crop.scale.is_finite() {
        f64::from(crop.scale).clamp(min_scale, 1.0)
    } else {
        1.0
    };
    let cw = (max_w * fraction).round().clamp(1.0, f64::from(w)) as u32;
    let ch = (max_h * fraction).round().clamp(1.0, f64::from(h)) as u32;
    let center = |v: f32| {
        if v.is_finite() {
            f64::from(v).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let x = (center(crop.x) * f64::from(w) - f64::from(cw) * 0.5)
        .round()
        .clamp(0.0, f64::from(w - cw)) as u32;
    let y = (center(crop.y) * f64::from(h) - f64::from(ch) * 0.5)
        .round()
        .clamp(0.0, f64::from(h - ch)) as u32;
    Ok((x, y, cw, ch))
}

pub fn transform(source: &DynamicImage, s: &Settings) -> Result<DynamicImage> {
    transform_with_crop(source, s, CropSelection::default())
}

/// Geometry shared by preparation, preview and actual transformation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub output: (u32, u32),
    pub fitted: (u32, u32),
    pub crop: Option<(u32, u32, u32, u32)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryError {
    InvalidDimensions,
    InvalidQuality,
    UpscalingRequired,
    InvalidCrop,
}
impl std::fmt::Display for GeometryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidDimensions=>"Image dimensions exceed the supported limits (12,000 px / 80 MP).",
            Self::InvalidQuality=>"Quality must be 1–100.",
            Self::UpscalingRequired=>"Exact output requires upscaling. Enlarge the crop, reduce target dimensions or allow upscaling.",
            Self::InvalidCrop=>"Invalid manual crop.",
        })
    }
}
impl Error for GeometryError {}

pub fn plan_geometry(
    w: u32,
    h: u32,
    s: &Settings,
    crop: CropSelection,
) -> std::result::Result<Geometry, GeometryError> {
    use GeometryError::*;
    dimensions_ok(w, h).map_err(|_| InvalidDimensions)?;
    if !(1..=100).contains(&s.quality) {
        return Err(InvalidQuality);
    }
    if s.resize != Resize::Original {
        dimensions_ok(s.width, s.height).map_err(|_| InvalidDimensions)?;
    }
    let target = (s.width, s.height);
    let plain = |size| Geometry {
        output: size,
        fitted: size,
        crop: None,
    };
    match s.resize {
        Resize::Original => Ok(plain((w, h))),
        Resize::Fit | Resize::Pad => {
            let mut factor =
                (f64::from(s.width) / f64::from(w)).min(f64::from(s.height) / f64::from(h));
            if !s.upscale {
                factor = factor.min(1.0);
            }
            let fitted = (
                (f64::from(w) * factor)
                    .round()
                    .clamp(1.0, f64::from(s.width)) as u32,
                (f64::from(h) * factor)
                    .round()
                    .clamp(1.0, f64::from(s.height)) as u32,
            );
            Ok(Geometry {
                output: if s.resize == Resize::Pad {
                    target
                } else {
                    fitted
                },
                fitted,
                crop: None,
            })
        }
        Resize::Crop => {
            if !s.upscale && (w < s.width || h < s.height) {
                return Err(UpscalingRequired);
            }
            // Crop the bounded source first, avoiding an enormous intermediate
            // resize_to_fill canvas for extreme source/target aspect ratios.
            let bounds = crop_bounds(w, h, s, CropSelection::default()).map_err(|_| InvalidCrop)?;
            Ok(Geometry {
                output: target,
                fitted: target,
                crop: Some(bounds),
            })
        }
        Resize::Manual => {
            if !crop.x.is_finite()
                || !crop.y.is_finite()
                || !crop.scale.is_finite()
                || !(0.0..=1.0).contains(&crop.x)
                || !(0.0..=1.0).contains(&crop.y)
                || !(0.01..=1.0).contains(&crop.scale)
            {
                return Err(InvalidCrop);
            }
            let bounds = crop_bounds(w, h, s, crop).map_err(|_| InvalidCrop)?;
            if !s.upscale && (bounds.2 < s.width || bounds.3 < s.height) {
                return Err(UpscalingRequired);
            }
            Ok(Geometry {
                output: target,
                fitted: target,
                crop: Some(bounds),
            })
        }
    }
}

pub fn transform_with_crop(
    source: &DynamicImage,
    s: &Settings,
    crop: CropSelection,
) -> Result<DynamicImage> {
    Ok(transform_pixels(source, s, crop)?.into_owned())
}

// Borrow unchanged pixels for encoding; retain the owned public transform API.
fn transform_pixels<'a>(
    source: &'a DynamicImage,
    s: &Settings,
    crop: CropSelection,
) -> Result<Cow<'a, DynamicImage>> {
    let g = plan_geometry(source.width(), source.height(), s, crop)?;
    let filter = FilterType::Lanczos3;
    let fitted = || {
        if g.fitted == (source.width(), source.height()) {
            Cow::Borrowed(source)
        } else {
            Cow::Owned(source.resize_exact(g.fitted.0, g.fitted.1, filter))
        }
    };
    match s.resize {
        Resize::Original => Ok(Cow::Borrowed(source)),
        Resize::Fit => Ok(fitted()),
        Resize::Crop | Resize::Manual => {
            let (x, y, w, h) = g.crop.ok_or("Missing manual geometry")?;
            Ok(Cow::Owned(
                source
                    .crop_imm(x, y, w, h)
                    .resize_exact(g.output.0, g.output.1, filter),
            ))
        }
        Resize::Pad => {
            let image = fitted();
            let [r, gc, b] = s.background;
            let mut canvas = RgbaImage::from_pixel(g.output.0, g.output.1, Rgba([r, gc, b, 255]));
            let x = i64::from((g.output.0 - g.fitted.0) / 2);
            let y = i64::from((g.output.1 - g.fitted.1) / 2);
            if let Some(pixels) = image.as_rgba8() {
                imageops::overlay(&mut canvas, pixels, x, y);
            } else {
                let pixels = match image {
                    Cow::Borrowed(image) => image.to_rgba8(),
                    Cow::Owned(image) => image.into_rgba8(),
                };
                imageops::overlay(&mut canvas, &pixels, x, y);
            }
            Ok(Cow::Owned(DynamicImage::ImageRgba8(canvas)))
        }
    }
}

pub type EncodedImage = (Vec<u8>, (u32, u32));

/// Encode the transformed pixels and release any temporary raster before returning.
pub fn encode_transformed(
    source: &DynamicImage,
    s: &Settings,
    crop: CropSelection,
) -> Result<EncodedImage> {
    let transformed = transform_pixels(source, s, crop)?;
    let dimensions = (transformed.width(), transformed.height());
    let bytes = encode(&transformed, s)?;
    Ok((bytes, dimensions))
}

/// Read a bounded snapshot and identify exactly the bytes whose dimensions were decoded.
/// No persistent cache; callers retain only the dimensions and digest.
pub fn inspect_source(path: &Path) -> Result<((u32, u32), [u8; 32])> {
    let (image, _, digest) = load_identified(path)?;
    Ok(((image.width(), image.height()), digest))
}
/// Return the decoded image and identity of exactly the same captured bytes.
pub fn load_identified(path: &Path) -> Result<(DynamicImage, u64, [u8; 32])> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("Source is not a regular file or exceeds the 64 MiB limit.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    let len = bytes.len() as u64;
    if len > MAX_BYTES {
        return Err("Source exceeds the 64 MiB limit.".into());
    }
    let digest = Sha256::digest(&bytes).into();
    let image = decode(ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?)?;
    Ok((image, len, digest))
}

pub fn encode(image: &DynamicImage, s: &Settings) -> Result<Vec<u8>> {
    let (w, h) = (image.width(), image.height());
    dimensions_ok(w, h)?;
    if !(1..=100).contains(&s.quality) {
        return Err("Quality must be 1–100.".into());
    }
    // Opaque RGB8 already matches the JPEG encoder's input.
    if let (Format::Jpeg, Some(rgb)) = (s.format, image.as_rgb8()) {
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, s.quality).encode(
            rgb.as_raw(),
            w,
            h,
            ExtendedColorType::Rgb8,
        )?;
        return Ok(bytes);
    }
    // Pixel-only encoders: no source EXIF, XMP or ICC payload is copied.
    // Borrow existing RGBA pixels instead of allocating a second full-size image.
    let pixels = match image.as_rgba8() {
        Some(pixels) => std::borrow::Cow::Borrowed(pixels),
        None => std::borrow::Cow::Owned(image.to_rgba8()),
    };
    let mut bytes = Vec::new();
    match s.format {
        Format::Png => {
            PngEncoder::new(&mut bytes).write_image(
                pixels.as_raw(),
                w,
                h,
                ExtendedColorType::Rgba8,
            )?;
        }
        Format::Jpeg => {
            let mut flat = RgbImage::new(w, h);
            for (dst, src) in flat.pixels_mut().zip(pixels.pixels()) {
                let a = u32::from(src[3]);
                let blend = |i: usize| {
                    ((u32::from(src[i]) * a + u32::from(s.background[i]) * (255 - a) + 127) / 255)
                        as u8
                };
                *dst = Rgb([blend(0), blend(1), blend(2)]);
            }
            JpegEncoder::new_with_quality(&mut bytes, s.quality).encode(
                flat.as_raw(),
                w,
                h,
                ExtendedColorType::Rgb8,
            )?;
        }
        Format::WebP => {
            let encoder = webp::Encoder::from_rgba(pixels.as_raw(), w, h);
            bytes = encoder
                .encode_simple(s.lossless, f32::from(s.quality))
                .map_err(|e| format!("WebP encoding failed: {e:?}"))?
                .to_vec();
        }
    }
    Ok(bytes)
}

/// Reserve a new filename atomically without replacing an existing file.
fn write_unique(
    source: &Path,
    directory: &Path,
    extension: &std::ffi::OsStr,
    bytes: &[u8],
) -> Result<PathBuf> {
    let stem = source
        .file_stem()
        .unwrap_or_else(|| std::ffi::OsStr::new("image"));
    for index in 0..10_000 {
        let mut name = stem.to_os_string();
        if index != 0 {
            name.push(format!("-{index}"));
        }
        if !extension.is_empty() {
            name.push(".");
            name.push(extension);
        }
        let path = directory.join(name);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        let result = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = result {
            let _ = fs::remove_file(&path);
            return Err(e.into());
        }
        return Ok(path);
    }
    Err("No free output filename found.".into())
}

pub fn write_new(
    source: &Path,
    directory: &Path,
    extension: &str,
    bytes: &[u8],
) -> Result<PathBuf> {
    if !["webp", "jpg", "png"].contains(&extension) {
        return Err("Unsupported output extension.".into());
    }
    write_unique(source, directory, std::ffi::OsStr::new(extension), bytes)
}

pub fn convert(path: &Path, output: &Path, s: &Settings) -> Result<PathBuf> {
    convert_with_crop(path, output, s, CropSelection::default())
}
fn convert_with_crop(
    path: &Path,
    output: &Path,
    s: &Settings,
    crop: CropSelection,
) -> Result<PathBuf> {
    let (source, _) = load(path)?;
    let (bytes, _) = encode_transformed(&source, s, crop)?;
    drop(source);
    write_new(path, output, s.format.extension(), &bytes)
}

/// Keep the successful export even if original relocation fails.
pub struct Export {
    pub output: PathBuf,
    pub original: Option<PathBuf>,
    pub move_error: Option<String>,
}

/// When relocation is enabled, verify both files byte-for-byte before removing
/// the source. Never overwrite another original, including across drives.
pub fn export(path: &Path, output: &Path, archive: Option<&Path>, s: &Settings) -> Result<Export> {
    export_with_crop(path, output, archive, s, CropSelection::default())
}

pub fn export_with_crop(
    path: &Path,
    output: &Path,
    archive: Option<&Path>,
    s: &Settings,
    crop: CropSelection,
) -> Result<Export> {
    let Some(archive) = archive else {
        return Ok(Export {
            output: convert_with_crop(path, output, s, crop)?,
            original: None,
            move_error: None,
        });
    };
    let output = output.canonicalize()?;
    let archive = archive.canonicalize()?;
    let source_dir = path
        .parent()
        .ok_or("Source has no parent directory")?
        .canonicalize()?;
    if archive == output || archive == source_dir {
        return Err("Original destination must differ from the output and source folders.".into());
    }
    if !archive.is_dir() || !output.is_dir() {
        return Err("Both destinations must be existing directories.".into());
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("Source is not a regular file or exceeds the 64 MiB limit.".into());
    }
    // On Windows block other writers and renames while exporting and verifying.
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let mut source_file = options.open(path)?;
    use std::io::Read;
    let mut original = Vec::new();
    (&mut source_file)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut original)?;
    if original.len() as u64 > MAX_BYTES {
        return Err("Source exceeds the 64 MiB limit.".into());
    }
    // Export exactly the same bytes that will be archived, not a second read of the path.
    let reader = ImageReader::new(std::io::Cursor::new(&original)).with_guessed_format()?;
    let source = decode(reader)?;
    let (bytes, dimensions) = encode_transformed(&source, s, crop)?;
    drop(source);
    let dest = write_new(path, &output, s.format.extension(), &bytes)?;
    let mut result = Export {
        output: dest,
        original: None,
        move_error: None,
    };
    let relocated = (|| -> Result<PathBuf> {
        if fs::read(&result.output)? != bytes {
            return Err("Export verification failed. Original retained.".into());
        }
        let decoded = image::load_from_memory(&bytes)?;
        if (decoded.width(), decoded.height()) != dimensions {
            return Err("Export dimensions did not verify. Original retained.".into());
        }
        drop(decoded);
        if fs::read(path)? != original {
            return Err("Source changed during export. Original retained.".into());
        }
        let dest = write_unique(
            path,
            &archive,
            path.extension().unwrap_or_default(),
            &original,
        )?;
        if fs::read(&dest)? != original {
            return Err("Original copy did not verify. Source retained.".into());
        }
        // Release the Windows read handle before deleting. Recheck the source.
        drop(source_file);
        if fs::read(path)? != original {
            return Err("Source changed after copying. Both files retained.".into());
        }
        fs::remove_file(path)?;
        Ok(dest)
    })();
    match relocated {
        Ok(dest) => result.original = Some(dest),
        Err(error) => result.move_error = Some(error.to_string()),
    }
    Ok(result)
}

/// Optional filename suffix, restricted to portable filename characters.
pub fn validate_suffix(s: &str) -> Result<()> {
    if s.len() > 48
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Suffix: up to 48 ASCII letters, digits, hyphens or underscores.".into());
    }
    Ok(())
}
#[derive(Debug, Clone)]
pub struct OutputJob {
    pub name: String,
    pub output: PathBuf,
    pub subfolder: bool,
    pub settings: Settings,
    pub suffix: String,
    pub crop: CropSelection,
}
pub struct MultiExport {
    pub outputs: Vec<Result<PathBuf>>,
    pub original: Option<PathBuf>,
    pub move_error: Option<String>,
    pub cancelled: bool,
}
pub(crate) fn file_digest(path: &Path) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().into())
}

/// All outputs use a single captured original. Retain the source on partial
/// failure or cancellation; never overwrite existing output or archive files.
pub fn export_many(
    path: &Path,
    jobs: &[OutputJob],
    archive: Option<&Path>,
    cancel: impl Fn() -> bool,
) -> Result<MultiExport> {
    export_many_impl(path, jobs, archive, None, &[], cancel, |_| {})
}

/// Verified output identity retained in memory for result display and later retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputReceipt {
    pub path: PathBuf,
    pub digest: [u8; 32],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportProgress {
    Started(usize),
    Succeeded(usize, OutputReceipt),
    Failed(usize, String),
}

/// Internal checked path; the expected digest is compared against the exact captured
/// bytes while the source read handle is held, before any output is written.
pub(crate) fn export_many_checked(
    path: &Path,
    jobs: &[OutputJob],
    archive: Option<&Path>,
    expected: [u8; 32],
    cancel: impl Fn() -> bool,
    notify: impl FnMut(ExportProgress),
) -> Result<MultiExport> {
    export_many_impl(path, jobs, archive, Some(expected), &[], cancel, notify)
}
/// Recheck retained receipts without following a replacement symlink.
pub(crate) fn verify_receipt(receipt: &OutputReceipt) -> Result<()> {
    if !fs::symlink_metadata(&receipt.path)?.is_file()
        || file_digest(&receipt.path)? != receipt.digest
    {
        return Err(format!(
            "Previously verified output changed: {}",
            receipt.path.display()
        )
        .into());
    }
    Ok(())
}
/// The retry writer accepts only a checked original and previously verified outputs.
/// An empty new-output list is allowed only for a verified archive-only retry.
pub(crate) fn retry_many_checked(
    path: &Path,
    jobs: &[OutputJob],
    archive: Option<&Path>,
    expected: [u8; 32],
    prior: &[OutputReceipt],
    cancel: impl Fn() -> bool,
    notify: impl FnMut(ExportProgress),
) -> Result<MultiExport> {
    export_many_impl(path, jobs, archive, Some(expected), prior, cancel, notify)
}
/// Bounded byte-for-byte comparison, rejecting replacement symlinks.
fn matches_original(path: &Path, original: &[u8]) -> Result<bool> {
    use std::io::Read;
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() != original.len() as u64 {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(original.len() as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes.as_slice() == original)
}
/// Resolve only one validated category component below an already canonical base.
/// Reparse points (including junctions) and files are never accepted as categories.
/// The review path is read-only; creation is permitted only during actual export.
pub(crate) fn category_directory(base: &Path, name: &str, create: bool) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    let invalid = || Error::new(ErrorKind::InvalidInput, "Invalid or redirected category folder");
    if !crate::preflight::filename_valid(name) || base.canonicalize()? != base || !base.is_dir() {
        return Err(invalid());
    }
    let child = base.join(name);
    match fs::symlink_metadata(&child) {
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound && !create => return Ok(child),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            match fs::create_dir(&child) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(&child)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also rejects directory junctions.
        if meta.file_attributes() & 0x400 != 0 { return Err(invalid()); }
    }
    let actual = child.canonicalize()?;
    if actual.parent() != Some(base) { return Err(invalid()); }
    Ok(actual)
}

fn export_many_impl(
    path: &Path,
    jobs: &[OutputJob],
    archive: Option<&Path>,
    expected: Option<[u8; 32]>,
    prior: &[OutputReceipt],
    cancel: impl Fn() -> bool,
    mut notify: impl FnMut(ExportProgress),
) -> Result<MultiExport> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    if jobs.is_empty() && (prior.is_empty() || archive.is_none() || expected.is_none()) {
        return Err("No active output profiles.".into());
    }
    let checked = expected.is_some();
    if checked && archive.is_some_and(|a| a.canonicalize().map_or(true, |p| p != a)) {
        return Err("Archive directory changed after preflight.".into());
    }
    let archive = archive.map(Path::canonicalize).transpose()?;
    let source_dir = path
        .parent()
        .ok_or("Source has no parent directory")?
        .canonicalize()?;
    if archive
        .as_ref()
        .is_some_and(|a| a == &source_dir || !a.is_dir())
    {
        return Err("Original destination must differ from source folder.".into());
    }
    let resolve = |job: &OutputJob, create: bool| -> Result<PathBuf> {
        validate_suffix(&job.suffix)?;
        let dir = if job.subfolder {
            let base = job.output.parent().ok_or("Missing category parent")?;
            let name = job.output.file_name().and_then(|n| n.to_str()).ok_or("Invalid category folder")?;
            if archive.as_ref().is_some_and(|a| a == &job.output) {
                return Err("Original destination must differ from output folder.".into());
            }
            category_directory(base, name, create)?
        } else {
            job.output.canonicalize()?
        };
        if !dir.is_dir() {
            return Err("Output folder must exist.".into());
        }
        if checked && dir != job.output {
            return Err("Output directory changed after preflight.".into());
        }
        if archive.as_ref().is_some_and(|a| a == &dir) {
            return Err("Original destination must differ from output folder.".into());
        }
        Ok(dir)
    };
    // Preserve legacy early validation; checked execution isolates a missing
    // output directory to its own output instead of failing its valid siblings.
    if !checked {
        for job in jobs {
            resolve(job, false)?;
        }
    }

    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("Source is not a regular file or exceeds the 64 MiB limit.".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let mut source_file = options.open(path)?;
    let mut original = Vec::new();
    (&mut source_file)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut original)?;
    if original.len() as u64 > MAX_BYTES {
        return Err("Source exceeds the 64 MiB limit.".into());
    }
    if let Some(expected) = expected {
        let actual: [u8; 32] = Sha256::digest(&original).into();
        if actual != expected {
            return Err("Source changed after preflight. Original retained.".into());
        }
    }
    // Validate prior exports before creating any missing outputs.
    for receipt in prior {
        verify_receipt(receipt)?;
    }
    let source = decode(ImageReader::new(std::io::Cursor::new(&original)).with_guessed_format()?)?;
    let mut result = MultiExport {
        outputs: Vec::new(),
        original: None,
        move_error: None,
        cancelled: false,
    };
    let mut verified: Vec<(PathBuf, [u8; 32])> = Vec::new();
    for (index, job) in jobs.iter().enumerate() {
        if cancel() {
            result.cancelled = true;
            break;
        }
        notify(ExportProgress::Started(index));
        let output = (|| -> Result<OutputReceipt> {
            let dir = resolve(job, true)?;
            let (bytes, dimensions) = encode_transformed(&source, &job.settings, job.crop)?;
            let decoded = image::load_from_memory(&bytes)?;
            if (decoded.width(), decoded.height()) != dimensions {
                return Err("Export dimensions did not verify.".into());
            }
            drop(decoded);
            let mut stem = path
                .file_stem()
                .unwrap_or_else(|| std::ffi::OsStr::new("image"))
                .to_os_string();
            stem.push(&job.suffix);
            stem.push(".placeholder");
            if job.subfolder {
                let base = dir.parent().ok_or("Missing category parent")?;
                let name = dir.file_name().and_then(|n| n.to_str()).ok_or("Invalid category folder")?;
                if category_directory(base, name, false)? != dir || !dir.is_dir() {
                    return Err("Category directory changed during export.".into());
                }
            }
            if checked && dir.canonicalize().map_or(true, |p| p != dir) {
                return Err("Output directory changed during export.".into());
            }
            let dest = write_new(
                &path.with_file_name(stem),
                &dir,
                job.settings.format.extension(),
                &bytes,
            )?;
            let hash: [u8; 32] = Sha256::digest(&bytes).into();
            if file_digest(&dest)? != hash {
                return Err("Export verification failed. Original retained.".into());
            }
            verified.push((dest.clone(), hash));
            Ok(OutputReceipt {
                path: dest,
                digest: hash,
            })
        })();
        match output {
            Ok(receipt) => {
                notify(ExportProgress::Succeeded(index, receipt.clone()));
                result.outputs.push(Ok(receipt.path));
            }
            Err(e) => {
                notify(ExportProgress::Failed(index, e.to_string()));
                result.outputs.push(Err(e));
            }
        }
    }
    drop(source);
    result.cancelled |= cancel();
    if let Some(archive) = archive {
        if !result.cancelled
            && result.outputs.len() == jobs.len()
            && result.outputs.iter().all(|r| r.is_ok())
        {
            let moved = (|| -> Result<Option<PathBuf>> {
                for receipt in prior {
                    verify_receipt(receipt)?;
                }
                for (dest, hash) in &verified {
                    if file_digest(dest)? != *hash {
                        return Err("Export changed before archiving. Original retained.".into());
                    }
                }
                if !matches_original(path, &original)? {
                    return Err("Source changed during export. Original retained.".into());
                }
                if cancel() {
                    return Ok(None);
                }
                if checked && archive.canonicalize().map_or(true, |p| p != archive) {
                    return Err(
                        "Archive directory changed during export. Original retained.".into(),
                    );
                }
                let dest = write_unique(
                    path,
                    &archive,
                    path.extension().unwrap_or_default(),
                    &original,
                )?;
                if !matches_original(&dest, &original)? {
                    return Err("Original copy did not verify. Source retained.".into());
                }
                // Keep the Windows source handle while rechecking potentially large exports.
                for receipt in prior {
                    verify_receipt(receipt)?;
                }
                for (path, digest) in &verified {
                    verify_receipt(&OutputReceipt {
                        path: path.clone(),
                        digest: *digest,
                    })?;
                }
                if !matches_original(&dest, &original)? {
                    return Err("Archive copy changed. Original retained.".into());
                }
                if cancel() {
                    return Ok(None);
                }
                drop(source_file);
                // No slow export verification after releasing the source handle.
                if !matches_original(path, &original)? {
                    return Err("Source changed after copying. Both files retained.".into());
                }
                if cancel() {
                    return Ok(None);
                }
                fs::remove_file(path)?;
                Ok(Some(dest))
            })();
            match moved {
                Ok(Some(dest)) => result.original = Some(dest),
                Ok(None) => result.cancelled = true,
                Err(e) => result.move_error = Some(e.to_string()),
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_export_original_pixels_suffix_and_safe_archive() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-multi-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let out = root.join("out");
        let archive = root.join("archive");
        fs::create_dir_all(&out).unwrap();
        fs::create_dir(&archive).unwrap();
        let src = root.join("source.png");
        DynamicImage::new_rgba8(40, 20).save(&src).unwrap();
        let original = fs::read(&src).unwrap();
        let job = |name: &str, w, h| OutputJob {
            name: name.into(),
            output: out.clone(),
            subfolder: false,
            settings: Settings {
                width: w,
                height: h,
                format: Format::Png,
                ..Default::default()
            },
            suffix: name.into(),
            crop: Default::default(),
        };
        let jobs = vec![job("-small", 10, 10), job("-large", 40, 20)];
        let mut bad = jobs.clone();
        bad[1].settings.width = 0;
        let partial = export_many(&src, &bad, Some(&archive), || false).unwrap();
        assert!(partial.outputs[0].is_ok() && partial.outputs[1].is_err());
        assert_eq!(fs::read(&src).unwrap(), original);
        assert!(fs::read_dir(&archive).unwrap().next().is_none());
        let stopped = export_many(&src, &jobs, Some(&archive), || true).unwrap();
        assert!(stopped.cancelled && stopped.outputs.is_empty() && src.exists());
        let done = export_many(&src, &jobs, Some(&archive), || false).unwrap();
        assert!(done.outputs.iter().all(|r| r.is_ok()));
        assert_eq!(
            image::open(done.outputs[0].as_ref().unwrap())
                .unwrap()
                .width(),
            10
        );
        assert_eq!(
            image::open(done.outputs[1].as_ref().unwrap())
                .unwrap()
                .width(),
            40
        );
        assert_eq!(
            done.outputs[0].as_ref().unwrap().file_name().unwrap(),
            "source-small-1.png"
        );
        assert_eq!(fs::read(done.original.unwrap()).unwrap(), original);
        assert!(!src.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn invalid_suffix_and_archive_conflicts_are_rejected() {
        assert!(validate_suffix("../escape").is_err());
        assert!(validate_suffix("-cover_2").is_ok());
        let root = std::env::temp_dir().join(format!(
            "imagexar-multi-conflict-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let src = root.join("source.png");
        DynamicImage::new_rgba8(40, 20).save(&src).unwrap();
        let jobs = vec![OutputJob {
            name: "One".into(),
            output: out.clone(),
            subfolder: false,
            settings: Default::default(),
            suffix: String::new(),
            crop: Default::default(),
        }];
        assert!(export_many(&src, &jobs, Some(&out), || false).is_err());
        assert!(export_many(&src, &jobs, Some(&root), || false).is_err());
        assert!(src.exists() && fs::read_dir(&out).unwrap().next().is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn multi_export_independent_crops_and_destinations_and_mid_batch_cancel() {
        use std::cell::Cell;
        let root = std::env::temp_dir().join(format!(
            "imagexar-multi-crop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let a = root.join("a");
        let b = root.join("b");
        let archive = root.join("archive");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::create_dir(&archive).unwrap();
        let src = root.join("source.png");
        DynamicImage::ImageRgba8(RgbaImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 255, 255])
            }
        }))
        .save(&src)
        .unwrap();
        let s = Settings {
            width: 10,
            height: 10,
            resize: Resize::Manual,
            format: Format::Png,
            ..Default::default()
        };
        let job = |name: &str, dir: PathBuf, x| OutputJob {
            name: name.into(),
            output: dir,
            subfolder: false,
            settings: s.clone(),
            suffix: String::new(),
            crop: CropSelection {
                x,
                y: 0.5,
                scale: 0.5,
            },
        };
        let jobs = vec![job("Left", a.clone(), 0.0), job("Right", b.clone(), 1.0)];
        let calls = Cell::new(0);
        let stopped = export_many(&src, &jobs, Some(&archive), || {
            let n = calls.get() + 1;
            calls.set(n);
            n >= 2
        })
        .unwrap();
        assert!(stopped.cancelled && stopped.outputs.len() == 1 && src.exists());
        assert!(
            fs::read_dir(&b).unwrap().next().is_none()
                && fs::read_dir(&archive).unwrap().next().is_none()
        );
        let result = export_many(&src, &jobs, None, || false).unwrap();
        let left = result.outputs[0].as_ref().unwrap();
        let right = result.outputs[1].as_ref().unwrap();
        assert_eq!(left.parent().unwrap(), a.canonicalize().unwrap());
        assert_eq!(right.parent().unwrap(), b.canonicalize().unwrap());
        assert_eq!(
            image::open(left).unwrap().to_rgba8().get_pixel(5, 5).0,
            [255, 0, 0, 255]
        );
        assert_eq!(
            image::open(right).unwrap().to_rgba8().get_pixel(5, 5).0,
            [0, 0, 255, 255]
        );
        assert!(src.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn manual_crop_uses_selected_pixels_and_exact_dimensions() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_fn(400, 200, |x, _| {
            if x < 200 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 0, 255, 255])
            }
        }));
        let s = Settings {
            width: 100,
            height: 100,
            resize: Resize::Manual,
            ..Default::default()
        };
        let left = CropSelection {
            x: 0.0,
            y: 0.5,
            scale: 0.5,
        };
        let right = CropSelection { x: 1.0, ..left };
        assert_eq!(crop_bounds(400, 200, &s, left).unwrap(), (0, 50, 100, 100));
        assert_eq!(
            crop_bounds(400, 200, &s, right).unwrap(),
            (300, 50, 100, 100)
        );
        let a = transform_with_crop(&source, &s, left).unwrap().to_rgba8();
        let b = transform_with_crop(&source, &s, right).unwrap().to_rgba8();
        assert_eq!(a.dimensions(), (100, 100));
        assert_eq!(a.get_pixel(50, 50).0, [255, 0, 0, 255]);
        assert_eq!(b.get_pixel(50, 50).0, [0, 0, 255, 255]);
        let larger = Settings {
            width: 300,
            height: 300,
            ..s
        };
        assert!(transform_with_crop(&source, &larger, left).is_err());
    }

    #[test]
    fn fit_preserves_ratio_without_upscaling() {
        let src = DynamicImage::new_rgba8(400, 200);
        let mut s = Settings {
            width: 100,
            height: 100,
            ..Default::default()
        };
        let out = transform(&src, &s).unwrap();
        assert_eq!((out.width(), out.height()), (100, 50));
        s.width = 800;
        s.height = 800;
        let out = transform(&src, &s).unwrap();
        assert_eq!((out.width(), out.height()), (400, 200));
    }

    #[test]
    fn crop_and_padding_have_exact_dimensions() {
        let src = DynamicImage::new_rgba8(400, 200);
        let mut s = Settings {
            width: 100,
            height: 100,
            resize: Resize::Crop,
            ..Default::default()
        };
        let out = transform(&src, &s).unwrap();
        assert_eq!((out.width(), out.height()), (100, 100));
        s.width = 800;
        assert!(transform(&src, &s).is_err());
        s.resize = Resize::Pad;
        let out = transform(&src, &s).unwrap();
        assert_eq!((out.width(), out.height()), (800, 100));
    }

    #[test]
    fn supported_encoders_produce_decodable_images() {
        let src = DynamicImage::ImageRgba8(RgbaImage::from_pixel(32, 24, Rgba([20, 90, 160, 150])));
        for format in [Format::Png, Format::Jpeg, Format::WebP] {
            let s = Settings {
                format,
                ..Default::default()
            };
            let out = image::load_from_memory(&encode(&src, &s).unwrap()).unwrap();
            assert_eq!((out.width(), out.height()), (32, 24));
        }
    }

    #[test]
    fn move_preserves_original_and_handles_collisions() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-move-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let input = root.join("input");
        let output = root.join("output");
        let archive = root.join("archive");
        for dir in [&input, &output, &archive] {
            fs::create_dir_all(dir).unwrap();
        }
        let path = input.join("original.png");
        let s = Settings {
            format: Format::Png,
            resize: Resize::Original,
            ..Default::default()
        };
        let bytes = encode(&DynamicImage::new_rgba8(16, 16), &s).unwrap();
        fs::write(&path, &bytes).unwrap();
        fs::write(archive.join("original.png"), b"existing").unwrap();
        let exported = export(&path, &output, Some(&archive), &s).unwrap();
        assert!(exported.move_error.is_none());
        assert!(!path.exists());
        assert_eq!(fs::read(exported.original.unwrap()).unwrap(), bytes);
        assert_eq!(fs::read(archive.join("original.png")).unwrap(), b"existing");
        assert!(exported.output.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_export_retains_source() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-failed-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("bad.png");
        fs::write(&path, b"not an image").unwrap();
        let archive = root.join("archive");
        fs::create_dir(&archive).unwrap();
        let output = root.join("output");
        fs::create_dir(&output).unwrap();
        assert!(export(&path, &output, Some(&archive), &Settings::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"not an image");
        assert_eq!(fs::read_dir(&archive).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_files_and_originals_are_not_overwritten() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-test-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let original = root.join("source.png");
        fs::write(&original, b"original").unwrap();
        let result = write_new(&original, &root, "png", b"export").unwrap();
        assert_ne!(original, result);
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert_eq!(fs::read(&result).unwrap(), b"export");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn extreme_automatic_crop_is_bounded_before_resize() {
        let src = DynamicImage::new_rgba8(12000, 1);
        let s = Settings {
            width: 1,
            height: 12000,
            resize: Resize::Crop,
            upscale: true,
            ..Default::default()
        };
        let g = plan_geometry(12000, 1, &s, CropSelection::default()).unwrap();
        assert_eq!(g.crop, Some((6000, 0, 1, 1)));
        let result = transform(&src, &s).unwrap();
        assert_eq!((result.width(), result.height()), (1, 12000));
    }
    #[test]
    fn original_mode_ignores_unused_target_size() {
        let s = Settings {
            width: 0,
            height: 0,
            resize: Resize::Original,
            ..Default::default()
        };
        let p = crate::preferences::OutputProfile {
            name: "Original".into(),
            settings: s.clone(),
            ..Default::default()
        };
        crate::preferences::validate_profile(&p).unwrap();
        assert_eq!(
            plan_geometry(40, 20, &s, CropSelection::default())
                .unwrap()
                .output,
            (40, 20)
        );
    }
    #[test]
    fn card_cover_wallpaper_geometry_is_independent() {
        let card = Settings {
            width: 640,
            height: 360,
            resize: Resize::Manual,
            ..Default::default()
        };
        let cover = Settings {
            width: 800,
            height: 1200,
            resize: Resize::Manual,
            ..Default::default()
        };
        let wall = Settings {
            width: 3440,
            height: 1440,
            resize: Resize::Crop,
            upscale: true,
            ..Default::default()
        };
        for (s, target) in [
            (&card, (640, 360)),
            (&cover, (800, 1200)),
            (&wall, (3440, 1440)),
        ] {
            assert_eq!(
                plan_geometry(2400, 1800, s, CropSelection::default())
                    .unwrap()
                    .output,
                target
            );
        }
        assert!(!card.upscale && !cover.upscale);
        let mut denied = wall;
        denied.upscale = false;
        assert_eq!(
            plan_geometry(2400, 1800, &denied, CropSelection::default()),
            Err(GeometryError::UpscalingRequired)
        );
    }

    #[test]
    fn unchanged_transforms_borrow_source_pixels() {
        let source = DynamicImage::new_rgb8(40, 20);
        for resize in [Resize::Original, Resize::Fit] {
            let settings = Settings {
                resize,
                width: 40,
                height: 20,
                format: Format::Jpeg,
                ..Settings::default()
            };
            let crop = CropSelection::default();
            let transformed = transform_pixels(&source, &settings, crop).unwrap();
            match transformed {
                Cow::Borrowed(image) => assert!(std::ptr::eq(image, &source)),
                Cow::Owned(_) => panic!("Unchanged image was copied"),
            }
            let (bytes, dimensions) = encode_transformed(&source, &settings, crop).unwrap();
            assert_eq!(dimensions, (40, 20));
            assert_eq!(bytes, encode(&source, &settings).unwrap());
        }
    }

    #[test]
    fn encoding_opaque_rgb_and_rgba_produces_identical_bytes() {
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_fn(11, 7, |x, y| {
            Rgb([(x * 19) as u8, (y * 31) as u8, ((x + y) * 11) as u8])
        }));
        let rgba = DynamicImage::ImageRgba8(rgb.to_rgba8());
        for (format, lossless) in [
            (Format::Png, false),
            (Format::Jpeg, false),
            (Format::WebP, false),
            (Format::WebP, true),
        ] {
            let settings = Settings {
                format,
                lossless,
                ..Settings::default()
            };
            assert_eq!(
                encode(&rgb, &settings).unwrap(),
                encode(&rgba, &settings).unwrap()
            );
        }
    }
}
