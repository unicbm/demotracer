# Copyright (c) 2026 unicbm. Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
function Invoke-Cargo {
    param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Arguments)
    & cargo @Arguments
    if ($LASTEXITCODE -ne 0) { throw "cargo $($Arguments -join ' ') failed ($LASTEXITCODE)" }
}

foreach ($dependency in @('../../third_party/demoparser/src/parser/Cargo.toml',
    '../../server/runtime/common/contracts/replay-source-fields.v1.json',
    '../../server/runtime/common/econ/cs2-lib-econ-index.v1.json')) {
    if (-not (Test-Path -LiteralPath (Join-Path $repoRoot $dependency) -PathType Leaf)) {
        throw "Missing $dependency. Initialize the repository's recursive Git submodules before checking."
    }
}
Push-Location $repoRoot
try {
    Invoke-Cargo fmt --package cs2-demotracer --package demotracer-parser '--' --check
    Invoke-Cargo check --workspace --all-targets --release --locked
    Invoke-Cargo test --workspace --release --locked
}
finally { Pop-Location }
