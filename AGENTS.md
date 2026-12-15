# ImageXar — current developer entry

Start with the [shared RendoXar agent rules](https://github.com/RendoXar/RendoXar/blob/main/AGENTS.md). Read this file next; linked details only for the task.

## Baseline (15 December 2026)
- v0.7.0 THE SEAMLESS UPDATE is published. Release source 4bc45e9; Windows [release run 49536690660](https://github.com/RendoXar/ImageXar/actions/runs/49536690660): 70/70 tests, no Rust compiler warnings/errors. [Quality run 49534651157](https://github.com/RendoXar/ImageXar/actions/runs/49534651157): strict Clippy and scoped Rustfmt passed, pinned dependencies. Updater unchanged.
- Owner reported successful in-app update from v0.6.1 to v0.7.0. This confirms that update path for the owner's installation, not complete native acceptance of every UI and safety case.
- Completed milestone: no further refactor, polish or test expansion without a concrete new task. Check actual HEAD/version/release before future work.

## Product contract
Standalone Windows x64, Rust/egui, local image conversion, resize and batch export. Workflow: images → outputs → required manual crops → review → explicit conversion → results. Automatic output skips required crop; optional preview is available. Profiles/locations are management views, not mandatory stages.
Each output comes from its original; temporary working copies must not silently modify saved profiles. Independent crop per source/profile, explicit confirmation, stale state invalidation, actual geometry/scale and encoded preview. Review checks source, targets and names; checked snapshot is not permission to write. Never overwrite existing files; preserve successful outputs on failure; retry only eligible outputs in current session. Archive only with separate consent, after verifying all intended outputs and archive copy; retain original on failure/cancellation before removal. No persistent job history. Limits: 64 MiB input, 12,000 px/edge, 80 MP, 1,000 images. Formats and privacy limits in README.
Use shared SEAMLESS UI, Clean Storage and Updater Standard; do not copy the old free-navigation concept.

## Targeted references
- [Architecture](docs/ARCHITECTURE.md): module boundaries; job/preflight/execution/processing for behavior, app and app/output_views for UI.
- [User-facing behavior and limitations](README.md); keep German README synchronized.
- [0.7.0 specification](docs/IMAGEXAR-0.7.0-SPEC.md): detailed historical requirements and acceptance matrix; section 09 supersedes earlier navigation. Old open checkboxes do not define new work.
- [Final quality evidence](docs/IMAGEXAR-0.7.0-FINAL-QUALITY.md); [earlier audit](docs/IMAGEXAR-0.7.0-AUDIT.md), [implementation record](docs/IMAGEXAR-0.7.0-IMPLEMENTATION.md), [updater audit](docs/XAR-UPDATER-AUDIT.md) are historical evidence, not startup reading.
- [Product storage specifics](docs/XAR-CLEAN-STORAGE.md).

## Build / release
Rust 1.100.1, committed Cargo.lock, Windows MSVC. Use cargo test --locked and cargo build --locked --release; targeted Clippy/UI/safety checks according to task. Existing Windows workflow on Cargo.toml changes on main builds a draft only; publish explicitly after consent. No version bump for docs. Keep previous updater behavior and actual limitations; never claim signed distribution.
