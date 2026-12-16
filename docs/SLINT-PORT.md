# ImageXar software-renderer port — development only

Baseline: main 1ceafb7963b9834dfad03fb6c210212a6604cd24; CI 75/75 tests. Owner observed a return to approximately 55 MB in Task Manager after closing the isolated native picker. Earlier same-PID measurements showed a sustained increase from 85.80 to 127.71 MiB total working set and 100.36 to 112.23 MiB private commit before isolation. Task Manager readings are not equivalent to private commit. WallpaperXar's retained software-renderer architecture is the reference, not a numerical promise.

## First slice

The separate slint-port manifest builds an explicitly named development executable, using Slint 1.17.1 / winit / software only. It references the existing ImageXar library and native-dialog module directly, with no copied processing implementation. The import and default WebP preview are read-only; the current prototype supports multiple image selection, nonrecursive folder import, selection/clear, bounded original/output preview and custom window chrome. It never writes output files, preferences, archive data or updater state. It does not yet support the complete guided workflow. The legacy executable and its tests remain untouched on main. The temporary dual-manifest arrangement is not the final product architecture.

The first Windows run resolves a port lockfile with pinned direct dependencies and preserves that exact lockfile as a separate artifact; subsequent runs must use the committed lockfile. The existing workflow on this branch cannot create a draft or publish. Validate that the selected dependency graph has no legacy UI/GPU renderer, run the shared library and dialog tests, then package the development executable. No claim of successful build or measured RAM reduction until evidence exists.

## Migration completion gate

Port the source/profile/job controller, manual crop and preview semantics, profile/location and settings views, checked preflight, explicit conversion, cancellation, retry, results, archive confirmation and existing updater integration without weakening any safety rules. Use the existing library and isolated dialog instead of a second processing engine. Restore the complete German and English interface, native file drops, recursive imports, keyboard/focus behavior and design baseline. Carry the behavioral coverage of the original application integration tests to the port; the first slice does not replace those tests.

Use the same normal Windows setup for a short comparison of idle and real preview interaction, not a repeat of the already completed native-picker diagnosis. Do not equate the Task Manager display with private commit. Require no relevant regressions, software-only graph, locked build, native acceptance of affected workflows and separate owner release approval. Merge only the complete accepted product, not this transitional target.

## Accepted renderer reference (16 December 2026)

CI run 49695036451 / b62e5d6: 50/50 shared core and isolated-dialog tests, strict Clippy, software-only active graph, portable candidate, 8m28s. Owner observed 5.7 MB in Task Manager (0.2% CPU in screenshot), compared with about 55 MB for the earlier complete egui application. In the Slint process PID 19700: total working set 34.32 MiB, private commit 6.21 MiB, 4 threads, 201 handles. Owner accepts the renderer candidate; this is not full product parity or proof of matched private-working-set savings after the complete port. No more renderer diagnosis.

The exact successful lockfile (598 package records, SHA-256 55c4cf52d7da3cc71e85ef77d1bab6139d3eee04dcb6cd27d8b9e93b5a1fdf15; Git blob fa73dfe3603beeb930d8766c0906c0594f81f7b2) is committed from that run's artifact. The port workflow requires it and no longer resolves dependencies automatically.

## SEAMLESS layout slice

Restore the approved 0.7.0 layout: numbered guided stages, separate management links, compact drop zone, recursive import, remove/clear and virtualized file rows, separate single/multiple output selection and preview, footer actions and bilingual settings shell. Read existing templates without migration or cleanup and keep temporary selections in the canonical Job and session-only Preferences. Use existing file-picker isolation and native PathBuf drops. The preview uses the selected output and original processing code, not a second encoder; invalid output geometry remains an error. Read-only locations and session folder selection do not alter the released program's settings. The unselected file cards use placeholders until bounded thumbnail loading and full image-strip rendering are ported. Crop editing/confirmation, persistent profile management, preflight, actual conversion, archive and updater remain unported; controls for incomplete stages are disabled. The layout and behavior of this slice need a successful native Windows build; no full visual parity claim or release.
