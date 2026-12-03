# Invoked only inside a Rust-created private staging directory, before credentials exist.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$manifest = Get-Content -LiteralPath $env:SHIJU_GROK_PYTHON_MANIFEST -Raw | ConvertFrom-Json
$archive = Join-Path $env:SHIJU_GROK_PYTHON_STAGE 'python.zip'
Invoke-WebRequest -UseBasicParsing -Uri $manifest.url -OutFile $archive -TimeoutSec 60
if ((Get-Item -LiteralPath $archive).Length -ne $manifest.size -or
    (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $manifest.sha256) {
    throw 'Grok Python archive identity mismatch'
}
$zip = [System.IO.Compression.ZipFile]::OpenRead($archive)
try {
    if ($zip.Entries.Count -ne @($manifest.files.PSObject.Properties).Count) {
        throw 'Grok Python archive file set mismatch'
    }
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName
        if ($name -match '[/\\:]' -or $name -eq '.' -or $name -eq '..' -or
            $null -eq $manifest.files.PSObject.Properties[$name]) {
            throw 'Unexpected Grok Python archive member'
        }
        $path = Join-Path $env:SHIJU_GROK_PYTHON_STAGE $name
        $source = $entry.Open()
        try {
            $target = [System.IO.File]::Open($path, [System.IO.FileMode]::CreateNew,
                [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
            try { $source.CopyTo($target) } finally { $target.Dispose() }
        } finally { $source.Dispose() }
    }
} finally { $zip.Dispose() }
Remove-Item -LiteralPath $archive
