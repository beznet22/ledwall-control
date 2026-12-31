<#
.SYNOPSIS
  Assemble the LED Wall Control release zip (ARCH SS15): standalone installer
  + ledwall-control payload folder (module DLL, EDID helper, locale data),
  with a published SHA-256.

.DESCRIPTION
  Builds the shim (Release) + installer (release), stages via
  `cmake --install --prefix dist`, lays out:

    build/release-staging/
      ledwall-installer.exe
      ledwall-control/ledwall-control.dll
      ledwall-control/helper.exe
      ledwall-control/data/locale/en-US.ini
      SHA256SUMS.txt

  then zips build/release-staging to dist/ledwall-control-<version>-windows-x64.zip
  (System32 tar.exe/bsdtar) and prints the zip SHA-256 for the release notes.
  The OBS build tree (libobs/Qt6 paths) is taken from the existing CMake cache;
  configure first per docs/PROGRESS.md shim-spike recipe if build/ is absent.
#>
[CmdletBinding()]
param([switch]$SkipBuild)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$cmake = Join-Path $env:LOCALAPPDATA "Programs\CMake\bin\cmake.exe"
$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:LOCALAPPDATA\Programs\CMake\bin;$env:Path"

if (-not (Test-Path "$repo\build\CMakeCache.txt")) {
  throw "No CMake cache at build/ - configure the shim build first (see docs/PROGRESS.md)."
}

if (-not $SkipBuild) {
  & $cmake --build "$repo\build" --config Release
  if ($LASTEXITCODE -ne 0) { throw "shim build failed" }
  & $cargo build --release -p installer --manifest-path "$repo\Cargo.toml"
  if ($LASTEXITCODE -ne 0) { throw "installer build failed" }
}

$dist = Join-Path $repo "dist"
Remove-Item -Recurse -Force $dist -ErrorAction SilentlyContinue
& $cmake --install "$repo\build" --config Release --prefix $dist
if ($LASTEXITCODE -ne 0) { throw "cmake --install failed" }

$stage = Join-Path $repo "build\release-staging"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
$payload = Join-Path $stage "ledwall-control"
New-Item -ItemType Directory -Force $payload | Out-Null
Copy-Item -Recurse "$dist\*" $payload
Copy-Item "$repo\target\release\installer.exe" (Join-Path $stage "ledwall-installer.exe")

# SHA256SUMS for the payload files (paths relative to staging root).
$sums = Get-ChildItem $stage -Recurse -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" } | Sort-Object FullName | ForEach-Object {
  $rel = $_.FullName.Substring($stage.Length + 1) -replace '\\', '/'
  "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $rel"
}
Set-Content -Path (Join-Path $stage "SHA256SUMS.txt") -Value $sums -Encoding ascii

$version = (& "$stage\ledwall-installer.exe" --version).Split(' ')[-1]
$zip = Join-Path $dist "ledwall-control-$version-windows-x64.zip"
if (Test-Path $zip) { Remove-Item $zip }
& "C:\Windows\System32\tar.exe" -a -c -f $zip -C $stage .
if ($LASTEXITCODE -ne 0) { throw "zip failed" }

"---- staging tree ----"
Get-ChildItem $stage -Recurse | ForEach-Object { $_.FullName.Replace($stage, '.') }
"---- SHA256SUMS.txt ----"
$sums
"zip: $zip"
"zip sha256: $((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower())"
