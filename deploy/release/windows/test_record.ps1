# Checks that the uninstaller reads the data folder's path back from
# install.json as service.ps1 writes it, for user names JSON escapes and
# names outside ASCII. On Windows, from the repository's root, with Inno
# Setup 6 (package-windows.sh says where ISCC is looked for):
#
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File deploy\release\windows\test_record.ps1
#
# It takes the line that writes the record from service.ps1 and
# RecordedDataDir from 6529-ai.iss, compiles that function alone into a
# program that installs nothing, and works in a temporary folder.
$ErrorActionPreference = 'Stop'
$iscc = if ($env:ISCC) { $env:ISCC } else { "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" }
$tmp = Join-Path ([IO.Path]::GetTempPath()) "6529-ai-record-$PID"
New-Item -ItemType Directory -Path $tmp | Out-Null
$failed = 0
try {
    function One($text, $pattern) {
        $m = [regex]::Matches($text, $pattern)
        if ($m.Count -ne 1) { throw "expected one match of $pattern, found $($m.Count)" }
        $m[0].Value
    }
    $ps = Get-Content -LiteralPath "$PSScriptRoot\service.ps1" -Raw -Encoding UTF8
    $iss = Get-Content -LiteralPath "$PSScriptRoot\6529-ai.iss" -Raw -Encoding UTF8
    $write = [scriptblock]::Create((One $ps '(?ms)^    \$json = @\{ user = .*?WriteAllText\(\$Record, \$json\)'))
    $read = One $iss '(?ms)^function RecordedDataDir: String;.*?^end;'
    $path = "'{commonappdata}\6529-ai-updater\install.json'"
    if (-not $read.Contains($path)) { throw 'RecordedDataDir reads another file' }
    $read = $read.Replace($path, "'{param:RECORD}'")
    $probe = @"
[Setup]
AppName=record test
AppVersion=1
CreateAppDir=no
Uninstallable=no
PrivilegesRequired=lowest
OutputDir=$tmp
OutputBaseFilename=probe

[Code]
$read

function InitializeSetup: Boolean;
var
  Lines: TArrayOfString;
begin
  SetArrayLength(Lines, 1);
  Lines[0] := RecordedDataDir;
  SaveStringsToUTF8File(ExpandConstant('{param:OUT}'), Lines, False);
  Result := False;
end;
"@
    [IO.File]::WriteAllText("$tmp\probe.iss", $probe, (New-Object Text.UTF8Encoding $true))
    & $iscc /Q "$tmp\probe.iss"
    if ($LASTEXITCODE -ne 0) { throw "ISCC ended with $LASTEXITCODE" }

    $User = 'HOST\test'
    $UserSid = 'S-1-5-21-1'
    $Record = "$tmp\install.json"
    # Jose, ursula and a name with a space are the controls. This file is
    # ASCII, so the others are spelled by code: an e with an acute accent,
    # and two Chinese characters.
    $names = 'Jose', 'ursula', 'Ann Lee', "O'Brien", 'u0027 & Co', ('Jos' + [char]0xe9), ([string][char]0x674e + [char]0x96f7)
    foreach ($name in $names) {
        $Data = "C:\Users\$name\AppData\Local\6529-ai"
        . $write
        $out = "$tmp\out.txt"
        Remove-Item -LiteralPath $out -ErrorAction SilentlyContinue
        Start-Process -FilePath "$tmp\probe.exe" -Wait -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', "/RECORD=$Record", "/OUT=$out"
        $got = [IO.File]::ReadAllText($out).TrimEnd("`r", "`n")
        $again = ([IO.File]::ReadAllText($Record) | ConvertFrom-Json).data_dir
        if ($got -ceq $Data -and $again -ceq $Data) {
            Write-Host "ok   $name"
        } else {
            Write-Host "FAIL $name`: the uninstaller reads $got"
            $failed++
        }
    }
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed) { exit 1 }
