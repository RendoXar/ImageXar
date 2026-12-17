# ImageXar architecture

ImageXar is a standalone, local Windows utility. It does not depend on a shared Xar engine, launcher or service.

| Module | Responsibility |
| --- | --- |
| `controller.rs` | Session/UI state, import, native pickers, preview workers and navigation |
| `controller/workflow.rs` | Crop, profile editor, preflight, export and result adapters |
| `controller/updates.rs` | Event-driven optional update state and consent |
| `ui/main.slint` | SEAMLESS interface, dialogs and lightweight window chrome |
| `job.rs` | Independent source/profile combinations, transient overrides, crop readiness |
| `preflight.rs` | Filesystem and geometry validation, immutable checked snapshot |
| `execution.rs` | Checked export, progress, partial failure, session retry |
| `processing.rs` | Bounded decoding, geometry, encoding, unique writes and original protection |
| `preferences.rs` | Durable configuration |
| `updater_core.rs` | Verified GitHub update, staging, startup acknowledgement and recovery |
| `main.rs` | Helper entry points and software-rendered winit startup |

## Native Windows file selection

Native file and folder pickers use a temporary invocation of the same executable before UI or updater startup. The parent keeps one pending request, passes its verified native window handle and PID, and gates startup until the child belongs to an unnamed kill-on-close Windows job. The anonymous pipe carries length-delimited UTF-16 paths, including multiple image selections. Cancellation preserves state; failures do not fall back to an in-process picker. The job and waiter are released on completion or shutdown. The existing native picker, image filters and portable single-EXE distribution are retained. The non-Windows development path remains in-process. This follows the proven WallpaperXar lifecycle, adapted to ImageXar; native resource and interaction acceptance remains separate from automated fixture tests.

## Safety contract

The controller prepares a job, preflight validates a snapshot, and explicit conversion starts execution. Each export derives from a captured original. Manual crops require confirmation; archiving requires separate consent and verification of all outputs and the original copy. Retry revalidates successful outputs and sources. Preferences are not a job history.

Filesystem checks are not a transaction against concurrent external changes or power loss. Disk estimates are advisory. Read the [specification](IMAGEXAR-0.7.0-SPEC.md) and [audit](IMAGEXAR-0.7.0-AUDIT.md) for the full contract, test evidence and remaining limits.

## Design choices

Independent applications, one shared state per job and no persistent image cache. Slint 1.17.1 uses winit and software rendering without egui or an active GPU renderer. The original processing, job, preflight and execution modules remain authoritative. The previous renderer and prototype are retained in Git history, not in the current build tree. Native Windows acceptance is distinct from automated tests.

## Category destinations (0.8.1)

A named OutputProfile stores a default-off subfolder flag. When enabled, destination() uses the global output folder plus the profile name; the previous explicit output path remains stored. validate_profile applies the existing Windows filename rules to category names, rejecting separators, traversal, reserved names and invalid endings. Quick output stays unchanged.

Job readiness and review use this canonical destination rule. Preflight canonicalizes the existing base, checks a category's type/containment, and uses the existing parent for writability/free-space estimates if the single child is absent. It does not create that child. Collision checking and archive conflict checks use the effective output directory. Checked OutputJob retains the effective path and the category flag; processing creates at most the approved child when conversion actually runs, reuses an existing real directory, rejects files, symlinks/junctions and changed canonical parent paths, and repeats validation before writing. Retry uses the immutable checked destination and existing receipt/source validation. This is not a filesystem transaction against arbitrary malicious concurrent changes. Empty app-created category directories may remain after a failed export; never delete existing user directories automatically.

The 0.8.1 settings view introduced language, optional updates and confirmed reset in separate tabs. Storage locations were independent in 0.8.1; 0.8.2 integrated them into Images as described below. Regular Segoe UI text and subdued graphite actions are owner-approved ImageXar refinements. No engine or dependency changes.

## Import gallery and profile editor (0.8.2)

The first guided step contains the compact import controls and the canonical global output/archive preferences. The separate Locations page is retired; existing review shortcuts and native picker callbacks keep the same preference, invalidation and persistence behavior. The optional archive explanation distinguishes imported source files from the archive destination; selecting a folder is not consent to move anything. Archive consent and verification remain unchanged.

The gallery derives column count from logical window width and groups the existing FileRow model into ListView row delegates. It reuses 96 × 64 bounded thumbnails and their existing selection indices; no thumbnail regeneration, disk cache, additional image decoder or persistent gallery state. Tiles retain the file name and metadata. The two-column profile editor retains dimensions, presets, resize methods, upscaling, formats, lossless, quality (slider and numeric input), background, category subfolder, custom/default folder, suffix and existing save/delete/apply semantics. The profile editor uses a reserved scroll gutter for constrained heights. Settings tabs and the Profiles link use underlines instead of focus frames, retaining visible focus without a surrounding rectangle. These ImageXar-specific refinements are now included in the approved XAR DESIGN MASTER 1.1. Native rendering, DPI behavior and actual gallery resource use require practical verification.

## Closing interface refinements (0.8.3)

Checkbox indicators are explicitly centered vertically within their interaction row, including the text-free profile selection control. Switch tracks and knobs are vertically centered independently of layout stretching. Unchecked option labels and idle flat/navigation labels use the existing muted color; checked options retain their visible cyan selection indicator and readable text. Active navigation/update indication remains cyan; keyboard focus on navigation remains an underline. Settings is now adjacent to Profiles in the top navigation; the existing ready-to-download or ready-to-install states replace its ordinary label with "Update available". Opening from that indication selects the Updates tab. Busy/empty-job/consent guards remain as before; no second update state or new updater behavior is introduced. The footer retains branding, the principal action and meaningful job status, without a second Settings action. Successful navigation between views clears the preceding page's status, before a new preview or review status can be produced. Existing gallery, editor, storage, conversion and updater mechanisms are unchanged.

Owner approved 0.8.3 as the provisional closing scope. [Release v0.8.3](https://github.com/RendoXar/ImageXar/releases/tag/v0.8.3) is public, with successful [release CI](https://github.com/RendoXar/ImageXar/actions/runs/49828261606) on the published source (66/66 tests, strict Clippy and locked software-only build). Separate final native UI/update acceptance remains unconfirmed. The [XAR DESIGN MASTER 1.1](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-SEAMLESS-UI.md), effective 17 December 2026, uses the published 0.8.3 interface as an implementation reference; this is not exhaustive native certification. See AGENTS.md for current evidence and limits. Do not open new refinement cycles without a concrete issue or new approval.
