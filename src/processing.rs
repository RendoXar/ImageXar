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

pub fn dimensions_ok(w: u32, h: u32) -> Result<()> {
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

/// Reserve a new filename atomically without replacing an existing file.
fn write_unique(source: &Path, directory: &Path, extension: &std::ffi::OsStr, bytes: &[u8]) -> Result<PathBuf> {
    let stem = source.file_stem().unwrap_or_else(|| std::ffi::OsStr::new("image"));
    for index in 0..10_000 {
        let mut name = stem.to_os_string();
        if index != 0 { name.push(format!("-{index}")); }
        if !extension.is_empty() { name.push("."); name.push(extension); }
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

pub fn write_new(source: &Path, directory: &Path, extension: &str, bytes: &[u8]) -> Result<PathBuf> {
    if !["webp", "jpg", "png"].contains(&extension) {
        return Err("Unsupported output extension.".into());
    }
    write_unique(source, directory, std::ffi::OsStr::new(extension), bytes)
}

pub fn convert(path: &Path, output: &Path, s: &Settings) -> Result<PathBuf> {
    let (source, _) = load(path)?;
    let image = transform(&source, s)?;
    let bytes = encode(&image, s)?;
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
    let Some(archive) = archive else {
        return Ok(Export { output: convert(path, output, s)?, original: None, move_error: None });
    };
    let output = output.canonicalize()?;
    let archive = archive.canonicalize()?;
    let source_dir = path.parent().ok_or("Source has no parent directory")?.canonicalize()?;
    if archive == output || archive == source_dir {
        return Err("Original destination must differ from the output and source folders.".into());
    }
    if !archive.is_dir() || !output.is_dir() {
        return Err("Both destinations must be existing directories.".into());
    }
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err("Source exceeds the 64 MiB limit.".into());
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
    (&mut source_file).take(MAX_BYTES + 1).read_to_end(&mut original)?;
    if original.len() as u64 > MAX_BYTES { return Err("Source exceeds the 64 MiB limit.".into()); }
    let (source, _) = load(path)?;
    let transformed = transform(&source, s)?;
    let bytes = encode(&transformed, s)?;
    let dest = write_new(path, &output, s.format.extension(), &bytes)?;
    let mut result = Export { output: dest, original: None, move_error: None };
    let relocated = (|| -> Result<PathBuf> {
        if fs::read(&result.output)? != bytes {
            return Err("Export verification failed. Original retained.".into());
        }
        let decoded = image::load_from_memory(&bytes)?;
        if (decoded.width(), decoded.height()) != (transformed.width(), transformed.height()) {
            return Err("Export dimensions did not verify. Original retained.".into());
        }
        if fs::read(path)? != original {
            return Err("Source changed during export. Original retained.".into());
        }
        let dest = write_unique(path, &archive, path.extension().unwrap_or_default(), &original)?;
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
    fn move_preserves_original_and_handles_collisions() {
        let root = std::env::temp_dir().join(format!("imagexar-move-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let input=root.join("input"); let output=root.join("output"); let archive=root.join("archive");
        for dir in [&input,&output,&archive] {fs::create_dir_all(dir).unwrap();}
        let path=input.join("original.png");
        let s=Settings { format:Format::Png, resize:Resize::Original, ..Default::default() };
        let bytes=encode(&DynamicImage::new_rgba8(16,16),&s).unwrap();
        fs::write(&path,&bytes).unwrap();
        fs::write(archive.join("original.png"),b"existing").unwrap();
        let exported=export(&path,&output,Some(&archive),&s).unwrap();
        assert!(exported.move_error.is_none());
        assert!(!path.exists());
        assert_eq!(fs::read(exported.original.unwrap()).unwrap(),bytes);
        assert_eq!(fs::read(archive.join("original.png")).unwrap(),b"existing");
        assert!(exported.output.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_export_retains_source() {
        let root=std::env::temp_dir().join(format!("imagexar-failed-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&root).unwrap();
        let path=root.join("bad.png");
        fs::write(&path,b"not an image").unwrap();
        let archive=root.join("archive");fs::create_dir(&archive).unwrap();
        let output=root.join("output");fs::create_dir(&output).unwrap();
        assert!(export(&path,&output,Some(&archive),&Settings::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(),b"not an image");
        assert_eq!(fs::read_dir(&archive).unwrap().count(),0);
        fs::remove_dir_all(root).unwrap();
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
