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
# Inno 6.7.3 includes the other eight languages. Fetch only the two missing
# .isl files from the upstream Inno repository, pinned by revision and SHA-256.
$rev = '8da890e724c80d1251fa2d4bc3c07713204a4318'
$translations = @{
    ChineseSimplified = 'E0B0B350E2245F3C5E65586DFE43D574F6E7F06F2261149ABA284954B3FC9A8D'
    ChineseTraditional = '368A84923B6AF835D89BA36E04D1E6A667B2B6AFD25F09F243703B337018F6AB'
}
foreach ($language in $translations.Keys) {
    $file = "target/innosetup/tools/Languages/$language.isl"
    if (!(Test-Path $file)) {
        Invoke-WebRequest -UseBasicParsing -Uri "https://raw.githubusercontent.com/jrsoftware/issrc/$rev/Files/Languages/$language.isl" -OutFile $file
    }
    if ((Get-FileHash $file).Hash -ne $translations[$language]) { throw "Invalid translation: $file" }
}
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
