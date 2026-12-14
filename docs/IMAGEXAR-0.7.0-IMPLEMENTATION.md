# ImageXar 0.7.0 / Implementation checkpoint 06.1

First core increment, not a release. See [approved specification](IMAGEXAR-0.7.0-SPEC.md).

- Session-only job model: independent working copies per source/profile, stable session profile IDs, active selection, explicit temporary overrides, source digest/dimensions, manual confirmation, geometry/destination-selection readiness and prepared snapshots.
- Shared geometry planner used by the existing transform; requested manual crop is no longer silently enlarged by the geometry calculation when upscaling is forbidden.
- Six new Rust tests in the job module cover independent confirmations, isolation, source replacement, activation and identity, same-ratio geometry, and transform consistency.
- Current UI is not connected to the job model yet. Confirmation enforcement, actual source revalidation during execution, filesystem preflight, progress, retry and Seamless UI still require integration. Readiness in this module is preparation only; it is not permission to write files or archive sources.
- Deliberate implementation details: deactivate/reactivate retains session work; explicit profile-wide temporary override replaces its current working copies and is inherited by newly added sources; individual override leaves other copies untouched. No persistence or additional dependencies.
- Existing updater, export/archiving functions, preferences schema and Cargo version unchanged. No release initiated. Tests must be executed in Rust/Windows build before acceptance.

## Checkpoint 06.2 / Filesystem preflight

- New preflight module collects blocking errors and advisory findings by job, source, output and directory. Inspects original bytes/dimensions once per active source and compares with the prepared identity; checks geometry/crop confirmation and resolved destination paths, validates Windows filenames including room for collision suffixes, detects existing/planned name collisions and archive conflicts with all active sources/destinations.
- Writability is tested only after earlier blocking checks pass, using an exclusively created empty, uniquely named probe in each canonical destination and removing exactly that probe. A cleanup error blocks execution and identifies the path; interrupted checks can leave an identifiable empty probe. No actual export or source mutation. The UI must call this on a worker, not every frame.
- Windows free-space query uses GetDiskFreeSpaceExW. Estimates are advisory, per directory (not aggregated by physical volume), based on RGBA bytes plus overhead and original archive sizes. Unknown space and low estimated space are explicit warnings; actual compressed sizes, shared volumes and later filesystem changes are not guaranteed. Existing safe numbered filenames remain the policy, not pre-reserved filenames.
- A successful report returns a checked snapshot with canonical output/archive paths; it is not permission to archive or a filesystem lock. Execution still needs explicit archive consent, source digest revalidation, current destination validation, runtime error handling and retry.
- Five new tests added for valid preparation/cleanup, changed or missing source, crop and path conflicts, safe collision warnings and Windows filenames. Tests not executed here. UI, updater, existing archive writer, Cargo version and settings schema unchanged.
