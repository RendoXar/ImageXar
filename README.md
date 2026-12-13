# ImageXar

**Local image conversion and resizing.** A compact Rust desktop tool by RendoXar.

Development version 0.2.0 · Windows x64 first · German / English.

ImageXar is independent of RendoXar HQ and the older GFX Studio. It uses a neutral graphite interface, no accounts, no telemetry and no network-based image processing.

## Xar Design Master

Compact custom title bar with native minimize, maximize, drag and resize commands, an embedded original slate banner, cyan accents and shared vector icons. Real file thumbnails are loaded on demand, and selecting a file automatically generates its encoded preview. Preview zoom displays the bounded preview image rather than the full-resolution original.

## Features

- Select files or folders, or drop images into the window.
- Import PNG, JPEG, WebP, TIFF, GIF and BMP (first image/frame only).
- Export WebP (lossy or lossless), JPEG and PNG.
- Original size, proportional resize, centered crop or padding.
- Common size presets, custom dimensions and quality.
- Compare the original with the actual encoded preview and file sizes.
- Batch processing with progress, per-file results and cancellation between images.
- Choose an output folder. Original files are read-only; existing outputs are never overwritten.
- Source metadata is not copied to the output; EXIF orientation is applied before encoding.

The current development version uses one export configuration per batch and 8-bit output. No automatic original relocation, custom saved profiles, AVIF support, interactive crop handles, metadata retention or adaptive blurred background yet. ICC profiles are not preserved or color-managed. Metadata removal does not remove visible watermarks.

## Build from source

Install stable Rust (MSVC toolchain on Windows) and Visual Studio C++ Build Tools, then run in this repository:

```powershell
cargo test
cargo run --release
```

For a standalone executable:

```powershell
cargo build --release
```

Windows executable: `target/release/imagexar.exe`.

The application is written in Rust, using egui/eframe, image and native file dialogs (rfd). WebP encoding uses libwebp through a Rust binding; there is no Electron, Node.js or JavaScript. No separate custom engine.

## Source layout

- `src/main.rs` — desktop entry point
- `src/theme.rs` — reusable Xar color, vector icons and spacing standard
- `src/chrome.rs` — custom title bar, window commands and embedded banner
- `src/app.rs` — interface and batch workflow
- `src/processing.rs` — conversion and original protection, with four focused unit tests

- `assets/xar-banner.webp` — independent generated artwork, 960 × 76 pixels; embedded in the executable.

## Development status

Windows builds #1 and #2 (0.1.0 and 0.1.1) compiled and passed core tests; both applications were started successfully. Version 0.2.0 implements the Xar Design Master. Compilation and native visual/resize checks are pending. This is not a production release.

GPL-3.0-only · by RendoXar.
