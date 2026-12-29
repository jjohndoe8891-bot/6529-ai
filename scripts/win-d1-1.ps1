# Repo root: powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\win-d1-1.ps1
$ErrorActionPreference = 'Stop'
$Record = [IO.Path]::GetTempFileName()
try {
    if ($PSVersionTable.PSVersion.Major -ne 5) { throw 'Use Windows PowerShell 5.1' }
    Write-Host "ANSI code page: $([Text.Encoding]::Default.CodePage)"
    $src = Get-Content .\deploy\release\windows\service.ps1 -Raw -Encoding UTF8
    function Extract($pattern) {
        $m = [regex]::Matches($src, $pattern)
        if ($m.Count -ne 1) { throw "Expected one block: $pattern" }
        [scriptblock]::Create($m[0].Value)
    }
    $save = Extract '(?ms)^    \$json = @\{ user = .*?WriteAllText\(\$Record, \$json\)'
    $load = Extract '(?ms)^    \$rec = Get-Content -LiteralPath \$Record .*?\$Data = \$rec.data_dir'
    $User = 'HOST\test'; $UserSid = 'S-1-5-21-123'
    foreach ($name in 'Jose', ('Jos' + [char]0xe9)) {
        $expected = "C:\Users\$name\AppData\Local\6529-ai"
        $Data = $expected
        . $save
        $Data = $null
        . $load
        . $save
        $actual = ([IO.File]::ReadAllText($Record) | ConvertFrom-Json).data_dir
        if ($actual -cne $expected) { throw "expected $expected; persisted $actual" }
        Write-Host "PASS install.json round trip: $name"
    }
} catch { Write-Host "FAIL install.json: $_"; exit 1 }
finally { Remove-Item -LiteralPath $Record -Force }
