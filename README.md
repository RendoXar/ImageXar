<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — by RendoXar" width="100%">

**Local image conversion, precise resizing and batch export.**

**Available** · Windows x64 · Rust · GPL-3.0-only

[Downloads](https://github.com/RendoXar/ImageXar/releases/latest) · [Source](https://github.com/RendoXar/ImageXar) · [Report an issue](https://github.com/RendoXar/ImageXar/issues) · [Xar family](https://github.com/RendoXar#02--xar-utility-family)

[English](README.md) · [Deutsch](README.de.md)

</div>

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="overview"></a>

## 01 / Overview

ImageXar is a portable Windows utility for preparing images for websites, digital collections and desktop wallpapers. It performs all image processing locally, without an account, internet connection or separate runtime installation.

**Source version:** ImageXar 0.7.0 (THE SEAMLESS UPDATE). See [Releases](https://github.com/RendoXar/ImageXar/releases) for published downloads and the [specification](docs/IMAGEXAR-0.7.0-SPEC.md) and [quality audit](docs/IMAGEXAR-0.7.0-FINAL-QUALITY.md) for development and verification details.

<a name="features"></a>

## 02 / Features

| Area | Capabilities |
| --- | --- |
| 📂 **Import** | Files, folders, drag and drop, optional subfolders |
| 🔄 **Convert** | WebP (lossy or lossless), JPEG, PNG |
| 📐 **Resize** | Original dimensions, proportional fit, centered crop, confirmed manual crop, padding |
| ⚙️ **Output profiles** | Independent sizes, formats, quality, upscaling permission, destinations and suffixes; quick output |
| 🔎 **Preview** | Original and actual encoded output, dimensions, file sizes and savings |
| 📦 **Batch export** | Independent outputs from the original, preflight, explicit conversion, cancellation and targeted retry |
| 🛡️ **Originals** | Optional relocation only after verified exports, verified original copy and separate consent |

<a name="guided-workflow-070-source"></a>

## 03 / Guided workflow (0.7.0 source)

1. **Images:** import files or folders.
2. **Outputs:** select one or several profiles; change the working copies without silently changing saved templates.
3. **Crop:** confirm each required manual crop. Automatic outputs skip this step; optional preview remains available.
4. **Review:** check dimensions, destinations and conflicts, then explicitly start conversion.
5. **Results:** review successes, failures and pending outputs; retry eligible work without recreating successful exports.

Profiles and locations are separate configuration views. Every output uses the original, not another export. A manual crop must be explicitly confirmed; a centered automatic crop is a separate method.

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="download-and-use"></a>

## 04 / Download and use

Download the Windows x64 ZIP from [the latest release](https://github.com/RendoXar/ImageXar/releases/latest), compare the SHA-256 checksum, extract and run `ImageXar.exe`.

The prebuilt executable requires neither Rust nor an installer. It is not digitally signed; Windows may display a security warning. Only run a package obtained from a trusted source.

To calculate the checksum in PowerShell:

```powershell
Get-FileHash -LiteralPath '.\YOUR-DOWNLOADED-FILE.zip' -Algorithm SHA256
```

Replace `YOUR-DOWNLOADED-FILE.zip` with the actual name of the downloaded ZIP.

<a name="original-protection"></a>

## 05 / Original protection

Normal conversion leaves the originals in place. Optional relocation requires a separate original destination, different from the output and the source directory. Since version 0.4.4, the relocation switch is remembered across restarts; it defaults to off for new installations and older preferences. Every relocation batch still requires explicit confirmation.

ImageXar reserves new filenames without overwriting existing files. It verifies all requested exports and compares the original copy byte-for-byte before removing the source. Cancellation or partial failure retains the original if not already moved; completed exports remain. If relocation fails, the export is retained and the error is reported. Do not edit or replace source files concurrently. Filesystem timestamps and permissions are not guaranteed to be preserved.

<a name="formats-and-limits"></a>

## 06 / Formats and limits

| | Specification |
| --- | --- |
| Input | PNG, JPEG, WebP, TIFF, GIF, BMP (first image/frame) |
| Output | WebP, JPEG, PNG; 8 bits per channel |
| Maximum source size | 64 MiB |
| Maximum dimensions | 12,000 px per edge, 80 megapixels |
| Batch limit | 1,000 images |

EXIF orientation is applied. Source EXIF, XMP and ICC payloads are not copied. ICC color management, AVIF and animation export are not supported. Keeping original dimensions does not imply a byte-identical or color-managed export.

<a name="updates"></a>

## 07 / Updates

Open **Settings** in the footer to check for published releases. Optional startup checks are off by default. Download, SHA-256 verification and installation are separate steps; installation requires approval and restarts the portable executable. Use the standard executable filename and a writable program directory. A temporary helper waits for the application to exit, retains a recovery copy until startup is confirmed and cleans its own files after success. For updates initiated by this version, launch failure, early process exit or a missing startup confirmation after 40 seconds triggers automatic restoration. Only the launched replacement process is terminated if needed; the recovery copy is kept until the restored application confirms startup. If restoration cannot be confirmed, retain the recovery directory for manual recovery. Known staging files are cleaned after confirmed success or rollback; interrupted cleanup may leave files. The first update from an older version still uses that version's helper. Unsigned releases are verified by HTTPS and SHA-256, not by publisher signature.

<a name="local-data-and-privacy"></a>

## 08 / Local data and privacy

Settings are stored in `%APPDATA%\RendoXar\ImageXar\settings.json`. This includes output profiles, selected directories, conversion options, language and the relocation switch. Preview textures and crop selections stay in memory.

No telemetry or accounts. Optional update checks contact GitHub; no image files are uploaded. No persistent preview cache, application registry entries, background service or permanent logs. The explicit local-settings reset removes ImageXar preferences, not images or other Xar applications. See [Xar Clean Storage Standard](https://github.com/RendoXar/ImageXar/blob/main/docs/XAR-CLEAN-STORAGE.md).

<a name="architecture"></a>

## 09 / Architecture

See [module responsibilities and safety contract](docs/ARCHITECTURE.md).

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="build-from-source"></a>

## 10 / Build from source

Requirements: Rust 1.100.1 (the release build toolchain) with the Windows MSVC toolchain and Visual Studio C++ Build Tools, including the Windows SDK.

```powershell
cargo test --locked
cargo build --locked --release
```

Executable: `target/release/imagexar.exe`. The [Windows workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) runs tests, builds the executable and prepares a draft release on version-file changes on main. Manual builds remain available; publication is explicit.

Built with Rust, egui/eframe, image, libwebp, rfd and serde. Release history and binaries are available under [Releases](https://github.com/RendoXar/ImageXar/releases).

<a name="license"></a>

## 11 / License

ImageXar is free and open-source software under the [GNU General Public License v3.0 only](LICENSE).

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<div align="center">

**Xar utility family · by RendoXar**

**Professional Software. Unprofessional Developers.**

*Compact. Consistent. Focused.*

Standalone. Local. Focused on what matters.

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="66%">

Quality Assurance by **IG Stein.**

[RENDOXAR HQ](https://rendoxar.de/) · [GitHub](https://github.com/RendoXar)

</div>
