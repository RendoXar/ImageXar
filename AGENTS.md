# ImageXar — current developer entry

Start with the [shared RendoXar agent rules](https://github.com/RendoXar/RendoXar/blob/main/AGENTS.md). Read this file next; linked details only for the task.

## Current milestone — 0.8.0 released (16 December 2026)
- [v0.8.0 — THE SLINT UPDATE](https://github.com/RendoXar/ImageXar/releases/tag/v0.8.0) is public since 05:28 CET. Release source 9862102761dd5eca2b03911fa79a1471c7f645d0 promoted to main after [CI 49717894787](https://github.com/RendoXar/ImageXar/actions/runs/49717894787): 64/64 tests, strict Clippy, locked software-only graph, EXE/ZIP and SHA256SUMS.txt; 3m37s including draft. Main follow-up run 49718480710 was in progress at handoff.
- Slint 1.17.1 / winit / software renderer, one root manifest, canonical ImageXar.exe and preferences, optional verified updater. The old egui and transitional target are retired.
- Owner accepted renderer and demonstrated import, thumbnails, crop, review, collision-safe export and update check in the development candidate. Reported Task Manager readings about 55 MB previously and 5 MB after work in Slint; not matched private-commit measurements or a final-release benchmark.
- Owner deferred separate native Slint rollback acceptance in favor of normal live updating. Automated safety tests passed, actual public 0.7.0 to 0.8.0 update success is not yet reported. Older version supplies the helper. Full native archive/multi-output/retry and DPI/language coverage not established. No more renderer diagnostics without a concrete defect.
- [Final release evidence](docs/SLINT-PORT.md#final-release-evidence--16-december-2026) supersedes transitional status. Public profile and README presentation belong to Chaotic Documentation Studio. Use release, release notes, README/README.de and technical evidence; distinguish observations from guarantees.

## Current task — 0.8.1 (16 December 2026)

Owner approved implementation directly on main, without test branches, followed by the normal Windows release CI and explicit publication. The 0.8.0 release remains public until 0.8.1 is published. Native acceptance of 0.8.1 is deferred to the owner's normal in-app update; do not report the new build or live update as passed until verified.

- ImageXar-specific UI refinement: regular Segoe UI typography (brand retained), graphite action surfaces, cyan focus/selection, tabbed Settings (General / Updates / Maintenance), language dropdown, persistent-option switch, card spacing, and duplicate collision-notice grouping. Locations remain separate. The owner-approved product-specific adaptation does not change the shared XAR DESIGN MASTER; coordinate family-wide adoption with the Design Studio.
- Named output profiles may opt into a category directory under the global destination, using the validated profile name. The old custom path is retained and ignored only while the option is on. The quick output has no category toggle. Old settings default to off. Job overrides remain session-only. Review validates the real destination without creating missing folders; explicit execution creates only the approved single child directory and rechecks it, including on retry. Do not follow redirected category folders. Preserve collision, cancellation and original-archive safeguards.
- No new third-party dependencies or changes to the Slint motor/updater backend. The existing version-neutral Cargo cache and release workflow are unchanged. Existing automated checks plus targeted profile compatibility and category export regressions are the acceptance gate. See architecture for details.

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
