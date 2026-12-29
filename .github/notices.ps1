param([switch]$Write)
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-gnu'
$metadata = cargo metadata --offline --locked --format-version 1 --filter-platform $target | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or !$metadata.resolve.root) { throw 'Cannot resolve dependencies' }

$notices = foreach ($package in $metadata.packages | Sort-Object -Culture en-US -Property name, version) {
    if ($package.id -eq $metadata.resolve.root) { continue }
    $dir = Split-Path $package.manifest_path
    if ($package.license -eq 'BSD-3-Clause' -or $package.license -eq 'MIT') {
        $file = @('LICENSE-MIT', 'LICENSE') | Where-Object { Test-Path (Join-Path $dir $_) } | Select-Object -First 1
    } elseif ($package.license -in @('MIT OR Apache-2.0', 'Apache-2.0 OR MIT', 'MIT/Apache-2.0', 'Unlicense OR MIT')) {
        $file = 'LICENSE-MIT'
    } else {
        throw "Review license for $($package.name)"
    }
    if (!$file) { throw "Missing license for $($package.name)" }
    "=== $($package.name) $($package.version) ==="
    Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $dir $file)
}
if (!$notices) { throw 'No dependency notices found' }
$notices += Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $PSScriptRoot '../src/popup/marks/NOTICE.txt')
$path = Join-Path $PSScriptRoot '../THIRD-PARTY-NOTICES.txt'
$content = (($notices -join "`n") -replace "`r`n", "`n") -replace '(?m)[ \t]+$', ''
$content = $content.TrimEnd() + "`n"
if ($Write) {
    [IO.File]::WriteAllText($path, $content, [Text.UTF8Encoding]::new($false))
} elseif (([IO.File]::ReadAllText($path) -replace "`r`n", "`n") -cne $content) {
    throw 'Review license changes, then run ./.github/notices.ps1 -Write and commit the updated notices.'
}
