$ErrorActionPreference = 'Stop'
$bytes = [IO.File]::ReadAllBytes((Resolve-Path 'target/release/token-tray.exe').Path)
if (!$bytes.Length -or $bytes.Length -gt 4MB) { throw 'Invalid size for in-app updates' }
$icon = [IO.File]::ReadAllBytes((Resolve-Path 'packaging/TokenTray.ico').Path)
$offset = [BitConverter]::ToInt32($icon, 18)
$size = [BitConverter]::ToInt32($icon, 14)
$latin1 = [Text.Encoding]::GetEncoding(28591)
$raw = $latin1.GetString($bytes)
if (!$raw.Contains($latin1.GetString($icon, $offset, $size))) {
    throw 'Missing TokenTray icon in the Windows executable'
}
foreach ($file in @('LICENSE', 'THIRD-PARTY-NOTICES.txt')) {
    $notice = [IO.File]::ReadAllBytes((Resolve-Path $file).Path)
    if (!$notice.Length -or !$raw.Contains($latin1.GetString($notice))) {
        throw "Missing embedded notice: $file"
    }
}
if (!$env:TOKENTRAY_RELEASE_REPOSITORY -or !$raw.Contains($env:TOKENTRAY_RELEASE_REPOSITORY)) {
    throw 'Missing update source in the release binary'
}
foreach ($pair in @(
    @{ Exe = 'token-tray.exe'; Sum = 'SHA256SUMS.txt' }
    @{ Exe = 'token-tray-setup-x64.exe'; Sum = 'SHA256SUMS-setup.txt' }
)) {
    $hash = (Get-FileHash "target/release/$($pair.Exe)" -Algorithm SHA256).Hash.ToLowerInvariant()
    $lines = @(Get-Content "target/release/$($pair.Sum)" -Encoding ascii)
    if ($lines.Count -ne 1 -or $lines[0] -cne "$hash  $($pair.Exe)") {
        throw "Incorrect checksum file: $($pair.Sum)"
    }
}
$raw += $latin1.GetString([IO.File]::ReadAllBytes((Resolve-Path 'target/release/token-tray-setup-x64.exe').Path))
foreach ($root in @($env:USERPROFILE, $env:GITHUB_WORKSPACE, $env:CARGO_HOME, $env:RUSTUP_HOME)) {
    if (!$root) { continue }
    foreach ($path in @($root, $root.Replace('\','/'))) {
        foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
            $needle = $latin1.GetString($encoding.GetBytes($path))
            if ($raw.IndexOf($needle,[StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw 'Release binary contains a local build path'
            }
        }
    }
}
