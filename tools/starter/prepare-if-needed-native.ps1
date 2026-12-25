# prepare-if-needed-native.ps1 - the native renderer's "no compile hitches" step, run before every play.
#
# Same rule as the classic renderer's prepare-if-needed.ps1: nothing new (build, pack, driver, switches) is played before
# its pipelines are compiled. Two parts:
#   1. csr-starter status / prepare: the PC program and render.pack for this game build and this card kind
#      (render.pack.from is the pack key: <exe BLAKE3> <card kind> <step version> <bytes>).
#   2. The native program's own compile-only mode (HUSTLER_PC_RENDER_COMPILE=<threads>; 1 = all threads but two): it
#      compiles every pipeline it knows of into the cache and ends, the title does not run.
# The prepared state is remembered in <Native>\prepared-native.id: SHA-256 of csr_native.dll, csr.exe and
# D3D12\D3D12Core.dll, the pack key (render.pack.key where our translator made the pack, else render.pack.from), the graphics driver's version, the cache folder, the size class of this PC's own
# pipeline list (it grows after a first session), and a hash of every HUSTLER_* / LARP_* switch of the play (an old HUSTLER_* name counts as its
# HUSTLER_* one, which wins where both are set, as in the program) except the
# runtime-only ones below. When any of these changes, the compile runs again.
#
# Exit: 0 prepared (or nothing to do), 1 the compile did not finish (do not play: it would hitch), 2 usage/setup error,
# 4 the game is running (two processes would fight over the cache's files).
param(
    [Parameter(Mandatory = $true)][string]$Native,
    [Parameter(Mandatory = $true)][string]$Game,
    [Parameter(Mandatory = $true)][string]$LogDir,
    [string]$Cache = $(if ($env:HUSTLER_CACHE_DIR) { $env:HUSTLER_CACHE_DIR } else { $env:HUSTLER_CACHE_DIR }),
    [string]$Starter = '',
    [string]$Threads = '1',
    # Our translator's pack maker (csr-pack.exe beside the starter): the card kind it makes the pack for (nvidia-32,
    # amd-64-rdna2, amd-64-rdna3, amd-64-rdna4, amd-32-<arch>). NVIDIA's is known from the starter; AMD's must be named.
    [string]$PackCard = $env:CSR_PACK_CARD,
    [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
function Say($t) { Write-Host "csr native: $t" }

if (-not (Test-Path -LiteralPath $Native -PathType Container)) { Say "no folder $Native"; exit 2 }
if (-not (Test-Path -LiteralPath $LogDir)) { New-Item -ItemType Directory -Force $LogDir | Out-Null }
if (-not $Starter) {
    $Starter = @((Join-Path $Native 'csr-starter.exe'), (Join-Path $PSScriptRoot 'csr-starter.exe')) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}
if (-not $Starter -or -not (Test-Path -LiteralPath $Starter)) { Say 'csr-starter.exe not found'; exit 2 }
$program = Join-Path $Native 'csr.exe'
if (Get-Process -Name csr, csr-native -ErrorAction SilentlyContinue) { Say 'the game is running: close it first'; exit 4 }

# Native programs' stderr through PowerShell 5 turns into errors: run them with 'Continue'.
function Run([string]$exe, [string[]]$a) {
    $eap = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $o = & $exe @a 2>&1 | ForEach-Object { "$_" }; $rc = $LASTEXITCODE
    $ErrorActionPreference = $eap
    return @{ rc = $rc; out = @($o) }
}

# --- 1. the PC program and the pack ---
$st = Run $Starter @('status', '--game', $Game, '--native', $Native)
if ($st.rc -eq 2) { Say "csr-starter: $($st.out -join ' ')"; exit 2 }
if ($st.rc -ne 0) {
    if ($CheckOnly) { Say 'not prepared: the PC program or render.pack is missing or for another build/card'; exit 1 }
    Say 'making the PC program and render.pack (once per game build and card kind; resumable)'
    $eap = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & $Starter prepare --game $Game --native $Native 2>&1 | ForEach-Object { Write-Host "  $_" }
    $rc = $LASTEXITCODE; $ErrorActionPreference = $eap
    if ($rc -ne 0) { Say "csr-starter prepare failed (exit $rc): the game is NOT started"; exit 1 }
    $st = Run $Starter @('status', '--game', $Game, '--native', $Native)
    if ($st.rc -ne 0) { Say "still not ready after prepare: $($st.out -join '; ')"; exit 1 }
}
$kind = ($st.out | Where-Object { $_ -like 'kind=*' } | Select-Object -First 1) -replace '^kind=', ''

# --- 1b. the pack of our translator (csr-pack.exe, when it is there): render.pack.key says what it was made with (the
# translator, its switches, the card); a pack whose key differs from the one a pack made now would have is made again.
$packer = @((Join-Path $Native 'csr-pack.exe'), (Join-Path $PSScriptRoot 'csr-pack.exe')) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
$keyFile = Join-Path $Native 'render.pack.key'
if ($packer) {
    if (-not $PackCard) { if ($kind -eq 'nvidia-32') { $PackCard = 'nvidia-32' } else { Say "csr-pack needs the card kind: -PackCard amd-64-rdna2 | amd-64-rdna3 | amd-64-rdna4 | amd-32-<arch> (this card: $kind)"; exit 2 } }
    $k = Run $packer @('--key', '--card', $PackCard)
    if ($k.rc -ne 0) { Say "csr-pack --key: $($k.out -join ' ')"; exit 2 }
    $want = ($k.out -join "`n").Trim()
    $have = if (Test-Path -LiteralPath $keyFile) { (Get-Content -LiteralPath $keyFile -Raw).Trim() } else { '' }
    if ($have -ne $want) {
        if ($CheckOnly) { Say 'not prepared: render.pack was made with another translator, switches or card (render.pack.key)'; exit 1 }
        Say "making render.pack with our translator for $PackCard (its key changed)"
        $eap = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        & $packer $Game (Join-Path $Native 'render.pack') --card $PackCard --threads $Threads 2>&1 | ForEach-Object { Write-Host "  $_" }
        $rc = $LASTEXITCODE; $ErrorActionPreference = $eap
        $have = if (Test-Path -LiteralPath $keyFile) { (Get-Content -LiteralPath $keyFile -Raw).Trim() } else { '' }
        if ($rc -ne 0 -or $have -ne $want) { Say "csr-pack failed (exit $rc): the game is NOT started"; exit 1 }
    }
}

# --- 2. the key of what the pipelines are compiled for ---
function Sha([string]$p) { if (Test-Path -LiteralPath $p) { (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash } else { 'none' } }
$packKey = ''; $note = Join-Path $Native 'render.pack.from'
if ($packer -and (Test-Path -LiteralPath $keyFile)) { $packKey = "csr-pack $((Get-Content -LiteralPath $keyFile -Raw).Trim())" }
elseif (Test-Path -LiteralPath $note) { $packKey = (Get-Content -LiteralPath $note -Raw).Trim() } else { $packKey = "by-hand $((Get-Item -LiteralPath (Join-Path $Native 'render.pack')).Length)" }
$driver = ''
try { $driver = (@(Get-CimInstance Win32_VideoController -ErrorAction Stop | Where-Object { $_.PNPDeviceID -match 'VEN_(1002|10DE)' } | ForEach-Object { "$($_.PNPDeviceID -replace '\\.*$','') $($_.DriverVersion)" }) | Sort-Object) -join ';' } catch { $driver = 'unknown' }
# This PC's own pipeline list grows after the first session: a new 512 KiB class compiles again.
$listClass = 'nolist'
if ($Cache) { $own = Join-Path $Cache 'pipelines\pc\created.bin'; if (Test-Path -LiteralPath $own) { $listClass = [string][math]::Floor((Get-Item -LiteralPath $own).Length / 524288) } }
# Switches that never change a pipeline (logs, scenes, the compile/prepare steps themselves, folders already keyed above).
$ignore = @('HUSTLER_LOG_FILE', 'HUSTLER_PC_RENDER_COMPILE', 'HUSTLER_PC_RENDER_PREPARE', 'HUSTLER_SCENE', 'HUSTLER_SCENE_END', 'HUSTLER_SCENE_SHOTS',
            'HUSTLER_GAME_DIR', 'HUSTLER_HOME', 'HUSTLER_DATA_DIR', 'HUSTLER_CACHE_DIR', 'HUSTLER_D3D12_DRED',
            'HUSTLER_GPU_TESTS', 'LARP_FRAME_TIMES', 'LARP_INPUT_SCRIPT', 'LARP_INPUT_ANCHOR_QPC', 'LARP_INPUT_SCRIPT_BEFORE', 'LARP_CARD_TIMES', 'LARP_PREPARE_IGNORE')
if ($env:LARP_PREPARE_IGNORE) { $ignore += ($env:LARP_PREPARE_IGNORE -split '\s+' | Where-Object { $_ -like 'LARP_*' -or $_ -like 'HUSTLER_*' -or $_ -like 'HUSTLER_*' } | ForEach-Object { $_ -replace '^HUSTLER_', 'HUSTLER_' }) }
$switches = @{}
foreach ($v in @(Get-ChildItem env: | Where-Object { $_.Name -like 'HUSTLER_*' }) + @(Get-ChildItem env: | Where-Object { $_.Name -like 'HUSTLER_*' -or $_.Name -like 'LARP_*' })) {
    $switches[($v.Name -replace '^HUSTLER_', 'HUSTLER_')] = $v.Value
}
$vars = $switches.GetEnumerator() | Where-Object { $_.Name -notin $ignore } | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }
$parts = @(
    "dll $(Sha (Join-Path $Native 'csr_native.dll'))", "program $(Sha $program)", "d3d12core $(Sha (Join-Path $Native 'D3D12\D3D12Core.dll'))",
    "pack $packKey", "kind $kind", "driver $driver", "cache $Cache", "list $listClass"
) + $vars
$sha = [Security.Cryptography.SHA256]::Create()
$id = [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes(($parts -join "`n")))).Replace('-', '')
# What was hashed, for when a compile runs unexpectedly (local file only: it holds paths).
Set-Content -LiteralPath (Join-Path $LogDir 'prepare-native-key-last.txt') -Encoding utf8 -Value (@("id $id") + $parts) -ErrorAction SilentlyContinue
$idFile = Join-Path $Native 'prepared-native.id'
if ((Test-Path -LiteralPath $idFile) -and ((Get-Content -LiteralPath $idFile -Raw).Trim() -eq $id)) { Say 'every known pipeline is already compiled for this build, pack, driver and these switches.'; exit 0 }
if ($CheckOnly) { Say 'not prepared: the pipelines are not compiled for this build, pack, driver or these switches'; exit 1 }

# --- 3. compile only, then end ---
Say 'COMPILING SHADERS before play (new build, pack, driver or switches): the game never stops to compile in play.'
Say '            the first time takes a while; later only what is new. The title does not run.'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$log = Join-Path $LogDir "session-$stamp-prepare-native.log"
$saved = @{}; foreach ($n in 'HUSTLER_PC_RENDER_COMPILE', 'HUSTLER_LOG_FILE') { $saved[$n] = [Environment]::GetEnvironmentVariable($n) }
$env:HUSTLER_PC_RENDER_COMPILE = $Threads; $env:HUSTLER_LOG_FILE = $log
try {
    # (The program must start from its own path: Windows keeps half of the compiled work for that path alone.)
    $p = Start-Process -FilePath $program -WorkingDirectory $Native -PassThru -Wait -WindowStyle Hidden
    $code = $p.ExitCode
} finally { foreach ($n in $saved.Keys) { [Environment]::SetEnvironmentVariable($n, $saved[$n]) } }

$text = Get-Content -LiteralPath $log -Raw -ErrorAction SilentlyContinue
if ($text) { $text = $text -replace ([string][char]27 + '\[[0-9;]*m'), '' }
if ($text -match 'every pipeline is compiled and there is nothing else to do') {
    Set-Content -LiteralPath $idFile -Value $id -Encoding ascii
    Say 'shaders compiled. Starting the game.'; exit 0
}
# Without any list yet (a first start on this PC) the program compiles the compute pipelines only, which need none, and
# never says that nothing is missing; what draws is compiled in the first session and listed for the next prepare
# (the list class in the key changes then). That is the best that can be done before a first session.
if ($text -match 'no list of the engine.s pipelines is there yet' -and $text -match 'not every pipeline is compiled' -and $text -notmatch 'cannot be written') {
    Set-Content -LiteralPath $idFile -Value $id -Encoding ascii
    Say 'first start: the compute shaders are compiled; the rest is listed in the first session and compiled at the next start.'; exit 0
}
Say "SHADER COMPILE DID NOT FINISH (exit code $code). Log: $log"
Say 'the game is NOT started: playing now would stop to compile shaders.'
exit 1
