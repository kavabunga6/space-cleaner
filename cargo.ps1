param([Parameter(ValueFromRemainingArguments = $true)][string[]]$CargoArgs)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath "$PSScriptRoot\.tools\cargo\bin\cargo.exe") {
    $env:RUSTUP_HOME = "$PSScriptRoot\.tools\rustup"
    $env:CARGO_HOME = "$PSScriptRoot\.tools\cargo"
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
Push-Location $PSScriptRoot
try {
    & cargo.exe @CargoArgs
    if ($LASTEXITCODE -ne 0) { throw "Cargo exited with code $LASTEXITCODE" }
} finally {
    Pop-Location
}
