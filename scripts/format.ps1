$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

if (!(Test-Path Cargo.toml) -or !(Test-Path rust-format.yml) -or !(Test-Path rust-format-auto.yml) -or !(Test-Path crates -PathType Container)) {
    throw "Cargo.toml, rust-format.yml, rust-format-auto.yml ou crates/ introuvable."
}

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME ".cargo" }
$env:Path = "$(Join-Path $cargoHome 'bin');$env:Path"

function Invoke-Checked {
    & $args[0] $args[1..($args.Count - 1)]
    if ($LASTEXITCODE -ne 0) { throw "Échec de $($args[0]) : $LASTEXITCODE" }
}

if (!(Get-Command rustup -ErrorAction SilentlyContinue)) {
    if (!(Get-Command winget -ErrorAction SilentlyContinue)) {
        throw "Installe winget ou rustup avant de relancer le script."
    }
    Invoke-Checked winget install --id Rustlang.Rustup --exact --source winget
    $env:Path = "$(Join-Path $cargoHome 'bin');$env:Path"
}

$toolchains = & rustup toolchain list
if ($LASTEXITCODE -ne 0) { throw "Impossible de lister les toolchains." }
if (-not ($toolchains -match '^nightly(-|\s|$)')) {
    Invoke-Checked rustup toolchain install nightly --profile minimal
}

Invoke-Checked rustup component add rustfmt --toolchain nightly

if (!(Get-Command ast-grep -ErrorAction SilentlyContinue)) {
    Invoke-Checked cargo +nightly install ast-grep --locked --root $cargoHome
}

# rustfmt sur chaque fichier : cargo fmt ignore ceux absents de l'arbre de modules.
$files = Get-ChildItem crates -Recurse -Filter *.rs | Where-Object { $_.FullName -notmatch '[\\/]target[\\/]' } | ForEach-Object { $_.FullName }
Invoke-Checked rustfmt +nightly @files

# Plusieurs passes : les littéraux imbriqués ne sont modifiés qu'une fois le parent traité.
do {
    $out = & ast-grep scan --rule rust-format-auto.yml -U crates/ 2>&1
    if ($LASTEXITCODE -ne 0) { throw "Échec de ast-grep : $LASTEXITCODE" }
} while ($out -match '^Applied')

Invoke-Checked ast-grep scan --rule rust-format.yml --interactive crates/