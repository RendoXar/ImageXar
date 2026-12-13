# ImageXar 0.4.2

Public release candidate of the Xar utility family.

0.4.2 restores the last-used conversion settings and recursive import preference across restarts. Original relocation remains off by default; its destination is retained.

0.4.1 fixes automatic preview refresh after changes to output settings, uses a subtle overlay scrollbar in the output panel and translates common crop validation messages.

- Rust desktop image converter with the Xar Design Master.
- PNG, JPEG and WebP export, resizing, crop, pad and original size.
- Real previews, thumbnails, batch conversion and German/English UI.
- Named custom size presets, retained output and original folders.
- Optional verified original relocation, off by default.
- Smaller quality slider and explicit f32 stroke widths.
- Interactive per-image crop with a fixed target aspect ratio, move/resize controls and real encoded preview.
- Compact German/English language dropdown.
- Central per-user settings, verified migration and explicit local preferences reset; no persistent image cache.

Windows x64 portable ZIP. Extract and start ImageXar.exe. Verify the SHA256SUMS.txt file against the ZIP. Unsigned executable; no telemetry or accounts.

Before publishing this draft, verify the local conversion, preset persistence, original move, manual crop and settings migration with disposable images.
