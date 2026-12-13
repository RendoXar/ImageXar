# Xar Clean Storage Standard

Applies to the Xar utility family.

- The portable binary and shipped assets live in the program directory.
- Store only necessary preferences in the per-user RendoXar/<tool>/settings.json directory.
- No persistent previews, thumbnail caches, telemetry, app-created registry entries, background services or permanent logs.
- Temporary files use identifiable app-owned names, are removed on failure, and stale settings temporaries are cleaned on startup.
- Migration must verify the replacement before deleting old settings; never recursively delete user directories.
- Offer an explicit, confirmed local-preferences reset. Do not remove images, exported files or other tools' data.
- Future updater/launcher: verify downloaded packages before replacing binaries, remove completed download packages and obsolete app-owned versions, never touch user documents.
- Unexpected termination can leave temporary or unfinished export files. Do not silently delete user output directories or unknown files.

ImageXar stores images and crop selections in memory. Only the settings JSON is intended to persist, outside the user's chosen export and original destinations.

The original-relocation preference is remembered, but defaults to disabled for new and older settings without the option. Each relocation batch requires explicit confirmation with both destinations shown. The original source is removed only after the export and archive copy have been checked. Do not edit or replace sources concurrently.

Updates are optional and contact only the public GitHub release endpoints over HTTPS. Verified executable downloads stay in RAM until explicit installation. A unique app-owned staging directory beside the portable executable contains the helper, replacement and recovery copy. Confirmed startup or confirmed rollback allows cleanup. If a replacement fails to launch, exits early or times out, restore from the retained recovery copy after the launched child has exited. Keep the backup until the restored version confirms startup; an unconfirmed recovery, interrupted update or failed cleanup may retain recovery files. Never kill processes by name. Never recursively delete an update directory or unrelated files.
