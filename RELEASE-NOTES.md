# ImageXar 0.5.1

- Automatic rollback for launch failure, early exit and startup timeout (40 seconds), using the specific replacement child process only.
- Keep an independent, verified recovery copy until the restored application confirms startup; retain recovery files if confirmation fails.
- Cleanup after confirmed rollback and German/English recovery notifications; no blocking success dialog in the helper.
- Extended automated tests for startup detection, child termination, restoration conflicts, retained backup and safe cleanup.
- This improved helper applies to subsequent updates initiated by 0.5.1; the upgrade to 0.5.1 itself still uses the previously installed helper.

Windows x64. Unsigned; verify SHA256SUMS.txt. No launcher or installer required.
