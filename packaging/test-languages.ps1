# Disposable installers only. Verify actual /LANG selection and independent
# removal-language resolution without touching the user's language settings.
$ErrorActionPreference='Stop'
$id='TokenTrayLocale'+[guid]::NewGuid().ToString('N')
$root=(New-Item -ItemType Directory "target/$id").FullName
$entry="HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${id}_is1"
$un="$root\app\unins000.exe"
$tags='en','zhCN','zhTW','ja','ko','de','fr','es','ptBR','ru'
$ids=0x0409,0x1004,0x0c04,0x0411,0x0412,0x0807,0x0c0c,0x080a,0x0816,0x0419
$version=(cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages[0].version
$source=Get-Content "$PSScriptRoot/windows.iss" -Raw -Encoding UTF8
$questions=[regex]::Matches($source,"SetLabels\(\d, '[^']+', '([^']+)'")
if ($questions.Count -ne 10) { throw 'Missing localized uninstall questions' }
$spec="$root\probe.iss"
$flags='/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
function Invoke-LocaleProbe($file, $options, $log) {
    $p=Start-Process $file -ArgumentList "$flags $options /LOG=`"$log`"" -WindowStyle Hidden -PassThru
    if (!$p.WaitForExit(30000) -or $p.ExitCode) { throw "Failed $log" }
    # The Inno first phase exits before the temporary uninstaller completes.
    for ($retry=0; $retry -lt 100; $retry++) {
        $contents=Get-Content $log -Raw -Encoding UTF8
        if ($contents -and $contents.Contains('Log closed.')) { return $contents }
        Start-Sleep -Milliseconds 100
    }
    throw "No final log: $log"
}
Write-Host "Locale logs: $root"
try {
    for ($i=0; $i -lt $tags.Length; $i++) {
        $tag=$tags[$i]
        $next=($i+1)%10
        $probe=$source.Replace('..\target\release\token-tray.exe',"$PWD\target\release\token-tray.exe")
        $probe=$probe.Replace('MatchLanguage(CurrentUILanguage)',"MatchLanguage($($ids[$next]))")
        $probe=$probe.Replace('Result := Form.ShowModal = mrOk;',@"
    Log('Default prompt: ' + Prompt.Caption);
    LanguageBox.ItemIndex := $i;
    ChangeRemovalLanguage(nil);
    Log('Manual prompt: ' + Prompt.Caption);
    PostMessage(RemoveButton.Handle, 245, 0, 0);
    Result := Form.ShowModal = mrOk;
"@).Replace('MsgBox(DoneLabels[RemovalLanguage], mbInformation, MB_OK)',"Log('Removed: ' + DoneLabels[RemovalLanguage])")
        $probe | Set-Content $spec -Encoding UTF8
        & ./target/innosetup/tools/ISCC.exe /Q "/DTestId=$id" "/DTestRoot=$root" "/DAppVersion=$version" "/O$root" /Fprobe $spec
        if ($LASTEXITCODE) { throw 'Compilation failed' }
        $null=Invoke-LocaleProbe "$root\probe.exe" "/LANG=$tag" "$root\$tag-install.log"
        $reg=Get-ItemProperty $entry
        if ($reg.'Inno Setup: Language' -cne $tag -or !$reg.UninstallString.EndsWith('/TTCONFIRM')) { throw "Wrong registration: $tag" }
        $log=Invoke-LocaleProbe $un '/TTCONFIRM' "$root\$tag-uninstall.log"
        if ((Test-Path $entry) -or (Test-Path $un) -or !$log.Contains("Uninstall UI language index $next") -or !$log.Contains("Default prompt: $($questions[$next].Groups[1].Value)") -or !$log.Contains("Manual prompt: $($questions[$i].Groups[1].Value)") -or !$log.Contains('Removed:')) { throw "Removal failed: $tag" }
        Write-Host "PASS setup $tag, simulated UI $($tags[$next]), manual removal $tag"
    }
} finally {
    if (Test-Path $un) { Start-Process $un -ArgumentList $flags -Wait }
}
