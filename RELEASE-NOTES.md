# ImageXar 0.6.0

- Compact output panel with independent, selectable complete output profiles and a quick output mode.
- Profile-specific format, dimensions, quality, resize mode, optional destination and filename suffix; shared default destination and originals folder.
- Multiple outputs from one captured original; per-image and per-profile crop selection, independent preview selection, no intermediate recompression.
- Verify every export; move each original only once after all its outputs succeed. Partial errors and cancellation retain the original where it has not already been moved; successful exports remain.
- Existing custom dimensions migrate to disabled full profiles; last conversion options remain available as Quick output.
- Centered in-app profile, program settings and confirmation dialogs; no detached settings window.
- New regression tests for migration, multi-export, cancellation, verification and suffix validation. Update/recovery mechanism otherwise unchanged.

Windows x64. Unsigned; verify SHA256SUMS.txt. No launcher or installer required.
