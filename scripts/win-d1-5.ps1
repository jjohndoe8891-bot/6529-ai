# Repo root: powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\scripts\win-d1-5.ps1
$ErrorActionPreference = 'Stop'
$Data = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
try {
    if ($PSVersionTable.PSVersion.Major -ne 5) { throw 'Use Windows PowerShell 5.1' }
    $src = Get-Content .\deploy\release\windows\service.ps1 -Raw -Encoding UTF8
    $m = [regex]::Match($src, '(?ms)if \(\$NoStart -eq ''1''\) \{[^\r\n]*\r?\n.*?^        \}\r?\n(?<body>.*?^        else \{ Write-Warning "the service has not started within 60 seconds[^\r\n]+)')
    if (!$m.Success) { throw 'Missing service start/wait block' }
    $wait = [scriptblock]::Create($m.Groups['body'].Value)
    $Folder = 'mock'; $User = 'test'
    $file = Join-Path $Data 'run\api.json'
    [void][IO.Directory]::CreateDirectory((Join-Path $Data 'run'))
    function Start-ScheduledTask($TaskPath, $TaskName) {
        if ($TaskName -ne 'Service') { throw 'Unexpected task' }
        $script:started = $true
    }
    function Start-Sleep($Seconds) {
        $script:ticks += $Seconds
        if ($script:ticks -gt 60) { throw 'Exceeded deadline' }
        if ($publish -and $script:ticks -eq 2) { [IO.File]::WriteAllText($file, '{"pid":2}') }
    }
    foreach ($case in 'absent','fresh','stale','replaced') {
        $script:ticks = 0; $script:started = $false
        $publish = $case -in 'fresh','replaced'
        if ($case -in 'stale','replaced') {
            [IO.File]::WriteAllText($file, '{"pid":1}')
            [IO.File]::SetLastWriteTimeUtc($file, [datetime]::UtcNow.AddDays(-1))
        }
        $log = (& $wait 3>&1 | Out-String -Width 512)
        $ready = $log -match 'the service runs;'
        $timeout = $log -match 'has not started within 60 seconds'
        $expectedTicks = if ($publish) { 2 } else { 60 }
        if (!$script:started -or $ready -ne $publish -or $timeout -eq $publish -or $script:ticks -ne $expectedTicks) {
            throw "${case}: ticks=$script:ticks log=$log"
        }
        Write-Host "PASS ${case}: ticks=$script:ticks ready=$ready"
    }
} catch { Write-Host "FAIL service wait: $_"; exit 1 }
finally { if (Test-Path -LiteralPath $Data) { Remove-Item -LiteralPath $Data -Recurse -Force } }
