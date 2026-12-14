<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — by RendoXar" width="100%">

**Local image conversion, precise resizing and batch export.**

Windows x64 · Rust · GPL-3.0-only

[Downloads](https://github.com/RendoXar/ImageXar/releases/latest) · [Source](https://github.com/RendoXar/ImageXar) · [Report an issue](https://github.com/RendoXar/ImageXar/issues) · [Xar family](https://github.com/RendoXar#xar-utility-family)

[English](README.md) · [Deutsch](README.de.md)

</div>

---

## Overview

ImageXar is a portable Windows utility for preparing images for websites, digital collections and desktop wallpapers. It performs all image processing locally, without an account, internet connection or separate runtime installation.

**Planned milestone:** [ImageXar 0.7.0 – THE SEAMLESS UPDATE (design specification, German)](docs/IMAGEXAR-0.7.0-SPEC.md). The following feature descriptions refer to the current implementation, not the planned redesign.

## Features

| Area | Capabilities |
| --- | --- |
| Import | Files, folders, drag and drop, optional subfolders |
| Convert | WebP (lossy or lossless), JPEG, PNG |
| Resize | Original dimensions, proportional fit, centered crop, interactive crop, padding |
| Output profiles | Full named configurations, optional independent folders and filename suffixes; quick output |
| Preview | Original and actual encoded output, dimensions, file sizes and savings |
| Batch export | Multiple independent outputs from one original, per-profile results, cancellation between outputs |
| Originals | Optional relocation after verified export and verified original copy |

Interactive crop selections are independent for each image. Images without a manual selection use the centered crop.

## Output profiles and multi-export

The output panel separates **Export** (single or multiple outputs, profile selection, archive switch and job summary), **Profiles** (central editing) and **Folders** (default destination and originals folder). Single output uses exactly one profile or Quick output; the separately saved multiple-output selection remains intact. Multiple output uses checkboxes. The preview selector above the output image lists active outputs. Folder controls show the folder name and reveal the full path on hover. Each profile stores dimensions, resize, format, quality, optional destination and filename suffix. Profiles without a destination use the default output folder. Each output is calculated from the captured original; only after all outputs verify can the original be moved to the shared originals folder. Partial failures retain successful exports and the source. Legacy dimension presets are copied into disabled profiles using the last saved conversion settings. New profiles are disabled in the multiple-output selection until selected. Settings and confirmation dialogs stay centered inside the main application.

## Download and use

1. Download the Windows x64 ZIP from [the latest release](https://github.com/RendoXar/ImageXar/releases/latest).
2. Compare the ZIP with its published SHA-256 checksum, extract the package and run `ImageXar.exe`.
3. Add images, select dimensions, resize mode, output format and quality.
4. Choose an output folder, inspect the preview and start conversion.

The prebuilt executable requires neither Rust nor an installer. It is not digitally signed; Windows may display a security warning. Only run a package obtained from a trusted source.

To calculate the checksum in PowerShell:

```powershell
Get-FileHash -LiteralPath '.\YOUR-DOWNLOADED-FILE.zip' -Algorithm SHA256
```

Replace `YOUR-DOWNLOADED-FILE.zip` with the actual name of the downloaded ZIP.

## Original protection

Normal conversion leaves the originals in place. Optional relocation requires a separate original destination, different from the output and the source directory. Since version 0.4.4, the relocation switch is remembered across restarts; it defaults to off for new installations and older preferences. Every relocation batch still requires explicit confirmation.

ImageXar reserves new filenames without overwriting existing files. It verifies all requested exports and compares the original copy byte-for-byte before removing the source. Cancellation or partial failure retains the original if not already moved; completed exports remain. If relocation fails, the export is retained and the error is reported. Do not edit or replace source files concurrently. Filesystem timestamps and permissions are not guaranteed to be preserved.

## Formats and limits

| | Specification |
| --- | --- |
| Input | PNG, JPEG, WebP, TIFF, GIF, BMP (first image/frame) |
| Output | WebP, JPEG, PNG; 8 bits per channel |
| Maximum source size | 64 MiB |
| Maximum dimensions | 12,000 px per edge, 80 megapixels |
| Batch limit | 1,000 images |

EXIF orientation is applied. Source EXIF, XMP and ICC payloads are not copied. ICC color management, AVIF and animation export are not supported. Keeping original dimensions does not imply a byte-identical or color-managed export.

## Updates

Open **Settings** in the footer to check for published releases. Optional startup checks are off by default. Download, SHA-256 verification and installation are separate steps; installation requires approval and restarts the portable executable. Use the standard executable filename and a writable program directory. A temporary helper waits for the application to exit, retains a recovery copy until startup is confirmed and cleans its own files after success. For updates initiated by this version, launch failure, early process exit or a missing startup confirmation after 40 seconds triggers automatic restoration. Only the launched replacement process is terminated if needed; the recovery copy is kept until the restored application confirms startup. If restoration cannot be confirmed, retain the recovery directory for manual recovery. Known staging files are cleaned after confirmed success or rollback; interrupted cleanup may leave files. The first update from an older version still uses that version's helper. Unsigned releases are verified by HTTPS and SHA-256, not by publisher signature.

## Local data and privacy

Settings are stored in `%APPDATA%\RendoXar\ImageXar\settings.json`. This includes output profiles, selected directories, conversion options, language and the relocation switch. Preview textures and crop selections stay in memory.

No telemetry or accounts. Optional update checks contact GitHub; no image files are uploaded. No persistent preview cache, application registry entries, background service or permanent logs. The explicit local-settings reset removes ImageXar preferences, not images or other Xar applications. See [Xar Clean Storage Standard](https://github.com/RendoXar/ImageXar/blob/main/docs/XAR-CLEAN-STORAGE.md).

## Build from source

Requirements: stable Rust with the Windows MSVC toolchain and Visual Studio C++ Build Tools, including the Windows SDK.

```powershell
cargo test
cargo build --release
```

Executable: `target/release/imagexar.exe`. The [Windows workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) runs tests, builds the executable and prepares a draft release on version-file changes on main. Manual builds remain available; publication is explicit.

Built with Rust, egui/eframe, image, libwebp, rfd and serde. Release history and binaries are available under [Releases](https://github.com/RendoXar/ImageXar/releases).

## License

ImageXar is free and open-source software under the [GNU General Public License v3.0 only](LICENSE).

---

<div align="center">

**Xar utility family · by RendoXar**

Standalone. Local. Focused on what matters.

[RENDOXAR HQ](https://rendoxar.de/) · [GitHub](https://github.com/RendoXar)

</div>
