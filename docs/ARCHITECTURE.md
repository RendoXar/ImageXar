# ImageXar architecture

ImageXar is a standalone, local Windows utility. It does not depend on a shared Xar engine, launcher or service.

| Module | Responsibility |
| --- | --- |
| `app.rs` | Session/UI controller, guided transitions, workers, previews, dialogs |
| `app/output_views.rs` | Rendering output configuration, preflight and results; delegates actions to the controller |
| `job.rs` | Independent source/profile combinations, transient overrides, crop readiness |
| `preflight.rs` | Filesystem and geometry validation, immutable checked snapshot |
| `execution.rs` | Checked export, progress, partial failure, session retry |
| `processing.rs` | Bounded decoding, geometry, encoding, unique writes and original protection |
| `preferences.rs` | Durable configuration |
| `theme.rs`, `chrome.rs` | Shared visual language and window controls |
| `updater.rs` | Existing optional verified updater and recovery |

## Native Windows file selection

Native file and folder pickers use a temporary invocation of the same executable before UI or updater startup. The parent keeps one pending request, passes its verified native window handle and PID, and gates startup until the child belongs to an unnamed kill-on-close Windows job. The anonymous pipe carries length-delimited UTF-16 paths, including multiple image selections. Cancellation preserves state; failures do not fall back to an in-process picker. The job and waiter are released on completion or shutdown. The existing native picker, image filters and portable single-EXE distribution are retained. The non-Windows development path remains in-process. This follows the proven WallpaperXar lifecycle, adapted to ImageXar; native resource and interaction acceptance remains separate from automated fixture tests.

## Safety contract

The controller prepares a job, preflight validates a snapshot, and explicit conversion starts execution. Each export derives from a captured original. Manual crops require confirmation; archiving requires separate consent and verification of all outputs and the original copy. Retry revalidates successful outputs and sources. Preferences are not a job history.

Filesystem checks are not a transaction against concurrent external changes or power loss. Disk estimates are advisory. Read the [specification](IMAGEXAR-0.7.0-SPEC.md) and [audit](IMAGEXAR-0.7.0-AUDIT.md) for the full contract, test evidence and remaining limits.

## Design choices

Independent applications, one shared state per job, no persistent image cache, no additional framework. The extracted view module is a source organization change, not a new state layer. Native Windows acceptance is distinct from automated headless rendering.
