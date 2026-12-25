# play-csr.ps1 - the helper of the csr PLAY scripts (PLAY / PRECOMPILE / TOOLS).
#
# It reads the build folder (bin\) and never changes it. It writes only: the compile key file it is asked for (-KeyOut), save
# backups, a copy of each run's log (logs\sessions), log zips, one line per run in play-history.log, and on -Step restore the
# saves it is told to put back. It opens nothing (no Explorer, editor or browser) and talks to no network.
#
#   -Step check    header, pre-flight checks, the settings that apply, the switches of this start; with -KeyOut it writes the
#                  compile key (SHA-256 of the six files PLAY's compile check covers, in its order, one space apart).
#                  Exit 0 all right, 1 a check failed (do not start), 2 this script failed, 3 all right but the window is elevated.
#   -Step backup   a fresh copy of the saves and settings into -BackupDir\csr-<date>-<time>[-variant]; the newest -Keep kept.
#   -Step report   after a run (-Kind play|prepare, -Started, -ExitCode, -Log): exit 0 all well, 1 something went wrong.
#   -Step tail     follows a log in this window (q or Esc ends; -Filter problems: only WARN and ERROR lines).
#   -Step zip      logs + settings + build facts into -Root\log-zips\csr-logs-<time>.zip (no saves).
#   -Step restore  puts a save backup back (asks first, takes a fresh backup first).
#   -Step history  the last runs (play-history.log).
param(
    [Parameter(Mandatory = $true)][ValidateSet('check', 'backup', 'report', 'tail', 'zip', 'restore', 'history')][string]$Step,
    [string]$Root = $PSScriptRoot,
    [string]$Bin = '',
    [string]$LogDir = '',
    [string]$DataDir = '',
    [string]$BackupDir = '',
    [string]$GameDir = '',
    [string]$Label = 'csr',
    [string]$Mode = 'play',
    [string]$Variant = 'normal',
    [string]$KeyOut = '',
    [ValidateSet('play', 'prepare')][string]$Kind = 'play',
    [string]$Started = '',
    [long]$ExitCode = 0,
    [string]$Log = '',
    [int]$Keep = 10,
    [ValidateSet('all', 'problems')][string]$Filter = 'all',
    # Every file of the compile key must be there (else only csr.exe, csr_native.dll, render.pack and D3D12Core.dll must).
    [switch]$Strict,
    # -Step report: do not copy the log into logs\sessions (the PLAY script already writes one log per run).
    [switch]$NoCopy
)
$ErrorActionPreference = 'Continue'
if (-not $Root) { $Root = Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $Bin) { $Bin = Join-Path $Root 'bin' }
if (-not $LogDir) { $LogDir = Join-Path $Root 'logs' }
if (-not $DataDir) { if ($env:HUSTLER_DATA_DIR) { $DataDir = $env:HUSTLER_DATA_DIR } else { $DataDir = Join-Path $Root 'data' } }
if (-not $BackupDir) { $BackupDir = Join-Path $Root 'save-backups' }
if (-not $GameDir) { $GameDir = $env:HUSTLER_GAME_DIR }

# The files PLAY's compile check hashes, in its order (bin\prepared.id holds their SHA-256, one space apart).
$KeyFiles = @('csr.exe', 'csr_native.dll', 'render.pack', 'render.pack.key', 'render.pipelines', 'D3D12\D3D12Core.dll')
$MustFiles = @('csr.exe', 'csr_native.dll', 'render.pack', 'D3D12\D3D12Core.dll')
$esc = [string][char]27

# ---------------------------------------------------------------------------------------------------------------- output
$script:nOk = 0; $script:nWarn = 0; $script:nFail = 0; $script:elevated = $false
function Clean([string]$s) { ($s -replace "`0", '') -replace ($esc + '\[[0-9;]*m'), '' }
function W([string]$t, [string]$c = 'Gray') { Write-Host $t -ForegroundColor $c }
function Rule([string]$ch = '-') { Write-Host ('  ' + ($ch * 100)) -ForegroundColor DarkGray }
function Head([string]$t) { Write-Host ''; Write-Host "  $t" -ForegroundColor White }
function Row([string]$k, [string]$v, [string]$c = 'Gray') { Write-Host ('    {0,-20} ' -f $k) -NoNewline -ForegroundColor DarkGray; Write-Host $v -ForegroundColor $c }
function Ok([string]$t) { $script:nOk++; Write-Host '    [ ok ] ' -NoNewline -ForegroundColor Green; Write-Host $t }
function Warn([string]$t) { $script:nWarn++; Write-Host '    [WARN] ' -NoNewline -ForegroundColor Yellow; Write-Host $t -ForegroundColor Yellow }
function Fail([string]$t) { $script:nFail++; Write-Host '    [FAIL] ' -NoNewline -ForegroundColor Red; Write-Host $t -ForegroundColor Red }
function Info([string]$t) { Write-Host '    [info] ' -NoNewline -ForegroundColor Cyan; Write-Host $t }
function Size([double]$n) { if ($n -ge 1GB) { '{0:N1} GB' -f ($n / 1GB) } elseif ($n -ge 1MB) { '{0:N1} MB' -f ($n / 1MB) } elseif ($n -ge 1KB) { '{0:N0} KB' -f ($n / 1KB) } else { "$n B" } }
function Short([string]$h) { if ($h -and $h.Length -ge 8) { $h.Substring(0, 8) } else { 'none' } }
function Cut([string]$s, [int]$n = 150) { if ($s.Length -gt $n) { $s.Substring(0, $n) + ' ...' } else { $s } }
function First([string]$p) { if (Test-Path -LiteralPath $p) { $l = Get-Content -LiteralPath $p -TotalCount 1 -ErrorAction SilentlyContinue; if ($l) { return ([string]$l).Trim() } }; return '' }
function Ver([string]$p) { if (Test-Path -LiteralPath $p) { $v = (Get-Item -LiteralPath $p).VersionInfo.FileVersion; if ($v) { return ([string]$v).Trim() } else { return 'there' } }; return '' }
# A log's lines without NULs and colour codes (the program's log can hold both).
function LogLines([string]$p) {
    if (-not $p -or -not (Test-Path -LiteralPath $p)) { return @() }
    $raw = $null
    try {
        $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite')
        try { $sr = New-Object IO.StreamReader($fs); $raw = $sr.ReadToEnd() } finally { $fs.Close() }
    } catch { return @() }
    return @((Clean $raw) -split "`r?`n" | Where-Object { $_ })
}
function TitleDir {
    $d = Get-ChildItem -LiteralPath $DataDir -Directory -ErrorAction SilentlyContinue | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'saves') } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($d) { return $d.FullName }; return $null
}
function Running([string[]]$names) { @(Get-Process -Name $names -ErrorAction SilentlyContinue) }
function FolderFacts([string]$p) {
    $f = @(Get-ChildItem -LiteralPath $p -Recurse -File -Force -ErrorAction SilentlyContinue)
    $b = 0; foreach ($x in $f) { $b += $x.Length }
    return @{ Count = $f.Count; Bytes = $b; Newest = ($f | Sort-Object LastWriteTime -Descending | Select-Object -First 1) }
}

