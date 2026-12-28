# Run after package.ps1. Only the disposable setup has redirected integration points.
$ErrorActionPreference = 'Stop'
$id = 'TokenTrayTest' + [guid]::NewGuid().ToString('N')
$root = (New-Item -ItemType Directory "target/$id").FullName
$setup = "$root\setup.exe"
$exe = "$root\app\token-tray.exe"
$remove = "$root\app\unins000.exe"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${id}_is1"
$run = "HKCU:\Software\$id\Run"
$menu = "$root\Menu\TokenTray.lnk"
$desktop = "$root\Desktop\TokenTray.lnk"
$hash = (Get-FileHash target/release/token-tray.exe).Hash
$flags = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
Write-Host "Test directory: $root"

function Build-TestSetup($version) {
    & ./target/innosetup/tools/ISCC.exe /Q "/DTestId=$id" "/DTestRoot=$root" "/DAppVersion=$version" "/O$root" /Fsetup "$PSScriptRoot/windows.iss"
    if ($LASTEXITCODE) { throw 'Test compilation failed' }
}
function Invoke-TestSetup($file, $options = '', [switch]$Reject) {
    $log = "$root\$([guid]::NewGuid()).log"
    $process = Start-Process -FilePath $file -ArgumentList "$flags $options /LOG=`"$log`"" -Wait -PassThru
    if (($process.ExitCode -eq 0) -eq $Reject.IsPresent) {
        throw "Unexpected exit code $($process.ExitCode), see $log"
    }
}
function Assert-Installed($version) {
    if ((Get-ItemProperty $entry).DisplayVersion -ne $version -or
        (Get-FileHash $exe).Hash -ne $hash -or
        (New-Object -ComObject WScript.Shell).CreateShortcut($menu).TargetPath -ne $exe) {
        throw 'Incorrect installation'
    }
}
function Read-TestStartup {
    (Get-ItemProperty -Path $run -Name TokenTray -ErrorAction SilentlyContinue).TokenTray
}
function Remove-TestInstall {
    Invoke-TestSetup $remove
    if ((Test-Path $entry) -or (Test-Path $exe) -or (Test-Path $menu) -or (Test-Path $desktop)) {
        throw 'Uninstall left owned integration behind'
    }
}
New-Item -Path $run -Force | Out-Null
try {
    Build-TestSetup '0.1.0'
    $running = [Threading.Mutex]::new($false, "Local\$id")
    try { Invoke-TestSetup $setup -Reject } finally { $running.Dispose() }
    Invoke-TestSetup $setup "/DIR=`"$root\other`"" -Reject
    Invoke-TestSetup $setup '/TTUPDATE=1' -Reject
    Write-Host 'PASS running instance and redirected destination rejected'
    New-Item -ItemType Directory "$root\app" | Out-Null
    Set-Content $exe 'portable'
    Invoke-TestSetup $setup -Reject
    if ((Get-Content $exe) -ne 'portable') { throw 'Portable file replaced' }
    Remove-Item -LiteralPath $exe
    Remove-Item -LiteralPath "$root\app"
    Invoke-TestSetup $setup
    Assert-Installed '0.1.0'
    if ((Read-TestStartup) -or (Test-Path $desktop)) { throw 'Unexpected default task' }
    Remove-TestInstall
    Write-Host 'PASS portable conflict, defaults and system uninstall'

    Invoke-TestSetup $setup '/TASKS=desktop,startup'
    Assert-Installed '0.1.0'
    if ((Read-TestStartup) -ne "`"$exe`"" -or !(Test-Path $desktop)) { throw 'Opt-in failed' }
    Remove-Item -LiteralPath $setup
    # The real single-instance guard must return cleanly without starting a poller.
    $guard = [Threading.Mutex]::new($false, 'Local\TokenTraySingleInstanceV1')
    try {
        $start = Start-Process $exe -PassThru -Wait
        if ($start.ExitCode) { throw 'Installed executable failed to start' }
    } finally { $guard.Dispose() }
    Write-Host 'PASS optional tasks and executable launch after deleting setup (single-instance exit)'

    $version = (cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json).packages[0].version
    if ($LASTEXITCODE -or !$version) { throw 'Missing package version' }
    Build-TestSetup $version
    Set-Content $exe 'old payload'
    Invoke-TestSetup $setup '/TTUPDATE=1'
    Assert-Installed $version
    if ((Read-TestStartup) -ne "`"$exe`"" -or !(Test-Path $desktop)) { throw 'Upgrade lost opt-in' }
    Remove-ItemProperty $run TokenTray
    Invoke-TestSetup $setup '/TASKS=startup'
    if (Read-TestStartup) { throw 'Upgrade reset startup' }
    Set-ItemProperty $run TokenTray "`"$exe`""
    $backup = "$root\app\token-tray.previous.exe"
    Set-Content $backup 'backup'
    Remove-TestInstall
    if ((Get-Content $backup) -ne 'backup') { throw 'Rollback copy deleted' }
    if (Read-TestStartup) { throw 'Owned startup survived' }
    Write-Host 'PASS overwrite, preserved startup on/off and removal'

    Set-ItemProperty $run TokenTray '"D:\Portable\token-tray.exe"'
    Set-ItemProperty $run Other 'unrelated'
    Invoke-TestSetup $setup '/TASKS=startup'
    Remove-TestInstall
    if ((Read-TestStartup) -ne '"D:\Portable\token-tray.exe"' -or (Get-ItemProperty $run).Other -ne 'unrelated') {
        throw 'Foreign startup changed'
    }
    Write-Host 'PASS foreign startup preserved'

    # Real shell links, including a portable copy, a missing target, and
    # a pre-existing desktop link pointing at the future install location.
    $shell = New-Object -ComObject WScript.Shell
    function Set-TestLink($path, $target) {
        $link = $shell.CreateShortcut($path)
        $link.TargetPath = $target
        $link.Save()
    }
    $portable = "$root\portable.exe"
    Copy-Item target/release/token-tray.exe $portable
    $second = "$root\Menu\TokenTray (Installed).lnk"
    $third = "$root\Menu\TokenTray (Installed 2).lnk"
    $ownedMenu = "$root\Menu\TokenTray (Installed 3).lnk"
    $ownedDesktop = "$root\Desktop\TokenTray (Installed).lnk"
    New-Item -ItemType Directory -Force "$root\Menu","$root\Desktop" | Out-Null
    Set-TestLink $menu $portable
    Set-TestLink $second "$root\missing.exe"
    Set-Content $third 'unknown shortcut'
    Set-TestLink $desktop $exe
    $originals = Get-FileHash -LiteralPath @($menu,$second,$third,$desktop,$portable)
    function Assert-Originals {
        foreach ($item in $originals) {
            if ((Get-FileHash -LiteralPath $item.Path).Hash -ne $item.Hash) {
                throw "Changed original: $($item.Path)"
            }
        }
    }
    Invoke-TestSetup $setup
    if (!(Test-Path $ownedMenu) -or (Test-Path $ownedDesktop)) { throw 'Default conflict handling failed' }
    Invoke-TestSetup $remove
    Assert-Originals
    if (Test-Path $ownedMenu) { throw 'Numbered menu link remained' }

    Build-TestSetup '0.1.0'
    Invoke-TestSetup $setup '/TASKS=desktop'
    foreach ($link in @($ownedMenu,$ownedDesktop)) {
        if ($shell.CreateShortcut($link).IconLocation -ne "$exe,0") {
            throw "Wrong application icon on $link"
        }
    }
    $created = Get-FileHash -LiteralPath @($ownedMenu,$ownedDesktop)
    Build-TestSetup $version
    Invoke-TestSetup $setup '/TTUPDATE=1'
    Invoke-TestSetup $setup
    foreach ($item in $created) {
        if ((Get-FileHash $item.Path).Hash -ne $item.Hash -or
            $shell.CreateShortcut($item.Path).TargetPath -ne $exe) { throw 'Owned link replaced' }
    }
    if (@(Get-ChildItem "$root\Menu","$root\Desktop" -Filter '*.lnk').Count -ne 6) {
        throw 'Duplicate shortcut on reinstall'
    }
    Set-TestLink $ownedDesktop $portable
    $originals += Get-FileHash $ownedDesktop
    Invoke-TestSetup $remove
    Assert-Originals
    if (Test-Path $ownedMenu) { throw 'Owned shortcut not removed' }
    Write-Host 'PASS multi-name collisions, opt-in desktop, upgrade, reinstall, retarget and uninstall'
} finally {
    if (Test-Path $remove) { Invoke-TestSetup $remove }
    Remove-Item -LiteralPath "HKCU:\Software\$id" -Recurse
}
