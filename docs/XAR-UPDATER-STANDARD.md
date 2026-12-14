# Xar Updater Standard 1.0

Status: accepted baseline, 2026-12-14. Applies to standalone Xar Windows utilities. Reference implementations: WallpaperXar 0.4.2 and ImageXar 0.5.1. GitHub source and the pinned commits in [the audit record](XAR-UPDATER-AUDIT.md) are the technical reference. Future tools, including RenameXar, must implement and test the same safety contract before claiming conformance.

## 1. Distribution and consent

- Portable Windows x64 executable with a stable product-specific filename, in a writable program directory. No launcher, installer, service, or permanent updater process.
- Query only the fixed product's public GitHub releases over HTTPS. Accept newer stable numeric versions, not drafts, prereleases or downgrades.
- Explicitly separate checking, downloading and installation. Optional startup checks default to off. Never install without user consent.
- Require the exact release asset name, bounded size (64 MiB executable limit), MZ header, and matching SHA-256 entry in SHA256SUMS.txt. Verify again from disk before replacement. Downloads remain in memory until installation.
- SHA-256 over HTTPS checks integrity; unsigned releases do not establish publisher authenticity by code signature. Do not describe this as signed distribution.
- Save settings before exit. Defer update while conflicting work is active. Do not alter user documents, wallpaper folders, image exports or startup preferences.

## 2. Staging and replacement

Use a unique sibling directory beside the portable executable: .<product>-update-<pid>-<timestamp> (lowercase product). The current executable supplies helper.exe; new.exe is the verified replacement. expected.sha256 and wait.lock support verification and synchronization; old.exe is the previous executable. ready and done are startup/finish markers.

Validate staging paths, filenames and regular files; do not overwrite existing backup or unknown entries. Keep a separate recovery copy whenever replacement has begun. The helper waits for the original process to release its exclusive lock (up to 60 seconds); do not replace the executable while that process is running. Launch the replacement with --xar-updated and the staging directory name.

## 3. Startup and recovery

The launched process writes ready after its first UI frame. The helper monitors that exact child process and a valid ready marker, for up to 40 seconds.

| Condition | Required behavior |
| --- | --- |
| New version confirms startup | Record done=ok; remove old.exe; allow cleanup. |
| New version cannot launch | Restore the previous executable; restart and await its startup confirmation. |
| New process exits early | Restore and restart the previous executable; await confirmation. |
| New process does not confirm startup within 40 seconds | Terminate only the launched child, verify its exit, then restore and restart. |
| Child cannot be stopped, filesystem operation fails, or recovery cannot be confirmed | Retain recovery files when available, show an actionable error, do not report success. |

Allow up to 10 seconds for a terminated child to exit. Never kill processes by executable name or affect another application instance. Restore byte-for-byte from old.exe, preserving a separate copy until the restored process confirms startup. Clear stale ready before relaunch, pass rollback reason and language via --xar-rollback, and wait up to 40 seconds again. Only then write done=rollback and remove old.exe. No recursive deletion of user or unknown directories. A failed restoration must not discard the last recovery copy. If the restored program times out, stop that specific child where possible and keep the backup.

## 4. Clean Storage and messaging

After confirmed update or rollback, the acknowledged application cleans the known staging files (helper.exe, new.exe, expected.sha256, wait.lock, ready, done) when done exists and old.exe is absent. Retry briefly for Windows file locks. Cleanup must not delete old.exe, unknown files or user data. Report recovery failures in German or English according to the initiating application's language; OS error details may follow Windows' language. Successful rollback notification is displayed by the restored application, not a blocking helper dialog. Interrupted updates and locked files can leave a recovery directory: retain it and investigate, never delete blindly.

Follow [Xar Clean Storage](XAR-CLEAN-STORAGE.md). Configuration stays product-specific under the per-user settings directory. No telemetry or scheduled background updater.

## 5. Release and verification

- Changes to Cargo.toml on main trigger the existing Windows build, tests, portable package and draft release workflow. Publication remains an explicit human action.
- A release must have passing Windows CI and the relevant practical recovery tests. Test invalid executable, early exit, startup timeout, and failure of restored startup using isolated program and settings directories.
- Assert byte integrity, process identity/exit, backup retention or cleanup as appropriate, correct dialog, and unchanged productive executables and settings. Use actual program copies for successful recovery tests.
- See [the audit record](XAR-UPDATER-AUDIT.md) and [the manual Windows test harness](../tools/Xar-Updater-Audit.ps1). The harness is manual QA only, not a runtime dependency or release installer.
- When updating from an older installed version, that older version supplies the helper. The newer recovery behavior is available for updates initiated by the newer version.

## 6. Scope and limits

A first UI frame is a startup acknowledgement, not proof of all application functions or long-term stability. The acceptance tests do not establish crash consistency after arbitrary power loss, behavior against malicious local filesystem races, all antivirus/file-lock/permission combinations, signed authenticity, or every possible interruption. Failed or interrupted cleanup can require manual intervention; keep recovery files. APPDATA isolation does not isolate Windows global integrations such as WallpaperXar's single-instance guard and startup shortcut. Avoid changing these integrations during tests.

This standard freezes the accepted behavior, not a guarantee of absolute reliability. Extend only in response to a concrete requirement or defect; keep utilities standalone.