# ---------------------------------------------------------------------------------------------------------------- facts
function Cards {
    $out = @(); $script:virtualCards = @()
    try { $vc = @(Get-CimInstance Win32_VideoController -ErrorAction Stop) } catch { $vc = @() }
    $reg = @()
    try { $reg = @(Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}' -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' } | ForEach-Object { Get-ItemProperty -LiteralPath $_.PSPath -ErrorAction SilentlyContinue }) } catch { }
    foreach ($v in $vc) {
        if ($v.ConfigManagerErrorCode -eq 22) { continue }   # switched off in Device Manager / firmware
        $pnp = [string]$v.PNPDeviceID
        if ($pnp -notmatch '^PCI\\') { $script:virtualCards += [string]$v.Name; continue }   # virtual displays (remote desktop tools)
        $ven = ''; $dev = ''
        if ($pnp -match 'VEN_([0-9A-F]{4})') { $ven = $Matches[1] }
        if ($pnp -match 'DEV_([0-9A-F]{4})') { $dev = $Matches[1] }
        $vendor = switch ($ven) { '1002' { 'AMD' } '10DE' { 'NVIDIA' } '8086' { 'Intel' } default { 'other' } }
        $arch = 'unknown'
        if ($vendor -eq 'NVIDIA') { if ($v.Name -match 'RTX') { $arch = 'nvidia-rtx' } else { $arch = 'nvidia (not RTX: not a csr target)' } }
        elseif ($vendor -eq 'Intel') { $arch = 'intel (not a csr target)' }
        elseif ($vendor -eq 'AMD' -and $dev) {
            $d = [Convert]::ToInt32($dev, 16)
            if (($d -ge 0x7310 -and $d -le 0x731F) -or ($d -ge 0x7340 -and $d -le 0x734F) -or ($d -ge 0x7360 -and $d -le 0x736F)) { $arch = 'rdna1 (RX 5000: not a csr target)' }
            elseif (($d -ge 0x73A0 -and $d -le 0x73FF) -or ($d -ge 0x7420 -and $d -le 0x743F)) { $arch = 'rdna2' }
            elseif ($d -ge 0x7440 -and $d -le 0x749F) { $arch = 'rdna3' }
            elseif ($d -ge 0x7550 -and $d -le 0x75FF) { $arch = 'rdna4' }
            else { $arch = 'unknown (integrated or not in this list)' }
        }
        $mem = $null
        $r = $reg | Where-Object { $_.DriverDesc -eq $v.Name } | Select-Object -First 1
        if ($r -and $r.'HardwareInformation.qwMemorySize') { $mem = [double]$r.'HardwareInformation.qwMemorySize' }
        elseif ($v.AdapterRAM -gt 0) { $mem = [double][uint32]$v.AdapterRAM }
        $date = ''
        if ($v.DriverDate) { try { $date = ([datetime]$v.DriverDate).ToString('yyyy-MM-dd') } catch { } }
        $out += [pscustomobject]@{ Name = [string]$v.Name; Vendor = $vendor; Ven = $ven; Dev = $dev; Arch = $arch; Driver = [string]$v.DriverVersion; Date = $date; Mem = $mem }
    }
    return $out
}
# The newest of the logs that names "this version:" (the build carries no readable id of its own).
function LastVersion {
    $cand = @(Get-ChildItem -LiteralPath $LogDir -Filter *.log -File -ErrorAction SilentlyContinue) + @(Get-ChildItem -LiteralPath (Join-Path $LogDir 'sessions') -Filter *.log -File -ErrorAction SilentlyContinue)
    foreach ($f in ($cand | Sort-Object LastWriteTime -Descending | Select-Object -First 6)) {
        $head = @(Get-Content -LiteralPath $f.FullName -TotalCount 40 -ErrorAction SilentlyContinue | ForEach-Object { Clean $_ })
        $v = $head -match 'this version: ' | Select-Object -Last 1
        $c = $head -match 'PC renderer: the card: ' | Select-Object -Last 1
        if ($v) {
            $name = ($v -replace '^.*this version: ', '').Trim()
            $card = ''; if ($c) { $card = ($c -replace '^.*PC renderer: the card: ', '').Trim() }
            return @{ Name = $name; File = $f.Name; When = $f.LastWriteTime; Card = $card }
        }
    }
    return $null
}
# settings.ini rows, with the switch that wins over each (its comment says "<SWITCH> wins over it").
function SettingsRows([string]$ini) {
    $rows = New-Object System.Collections.ArrayList
    if (-not $ini -or -not (Test-Path -LiteralPath $ini)) { return $rows }
    $sec = ''; $note = ''
    foreach ($l in (Get-Content -LiteralPath $ini -ErrorAction SilentlyContinue)) {
        if ($l -match '^\s*;') { $note += ' ' + $l; continue }
        if ($l -match '^\s*\[(.+?)\]') { $sec = $Matches[1]; $note = ''; continue }
        if ($l -match '^\s*([A-Za-z0-9_]+)\s*=\s*(.*?)\s*$') {
            $key = $Matches[1]; $val = $Matches[2]; $env = ''; $envVal = $null
            if ($note -match '\bHUSTLER_([A-Z0-9_]+) wins over it') {
                $env = 'HUSTLER_' + $Matches[1]
                $envVal = [Environment]::GetEnvironmentVariable($env)
            }
            [void]$rows.Add([pscustomobject]@{ Section = $sec; Key = $key; Value = $val; Env = $env; EnvValue = $envVal })
            $note = ''
        }
    }
    return $rows
}

