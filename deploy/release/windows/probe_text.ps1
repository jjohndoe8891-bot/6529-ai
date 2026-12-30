$ErrorActionPreference = 'Stop'
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
Write-Host "Inno Setup $((Get-Item $iscc).VersionInfo.ProductVersion)"
$tmp = Join-Path ([IO.Path]::GetTempPath()) "probe-$PID"
New-Item -ItemType Directory -Path $tmp | Out-Null
$text = 'a' + [char]0x674e + [char]0xe9 + 'b'
[IO.File]::WriteAllText("$tmp\nobom.txt", $text)
[IO.File]::WriteAllText("$tmp\bom.txt", $text, (New-Object Text.UTF8Encoding $true))
$iss = @'
[Setup]
AppName=probe
AppVersion=1
CreateAppDir=no
Uninstallable=no
PrivilegesRequired=lowest
OutputDir=@T@
OutputBaseFilename=p

[Code]
var
  Report: AnsiString;
procedure Say(N, S: String);
var
  I: Integer;
begin
  Report := Report + AnsiString(N) + ':';
  for I := 1 to Length(S) do
    Report := Report + ' ' + AnsiString(IntToStr(Ord(S[I])));
  Report := Report + #13#10;
end;
function InitializeSetup: Boolean;
var
  A: AnsiString;
  L: TArrayOfString;
  S, R: String;
  I: Integer;
begin
  LoadStringsFromFile('@T@\bom.txt', L);
  S := L[0];
  Say('read with mark', S);
  LoadStringsFromFile('@T@\nobom.txt', L);
  Say('read without mark', L[0]);
  R := '';
  for I := 1 to Length(S) do
    R := R + Copy(S, I, 1);
  Say('copied one by one', R);
  Say('Chr of 26446', Chr(26446));
  LoadStringFromFile('@T@\nobom.txt', A);
  SaveStringToFile('@T@\copy1.txt', #$EF#$BB#$BF + A, False);
  LoadStringsFromFile('@T@\copy1.txt', L);
  Say('mark joined to text', L[0]);
  SaveStringToFile('@T@\copy2.txt', #$EF#$BB#$BF, False);
  SaveStringToFile('@T@\copy2.txt', A, True);
  LoadStringsFromFile('@T@\copy2.txt', L);
  Say('mark written first', L[0]);
  SetArrayLength(L, 1);
  L[0] := S;
  SaveStringsToUTF8File('@T@\out1.txt', L, False);
  SaveStringToFile('@T@\report.txt', Report, False);
  Result := False;
end;
'@
[IO.File]::WriteAllText("$tmp\p.iss", $iss.Replace('@T@', $tmp), (New-Object Text.UTF8Encoding $true))
& $iscc /Q "$tmp\p.iss"
if ($LASTEXITCODE -ne 0) { throw "ISCC ended with $LASTEXITCODE" }
Start-Process -FilePath "$tmp\p.exe" -Wait -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES'
Get-Content "$tmp\report.txt" | Write-Host
foreach ($f in 'nobom', 'copy1', 'copy2', 'out1') {
    Write-Host "$f bytes: $([IO.File]::ReadAllBytes("$tmp\$f.txt") -join ' ')"
}
Write-Host 'PROBE done'
