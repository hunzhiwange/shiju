# Fixed gateway-owned helper. No PATH Python, uv, package resolution or credentials.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$contract = (Get-Content -LiteralPath $env:SHIJU_VIBE_CONTRACT -Raw | ConvertFrom-Json).x86_64
$archive = Join-Path $env:SHIJU_VIBE_STAGE 'vibe.zip'
$runtime = Join-Path $env:SHIJU_VIBE_STAGE 'runtime'

function Test-VibeDownloadInterrupted([Exception]$failure) {
    # PowerShell and .NET can wrap the transport exception in a method or stream error.
    while ($null -ne $failure) {
        if ($failure -is [System.Net.WebException]) {
            return ([string]$failure.Status) -in @(
                'ConnectFailure', 'SendFailure', 'ReceiveFailure', 'ConnectionClosed',
                'KeepAliveFailure', 'Timeout'
            )
        }
        if ($failure -is [System.Net.Sockets.SocketException]) {
            return ([string]$failure.SocketErrorCode) -in @(
                'ConnectionAborted', 'ConnectionRefused', 'ConnectionReset', 'TimedOut'
            )
        }
        if ($failure -is [System.IO.EndOfStreamException]) { return $true }
        $failure = $failure.InnerException
    }
    return $false
}

function Save-VibeArchive([Uri]$url, [System.IO.Stream]$output, [long]$expectedSize) {
    for ($redirect = 0; $redirect -le 5; $redirect++) {
        if ($url.Scheme -cne 'https' -or $url.UserInfo) { throw 'Vibe requires HTTPS' }
        $request = [System.Net.HttpWebRequest]::Create($url)
        $request.AllowAutoRedirect = $false
        $request.Timeout = 30000
        $request.ReadWriteTimeout = 30000
        $response = $request.GetResponse()
        try {
            $status = [int]$response.StatusCode
            if ($status -in @(301,302,303,307,308)) {
                $url = [Uri]::new($url, $response.Headers['Location'])
                continue
            }
            if ($status -ne 200) { throw 'Vibe download failed' }
            $inputStream = $response.GetResponseStream()
            try {
                $buffer = New-Object byte[] 65536
                [long]$total = 0
                while (($count = $inputStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                    $total += $count
                    if ($total -gt $expectedSize) { throw 'Vibe archive exceeds pin' }
                    $output.Write($buffer, 0, $count)
                }
                if ($total -ne $expectedSize) {
                    throw [System.IO.EndOfStreamException]::new('Vibe archive download ended early')
                }
            } finally { $inputStream.Dispose() }
            return
        } finally { $response.Dispose() }
    }
    throw 'Vibe download exceeded redirect limit'
}

$maxAttempts = 3
for ($attempt = 1; $attempt -le $maxAttempts; $attempt++) {
    $output = [System.IO.File]::Open($archive, 'CreateNew', 'Write', 'None')
    try {
        try { Save-VibeArchive $contract.archive_url $output $contract.archive_size }
        finally { $output.Dispose() }
        break
    } catch {
        if (-not (Test-VibeDownloadInterrupted $_.Exception)) { throw }
        [System.IO.File]::Delete($archive)
        if ($attempt -eq $maxAttempts) { throw }
        Start-Sleep -Seconds $attempt
    }
}
if (-not (Test-Path -LiteralPath $archive) -or
    (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -cne $contract.archive_sha256) {
    throw 'Vibe archive digest differs'
}
$zip = [System.IO.Compression.ZipFile]::OpenRead($archive)
try {
    $seen = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($entry in $zip.Entries) {
        if ($entry.FullName.EndsWith('/')) { continue }
        $name = $entry.FullName
        $pin = $contract.files.PSObject.Properties | Where-Object { $_.Name -ceq $name }
        $kind = ($entry.ExternalAttributes -shr 16) -band 0xF000
        if ($null -eq $pin -or -not $seen.Add($name) -or
            $kind -notin @(0,0x8000) -or ($entry.ExternalAttributes -band 0x400)) {
            throw 'Unexpected Vibe archive member'
        }
        # Rust validated the exact contract paths and rejects aliases before launch.
        $path = Join-Path $runtime $name
        [void][System.IO.Directory]::CreateDirectory([System.IO.Path]::GetDirectoryName($path))
        $source = $entry.Open()
        try {
            $target = [System.IO.File]::Open($path, 'CreateNew', 'Write', 'None')
            try { $source.CopyTo($target) } finally { $target.Dispose() }
        } finally { $source.Dispose() }
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -cne $pin.Value) {
            throw 'Vibe member digest differs'
        }
    }
    if ($seen.Count -ne @($contract.files.PSObject.Properties).Count) { throw 'Incomplete Vibe archive' }
} finally { $zip.Dispose() }
