$ErrorActionPreference = 'Stop'
$bytes = [IO.File]::ReadAllBytes((Resolve-Path 'target/release/token-tray.exe').Path)
if (!$bytes.Length -or $bytes.Length -gt 4MB) { throw 'Invalid size for in-app updates' }
$raw = [Text.Encoding]::Latin1.GetString($bytes)
foreach ($file in @('LICENSE', 'THIRD-PARTY-NOTICES.txt')) {
    $notice = [IO.File]::ReadAllBytes((Resolve-Path $file).Path)
    if (!$notice.Length -or !$raw.Contains([Text.Encoding]::Latin1.GetString($notice))) {
        throw "Missing embedded notice: $file"
    }
}
if (!$env:TOKENTRAY_RELEASE_REPOSITORY -or !$raw.Contains($env:TOKENTRAY_RELEASE_REPOSITORY)) {
    throw 'Missing update source in the release binary'
}
foreach ($root in @($env:USERPROFILE, $env:GITHUB_WORKSPACE, $env:CARGO_HOME, $env:RUSTUP_HOME)) {
    if (!$root) { continue }
    foreach ($path in @($root, $root.Replace('\','/'))) {
        foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
            $needle = [Text.Encoding]::Latin1.GetString($encoding.GetBytes($path))
            if ($raw.Contains($needle,[StringComparison]::OrdinalIgnoreCase)) {
                throw 'Release binary contains a local build path'
            }
        }
    }
}
