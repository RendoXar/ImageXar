# Xar Updater Audit - Windows PowerShell 5.1
# Manual QA only. No network downloads, no repository writes, no administrator needed.
& {
    $ErrorActionPreference = 'Stop'
    function Hash($path) {
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        }
        return 'NOT_PRESENT'
    }
    function Wait-Until([scriptblock]$condition, [int]$seconds) {
        $clock = [Diagnostics.Stopwatch]::StartNew()
        do {
            if (& $condition) { return $true }
            Start-Sleep -Milliseconds 250
        } while ($clock.Elapsed.TotalSeconds -lt $seconds)
        return [bool](& $condition)
    }
    function Processes-At($name, $path) {
        @(Get-Process -Name $name -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -eq $path })
    }
    function Test-Dialog($description) {
        Write-Host $description -ForegroundColor Yellow
        return ((Read-Host 'Dialog gesehen und mit OK bestaetigt? (j/n)') -eq 'j')
    }
    $production = @{}
    foreach ($product in @('WallpaperXar','ImageXar')) {
        $p = @(Get-Process -Name $product -ErrorAction SilentlyContinue)
        if ($p.Count -ne 1 -or !$p[0].Path -or
            [IO.Path]::GetFileName($p[0].Path) -ine "$product.exe") {
            throw "Bitte $product genau einmal unter dem Standarddateinamen starten und das Skript erneut ausfuehren."
        }
        $production[$product] = $p[0].Path
        Write-Host "$product : $($p[0].Path)"
    }
    Write-Host 'Beide Programme normal beenden (WallpaperXar ueber Tray). Keine laufenden Konvertierungen abbrechen.' -ForegroundColor Yellow
    [void](Read-Host 'Danach Enter')
    if (Get-Process -Name WallpaperXar,ImageXar -ErrorAction SilentlyContinue) {
        throw 'Beide Programme muessen vollstaendig beendet sein.'
    }
    $savedAppData = $env:APPDATA
    if (!$savedAppData) { throw 'APPDATA fehlt.' }
    $baseline = @{}
    $settings = @{}
    $settingsBaseline = @{}
    foreach ($product in $production.Keys) {
        $baseline[$product] = Hash $production[$product]
        if ($baseline[$product] -eq 'NOT_PRESENT') { throw 'Produktive EXE fehlt.' }
        $settings[$product] = Join-Path $savedAppData "RendoXar\$product\settings.json"
        $settingsBaseline[$product] = Hash $settings[$product]
    }
    $cases = @(
        @{Product='WallpaperXar'; Mode='Invalid'},
        @{Product='WallpaperXar'; Mode='EarlyExit'},
        @{Product='ImageXar'; Mode='Invalid'},
        @{Product='ImageXar'; Mode='EarlyExit'},
        @{Product='ImageXar'; Mode='Timeout'},
        @{Product='ImageXar'; Mode='DoubleFailure'}
    )
    $suite = Join-Path $env:TEMP ('Xar-Final-Audit-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $suite | Out-Null
    $summary = @()
    foreach ($case in $cases) {
        $product = $case.Product; $mode = $case.Mode
        $id = [guid]::NewGuid().ToString('N')
        $root = Join-Path $suite "$product-$mode"
        $stage = Join-Path $root ('.' + $product.ToLowerInvariant() + "-update-$PID-" + [DateTime]::UtcNow.Ticks)
        $isolatedData = Join-Path $root 'AppData'
        $config = Join-Path $isolatedData "RendoXar\$product"
        New-Item -ItemType Directory -Path $stage,$config -Force | Out-Null
        $target = Join-Path $root "$product.exe"
        $helper = Join-Path $stage 'helper.exe'
        $new = Join-Path $stage 'new.exe'
        $backup = Join-Path $stage 'old.exe'
        $ready = Join-Path $stage 'ready'
        $done = Join-Path $stage 'done'
        $marker = Join-Path $root 'replacement-started.txt'
        $oldMarker = Join-Path $root 'original-started.txt'
        $double = $mode -eq 'DoubleFailure'
        $timeout = $mode -eq 'Timeout'
        Write-Host "`n=== $product / $mode ===" -ForegroundColor Cyan
        Write-Host "Testordner: $root"
        Copy-Item -LiteralPath $production[$product] -Destination $helper
        if ($double) {
            $code = @"
using System;
using System.IO;
public class Original$id {
    public static int Main(string[] args) {
        File.WriteAllLines(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "original-started.txt"), args);
        return 17;
    }
}
"@
            Add-Type -TypeDefinition $code -Language CSharp -OutputAssembly $target -OutputType WindowsApplication
        } else {
            Copy-Item -LiteralPath $production[$product] -Destination $target
        }
        if ($product -eq 'WallpaperXar') {
            @{english=$false;auto_update=$false;monitors=@{};start_slideshow=$false;start_hidden=$false;close_to_tray=$false} |
                ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $config 'settings.json') -Encoding ASCII
        }
        if ($mode -eq 'Invalid') {
            [IO.File]::WriteAllBytes($new,[Text.Encoding]::ASCII.GetBytes('MZ_INVALID_TEST_EXECUTABLE'))
            Write-Host 'Falls Windows einen ungueltigen EXE-Start meldet, Dialog mit OK bestaetigen.' -ForegroundColor Yellow
        } else {
            $sleep = if ($timeout) { 'Thread.Sleep(180000);' } else { '' }
            $code = @"
using System;
using System.IO;
using System.Diagnostics;
using System.Threading;
public class Replacement$id {
    public static int Main(string[] args) {
        File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "replacement-started.txt"), Process.GetCurrentProcess().Id.ToString());
        $sleep
        return 23;
    }
}
"@
            Add-Type -TypeDefinition $code -Language CSharp -OutputAssembly $new -OutputType WindowsApplication
        }
        $oldHash = Hash $target
        $newHash = Hash $new
        [IO.File]::WriteAllText((Join-Path $stage 'expected.sha256'),$newHash.ToLowerInvariant(),[Text.Encoding]::ASCII)
        New-Item -ItemType File -Path (Join-Path $stage 'wait.lock') | Out-Null
        try {
            $env:APPDATA = $isolatedData
            $hp = Start-Process -FilePath $helper -ArgumentList '--xar-update-helper','de' -WorkingDirectory $root -PassThru
        } finally { $env:APPDATA = $savedAppData }
        $checks = [ordered]@{}
        $badProcess = $null
        if ($timeout) {
            if (!(Wait-Until { Test-Path -LiteralPath $marker } 20)) { throw "Ersatzprozess nicht gestartet. Testordner erhalten: $root" }
            $badPid = [int](Get-Content -LiteralPath $marker -Raw)
            $badProcess = Get-Process -Id $badPid -ErrorAction Stop
            if ($badProcess.Path -ne $target) { throw 'Unerwarteter Ersatzprozesspfad.' }
            $checks.BackupBeforeTimeout = ((Hash $backup) -eq $oldHash)
        }
        if ($double) {
            $checks.OriginalAttempt = Wait-Until { Test-Path -LiteralPath $oldMarker } 30
            Start-Sleep -Seconds 2
            $checks.ReplacementAttempt = Test-Path -LiteralPath $marker
            $checks.RestoredBytes = ((Hash $target) -eq $oldHash)
            $checks.BackupRetained = ((Hash $backup) -eq $oldHash)
            $checks.BadExeRetained = ((Hash $new) -eq $newHash)
            $checks.NoReadyOrDone = (!(Test-Path -LiteralPath $ready) -and !(Test-Path -LiteralPath $done))
            $checks.RollbackArgument = ($checks.OriginalAttempt -and (@(Get-Content -LiteralPath $oldMarker -Encoding UTF8) -contains '--xar-rollback'))
            $checks.NoTestApplication = (@(Processes-At $product $target).Count -eq 0)
            $checks.GermanErrorDialog = Test-Dialog 'Erwartet: Update konnte nicht sicher abgeschlossen werden; old.exe nicht loeschen.'
            $checks.HelperExited = Wait-Until { $hp.Refresh(); $hp.HasExited } 10
        } else {
            Write-Host 'Auf bestaetigte Wiederherstellung und automatische Bereinigung pruefen ...'
            $checks.StageRemoved = Wait-Until { !(Test-Path -LiteralPath $stage) } 115
            $hp.Refresh()
            $checks.HelperExited = $hp.HasExited
            $checks.RestoredBytes = ((Hash $target) -eq $oldHash)
            $checks.RestoredRunning = (@(Processes-At $product $target).Count -eq 1)
            if ($mode -ne 'Invalid') { $checks.ReplacementAttempt = Test-Path -LiteralPath $marker }
            if ($timeout) { $badProcess.Refresh(); $checks.TimedOutProcessExited = $badProcess.HasExited }
            if ($checks.StageRemoved -and $checks.RestoredRunning) {
                $checks.GermanRollbackDialog = Test-Dialog 'Erwartet: Vorherige Version wiederhergestellt und gestartet; passender Fehlergrund.'
                Write-Host 'Jetzt NUR die Testanwendung normal beenden. Keine Einstellungen aendern, keinen Reset oder Autostart ausloesen.' -ForegroundColor Yellow
                [void](Read-Host 'Danach Enter')
                $checks.TestAppClosed = Wait-Until { @(Processes-At $product $target).Count -eq 0 } 10
            }
        }
        foreach ($p in $production.Keys) {
            $checks["${p}_ExeUnchanged"] = ((Hash $production[$p]) -eq $baseline[$p])
            $checks["${p}_SettingsUnchanged"] = ((Hash $settings[$p]) -eq $settingsBaseline[$p])
        }
        $passed = 0
        foreach ($entry in $checks.GetEnumerator()) {
            if ($entry.Value -eq $true) { $passed++; Write-Host "PASS: $($entry.Key)" -ForegroundColor Green }
            else { Write-Host "FAIL: $($entry.Key)" -ForegroundColor Red }
        }
        $summary += [pscustomobject]@{Product=$product;Case=$mode;Pass=$passed;Total=$checks.Count}
        Write-Host "ERGEBNIS: $passed/$($checks.Count)"
        if ($passed -ne $checks.Count) {
            $summary | Format-Table -AutoSize
            throw "Abnahme gestoppt. Testdateien erhalten: $suite. Keine weiteren Tests oder Loeschungen ausfuehren."
        }
    }
    Write-Host "`n=== XAR FINAL AUDIT ===" -ForegroundColor Cyan
    $summary | Format-Table -AutoSize
    $passed = ($summary | Measure-Object -Property Pass -Sum).Sum
    $total = ($summary | Measure-Object -Property Total -Sum).Sum
    Write-Host "GESAMT: $passed/$total; $($summary.Count)/$($cases.Count) Szenarien"
    Write-Host "Testordner (zur Kontrolle erhalten): $suite"
    Write-Host 'Produktive Programme koennen jetzt wieder normal gestartet werden.'
}
