# play-progress.ps1 - live progress of a shader compile, in the window of PLAY-CSR.cmd (it starts it beside the compiler).
# Reads the compile log every 3 s and draws one line: a bar, the share of the work, pipelines done, minutes, speed and time left.
# Ends when the compile says it is through, or when the compiler (csr.exe) ends. Writes no file, opens nothing.
param(
    [string]$Log = (Join-Path $env:LOCALAPPDATA 'csr\logs\csr-prepare.log'),
    [string]$Threads = ''
)
$start = Get-Date
$esc = [string][char]27
function Clean([string]$s) { ($s -replace "`0", '') -replace ($esc + '\[[0-9;]*m'), '' }
$width = 110
try { $width = [math]::Max(60, [Console]::WindowWidth - 2) } catch { }
Write-Host ''
Write-Host '  csr - compiling shaders before play (the title does not run). Do not close this window.' -ForegroundColor White
$t = ''; if ($Threads) { $t = "   threads: $Threads"; if ($Threads -eq '1') { $t += ' (= all but two)' } }
Write-Host "  log: $Log$t" -ForegroundColor DarkGray
Write-Host ''

# The last lines of the log, read without locking it.
function Tail([string]$p) {
    try {
        $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite')
        try {
            $n = [math]::Min($fs.Length, 32768); [void]$fs.Seek(-$n, 'End')
            $b = New-Object byte[] $n; [void]$fs.Read($b, 0, $n)
            return @((Clean ([Text.Encoding]::UTF8.GetString($b))) -split "`r?`n" | Where-Object { $_ })
        } finally { $fs.Close() }
    } catch { return @() }
}

$seen = $false; $first = $null; $drew = $false
while ($true) {
    Start-Sleep -Seconds 3
    $running = [bool](Get-Process -Name csr -ErrorAction SilentlyContinue)
    if ($running) { $seen = $true }
    $fresh = (Test-Path -LiteralPath $Log) -and ((Get-Item -LiteralPath $Log).LastWriteTime -ge $start.AddSeconds(-2))
    if ($fresh) {
        $tail = Tail $Log
        $prog = $tail | Where-Object { $_ -match 'compiling before play: ' } | Select-Object -Last 1
        $end = $tail | Where-Object { $_ -match 'every pipeline is compiled and there is nothing else to do|not every pipeline is compiled' } | Select-Object -Last 1
        if ($prog -and $prog -match '(\d+) of (\d+) compiled in ([\d.]+) minutes, (\d+) % of the work') {
            $done = [int]$Matches[1]; $all = [int]$Matches[2]; $min = [double]$Matches[3]; $pct = [int]$Matches[4]
            $now = Get-Date
            if (-not $first) { $first = @{ t = $now; p = $pct; n = $done } }
            $dt = ($now - $first.t).TotalMinutes
            $speed = ''; $left = ''
            if ($dt -gt 0.25) {
                $speed = '   {0:N0} a second' -f (($done - $first.n) / ($dt * 60))
                if ($pct -gt $first.p) { $left = '   about {0:N0} min left' -f ((100 - $pct) / (($pct - $first.p) / $dt)) }
            }
            $bar = ('#' * [math]::Floor($pct / 4)).PadRight(25, '.')
            $line = '  [{0}] {1,3} %   {2} of {3} pipelines   {4:N1} min{5}{6}' -f $bar, $pct, $done, $all, $min, $speed, $left
            if ($line.Length -gt $width) { $line = $line.Substring(0, $width) }
            Write-Host -NoNewline ("`r" + $line.PadRight($width))
            $drew = $true
        }
        if ($end) {
            if ($drew) { Write-Host '' }
            if ($end -match 'every pipeline is compiled and there is nothing else to do: (.*)$') {
                Write-Host '  Done: every pipeline is compiled.' -ForegroundColor Green
                $d = $Matches[1]; if ($d.Length -gt $width - 4) { $d = $d.Substring(0, $width - 4) }
                Write-Host "  $d" -ForegroundColor DarkGray
            } else {
                Write-Host '  NOT every pipeline is compiled (see the report below and the log).' -ForegroundColor Red
            }
            break
        }
    }
    if ($seen -and -not $running) {
        if ($drew) { Write-Host '' }
        Write-Host "  The compiler stopped before it said it was through. Log: $Log" -ForegroundColor Red
        break
    }
    if (-not $seen -and ((Get-Date) - $start).TotalSeconds -gt 90) {
        Write-Host '  The compiler did not start (no csr.exe after 90 s).' -ForegroundColor Red
        break
    }
}
Write-Host ''
