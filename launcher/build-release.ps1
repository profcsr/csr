# Release build of csr.exe with this PC's build paths removed from the binary.
#
# Paths are read from the environment at build time and passed to rustc as
# --remap-path-prefix, so the exe holds "cargo/...", "rustup/..." and
# "csr/..." instead of folders on the build machine. Nothing personal is
# stored in the repository. See BUILDING.md.

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }

# CARGO_ENCODED_RUSTFLAGS separates flags with 0x1F, so paths with spaces work.
# It replaces the rustflags in .cargo/config.toml, so the linker flag is repeated.
$flags = @(
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustupHome=rustup",
    "--remap-path-prefix=$here=csr",
    '-C', 'link-arg=/PDBALTPATH:%_PDB%',
    # The C runtime linked in: no Visual C++ redistributable needed.
    '-C', 'target-feature=+crt-static'
)
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1F

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
$cargo = if ($cargo) { $cargo.Source } else { Join-Path $cargoHome 'bin\cargo.exe' }
Push-Location $here
try {
    & $cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

# Check the result for this PC's names and paths.
$exe = Join-Path $here 'target\release\csr.exe'
$bytes = [IO.File]::ReadAllBytes($exe)
$text = [Text.Encoding]::ASCII.GetString($bytes) + [Text.Encoding]::Unicode.GetString($bytes)
$leak = $false
foreach ($s in @($env:USERNAME, $env:USERPROFILE, $env:COMPUTERNAME, $here)) {
    if ($s -and $s.Length -ge 3 -and $text.IndexOf($s, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $leak = $true }
}
# Linked with the C runtime inside: no vcruntime140*.dll import.
# (The import table names it in capitals; csr's own list of runtimes in lower case.)
if ($text.IndexOf('VCRUNTIME140', [StringComparison]::Ordinal) -ge 0) {
    Write-Warning 'csr.exe still imports the Visual C++ runtime (vcruntime140.dll).'
    exit 1
}
if ($leak) {
    Write-Warning 'csr.exe still contains a local name or path. Do not publish it.'
    exit 1
}
Write-Host "Built $exe ($([math]::Round($bytes.Length / 1MB, 1)) MB). No local names or paths found."