# ---------------------------------------------------------------------------------------------------------------- check
function Do-Check {
    Write-Host ''
    Rule '='
    W "  $Label" White
    Rule '='
    $vtxt = $Variant; if ($Variant -ne 'normal') { $vtxt = "$Variant   <- TEST VARIANT" }
    Row 'now' ('{0}   {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Mode)
    Row 'variant' $vtxt $(if ($Variant -ne 'normal') { 'Yellow' } else { 'Gray' })
    Row 'build folder' $Bin
    $lv = LastVersion
    if ($lv) { Row 'build' ('{0}   (named by the last run: {1}, {2:yyyy-MM-dd HH:mm})' -f $lv.Name, $lv.File, $lv.When) }
    else { Row 'build' 'not known yet (the first run names it in its log: "this version:")' }

    # ---- program files: short hash, size, time, version ----
    Head 'Program files (short SHA-256, size, time; the pack takes a few seconds to hash)'
    $hash = @{}
    foreach ($f in ($KeyFiles + @('csr-native.exe', 'csr-starter.exe', 'csr-pack.exe'))) {
        $p = Join-Path $Bin $f
        if (Test-Path -LiteralPath $p) {
            $i = Get-Item -LiteralPath $p
            $h = (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash
            $hash[$f] = $h
            $v = $i.VersionInfo.FileVersion; $vt = ''; if ($v) { $vt = "   v$($v.Trim())" }
            Row $f ('{0}   {1,9}   {2:yyyy-MM-dd HH:mm}{3}' -f (Short $h), (Size $i.Length), $i.LastWriteTime, $vt)
        } elseif ($KeyFiles -contains $f) { $hash[$f] = $null; Row $f 'MISSING' Red }
    }

    # ---- the pack ----
    Head 'Shader pack'
    $packCard = ''
    $keyTxt = First (Join-Path $Bin 'render.pack.key'); $fromTxt = First (Join-Path $Bin 'render.pack.from')
    if ($keyTxt -match '^csr-pack (\S+) (\S+) translator (\S+) switches (\[.*?\]) key (\S+)') {
        $packCard = $Matches[2]
        Row 'made by' ('our translator (csr-pack {0}), card kind {1}' -f $Matches[1], $Matches[2])
        Row 'key' ('translator {0}, switches {1}, key {2}' -f $Matches[3], $Matches[4], (Short $Matches[5]))
    } elseif ($keyTxt) { Row 'made by' "$keyTxt   (render.pack.key; not our translator's form)" }
    else { Row 'made by' "the engine's own step (no render.pack.key)" }
    if ($fromTxt -match '^(\S+)\s+(\S+)\s+(\S+)\s+(\d+)') {
        if (-not $packCard) { $packCard = $Matches[2] }
        Row 'from' ('program {0}, card kind {1}, step {2}, {3}' -f (Short $Matches[1]), $Matches[2], $Matches[3], (Size ([double]$Matches[4])))
    } elseif ($fromTxt) { if (-not $packCard) { $packCard = $fromTxt }; Row 'from' "card kind $fromTxt (render.pack.from)" }
    $miss = Join-Path $Bin 'render.pack.missing.txt'
    if (Test-Path -LiteralPath $miss) { Row 'not in the pack' ('{0} programs listed in render.pack.missing.txt' -f @(Get-Content -LiteralPath $miss).Count) }

    # ---- runtime DLLs ----
    Head 'Runtime DLLs'
    $d3d = Ver (Join-Path $Bin 'D3D12\D3D12Core.dll')
    if ($d3d) { Row 'D3D12 Agility SDK' "$d3d   (bin\D3D12\D3D12Core.dll)" } else { Row 'D3D12 Agility SDK' 'MISSING' Red }
    $fsr = [ordered]@{ 'loader' = 'amd_fidelityfx_loader_dx12.dll'; 'upscaler' = 'amd_fidelityfx_upscaler_dx12.dll'; 'frame generation' = 'amd_fidelityfx_framegeneration_dx12.dll' }
    $xess = [ordered]@{ 'upscaler' = 'libxess.dll'; 'frame generation' = 'libxess_fg.dll'; 'latency (XeLL)' = 'libxell.dll' }
    $have = @{}
    foreach ($k in $fsr.Keys) { $have["fsr $k"] = Ver (Join-Path $Bin "fsr\$($fsr[$k])") }
    foreach ($k in $xess.Keys) { $have["xess $k"] = Ver (Join-Path $Bin "xess\$($xess[$k])") }
    Row 'FSR (bin\fsr)' (($fsr.Keys | ForEach-Object { $x = $have["fsr $_"]; if ($x) { "$_ $x" } else { "$_ MISSING" } }) -join ', ')
    Row 'XeSS (bin\xess)' (($xess.Keys | ForEach-Object { $x = $have["xess $_"]; if ($x) { "$_ $x" } else { "$_ MISSING" } }) -join ', ')

    # ---- this PC ----
    Head 'This PC'
    $cards = @(Cards)
    foreach ($c in $cards) {
        $m = ''; if ($c.Mem) { $m = '   ' + (Size $c.Mem) }
        Row 'card' ('{0}{1}   driver {2} ({3})   {4}, DEV_{5}' -f $c.Name, $m, $c.Driver, $c.Date, $c.Arch, $c.Dev)
    }
    if (-not $cards) { Row 'card' 'not readable from Windows (WMI)' Yellow }
    if ($script:virtualCards) { Row 'virtual displays' (($script:virtualCards | Select-Object -Unique) -join ', ') }
    if ($lv -and $lv.Card) { Row 'last run saw' (Cut $lv.Card 120) }
    try {
        $cpu = Get-CimInstance Win32_Processor -ErrorAction Stop | Select-Object -First 1
        $os = Get-CimInstance Win32_OperatingSystem -ErrorAction Stop
        $cs = Get-CimInstance Win32_ComputerSystem -ErrorAction Stop
        Row 'CPU' ('{0}, {1} threads' -f ([string]$cpu.Name).Trim(), $cpu.NumberOfLogicalProcessors)
        Row 'RAM' ('{0}, {1} free now' -f (Size ([double]$cs.TotalPhysicalMemory)), (Size ([double]$os.FreePhysicalMemory * 1KB)))
        Row 'Windows' ('{0} (build {1})' -f $os.Caption, $os.BuildNumber)
        $script:freeRam = [double]$os.FreePhysicalMemory * 1KB
    } catch { Row 'CPU / RAM' 'not readable from Windows (WMI)' Yellow }
    $main = $cards | Where-Object { $_.Vendor -eq 'AMD' -or $_.Vendor -eq 'NVIDIA' } | Select-Object -First 1
    $dxc = $null
    if ($main -and $main.Vendor -eq 'AMD') {
        $dc = Join-Path $env:LOCALAPPDATA 'AMD\DxcCache'
        if (Test-Path -LiteralPath $dc) { $dxc = (FolderFacts $dc).Bytes; Row 'AMD shader cache' ('{0} in {1}   (the driver caps it, about 13.9 GB on an RX 6700 XT)' -f (Size $dxc), $dc) }
    }
    $title = TitleDir
    if ($title) {
        $sf = FolderFacts (Join-Path $title 'saves')
        $nw = ''; if ($sf.Newest) { $nw = '{0:yyyy-MM-dd HH:mm}' -f $sf.Newest.LastWriteTime }
        Row 'saves' ('{0}   {1} files, {2}, newest {3}' -f (Join-Path $title 'saves'), $sf.Count, (Size $sf.Bytes), $nw)
    } else { Row 'saves' "none yet in $DataDir" }
    Row 'logs' $LogDir

    # ---- pre-flight checks ----
    Head 'Pre-flight checks'
    $missing = @($KeyFiles | Where-Object { -not $hash[$_] })
    $mustMissing = @($missing | Where-Object { $Strict -or ($MustFiles -contains $_) })
    if ($mustMissing) { Fail ('missing in {0}: {1}' -f $Bin, ($mustMissing -join ', ')) }
    elseif ($missing) { Warn ('not in the build folder: {0} (the compile key counts them as "none")' -f ($missing -join ', ')) }
    else { Ok 'program files there: csr.exe, csr_native.dll, render.pack (+ .key), render.pipelines, D3D12Core.dll' }

    if (-not $GameDir) { Fail 'no game folder set (HUSTLER_GAME_DIR)' }
    elseif (-not (Test-Path -LiteralPath $GameDir -PathType Container)) { Fail "the game folder is not there: $GameDir" }
    else {
        $cfg = Test-Path -LiteralPath (Join-Path $GameDir 'MicrosoftGame.Config')
        $exe = @(Get-ChildItem -LiteralPath $GameDir -Filter *.exe -File -ErrorAction SilentlyContinue).Count
        if ($cfg -and $exe) { Ok "game folder: $GameDir" } else { Fail "the game folder has no MicrosoftGame.Config or no program: $GameDir" }
    }

    if ($d3d) {
        $agility = $true
        try { if ([int](Get-CimInstance Win32_OperatingSystem).BuildNumber -lt 19041) { $agility = $false } } catch { }
        if ($agility) { Ok "D3D12 Agility SDK $d3d beside the program (bin\D3D12)" } else { Warn "D3D12 Agility SDK $d3d is there, but this Windows is older than 10 2004: it may not load it" }
    } else { Fail 'bin\D3D12\D3D12Core.dll is missing (the D3D12 Agility SDK the renderer needs)' }

    $rows = @(SettingsRows $(if ($title) { Join-Path $title 'settings.ini' } else { '' }))
    function Eff([string]$k) {
        $r = $rows | Where-Object { $_.Key -eq $k } | Select-Object -First 1
        if (-not $r) { $e = [Environment]::GetEnvironmentVariable('HUSTLER_' + $k.ToUpper()); if ($e) { return $e }; return 'default' }
        if ($r.EnvValue) { return [string]$r.EnvValue }
        return [string]$r.Value
    }
    $up = Eff 'upscaler'; $fg = Eff 'frame_generation'; $gen = Eff 'frame_generator'
    $fsrAll = $have['fsr loader'] -and $have['fsr upscaler'] -and $have['fsr frame generation']
    $xessAll = $have['xess upscaler'] -and $have['xess frame generation'] -and $have['xess latency (XeLL)']
    if ($fsrAll) { Ok 'FSR DLLs there (bin\fsr: loader, upscaler, frame generation)' } else { Warn 'bin\fsr is not complete: FSR upscaling / frame generation does not run' }
    if ($xessAll) { Ok 'XeSS DLLs there (bin\xess: XeSS, XeSS frame generation, XeLL)' } else { Warn 'bin\xess is not complete: XeSS upscaling / frame generation does not run' }
    if ($up -eq 'fsr' -and -not $have['fsr upscaler']) { Fail 'settings ask for the FSR upscaler, and bin\fsr\amd_fidelityfx_upscaler_dx12.dll is missing (it would silently not run)' }
    if ($up -eq 'xess' -and -not $have['xess upscaler']) { Fail 'settings ask for the XeSS upscaler, and bin\xess\libxess.dll is missing' }
    $fgOn = $fg -and $fg -ne 'default' -and $fg -ne 'off'
    if ($fgOn -and $gen -eq 'xess' -and -not ($have['xess frame generation'] -and $have['xess latency (XeLL)'])) { Fail 'settings ask for XeSS frame generation, and bin\xess\libxess_fg.dll or libxell.dll is missing' }
    if ($fgOn -and $gen -eq 'fsr' -and -not $have['fsr frame generation']) { Fail 'settings ask for FSR frame generation, and bin\fsr\amd_fidelityfx_framegeneration_dx12.dll is missing' }
    if (($up -eq 'dlss' -or $gen -eq 'dlss') -and -not ($cards | Where-Object { $_.Vendor -eq 'NVIDIA' })) { Warn 'settings ask for DLSS, and there is no NVIDIA card: it falls back' }

    # compiled state
    $now = ($KeyFiles | ForEach-Object { if ($hash[$_]) { $hash[$_] } else { 'none' } }) -join ' '
    $idf = Join-Path $Bin 'prepared.id'
    $was = First $idf
    if (-not $was) { Info 'not compiled yet for this folder (no bin\prepared.id): the compile runs first (long the first time, minutes when the cache has most)' }
    elseif ($was -eq $now) { Ok 'every pipeline is compiled for these files (bin\prepared.id matches): no compile before play' }
    else {
        $w = $was -split ' '; $n = $now -split ' '
        if ($w.Count -ne $n.Count) { Info 'bin\prepared.id was written by another script: the compile runs first' }
        else {
            $chg = @(); for ($i = 0; $i -lt $n.Count; $i++) { if ($w[$i] -ne $n[$i]) { $chg += $KeyFiles[$i] } }
            Info ('COMPILE FIRST: changed since the last compile: {0}' -f ($chg -join ', '))
        }
    }
    if ($dxc -and $dxc -gt 13GB) { Warn ('the AMD shader cache is {0}, near its cap: a broadly new pack can push entries out (play would compile them again; move DxcCache aside and compile)' -f (Size $dxc)) }

    # programs that must not run beside it
    $other = @(Running @('csr', 'larp'))
    if ($other) { Fail ('already running: {0} - close it first (two would fight over the card and the cache)' -f (($other | ForEach-Object { "$($_.ProcessName).exe" } | Select-Object -Unique) -join ', ')) }
    else { Ok 'no other copy of the game or another build is running' }
    $busy = @(Running @('cargo', 'rustc', 'csr-pack', 'link', 'dxc'))
    if ($busy) { Warn ('a build or pack maker is running ({0}): the game shares the CPU with it (lower fps, slower compile)' -f (($busy | ForEach-Object { $_.ProcessName } | Select-Object -Unique) -join ', ')) }
    $remote = @(Running @('AnyDesk', 'parsecd'))
    if ($remote) { Warn ('{0} is running: a remote view takes CPU from the game (a few threads while someone watches). For fps numbers close the view; this script never stops it.' -f (($remote | ForEach-Object { if ($_.ProcessName -eq 'parsecd') { 'Parsec' } else { 'AnyDesk' } } | Select-Object -Unique) -join ' and ')) }

    $dev = $null
    try { $dev = (Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction Stop).AllowDevelopmentWithoutDevLicense } catch { }
    if ($main -and $main.Vendor -eq 'AMD') {
        if ($dev -eq 1) { Warn "Windows Developer Mode is on: it lets programs turn the driver's shader cache off and pipelines load slowly then; turn it off (Settings > System > For developers) if loads are slow" }
        else { Ok 'Windows Developer Mode is off (the AMD driver keeps its shader cache)' }
    }
    if ($main -and $packCard) {
        $want = ''
        if ($main.Vendor -eq 'NVIDIA') { $want = 'nvidia' } elseif ($main.Arch -match '^rdna[234]') { $want = 'amd-64-' + $Matches[0] }
        if ($want -eq 'nvidia' -and $packCard -notmatch '^nvidia') { Warn "the pack is for $packCard, this card is NVIDIA: make the pack for nvidia-32" }
        elseif ($want -like 'amd-64-*' -and $packCard -match '^nvidia') { Warn "the pack is for $packCard, this card is AMD ($($main.Arch))" }
        elseif ($want -like 'amd-64-*' -and $packCard -match '^amd-64-(rdna\d)$' -and ('amd-64-' + $Matches[1]) -ne $want) { Warn "the pack is for $packCard, this card is $($main.Arch) (by its device id)" }
        else { Ok "the pack's card kind ($packCard) fits this card ($($main.Name), $($main.Arch))" }
    }
    if (([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        $script:elevated = $true
        Warn 'this window runs as administrator: the driver keeps a separate, empty shader cache for it, so everything would compile again. Start the script normally.'
    }
    $cacheDir = $env:HUSTLER_CACHE_DIR
    foreach ($p in (@($cacheDir, $LogDir, $Bin) | Where-Object { $_ } | ForEach-Object { [IO.Path]::GetPathRoot($_) } | Select-Object -Unique)) {
        try { $free = (New-Object IO.DriveInfo $p).AvailableFreeSpace; if ($free -lt 10GB) { Warn ('only {0} free on {1} (cache, logs): a compile or a long log can fill it' -f (Size $free), $p) } } catch { }
    }
    if ($script:freeRam -and $script:freeRam -lt 6GB) { Warn ('only {0} of RAM free now: close what is not needed' -f (Size $script:freeRam)) }
    $marker = Join-Path $LogDir 'gpu-lost.marker'; $note = Join-Path $LogDir 'safe-start.note'
    if (Test-Path -LiteralPath $note) {
        $nt = (Get-Content -LiteralPath $note -ErrorAction SilentlyContinue) -join ', '
        Warn ('the last run lost the card or stood still ({0}; logs\safe-start.note): watch this run' -f $nt)
    }
    if (Test-Path -LiteralPath $marker) { Info ('gpu-lost.marker ({0:yyyy-MM-dd HH:mm}): {1}' -f (Get-Item -LiteralPath $marker).LastWriteTime, (First $marker)) }
    if (-not (Test-Path -LiteralPath $note) -and -not (Test-Path -LiteralPath $marker)) { Ok 'the last run left no device-loss note (safe-start.note / gpu-lost.marker)' }

    # ---- settings that apply ----
    Head "Settings that apply (settings.ini; F10 changes most while playing, a switch in the environment wins over a row)"
    if (-not $rows) { Info 'no settings.ini yet: the game makes one with every row at default' }
    else {
        $show = @('resolution', 'display_mode', 'hdr', 'frame_rate', 'sync_interval', 'pace', 'upscaler', 'upscaler_mode', 'upscaler_sharpening',
                  'frame_generation', 'frame_generator', 'reflex', 'frame_warp', 'ray_tracing', 'texture_detail', 'draw_distance', 'motion_blur',
                  'vignette', 'aim_vignette', 'dark_edges', 'heat_haze', 'depth_of_field', 'weather', 'adapter')
        foreach ($k in $show) {
            $r = $rows | Where-Object { $_.Key -eq $k } | Select-Object -First 1
            if (-not $r) { continue }
            $txt = $r.Value; $col = 'Gray'
            if ($r.EnvValue) { $txt = '{0}   <- {1}={2} wins (file says {3})' -f $r.EnvValue, $r.Env, $r.EnvValue, $r.Value; $col = 'Yellow' }
            if ($k -eq 'frame_generation') {
                $e = Eff 'frame_generation'
                if ($e -ne 'default' -and $e -ne 'off') { $txt += '   (frame generation ON; csr''s default is off)'; if ($col -eq 'Gray') { $col = 'Cyan' } }
            }
            Row $k $txt $col
        }
        $rest = @($rows | Where-Object { $show -notcontains $_.Key -and ($_.Value -ne 'default' -or $_.EnvValue) } | ForEach-Object { if ($_.EnvValue) { "$($_.Key) = $($_.EnvValue) (env)" } else { "$($_.Key) = $($_.Value)" } })
        if ($rest) { Row 'also set' ($rest -join ', ') }
    }

    # ---- switches of this start ----
    Head 'Switches of this start (environment)'
    $sw = @(Get-ChildItem env: | Where-Object { $_.Name -match '^(HUSTLER|LARP|CSR)_' -and $_.Name -notmatch '_(DIR|PACK|LOG_FILE)$' } | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" })
    if ($sw) {
        $line = ''
        foreach ($s in $sw) { if (($line.Length + $s.Length) -gt 96) { W "    $line"; $line = '' }; if ($line) { $line += '  ' }; $line += $s }
        if ($line) { W "    $line" }
    } else { W '    none' }

    Write-Host ''
    $sum = '  {0} ok, {1} warnings, {2} failed' -f $script:nOk, $script:nWarn, $script:nFail
    if ($script:nFail) { W $sum Red } elseif ($script:nWarn) { W $sum Yellow } else { W $sum Green }
    Rule '='
    if ($KeyOut) { [IO.File]::WriteAllText($KeyOut, $now) }
    if ($script:nFail) { return 1 }
    if ($script:elevated) { return 3 }
    return 0
}

# ---------------------------------------------------------------------------------------------------------------- backup
function Do-Backup([string]$why) {
    $title = TitleDir
    if (-not $title) { Info "no saves yet in $DataDir (the first start makes them): no backup"; return 0 }
    $tag = ''; if ($Variant -and $Variant -ne 'normal') { $tag = "-$Variant" }
    if ($why -and $why -ne 'play') { $tag += "-$why" }
    $dst = Join-Path $BackupDir ('csr-{0}{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $tag)
    try {
        New-Item -ItemType Directory -Force -Path $dst -ErrorAction Stop | Out-Null
        foreach ($d in 'saves', 'storage', 'GraphicsProfiles') {
            $s = Join-Path $title $d
            if (Test-Path -LiteralPath $s) { Copy-Item -LiteralPath $s -Destination $dst -Recurse -Force -ErrorAction Stop }
        }
        Get-ChildItem -LiteralPath $title -File -Filter *.ini -ErrorAction Stop | Copy-Item -Destination $dst -Force -ErrorAction Stop
        if (Test-Path -LiteralPath (Join-Path $Bin 'bindings.ini')) { Copy-Item -LiteralPath (Join-Path $Bin 'bindings.ini') -Destination (Join-Path $dst 'bin-bindings.ini') -Force }
        Set-Content -LiteralPath (Join-Path $dst 'from.txt') -Encoding ascii -Value @("from $title", ('taken {0} before {1} ({2})' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $why, $Variant), "build folder $Bin")
    } catch { Fail "save backup failed: $($_.Exception.Message)"; return 1 }
    $a = FolderFacts (Join-Path $title 'saves'); $b = FolderFacts (Join-Path $dst 'saves')
    if ($a.Count -ne $b.Count -or $a.Bytes -ne $b.Bytes) { Fail ('save backup is not whole: {0} files / {1} there, {2} / {3} copied' -f $a.Count, $a.Bytes, $b.Count, $b.Bytes); return 1 }
    $ini = @(Get-ChildItem -LiteralPath $dst -File -Filter *.ini).Count
    Ok ('saves backed up: {0} ({1} files, {2}; {3} settings files)' -f $dst, $b.Count, (Size $b.Bytes), $ini)
    $old = @(Get-ChildItem -LiteralPath $BackupDir -Directory -Filter 'csr-*' -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -Skip $Keep)
    foreach ($o in $old) { Remove-Item -LiteralPath $o.FullName -Recurse -Force -ErrorAction SilentlyContinue }
    if ($old) { Info ('{0} older backup(s) removed (the newest {1} csr-* are kept; other folders in save-backups are never touched)' -f $old.Count, $Keep) }
    return 0
}

# ---------------------------------------------------------------------------------------------------------------- report
function ExitName([long]$c) {
    $u = $c; if ($u -lt 0) { $u += 4294967296 }
    $hex = '0x{0:X8}' -f $u
    $names = @{ '0x00000000' = 'ended normally'; '0x00000001' = 'ended with an error'; '0x00000065' = 'a panic (Rust exit 101)';
        '0xC0000005' = 'access violation'; '0xC0000409' = 'fail fast (an abort, a failed check or a panic that aborts)'; '0xC00000FD' = 'stack overflow';
        '0xC0000374' = 'heap corruption'; '0x80000003' = 'breakpoint'; '0x887A0005' = 'DXGI: device removed'; '0x887A0006' = 'DXGI: device hung';
        '0x887A0007' = 'DXGI: device reset'; '0xC000013A' = 'closed with Ctrl+C or its window'; '0x40010004' = 'ended by another program (Task Manager or a debugger)';
        '0xE0434352' = 'a .NET exception'; '0xC0000142' = 'a DLL failed to start' }
    $n = $names[$hex]; if (-not $n) { $n = 'not a known code' }
    return "$c ($hex, $n)"
}
function Do-Report {
    $since = Get-Date
    if ($Started) { try { $since = [datetime]::Parse($Started) } catch { } }
    $bad = @(); $notes = @()
    # A restart from the game's menu starts a new process: follow it, so the report is of the whole session.
    if ($Kind -eq 'play') {
        $again = @(Running @('csr'))
        if ($again) {
            W '  csr: the game started itself anew (a restart from its menu); this window waits for that one too.' Cyan
            $again | Wait-Process -ErrorAction SilentlyContinue
            $notes += 'the game restarted itself during the session (exit code is the first process''s)'
        }
    }
    $end = Get-Date
    $dur = $end - $since
    Write-Host ''
    Rule '='
    W ('  {0} - {1} report' -f $Label, $(if ($Kind -eq 'play') { 'play' } else { 'compile' })) White
    Rule '='
    Row 'started' ('{0:yyyy-MM-dd HH:mm:ss}' -f $since)
    Row 'ended' ('{0:yyyy-MM-dd HH:mm:ss}   ({1}h {2:00}m {3:00}s)' -f $end, [math]::Floor($dur.TotalHours), $dur.Minutes, $dur.Seconds)
    Row 'variant' $Variant
    $lines = @(LogLines $Log)
    $ended = $lines -match 'the game ends' | Select-Object -Last 1
    $codeTxt = ExitName $ExitCode
    if ($ExitCode -ne 0) {
        if ($Kind -eq 'play' -and $ended) { Row 'exit code' "$codeTxt   (after a normal end in the log)" Yellow; $notes += "exit code $ExitCode after the log's normal end" }
        else { Row 'exit code' $codeTxt Red; $bad += "exit code $codeTxt" }
    } else { Row 'exit code' $codeTxt Green }
    $ver = $lines -match 'this version: ' | Select-Object -First 1
    if ($ver) { Row 'build' (($ver -replace '^.*this version: ', '').Trim()) }
    $card = $lines -match 'PC renderer: the card: ' | Select-Object -First 1
    if ($card) { Row 'card' (Cut (($card -replace '^.*PC renderer: the card: ', '').Trim()) 120) }
    if ($ended) { Row 'how it ended' (Cut (($ended -replace '^\S+\s+\S+\s+\S+\s+', '').Trim()) 120) }
    elseif ($Kind -eq 'play') { Row 'how it ended' 'the log has no end line (the program was ended from outside or broke)' Yellow }

    # device loss
    $gone = @($lines -match 'device is gone|device removed|DEVICE_REMOVED|DEVICE_HUNG|stood still')
    if ($gone) { $bad += 'the card''s device was lost'; Row 'device' ('LOST: ' + (Cut (($gone[0] -replace '^\S+\s+\S+\s+\S+\s+', '').Trim()) 140)) Red }
    $marker = Join-Path $LogDir 'gpu-lost.marker'; $note = Join-Path $LogDir 'safe-start.note'
    if ((Test-Path -LiteralPath $marker) -and (Get-Item -LiteralPath $marker).LastWriteTime -ge $since.AddSeconds(-5)) {
        if (-not $gone) { $bad += 'gpu-lost.marker written by this run' }
        Row 'gpu-lost.marker' (First $marker) Red
    }
    if ((Test-Path -LiteralPath $note) -and (Get-Item -LiteralPath $note).LastWriteTime -ge $since.AddSeconds(-5)) {
        $bad += 'safe-start.note written by this run'
        Row 'safe-start.note' ((Get-Content -LiteralPath $note -ErrorAction SilentlyContinue) -join ', ') Red
    } elseif (Test-Path -LiteralPath $note) { Row 'safe-start.note' ('still there from an older run: ' + ((Get-Content -LiteralPath $note -ErrorAction SilentlyContinue) -join ', ')) Yellow }
    $panic = @($lines -match 'panicked at')
    if ($panic) { $bad += 'a panic'; Row 'panic' (Cut (($panic[0] -replace '^\S+\s+\S+\s+\S+\s+', '').Trim()) 140) Red }

    # Windows' own records of this program since the start
    $evs = @()
    try { $evs = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = $since.AddSeconds(-5); Id = 1000, 1002 } -ErrorAction Stop | Where-Object { $_.Message -match 'csr\.exe' }) } catch { }
    foreach ($e in $evs) {
        $m = [string]$e.Message
        $mod = ''; $exc = ''; $off = ''
        if ($m -match 'Faulting module name: ([^,\r\n]+)') { $mod = $Matches[1].Trim() }
        if ($m -match 'Exception code: (0x[0-9a-fA-F]+)') { $exc = $Matches[1] }
        if ($m -match 'Fault offset: (0x[0-9a-fA-F]+)') { $off = $Matches[1] }
        $what = if ($e.Id -eq 1002) { 'Application Hang' } else { 'Application Error' }
        $txt = if ($mod) { '{0:HH:mm:ss}  module {1}, exception {2}, offset {3}' -f $e.TimeCreated, $mod, $exc, $off } else { '{0:HH:mm:ss}  {1}' -f $e.TimeCreated, (Cut (($m -split "`r?`n")[0]) 120) }
        Row $what $txt Red
        $bad += "Windows recorded an $what"
    }
    if (-not $evs) { Row 'Windows records' 'no Application Error or Hang for csr.exe since the start' Green }
    $sys = @()
    foreach ($q in @(@{ LogName = 'System'; ProviderName = 'Display'; Id = 4101 }, @{ LogName = 'System'; ProviderName = 'nvlddmkm' }, @{ LogName = 'System'; ProviderName = 'amdkmdag' })) {
        $q.StartTime = $since.AddSeconds(-5)
        try { $sys += @(Get-WinEvent -FilterHashtable $q -ErrorAction Stop | Where-Object { $_.Level -le 3 }) } catch { }
    }
    foreach ($e in ($sys | Sort-Object TimeCreated | Select-Object -First 5)) { Row "driver ($($e.ProviderName))" ('{0:HH:mm:ss}  {1}' -f $e.TimeCreated, (Cut (([string]$e.Message -split "`r?`n")[0]) 120)) Red; $bad += 'the display driver recorded a problem' }
    $title = TitleDir
    if ($title) {
        $dumps = @(Get-ChildItem -LiteralPath $title -Filter 'crash-*.dmp' -File -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -ge $since })
        foreach ($d in $dumps) { Row 'crash dump' ('{0} ({1})' -f $d.FullName, (Size $d.Length)) Red; $bad += 'a crash dump was written' }
        $cl = Join-Path $title 'crashes.log'
        if ($dumps -and (Test-Path -LiteralPath $cl)) { foreach ($l in (Get-Content -LiteralPath $cl -Tail 4)) { W "      $(Cut $l 130)" DarkGray } }
    }

    # what the run did (from the log's 5 s lines)
    if ($Kind -eq 'play' -and $lines) {
        $fps = @(); $gfps = @(); $long = 0; $vram = 0
        foreach ($l in ($lines -match 'render::frames: [\d.]+ fps')) {
            if ($l -match ': ([\d.]+) fps, ') { $fps += [double]$Matches[1] }
            if ($l -match '(\d+) fps with generated ones') { $gfps += [double]$Matches[1] }
            if ($l -match ', (\d+) long;') { $long += [int]$Matches[1] }
            if ($l -match '; (\d+) of (\d+) MiB on the card') { if ([int]$Matches[1] -gt $vram) { $vram = [int]$Matches[1]; $vcap = [int]$Matches[2] } }
        }
        if ($fps.Count -ge 3) {
            $s = $fps | Sort-Object; $med = $s[[int][math]::Floor($s.Count / 2)]; $low = $s[[int][math]::Floor(($s.Count - 1) * 0.05)]
            $t = '{0:N1} median, {1:N1} low (5 %), {2:N1} best, over {3} five-second lines (menus and loading included); {4} long frames' -f $med, $low, $s[-1], $s.Count, $long
            Row 'fps' $t
            if ($gfps.Count -ge 3) { $g = $gfps | Sort-Object; Row 'with generated' ('{0:N0} median shown a second' -f $g[[int][math]::Floor($g.Count / 2)]) }
            if ($vram) { Row 'card memory' ('{0} of {1} MiB at most' -f $vram, $vcap) }
        }
        $fg = @($lines -match 'FGASSOC_SUMMARY')
        if ($fg) {
            $gen = 0; $drop = 0; $real = 0; $nopass = 0
            foreach ($l in $fg) {
                if ($l -match '\sgenerated=(\d+)') { $gen += [long]$Matches[1] }
                if ($l -match 'dropped_generated=(\d+)') { $drop += [long]$Matches[1] }
                if ($l -match 'real=(\d+)') { $real += [long]$Matches[1] }
                if ($l -match 'no_pass=(\d+)') { $nopass += [long]$Matches[1] }
            }
            $c = 'Gray'; if ($drop) { $c = 'Yellow'; $notes += "$drop generated frames dropped" }
            Row 'frame generation' ('{0} real, {1} generated, {2} generated dropped, {3} without a pass (FGASSOC_SUMMARY, {4} lines)' -f $real, $gen, $drop, $nopass, $fg.Count) $c
        }
        $sum = $lines -match 'PC renderer: \d+ frames, \d+ s;' | Select-Object -Last 1
        if ($sum -and $sum -match '(\d+) frames, (\d+) s;') { Row 'frames' ('{0} in {1} s ({2:N1} a second on average)' -f $Matches[1], $Matches[2], ([double]$Matches[1] / [math]::Max(1, [double]$Matches[2]))) }
    }
    if ($Kind -eq 'prepare' -and $lines) {
        $p = $lines -match 'compiling before play: ' | Select-Object -Last 1
        if ($p) { Row 'last progress' (Cut (($p -replace '^.*compiling before play: ', '').Trim()) 140) }
        $nd = $lines -match 'not every pipeline is compiled|every pipeline is compiled and there is nothing else to do' | Select-Object -Last 1
        if ($nd) { Row 'end' (Cut (($nd -replace '^.*PC renderer: ', '').Trim()) 140) } else { $bad += 'the compile log has no end line' }
        if (-not ($lines -match 'every pipeline is compiled and there is nothing else to do')) { $bad += 'not every pipeline was compiled' }
    }

    $errs = @($lines -match '^\S+\s+ERROR\s')
    $wrn = @($lines -match '^\S+\s+WARN\s')
    Row 'log lines' ('{0} lines, {1} warnings, {2} errors' -f $lines.Count, $wrn.Count, $errs.Count) $(if ($errs) { 'Yellow' } else { 'Gray' })
    if ($errs) {
        W '    last ERROR lines (times in UTC, as the log has them):' Yellow
        foreach ($l in ($errs | Select-Object -Last 8)) { W ('      ' + (Cut (($l -replace '^(\S+)T(\S+?)\.\d+Z\s+ERROR\s+', '$2 ')) 150)) Yellow }
    }

    # keep this run's log (the next start writes the same file anew)
    $kept = ''
    if (-not $NoCopy -and $Log -and (Test-Path -LiteralPath $Log)) {
        $sd = Join-Path $LogDir 'sessions'
        New-Item -ItemType Directory -Force -Path $sd | Out-Null
        $tag = ''; if ($Variant -and $Variant -ne 'normal') { $tag = "-$Variant" }
        $pre = if ($Kind -eq 'play') { 'csr' } else { 'prepare' }
        $kept = Join-Path $sd ('{0}-{1:yyyyMMdd-HHmm}{2}.log' -f $pre, $since, $tag)
        try { Copy-Item -LiteralPath $Log -Destination $kept -Force -ErrorAction Stop } catch { $kept = '' }
        foreach ($pfx in 'csr', 'prepare') {
            Get-ChildItem -LiteralPath $sd -Filter "$pfx-*.log" -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -Skip $Keep | Remove-Item -Force -ErrorAction SilentlyContinue
        }
    }
    Head 'Where things are'
    Row 'log' $Log
    if ($kept) { Row 'kept as' "$kept   (the newest $Keep runs are kept)" }
    Row 'logs folder' $LogDir
    if ($title) { Row 'saves' (Join-Path $title 'saves') }
    Row 'save backups' $BackupDir
    Write-Host ''
    if ($bad) { W ('  SOMETHING WENT WRONG: ' + (($bad | Select-Object -Unique) -join '; ')) Red; W '  The TOOLS script makes a log zip of all of it (log zip).' Red }
    else { W '  All went well.' Green }
    foreach ($n in ($notes | Select-Object -Unique)) { W "  note: $n" Yellow }
    Rule '='
    # one line per run
    $hl = '{0:yyyy-MM-dd HH:mm}  {1,-7}  {2,-8}  {3,9}  exit {4,-11}  {5}  {6}' -f $since, $Kind, $Variant, ('{0}h{1:00}m' -f [math]::Floor($dur.TotalHours), $dur.Minutes), $ExitCode, $(if ($bad) { 'PROBLEM: ' + (($bad | Select-Object -Unique) -join '; ') } else { 'ok' }), $(if ($ver) { ($ver -replace '^.*this version: ', '').Trim() } else { '' })
    Add-Content -LiteralPath (Join-Path $Root 'play-history.log') -Value $hl -Encoding ascii -ErrorAction SilentlyContinue
    if ($bad) { return 1 }; return 0
}

# ---------------------------------------------------------------------------------------------------------------- tail
function Do-Tail {
    $p = $Log; if (-not $p) { $p = Join-Path $LogDir 'csr.log' }
    W "  following $p   (q or Esc ends; this window only, nothing opens)" White
    if ($Filter -eq 'problems') { W '  only WARN and ERROR lines' White }
    $pos = -1; $rest = ''
    while ($true) {
        $stop = $false
        try { if ([Console]::KeyAvailable) { $k = [Console]::ReadKey($true); if ($k.Key -eq 'Q' -or $k.Key -eq 'Escape') { $stop = $true } } } catch { }
        if ($stop) { break }
        if (Test-Path -LiteralPath $p) {
            try {
                $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite')
                try {
                    $len = $fs.Length
                    if ($pos -lt 0) { $pos = [math]::Max(0, $len - 12000) }
                    if ($len -lt $pos) { W '  --- the log began anew (a new start) ---' Cyan; $pos = 0; $rest = '' }
                    if ($len -gt $pos) {
                        [void]$fs.Seek($pos, 'Begin')
                        $buf = New-Object byte[] ($len - $pos)
                        $n = $fs.Read($buf, 0, $buf.Length); $pos += $n
                        $text = $rest + [Text.Encoding]::UTF8.GetString($buf, 0, $n)
                        $parts = $text -split "`n"
                        $rest = $parts[-1]
                        $full = @(); if ($parts.Count -gt 1) { $full = $parts[0..($parts.Count - 2)] }
                        foreach ($l in $full) {
                            $l = (Clean $l).TrimEnd()
                            if (-not $l) { continue }
                            $isErr = $l -match '^\S+\s+ERROR\s'; $isWarn = $l -match '^\S+\s+WARN\s'
                            if ($Filter -eq 'problems' -and -not ($isErr -or $isWarn)) { continue }
                            $c = if ($isErr) { 'Red' } elseif ($isWarn) { 'Yellow' } else { 'Gray' }
                            W ($l -replace '^(\S+)T(\S+?)\.\d+Z\s+', '$2 ') $c
                        }
                    }
                } finally { $fs.Close() }
            } catch { }
        }
        Start-Sleep -Milliseconds 500
    }
    return 0
}

# ---------------------------------------------------------------------------------------------------------------- zip
function Do-Zip {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $tmp = Join-Path $env:TEMP "csr-logzip-$stamp"
    $zd = Join-Path $Root 'log-zips'
    New-Item -ItemType Directory -Force -Path $tmp, $zd, "$tmp\logs", "$tmp\logs\sessions", "$tmp\data", "$tmp\bin" | Out-Null
    # the newest four logs, every note and marker
    $pick = @(Get-ChildItem -LiteralPath $LogDir -File -Filter *.log -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 4) +
            @(Get-ChildItem -LiteralPath $LogDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.marker', '.note', '.txt' })
    foreach ($f in $pick) { try { Copy-Item -LiteralPath $f.FullName "$tmp\logs" -ErrorAction Stop } catch { } }
    Get-ChildItem -LiteralPath (Join-Path $LogDir 'sessions') -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 3 | Copy-Item -Destination "$tmp\logs\sessions" -ErrorAction SilentlyContinue
    $title = TitleDir
    if ($title) {
        Get-ChildItem -LiteralPath $title -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.ini', '.log' } | Copy-Item -Destination "$tmp\data" -ErrorAction SilentlyContinue
        $dump = Get-ChildItem -LiteralPath $title -Filter 'crash-*.dmp' -File -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -gt (Get-Date).AddDays(-3) -and $_.Length -lt 150MB } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($dump) { Copy-Item -LiteralPath $dump.FullName "$tmp\data" }
    }
    foreach ($f in 'render.pack.key', 'render.pack.from', 'render.pack.missing.txt', 'prepared.id', 'bindings.ini') { $p = Join-Path $Bin $f; if (Test-Path -LiteralPath $p) { Copy-Item -LiteralPath $p "$tmp\bin" } }
    $hist = Join-Path $Root 'play-history.log'; if (Test-Path -LiteralPath $hist) { Copy-Item -LiteralPath $hist $tmp }
    # build and PC facts, as the header shows them (no colours)
    $facts = @("made $(Get-Date -Format o)", "build folder $Bin")
    foreach ($f in ($KeyFiles + @('csr-native.exe', 'csr-starter.exe'))) { $p = Join-Path $Bin $f; if (Test-Path -LiteralPath $p) { $i = Get-Item -LiteralPath $p; $facts += ('{0}  {1}  {2}  {3:yyyy-MM-dd HH:mm}  {4}' -f $f, (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash, $i.Length, $i.LastWriteTime, $i.VersionInfo.FileVersion) } }
    foreach ($d in 'fsr', 'xess', 'D3D12') { Get-ChildItem -LiteralPath (Join-Path $Bin $d) -Filter *.dll -File -ErrorAction SilentlyContinue | ForEach-Object { $facts += ('{0}\{1}  {2}' -f $d, $_.Name, $_.VersionInfo.FileVersion) } }
    foreach ($c in (Cards)) { $facts += ('card {0}  {1}  driver {2} ({3})  {4}  VEN_{5} DEV_{6}' -f $c.Name, $(if ($c.Mem) { Size $c.Mem } else { '' }), $c.Driver, $c.Date, $c.Arch, $c.Ven, $c.Dev) }
    try { $os = Get-CimInstance Win32_OperatingSystem; $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1; $facts += "windows $($os.Caption) build $($os.BuildNumber)"; $facts += "cpu $(([string]$cpu.Name).Trim()) $($cpu.NumberOfLogicalProcessors) threads" } catch { }
    Set-Content -LiteralPath "$tmp\facts.txt" -Value $facts -Encoding ascii
    $zip = Join-Path $zd "csr-logs-$stamp.zip"
    try { Compress-Archive -Path "$tmp\*" -DestinationPath $zip -CompressionLevel Optimal -ErrorAction Stop } catch { Fail "zip failed: $($_.Exception.Message)"; Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue; return 1 }
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    Get-ChildItem -LiteralPath $zd -Filter 'csr-logs-*.zip' -File | Sort-Object Name -Descending | Select-Object -Skip $Keep | Remove-Item -Force -ErrorAction SilentlyContinue
    Ok ('log zip: {0} ({1})' -f $zip, (Size (Get-Item -LiteralPath $zip).Length))
    Info 'it holds the newest logs, settings, build facts and the newest crash dump (if from the last 3 days), no saves.'
    Info 'logs name folders on this PC (your Windows user name among them): look before you share it.'
    return 0
}

# ---------------------------------------------------------------------------------------------------------------- restore
function Do-Restore {
    if (Running @('csr')) { Fail 'the game is running: close it first'; return 1 }
    $list = @(Get-ChildItem -LiteralPath $BackupDir -Directory -ErrorAction SilentlyContinue | Where-Object { @(Get-ChildItem -LiteralPath (Join-Path $_.FullName 'saves') -Force -ErrorAction SilentlyContinue).Count -gt 0 } | Sort-Object LastWriteTime -Descending)
    if (-not $list) { Info "no save backup in $BackupDir"; return 0 }
    Head "Save backups in $BackupDir (newest first)"
    for ($i = 0; $i -lt $list.Count; $i++) {
        $f = FolderFacts (Join-Path $list[$i].FullName 'saves')
        $why = (Get-Content -LiteralPath (Join-Path $list[$i].FullName 'from.txt') -ErrorAction SilentlyContinue | Where-Object { $_ -like 'taken *' } | Select-Object -First 1)
        if (-not $why) { $why = 'from.txt missing (made by hand or by an older script)' }
        W ('    {0,2}  {1,-44} {2,4} files {3,9}   {4}' -f ($i + 1), $list[$i].Name, $f.Count, (Size $f.Bytes), $why)
    }
    Write-Host ''
    $pick = Read-Host '  Number to put back (Enter = none)'
    if (-not $pick) { Info 'nothing changed'; return 0 }
    $n = 0; if (-not [int]::TryParse($pick, [ref]$n) -or $n -lt 1 -or $n -gt $list.Count) { Fail "no backup number $pick"; return 1 }
    $src = $list[$n - 1].FullName
    $title = TitleDir
    if (-not $title) {
        $from = (Get-Content -LiteralPath (Join-Path $src 'from.txt') -ErrorAction SilentlyContinue | Where-Object { $_ -like 'from *' } | Select-Object -First 1)
        if ($from) { $title = $from.Substring(5).Trim() } else { Fail "no saves folder in $DataDir to put it in"; return 1 }
        New-Item -ItemType Directory -Force -Path $title | Out-Null
    }
    W "  This puts $src\saves over $title\saves (and storage). The saves there now are backed up first." Yellow
    $yes = Read-Host '  Type YES to go on'
    if ($yes -cne 'YES') { Info 'nothing changed'; return 0 }
    if (@(Do-Backup 'before-restore')[-1] -ne 0) { Fail 'the backup of the saves there now failed: nothing changed'; return 1 }
    try {
        foreach ($d in 'saves', 'storage') {
            $s = Join-Path $src $d
            if (-not (Test-Path -LiteralPath $s)) { continue }
            $t = Join-Path $title $d
            if (Test-Path -LiteralPath $t) { Remove-Item -LiteralPath $t -Recurse -Force -ErrorAction Stop }
            Copy-Item -LiteralPath $s -Destination $title -Recurse -Force -ErrorAction Stop
        }
    } catch { Fail "restore failed: $($_.Exception.Message) (the backup taken just now has what was there)"; return 1 }
    $a = FolderFacts (Join-Path $src 'saves'); $b = FolderFacts (Join-Path $title 'saves')
    if ($a.Count -ne $b.Count -or $a.Bytes -ne $b.Bytes) { Fail 'the saves put back are not whole (counts differ)'; return 1 }
    Ok ('saves put back: {0} files, {1}' -f $b.Count, (Size $b.Bytes))
    $ini = @(Get-ChildItem -LiteralPath $src -File -Filter *.ini | Where-Object { $_.Name -ne 'bin-bindings.ini' })
    if ($ini) {
        $s = Read-Host ('  Also put its settings back ({0})? y/N' -f (($ini | ForEach-Object { $_.Name }) -join ', '))
        if ($s -eq 'y' -or $s -eq 'Y') { $ini | Copy-Item -Destination $title -Force; Ok 'settings put back' } else { Info 'settings left as they are' }
    }
    return 0
}

# ---------------------------------------------------------------------------------------------------------------- main
try {
    $rc = 0
    switch ($Step) {
        'check' { $rc = @(Do-Check)[-1] }
        'backup' { $rc = @(Do-Backup $Mode)[-1] }
        'report' { $rc = @(Do-Report)[-1] }
        'tail' { $rc = @(Do-Tail)[-1] }
        'zip' { $rc = @(Do-Zip)[-1] }
        'restore' { $rc = @(Do-Restore)[-1] }
        'history' {
            $h = Join-Path $Root 'play-history.log'
            if (Test-Path -LiteralPath $h) { Get-Content -LiteralPath $h -Tail 25 | ForEach-Object { W "  $_" } } else { Info 'no runs written yet (play-history.log)' }
        }
    }
    exit ([int]$rc)
} catch {
    Write-Host "  csr: the helper script failed: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" -ForegroundColor Red
    exit 2
}
