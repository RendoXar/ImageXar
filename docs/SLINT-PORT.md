# ImageXar software-renderer port — development only

Baseline: main 1ceafb7963b9834dfad03fb6c210212a6604cd24; CI 75/75 tests. Owner observed a return to approximately 55 MB in Task Manager after closing the isolated native picker. Earlier same-PID measurements showed a sustained increase from 85.80 to 127.71 MiB total working set and 100.36 to 112.23 MiB private commit before isolation. Task Manager readings are not equivalent to private commit. WallpaperXar's retained software-renderer architecture is the reference, not a numerical promise.

## First slice

The separate slint-port manifest builds an explicitly named development executable, using Slint 1.17.1 / winit / software only. It references the existing ImageXar library and native-dialog module directly, with no copied processing implementation. The import and default WebP preview are read-only; the current prototype supports multiple image selection, nonrecursive folder import, selection/clear, bounded original/output preview and custom window chrome. It never writes output files, preferences, archive data or updater state. It does not yet support the complete guided workflow. The legacy executable and its tests remain untouched on main. The temporary dual-manifest arrangement is not the final product architecture.

The first Windows run resolves a port lockfile with pinned direct dependencies and preserves that exact lockfile as a separate artifact; subsequent runs must use the committed lockfile. The existing workflow on this branch cannot create a draft or publish. Validate that the selected dependency graph has no legacy UI/GPU renderer, run the shared library and dialog tests, then package the development executable. No claim of successful build or measured RAM reduction until evidence exists.

## Migration completion gate

Port the source/profile/job controller, manual crop and preview semantics, profile/location and settings views, checked preflight, explicit conversion, cancellation, retry, results, archive confirmation and existing updater integration without weakening any safety rules. Use the existing library and isolated dialog instead of a second processing engine. Restore the complete German and English interface, native file drops, recursive imports, keyboard/focus behavior and design baseline. Carry the behavioral coverage of the original application integration tests to the port; the first slice does not replace those tests.

Use the same normal Windows setup for a short comparison of idle and real preview interaction, not a repeat of the already completed native-picker diagnosis. Do not equate the Task Manager display with private commit. Require no relevant regressions, software-only graph, locked build, native acceptance of affected workflows and separate owner release approval. Merge only the complete accepted product, not this transitional target.
