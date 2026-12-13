//! Image conversion; never writes to the source file.
use image::{
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
    imageops::{self, FilterType},
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader,
    Limits, Rgb, RgbImage, Rgba, RgbaImage,
};
use std::{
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format { WebP, Jpeg, Png }

impl Format {
    pub fn extension(self) -> &'static str {
        match self { Self::WebP => "webp", Self::Jpeg => "jpg", Self::Png => "png" }
    }
    pub fn label(self) -> &'static str {
        match self { Self::WebP => "WebP", Self::Jpeg => "JPEG", Self::Png => "PNG" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resize { Original, Fit, Crop, Pad }

#[derive(Debug, Clone, PartialEq, Eq)]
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
            width: 1920, height: 1080, resize: Resize::Fit, format: Format::WebP,
            quality: 90, lossless: false, upscale: false, background: [255; 3],
        }
    }
}

fn dimensions_ok(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_EDGE || h > MAX_EDGE
        || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Image dimensions exceed the supported limits (12,000 px / 80 MP).".into());
    }
    Ok(())
}

pub fn supported(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn load(path: &Path) -> Result<(DynamicImage, u64)> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("Not a regular image file, or larger than 64 MiB.".into());
    }
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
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
    Ok((image, meta.len()))
}

pub fn transform(source: &DynamicImage, s: &Settings) -> Result<DynamicImage> {
    dimensions_ok(source.width(), source.height())?;
    if !(1..=100).contains(&s.quality) { return Err("Quality must be 1–100.".into()); }
    if s.resize == Resize::Original { return Ok(source.clone()); }
    dimensions_ok(s.width, s.height)?;
    let filter = FilterType::Lanczos3;
    let (w, h) = (source.width(), source.height());
    match s.resize {
        Resize::Original => Ok(source.clone()),
        Resize::Fit => {
            if !s.upscale && w <= s.width && h <= s.height { Ok(source.clone()) }
            else { Ok(source.resize(s.width, s.height, filter)) }
        }
        Resize::Crop => {
            if !s.upscale && (w < s.width || h < s.height) {
                return Err("Exact crop would require upscaling. Choose Fit, Pad or allow upscaling.".into());
            }
            Ok(source.resize_to_fill(s.width, s.height, filter))
        }
        Resize::Pad => {
            let fitted = if !s.upscale && w <= s.width && h <= s.height {
                source.clone()
            } else { source.resize(s.width, s.height, filter) };
            let [r, g, b] = s.background;
            let mut canvas = RgbaImage::from_pixel(s.width, s.height, Rgba([r, g, b, 255]));
            let x = i64::from((s.width - fitted.width()) / 2);
            let y = i64::from((s.height - fitted.height()) / 2);
            imageops::overlay(&mut canvas, &fitted.to_rgba8(), x, y);
            Ok(DynamicImage::ImageRgba8(canvas))
        }
    }
}

pub fn encode(image: &DynamicImage, s: &Settings) -> Result<Vec<u8>> {
    let (w, h) = (image.width(), image.height());
    dimensions_ok(w, h)?;
    if !(1..=100).contains(&s.quality) { return Err("Quality must be 1–100.".into()); }
    // Pixel-only encoders: no source EXIF, XMP or ICC payload is copied.
    let mut bytes = Vec::new();
    match s.format {
        Format::Png => {
            let pixels = image.to_rgba8();
            PngEncoder::new(&mut bytes).write_image(pixels.as_raw(), w, h, ExtendedColorType::Rgba8)?;
        }
        Format::Jpeg => {
            let mut flat = RgbImage::new(w, h);
            for (dst, src) in flat.pixels_mut().zip(image.to_rgba8().pixels()) {
                let a = u32::from(src[3]);
                let blend = |i: usize| ((u32::from(src[i]) * a
                    + u32::from(s.background[i]) * (255-a) + 127) / 255) as u8;
                *dst = Rgb([blend(0), blend(1), blend(2)]);
            }
            JpegEncoder::new_with_quality(&mut bytes, s.quality)
                .encode(flat.as_raw(), w, h, ExtendedColorType::Rgb8)?;
        }
        Format::WebP => {
            let pixels = image.to_rgba8();
            let encoder = webp::Encoder::from_rgba(pixels.as_raw(), w, h);
            bytes = encoder.encode_simple(s.lossless, f32::from(s.quality))
                .map_err(|e| format!("WebP encoding failed: {e:?}"))?.to_vec();
        }
    }
    Ok(bytes)
}

/// Reserve a new filename atomically. Existing files are never replaced.
/// A partial output is removed if writing fails.
pub fn write_new(source: &Path, directory: &Path, extension: &str, bytes: &[u8]) -> Result<PathBuf> {
    if !["webp", "jpg", "png"].contains(&extension) {
        return Err("Unsupported output extension.".into());
    }
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    for index in 0..10_000 {
        let name = if index == 0 { format!("{stem}.{extension}") }
            else { format!("{stem}-{index}.{extension}") };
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

pub fn convert(path: &Path, output: &Path, s: &Settings) -> Result<PathBuf> {
    let (source, _) = load(path)?;
    let image = transform(&source, s)?;
    let bytes = encode(&image, s)?;
    write_new(path, output, s.format.extension(), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_preserves_ratio_without_upscaling() {
        let src = DynamicImage::new_rgba8(400, 200);
        let mut s = Settings { width: 100, height: 100, ..Default::default() };
        let out = transform(&src, &s).unwrap();
        assert_eq!((out.width(), out.height()), (100, 50));
        s.width = 800; s.height = 800;
        let out = transform(&src, &s).unwrap();
        assert_eq!((out.width(), out.height()), (400, 200));
    }

    #[test]
    fn crop_and_padding_have_exact_dimensions() {
        let src = DynamicImage::new_rgba8(400, 200);
        let mut s = Settings { width: 100, height: 100, resize: Resize::Crop, ..Default::default() };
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
            let s = Settings { format, ..Default::default() };
            let out = image::load_from_memory(&encode(&src, &s).unwrap()).unwrap();
            assert_eq!((out.width(), out.height()), (32, 24));
        }
    }

    #[test]
    fn existing_files_and_originals_are_not_overwritten() {
        let root = std::env::temp_dir().join(format!("imagexar-test-{}-{:?}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let original = root.join("source.png");
        fs::write(&original, b"original").unwrap();
        let result = write_new(&original, &root, "png", b"export").unwrap();
        assert_ne!(original, result);
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert_eq!(fs::read(&result).unwrap(), b"export");
        fs::remove_dir_all(root).unwrap();
    }
}
