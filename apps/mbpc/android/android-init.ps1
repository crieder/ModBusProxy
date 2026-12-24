# SPDX-License-Identifier: GPL-3.0-only
# Legt das Android-Projekt (src-tauri/gen/android) an und passt es für MBPC an. Mehrfach aufrufbar.
# Braucht: tauri-cli 2 (cargo tauri), Android SDK + NDK (ANDROID_HOME, NDK_HOME), JDK 17 (JAVA_HOME),
# Rust-Ziele für Android. Siehe ../README.md.
$ErrorActionPreference = 'Stop'
$app = Join-Path $PSScriptRoot '..\src-tauri' | Resolve-Path
$gen = Join-Path $app 'gen\android'

if (-not (Test-Path $gen)) {
    Push-Location $app
    try { cargo tauri android init } finally { Pop-Location }
}

$main = Join-Path $gen 'app\src\main'
$res = Join-Path $main 'res'

# 1. Eigene Ressourcen: Farben (mbpc_colors.xml, hell/dunkel), network security config, adaptives Icon (mipmap-anydpi-v26)
Copy-Item (Join-Path $PSScriptRoot 'res\*') $res -Recurse -Force

# 2. Klartext-HTTP ins LAN: Manifest-Verweis auf die network security config
$manifest = Join-Path $main 'AndroidManifest.xml'
$m = [IO.File]::ReadAllText($manifest)
if ($m -notmatch 'networkSecurityConfig') {
    $m = $m -replace '<application', '<application android:networkSecurityConfig="@xml/network_security_config"'
    [IO.File]::WriteAllText($manifest, $m)
}

# 2b. Wechsel hell/dunkel ohne Neuaufbau der Activity, sonst geht der Verlauf der Webview verloren und die
#     Zurück-Geste beendet die App
$m = [IO.File]::ReadAllText($manifest)
if ($m -match 'android:configChanges="([^"]*)"' -and $Matches[1] -notmatch 'uiMode') {
    $m = $m -replace 'android:configChanges="([^"]*)"', 'android:configChanges="$1|uiMode"'
    [IO.File]::WriteAllText($manifest, $m)
} elseif ($m -notmatch 'android:configChanges=') {
    Write-Warning "$manifest ohne android:configChanges, uiMode bitte von Hand ergänzen"
}

# 3. Tauri setzt usesCleartextTraffic nur im Debug-Build auf true; für MBPC auch im Release
$gradle = Join-Path $gen 'app\build.gradle.kts'
$g = [IO.File]::ReadAllText($gradle)
$g2 = $g -replace 'manifestPlaceholders\["usesCleartextTraffic"\] = "false"', 'manifestPlaceholders["usesCleartextTraffic"] = "true"'
if ($g2 -ne $g) { [IO.File]::WriteAllText($gradle, $g2) }

# 4. System-Leisten und Fensterhintergrund in bg bis zum ersten Bild; danach steuert sie MainActivity.kt
foreach ($ordner in 'values', 'values-night') {
    $datei = Join-Path $res "$ordner\themes.xml"
    if (-not (Test-Path $datei)) { continue }
    $t = [IO.File]::ReadAllText($datei)
    if ($t -match 'mbpc-leisten') { continue }
    $hell = if ($ordner -eq 'values') { 'true' } else { 'false' }
    $items = @"
        <!-- mbpc-leisten -->
        <item name="android:windowBackground">@color/bg</item>
        <item name="android:statusBarColor">@color/bg</item>
        <item name="android:navigationBarColor">@color/bg</item>
        <item name="android:windowLightStatusBar">$hell</item>
    </style>
"@
    $i = $t.IndexOf('</style>')
    if ($i -lt 0) { Write-Warning "$datei ohne <style>, Leisten bitte von Hand setzen"; continue }
    [IO.File]::WriteAllText($datei, $t.Substring(0, $i) + $items.TrimStart() + $t.Substring($i + 8))
}

# 5. Launcher-Icons und Ebenen des adaptiven Icons aus src-tauri/icons/android (erzeugt von ../icons.py)
Get-ChildItem (Join-Path $app 'icons\android') -Directory | ForEach-Object {
    $ziel = Join-Path $res $_.Name
    New-Item -ItemType Directory -Force $ziel | Out-Null
    Copy-Item (Join-Path $_.FullName '*.png') $ziel -Force
}

# 6. Eigene MainActivity (Edge-to-Edge, Farben und Symbole der System-Leisten), package-Zeile aus der Vorlage
$activity = Get-ChildItem (Join-Path $main 'java') -Recurse -Filter 'MainActivity.kt' | Select-Object -First 1
if (-not $activity) { throw "MainActivity.kt unter $main\java nicht gefunden" }
$paket = ([IO.File]::ReadAllLines($activity.FullName) | Where-Object { $_ -match '^package ' } | Select-Object -First 1)
$eigen = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'MainActivity.kt')) -replace '(?m)^package .*$', $paket
[IO.File]::WriteAllText($activity.FullName, $eigen)

Write-Host "Android-Projekt bereit: $gen"
