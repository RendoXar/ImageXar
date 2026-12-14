# ImageXar 0.7.0 / Implementation checkpoint 06.1

First core increment, not a release. See [approved specification](IMAGEXAR-0.7.0-SPEC.md).

- Session-only job model: independent working copies per source/profile, stable session profile IDs, active selection, explicit temporary overrides, source digest/dimensions, manual confirmation, geometry/destination-selection readiness and prepared snapshots.
- Shared geometry planner used by the existing transform; requested manual crop is no longer silently enlarged by the geometry calculation when upscaling is forbidden.
- Six new Rust tests in the job module cover independent confirmations, isolation, source replacement, activation and identity, same-ratio geometry, and transform consistency.
- Current UI is not connected to the job model yet. Confirmation enforcement, actual source revalidation during execution, filesystem preflight, progress, retry and Seamless UI still require integration. Readiness in this module is preparation only; it is not permission to write files or archive sources.
- Deliberate implementation details: deactivate/reactivate retains session work; explicit profile-wide temporary override replaces its current working copies and is inherited by newly added sources; individual override leaves other copies untouched. No persistence or additional dependencies.
- Existing updater, export/archiving functions, preferences schema and Cargo version unchanged. No release initiated. Tests must be executed in Rust/Windows build before acceptance.
