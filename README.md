<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — Local image processing by RendoXar" width="100%">

**Fast, focused, local image conversion.**

Windows x64 · Rust · GPL-3.0 · DE / EN

[Downloads](https://github.com/RendoXar/ImageXar/releases) · [Deutsch](README.de.md)

</div>

## What ImageXar does

- Import individual images or folders, including drag and drop and optional subfolders.
- Convert to WebP (lossy or lossless), JPEG and PNG.
- Resize proportionally, crop to exact dimensions, pad with a solid background or retain the original size.
- Save, edit and delete named custom dimension presets.
- Compare real encoded previews, dimensions, sizes and compression savings.
- Export batches locally, with per-file results and cancellation between images.
- Optionally move originals to a separate folder after a verified export.

No accounts, cloud processing, telemetry, Electron or Node.js.

## Getting started

Download a Windows x64 ZIP from [Releases](https://github.com/RendoXar/ImageXar/releases) once published. Extract it and run `ImageXar.exe`. No Rust installation is needed for the prebuilt executable. The portable executable is unsigned; Windows may show a SmartScreen warning. Check the published SHA-256 checksum before running it.

1. Add images.
2. Select a size preset or set your own dimensions; choose format and quality.
3. Inspect the preview and select the output folder.
4. Click **Convert**.

### Original protection

Moving originals is **off by default every time the application starts**. Enabling it requires a different destination folder and confirmation. Exports and archived originals use exclusive new filenames; conflicts are numbered. Before removing the source, ImageXar verifies the exported image and compares the original copy byte-for-byte. An unsuccessful move is reported separately from the already written export. Do not edit or replace source files concurrently during processing. Original content is preserved, but filesystem timestamps and permissions are not guaranteed to be copied.

Presets, folder selections and language are stored locally in `%APPDATA%\ImageXar\settings.json` on Windows. The program itself is portable; its preferences are per user.

## Formats and limits

Input: PNG, JPEG, WebP, TIFF, GIF, BMP (first image/frame). Output: WebP, JPEG, PNG, 8 bits per channel. EXIF orientation is applied; source EXIF, XMP and ICC data are not copied. No ICC color management, AVIF or animation export. One output configuration per batch. Maximum source file size 64 MiB, 12,000 pixels per edge and 80 megapixels; up to 1,000 files per batch.

## Build from source

Install stable Rust with the Windows MSVC toolchain and Visual Studio C++ Build Tools.

```powershell
cargo test
cargo build --release
```

Executable: `target/release/imagexar.exe`.

The application uses egui/eframe, image, rfd, libwebp through a Rust binding and serde/serde_json for local preferences. The [manual Windows workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) builds and tests the source and can prepare a draft release.

## Status

**0.3.0 — release candidate.** The 0.2.0 Windows build and four original core tests passed. The new custom presets and original relocation require the new build and a local smoke test before publication.

GPL-3.0-only · [License](LICENSE) · by RendoXar
