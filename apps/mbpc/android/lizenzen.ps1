# SPDX-License-Identifier: GPL-3.0-only
# Listet nach `tauri android init` (siehe android-init.ps1) die Bibliotheken auf, die in die APK gehen, damit
# android/android-lizenzen.txt und danach THIRD-PARTY-NOTICES (python ../lizenzen.py) abgeglichen werden können.
# Ausgabe: android/gradle-abhaengigkeiten.txt (volle Baumansicht) und eine Liste group:artifact:version auf der Konsole.
$ErrorActionPreference = 'Stop'
$gen = Join-Path $PSScriptRoot '..\src-tauri\gen\android'
if (-not (Test-Path $gen)) { throw "Kein Android-Projekt unter $gen, zuerst android-init.ps1 ausführen." }
$aus = Join-Path $PSScriptRoot 'gradle-abhaengigkeiten.txt'

Push-Location $gen
try {
    $gradlew = if ($IsWindows -or $env:OS -eq 'Windows_NT') { '.\gradlew.bat' } else { './gradlew' }
    & $gradlew -q :app:dependencies --configuration releaseRuntimeClasspath | Out-File $aus -Encoding utf8
    if ($LASTEXITCODE -ne 0) { throw "gradlew ist mit $LASTEXITCODE abgebrochen" }
} finally { Pop-Location }

# group:artifact:version aus Zeilen wie "+--- androidx.core:core-ktx:1.13.1 -> 1.15.0 (*)"
Get-Content $aus | ForEach-Object {
    if ($_ -match '[-\\]--- ([\w.\-]+):([\w.\-]+):(?:[\w.\-]+ -> )?([\w.\-]+)') { "$($Matches[1]):$($Matches[2]):$($Matches[3])" }
} | Sort-Object -Unique
Write-Host "Baumansicht: $aus"
