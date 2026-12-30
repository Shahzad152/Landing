# Builds the dock and its installer: rust\target\Landing-Setup-<version>.exe. (It needs NSIS 3: https://nsis.sourceforge.io)
$ErrorActionPreference = 'Stop'
$version = (Select-String -Path "$PSScriptRoot\..\dock\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$nsis = Get-Item "${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:LOCALAPPDATA\electron-builder\Cache\nsis\nsis-3*\makensis.exe" -ErrorAction SilentlyContinue | Select-Object -Last 1
if (!$nsis) { throw 'makensis was not found: install NSIS 3' }
Push-Location "$PSScriptRoot\.."
try { & "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release; if ($LASTEXITCODE) { throw 'the build failed' } } finally { Pop-Location }
& $nsis.FullName /V2 "/DVERSION=$version" "$PSScriptRoot\landing.nsi"
if ($LASTEXITCODE) { throw 'the installer was not made' }
Get-Item "$PSScriptRoot\..\target\Landing-Setup-$version.exe" | ForEach-Object { "$($_.Name) $($_.Length) bytes" }
