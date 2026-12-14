# Xar Updater Audit — acceptance record

Date: 2026-12-14 (local session). Scope: WallpaperXar 0.4.2 and ImageXar 0.5.1, Windows x64. Results below are recorded from the successful GitHub Actions logs and the operator's Windows PowerShell 5.1 transcripts and screenshots. Counts are assertions, including repeated integrity checks and human dialog confirmations, not distinct defects or a guarantee of exhaustive coverage.

## 1. Reference builds

| Product | Version | Source commit | Windows workflow | Rust tests |
| --- | --- | --- | --- | ---: |
| WallpaperXar | 0.4.2 | [07e2b4c](https://github.com/RendoXar/WallpaperXar/commit/07e2b4c2dfb113a8d3b4171dbd374d50660d0235) | [Build #7](https://github.com/RendoXar/WallpaperXar/actions/runs/49181490964) | 16/16 |
| ImageXar | 0.5.1 | [02e1a45](https://github.com/RendoXar/ImageXar/commit/02e1a45d7df4df4e7bdb9a539bfb4048fdd55735) | [Build #12](https://github.com/RendoXar/ImageXar/actions/runs/49181493910) | 22/22 |

Both Windows and draft jobs succeeded. Each binary test suite contains 11 updater test entries, including the child fixture; ImageXar also has 11 library tests. Both regular live updates were reported successful by the operator. They used the previously installed helper, not the new one. Earlier WallpaperXar 0.4.1 live update also showed zero residual stage directories and one application instance; its old helper was separately tested for launch failure and backup retention at timeout. Those historical tests are excluded from the totals below.

## 2. Practical acceptance matrix

| Scenario | WallpaperXar | ImageXar |
| --- | ---: | ---: |
| Invalid executable / launch failure | 10/10 | 10/10 |
| Early process exit, successful recovery | 11/11 | 11/11 |
| Startup timeout, successful recovery | 8/8 | 13/13 |
| Double failure, recovery startup fails | 13/13 | 14/14 |
| Practical total | 42/42 | 48/48 |

WallpaperXar timeout and double failure were separate preliminary scripts (21/21 assertions). The final shared harness covered the other two WallpaperXar cases and all four ImageXar cases (69/69 assertions, 6/6 scenarios). Combined: 90/90 practical assertions across eight scenarios; 38/38 Rust test entries; 128/128 counted checks. No failed assertion in those completed runs. The earlier preliminary harness startup/download errors are not counted as successful application tests.

## 3. Evidence and observed outcomes

- Invalid: deliberately malformed MZ executable with matching test checksum; Windows rejected launch (OS error 216). The old program was restored byte-for-byte, started, and staging removed. The German message included English OS error text.
- EarlyExit: harmless synthetic replacement started and exited before ready; actual previous application restored and restarted; stage and helper removed.
- Timeout: replacement slept without ready; backup hash checked before timeout; the launched child exited; previous program restored, restarted, and staging removed. German dialog confirmed.
- DoubleFailure: synthetic replacement and synthetic original both exited without ready; restored original and old.exe matched the original hash; failed replacement retained; no ready/done success markers; German error dialog warned against deleting old.exe. Recovery folder retained intentionally.
- Productive executable and settings hashes stayed unchanged during the final suite; earlier WallpaperXar double-failure test also verified its productive process survived. Real program copies used isolated APPDATA during successful rollback. No production settings reset or startup modification was performed.
- Operator manually confirmed dialogs, closed recovered test apps, removed the known temporary audit directories after checking for running test processes, and issued start commands for the productive programs. This is separate from updater-owned staging cleanup.

## 4. Reproduction

The archived [Xar-Updater-Audit.ps1](../tools/Xar-Updater-Audit.ps1) is the exact final six-scenario harness used in the acceptance run, not a new untested rewrite. SHA-256 of the original 10,202-byte LF-encoded file:

    000f386d92b54b3aae9e137bbc7dd487071508a8333638be7aa779f40cdf32ec

A checkout that converts line endings may produce a different hash; compare the raw Git blob bytes. Use Windows PowerShell 5.1. Start both installed programs exactly once under their standard filenames and run the local, reviewed script. Follow prompts to close both applications normally, confirm expected dialogs, and close only the temporary recovered instances when instructed. Do not change settings, reset or enable/disable startup in test instances. No administrator rights are normally required. Respect local script execution policy; do not weaken system policy.

The harness discovers install paths, creates unique temporary test directories, uses synthetic executables and actual executable copies, checks the production hashes and stops on a failed assertion. It deliberately leaves the suite directory for examination. On failure, preserve it and do not start further tests or delete recovery copies. On success, close all test processes and remove only the identified test suite directory, then restart the productive programs normally.

The archived harness is scoped to the six cases above; it does not rerun WallpaperXar Timeout or DoubleFailure. The additional two cases were already run separately for this baseline. Future releases should also rerun those two scenarios, and adapt/extend the harness under explicit review if broader coverage is required.

## 5. Limitations and decision

Accepted for the defined Windows recovery scenarios, not certified against all conceivable failures. Power loss, interrupted helper execution, permission failures, antivirus interference, adversarial filesystem races and long-term health after first UI frame were not exhaustively tested. English UI messages were not separately visually accepted. Dialog checks in the harness are operator confirmations. The checks do not prove all functionality or cryptographic publisher identity.

The shared standard is [Xar Updater Standard 1.0](XAR-UPDATER-STANDARD.md). No runtime change or new release is required for this documentation baseline.
