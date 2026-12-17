<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — by RendoXar" width="100%">

**Local image conversion, precise resizing and batch export — with a lightweight SEAMLESS interface.**

**Available** · Windows x64 · Rust · GPL-3.0-only

[Downloads](https://github.com/RendoXar/ImageXar/releases/latest) · [Source](https://github.com/RendoXar/ImageXar) · [Report an issue](https://github.com/RendoXar/ImageXar/issues) · [Xar family](https://github.com/RendoXar#02--xar-utility-family)

[English](README.md) · [Deutsch](README.de.md)

</div>

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="overview"></a>

## 01 / Overview

ImageXar is a portable Windows utility for preparing images for websites, digital collections and desktop wallpapers. It performs all image processing locally, without an account, internet connection or separate runtime installation.

**Published: [ImageXar 0.8.3 — FINAL UI POLISH](https://github.com/RendoXar/ImageXar/releases/tag/v0.8.3).** This release marks the provisional conclusion of the current development milestone. Further development is not ruled out.

### Lightweight by design

- **Software rendering:** Slint 1.17.1 replaces egui and the previous renderer without an active GPU renderer. The SEAMLESS workflow and established image-processing core remain intact.
- **Lower observed memory after work:** the project owner reported approximately 55 MB in Task Manager before the migration and about 5 MB after completing work in the tested Slint development candidate. This is not a matched private-commit measurement, final-release benchmark or guaranteed memory requirement. Actual usage depends on images, workload and system.
- **Isolated native dialogs:** file and folder selection runs in a temporary separate process of the same executable. Cancellation preserves the current selection; no additional resident service or separate executable is required.

See [Releases](https://github.com/RendoXar/ImageXar/releases) for downloads, the [release notes](RELEASE-NOTES.md) for the current release, the [Slint port record](docs/SLINT-PORT.md) for technical evidence, and the [0.7.0 specification](docs/IMAGEXAR-0.7.0-SPEC.md) for the established workflow.

### SEAMLESS workspace

The published interface is a reference for the approved [XAR DESIGN MASTER 1.1 — SLINT REVISION](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-SEAMLESS-UI.md); this does not imply new native acceptance.

- **0.8.1:** regular typography, restrained graphite actions, tabbed settings, optional category subfolders and grouped identical collision notices.
- **0.8.2:** responsive thumbnail gallery with columns adapting to window width; only the gallery scrolls. Compact import controls and side-by-side global output/archive folders in Images replace the separate Locations page. The two-column profile editor groups dimensions, presets and resize on the left, format and quality on the right, and destination/suffix below. Quality supports a slider and numeric input. Settings tabs and Profiles navigation use subtle focus underlines; redundant footer text is removed.
- **0.8.3:** Settings moves beside Profiles in the upper navigation. The existing cyan Update available indication appears when download or installation is ready and opens the Updates tab. Checkboxes and switches are vertically aligned; inactive labels are muted, active selections remain cyan, and navigation clears stale page status. No changes to the processing engine, dependencies or updater backend.

<a name="features"></a>

## 02 / Features

| Area | Capabilities |
| --- | --- |
| 📂 **Import & gallery** | Files, folders, drag and drop, optional recursive import, responsive thumbnail tiles with file names and metadata |
| 🔄 **Convert** | WebP (lossy or lossless), JPEG, PNG |
| 📐 **Resize** | Original dimensions, proportional fit, centered crop, confirmed manual crop, padding |
| ⚙️ **Output profiles** | Independent sizes, formats, quality, upscaling permission, destinations and suffixes; compact editor, slider/numeric quality and quick output |
| 🗂️ **Category folders & locations** | Optional profile-name subfolder under the global output folder; integrated output/archive controls in Images |
| 🔎 **Preview** | Original and actual encoded output, dimensions, file sizes and savings |
| 📦 **Batch export** | Independent outputs from the original, preflight, explicit conversion, cancellation and targeted retry |
| 🛡️ **Originals** | Optional relocation only after verified exports, verified original copy and separate consent |
| ⚡ **Resource efficiency** | Software-rendered UI, bounded thumbnails and temporary isolated native file/folder dialogs |
| 🔃 **Integrated updater** | Optional checks, SHA-256 verification, explicit installation and startup recovery |

<a name="guided-workflow-070-source"></a>

## 03 / Guided workflow

1. **Images:** import files or folders, select images in the responsive gallery and set global output and optional original archive folders.
2. **Outputs:** select one or several profiles; change the working copies without silently changing saved templates.
3. **Crop:** confirm each required manual crop. Automatic outputs skip this step; optional preview remains available.
4. **Review:** check dimensions, effective destinations and conflicts (identical collision notices are grouped), then explicitly start conversion.
5. **Results:** review successes, failures and pending outputs; retry eligible work without recreating successful exports.

Profiles remain a separate management view. Global folders are managed in Images; review shortcuts use the same preferences. Every output uses the original, not another export. A manual crop must be explicitly confirmed; a centered automatic crop is a separate method.

**Optional category folders:** a named profile can use its validated name as one subfolder of the global output directory. The option is off by default and preserves the previous explicit destination. Review checks the effective path; the folder is created only during export if needed. Invalid names and redirected category directories are rejected. Quick output is unchanged. An empty newly created folder may remain after a failed export.

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="download-and-use"></a>

## 04 / Download and use

Download the Windows x64 ZIP from [the latest release](https://github.com/RendoXar/ImageXar/releases/latest), compare the SHA-256 checksum against `SHA256SUMS.txt`, extract and run `ImageXar.exe`.

The prebuilt executable requires neither Rust nor an installer. It is not digitally signed; Windows may display a security warning. Only run a package obtained from a trusted source.

To calculate the checksum in PowerShell:

```powershell
Get-FileHash -LiteralPath '.\YOUR-DOWNLOADED-FILE.zip' -Algorithm SHA256
```

Replace `YOUR-DOWNLOADED-FILE.zip` with the actual name of the downloaded ZIP.

<a name="original-protection"></a>

## 05 / Original protection

Normal conversion leaves the originals in place. Optional relocation requires a separate original destination, different from the output and the source directory. Since version 0.4.4, the relocation switch is remembered across restarts; it defaults to off for new installations and older preferences. Selecting an archive folder does not authorize moving originals. Every relocation batch still requires separate explicit confirmation.

ImageXar reserves new filenames without overwriting existing files. It verifies all requested exports and compares the original copy byte-for-byte before removing the source. Cancellation or partial failure retains the original if not already moved; completed exports remain. If relocation fails, the export is retained and the error is reported. Do not edit or replace source files concurrently. Filesystem timestamps and permissions are not guaranteed to be preserved. Filesystem checks are not a transaction against concurrent external changes or power loss.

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

Open the **Updates** tab in Settings to check for published releases. Settings is next to Profiles in the top navigation. When a download or installation is ready, the cyan Update available indication opens the Updates tab. Optional startup checks are off by default. Download, SHA-256 verification and installation are separate steps; installation requires approval and restarts the portable executable. Use the standard executable filename and a writable program directory. A temporary helper waits for the application to exit, retains a recovery copy until startup is confirmed and cleans its own files after success. For updates initiated by this version, launch failure, early process exit or a missing startup confirmation after 40 seconds triggers automatic restoration. Only the launched replacement process is terminated if needed; the recovery copy is kept until the restored application confirms startup. If restoration cannot be confirmed, retain the recovery directory for manual recovery. Known staging files are cleaned after confirmed success or rollback; interrupted cleanup may leave files. The first update from an older version (including 0.7.0) still uses that version's helper. The new helper rechecks update-file integrity immediately before replacement. Unsigned releases are verified by HTTPS and SHA-256, not by publisher signature.

<a name="local-data-and-privacy"></a>

## 08 / Local data and privacy

Settings are stored in `%APPDATA%\RendoXar\ImageXar\settings.json`. This includes output profiles (including the category-folder option), selected directories, conversion options, language and the relocation switch. Preview textures and crop selections stay in memory.

No telemetry or accounts. Optional update checks contact GitHub; no image files are uploaded. No persistent preview cache, application registry entries, background service or permanent logs. The explicit local-settings reset removes ImageXar preferences, not images or other Xar applications. See [Xar Clean Storage Standard](https://github.com/RendoXar/ImageXar/blob/main/docs/XAR-CLEAN-STORAGE.md).

<a name="architecture"></a>

## 09 / Architecture

The Slint interface uses the established processing, job, preflight and execution modules rather than a second image-processing engine. See [module responsibilities and safety contract](docs/ARCHITECTURE.md).

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="build-from-source"></a>

## 10 / Build from source

Requirements: Rust 1.100.1 (the release build toolchain) with the Windows MSVC toolchain and Visual Studio C++ Build Tools, including the Windows SDK.

```powershell
cargo test --locked
cargo build --locked --release
```

Executable: `target/release/imagexar.exe`. The [Windows workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) runs tests, builds the executable and prepares a draft release on version-file changes on main. Manual builds remain available; publication is explicit.

Built with Rust, Slint 1.17.1 (winit/software rendering), image, libwebp, rfd and serde. Release history and binaries are available under [Releases](https://github.com/RendoXar/ImageXar/releases).

### Release verification

The [0.8.2 release build](https://github.com/RendoXar/ImageXar/actions/runs/49820255136) passed 66/66 automated tests, strict Clippy and the locked software-only dependency check. The [0.8.3 release build](https://github.com/RendoXar/ImageXar/actions/runs/49828261606) passed 66/66 automated tests (48 library + 18 binary), strict Clippy, locked dependencies, the software-only dependency check and portable packaging. The [0.8.0 release build](https://github.com/RendoXar/ImageXar/actions/runs/49717894787) passed 64/64 tests. For 0.8.0 the observed CI duration was 3:37 minutes versus 14:41 in an earlier development run; dependency caching contributed to the improvement. The 0.8.2 build took 18:17 with a cache miss after a runner-image change. This is a comparison of individual CI runs, not an application performance benchmark or a guaranteed build duration.

Practical checks in the development candidate included import, thumbnails, profile selection, manual crop with encoded preview, preflight, collision handling, numbered export and update search. The owner demonstrated the running 0.8.2 gallery, integrated folders and compact import controls. Separate native acceptance of 0.8.3 is deferred to normal live updating; the successful CI does not establish that update or visual acceptance. Automated tests do not establish exhaustive native acceptance: separate Slint rollback acceptance was deferred, the actual public 0.7.0 to 0.8.0 update had not yet been confirmed at the documented release handoff, and full native archive, multi-output, retry, minimum-window, DPI and language coverage was not established. See the [final release evidence](docs/SLINT-PORT.md#final-release-evidence--16-december-2026).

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
