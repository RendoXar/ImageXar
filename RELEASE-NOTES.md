# ImageXar 0.4.4

Maintenance release including the unpublished 0.4.3 improvements.

- Keep original dimensions directly from the size menu.
- Distinguish built-in and custom presets with identical pixel dimensions; remember the selected preset.
- Embed the Xar icon in the Windows executable (seven sizes from 16 to 256 px) and Windows product metadata.
- Remember the original-relocation switch across restarts. New installations and older settings without this preference default to off.
- Select and display both destination folders before confirming each relocation batch.
- Decode the captured source bytes for relocation so export and archive refer to the same input; retain the existing verification and non-overwriting file creation.

Portable Windows x64 ZIP. Extract and run ImageXar.exe. The executable is unsigned; verify SHA256SUMS.txt against the ZIP. No accounts, telemetry, installer or background service.
