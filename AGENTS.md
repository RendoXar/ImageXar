# ImageXar — current developer entry

Start with the [shared RendoXar agent rules](https://github.com/RendoXar/RendoXar/blob/main/AGENTS.md). Read this file next; linked details only for the task.

## Current milestone (16 December 2026)
- Source version 0.8.0: Slint software-rendered product integration. The published baseline is v0.7.0 (egui) until the next draft is explicitly published. Check actual branch, HEAD, CI and release before any task.
- Port run [49713392497](https://github.com/RendoXar/ImageXar/actions/runs/49713392497) passed 63/63 tests, strict Clippy and the locked software-only graph. The owner successfully imported, cropped, checked and converted an image with collision-safe numbering; update search returned current. Reported Task Manager readings fell from about 55 MB on the previous renderer to about 5 MB after work in the port. These are practical observations, not exhaustive native acceptance or a general memory guarantee.
- The owner approved final integration and elected to exercise the update in normal release use rather than repeat a separate isolated rollback pass for this transition. The existing automated safety tests remain mandatory. Native Slint rollback acceptance is explicitly deferred, not passed. The first update from 0.7.0 still uses its helper.
- See [Slint port record](docs/SLINT-PORT.md) for evidence and remaining limits. No new renderer diagnostics or unrelated refactoring. Final integrated build and draft publication status must be verified.

## Product contract
Standalone Windows x64, Rust/Slint (winit/software), local image conversion, resize and batch export. Workflow: images → outputs → required manual crops → review → explicit conversion → results. Automatic output skips required crop; optional preview is available. Profiles/locations are management views, not mandatory stages.
Each output comes from its original; temporary working copies must not silently modify saved profiles. Independent crop per source/profile, explicit confirmation, stale state invalidation, actual geometry/scale and encoded preview. Review checks source, targets and names; checked snapshot is not permission to write. Never overwrite existing files; preserve successful outputs on failure; retry only eligible outputs in current session. Archive only with separate consent, after verifying all intended outputs and archive copy; retain original on failure/cancellation before removal. No persistent job history. Limits: 64 MiB input, 12,000 px/edge, 80 MP, 1,000 images. Formats and privacy limits in README.
Use shared SEAMLESS UI, Clean Storage and Updater Standard; do not copy the old free-navigation concept.

## Targeted references
- [Architecture](docs/ARCHITECTURE.md): module boundaries; job/preflight/execution/processing for behavior, controller and ui/main.slint for UI.
- [User-facing behavior and limitations](README.md); keep German README synchronized.
- [0.7.0 specification](docs/IMAGEXAR-0.7.0-SPEC.md): detailed historical requirements and acceptance matrix; section 09 supersedes earlier navigation. Old open checkboxes do not define new work.
- [Final quality evidence](docs/IMAGEXAR-0.7.0-FINAL-QUALITY.md); [earlier audit](docs/IMAGEXAR-0.7.0-AUDIT.md), [implementation record](docs/IMAGEXAR-0.7.0-IMPLEMENTATION.md), [updater audit](docs/XAR-UPDATER-AUDIT.md) are historical evidence, not startup reading.
- [Product storage specifics](docs/XAR-CLEAN-STORAGE.md).

## Build / release
Rust 1.100.1, committed Cargo.lock, Windows MSVC. Use cargo test --locked and cargo build --locked --release; targeted Clippy/UI/safety checks according to task. The root manifest is canonical. Existing Windows workflow on Cargo.toml changes on main builds a draft only; the final development/slint candidate may also prepare a draft via explicit manual dispatch. Publish explicitly after successful CI and source promotion. No version bump for docs. Keep previous updater behavior and actual limitations; never claim signed distribution.
