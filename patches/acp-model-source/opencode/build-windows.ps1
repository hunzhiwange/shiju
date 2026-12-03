param([Parameter(Mandatory = $true)][string]$Source)
$ErrorActionPreference = 'Stop'

# Authoring this entry does not authorize executing it. It builds only a private
# source export; it never signs, publishes or updates a gateway install contract.
$recipe = Get-Content -Raw (Join-Path $PSScriptRoot 'windows-source.json') | ConvertFrom-Json
$sourceRoot = (Resolve-Path $Source).Path
$arch = [System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()
$osArch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
if ($env:OS -ne 'Windows_NT' -or $arch -ne $osArch -or $arch -notin @('X64', 'Arm64')) {
    throw 'OpenCode build requires native Windows x64 or ARM64 without emulation'
}
foreach ($item in $recipe.files) {
    $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $sourceRoot $item.path)).Hash.ToLowerInvariant()
    if ($actual -ne $item.prepared_sha256) { throw 'OpenCode prepared source checksum mismatch' }
}
$test = Join-Path $sourceRoot 'packages/opencode/test/server/shiju-windows-auth.test.ts'
if ((Get-FileHash -Algorithm SHA256 $test).Hash.ToLowerInvariant() -ne $recipe.test_sha256) {
    throw 'OpenCode prepared auth test checksum mismatch'
}
$bunVersion = (& bun --version).Trim()
if ($LASTEXITCODE -ne 0 -or $bunVersion -ne $recipe.bun) { throw 'OpenCode requires pinned Bun 1.4.4' }
$saved = @{}
foreach ($key in @('OPENCODE_VERSION', 'OPENCODE_CHANNEL', 'OPENCODE_BUMP', 'OPENCODE_RELEASE')) {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
try {
    $env:OPENCODE_VERSION = $recipe.version
    $env:OPENCODE_CHANNEL = 'latest'
    Remove-Item Env:OPENCODE_BUMP -ErrorAction SilentlyContinue
    Remove-Item Env:OPENCODE_RELEASE -ErrorAction SilentlyContinue
    Push-Location $sourceRoot
    try {
        & bun install --frozen-lockfile
        if ($LASTEXITCODE -ne 0) { throw 'OpenCode frozen dependency install failed' }
        Push-Location 'packages/opencode'
        try {
            $buildArgs = @('run', 'script/build.ts', '--single', '--skip-install', '--skip-embed-web-ui')
            $target = 'opencode-windows-arm64'
            if ($arch -eq 'X64') {
                $buildArgs += '--baseline'
                $target = 'opencode-windows-x64-baseline'
            }
            & bun @buildArgs
            if ($LASTEXITCODE -ne 0) { throw 'OpenCode native build failed' }
            $binary = Join-Path (Get-Location).Path "dist/$target/bin/opencode.exe"
            $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($binary))
            try {
                if ($reader.ReadUInt16() -ne 0x5A4D) { throw 'OpenCode build is not a PE file' }
                $reader.BaseStream.Position = 0x3C
                $peOffset = $reader.ReadUInt32()
                $reader.BaseStream.Position = $peOffset
                if ($reader.ReadUInt32() -ne 0x4550) { throw 'OpenCode PE signature mismatch' }
                $machine = $reader.ReadUInt16()
                $expected = if ($arch -eq 'X64') { 0x8664 } else { 0xAA64 }
                if ($machine -ne $expected) { throw 'OpenCode native PE architecture mismatch' }
            } finally { $reader.Dispose() }
            [ordered]@{
                status = 'built_not_reviewed'
                revision = $recipe.revision
                source_commit = $recipe.source_commit
                patch_sha256 = $recipe.patch_sha256
                bun = $bunVersion
                target = $target
                entry_sha256 = (Get-FileHash -Algorithm SHA256 $binary).Hash.ToLowerInvariant()
            } | ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $sourceRoot 'windows-build-receipt.json')
        } finally { Pop-Location }
    } finally { Pop-Location }
} finally {
    foreach ($key in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($key, $saved[$key], 'Process')
    }
}
