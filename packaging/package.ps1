# Run from the repository root after cargo build --release --locked.
$ErrorActionPreference = 'Stop'
$version = (cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json).packages[0].version
if ($LASTEXITCODE -or $version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid Windows version' }
$archive = 'target/tools.innosetup.6.7.3.zip'
$expected = 'F780898E402FF80612CC8D9FCB8C6E02932BD1CB4C900FFDAA31F9341CFB49F4'
if (!(Test-Path $archive)) {
    Invoke-WebRequest -UseBasicParsing -Uri 'https://api.nuget.org/v3-flatcontainer/tools.innosetup/6.7.3/tools.innosetup.6.7.3.nupkg' -OutFile $archive
}
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $expected) { throw "Invalid compiler archive: $archive" }
Expand-Archive $archive target/innosetup -Force
& ./target/innosetup/tools/ISCC.exe /Q "/DAppVersion=$version" "$PSScriptRoot/windows.iss"
if ($LASTEXITCODE) { throw 'Setup compilation failed' }

# Existing updaters require exactly one entry in SHA256SUMS.txt.
foreach ($asset in @('token-tray.exe','token-tray-setup-x64.exe')) {
    $file = "target/release/$asset"
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $file).Path)
    $pe = [BitConverter]::ToInt32($bytes, 60)
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or
        [BitConverter]::ToUInt16($bytes, $pe + 4) -ne 0x8664) { throw "Expected x64 PE: $asset" }
    $sum = if ($asset -eq 'token-tray.exe') { 'SHA256SUMS.txt' } else { 'SHA256SUMS-setup.txt' }
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $asset" | Set-Content -Encoding ascii "target/release/$sum"
}
