# CI only. No device creation, driver staging, elevation or installer execution.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Hosted verification only' }
$dir = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $dir | Out-Null
$archive = Join-Path $dir 'package.zip'
$source = 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip'
$hash = 'bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90'
Invoke-WebRequest -Uri $source -OutFile $archive -MaximumRedirection 0 -TimeoutSec 60
if ((Get-FileHash $archive).Hash -ne $hash) { throw 'Unexpected VB-CABLE package' }
Expand-Archive $archive -DestinationPath $dir
$tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
if (!$tool) { throw 'Windows SDK is missing' }
Push-Location $dir
try {
    $catalog = 'vbaudio_cable64_win10.cat'
    foreach ($file in @('VBCABLE_Setup_x64.exe', 'VBCABLE_ControlPanel.exe', $catalog)) {
        $signature = Get-AuthenticodeSignature -LiteralPath $file
        if ($signature.Status -ne 'Valid') { throw "Invalid signature on $file ($($signature.Status))" }
        $publisher = $signature.SignerCertificate.GetNameInfo('SimpleName', $false)
        Write-Host "$file signed by $publisher"
        if ($file -eq $catalog -and $publisher -ne 'Microsoft Windows Hardware Compatibility Publisher') {
            throw 'Unexpected catalog signer'
        }
    }
    foreach ($file in @('vbaudio_cable64_win10.sys','vbMmeCable64_win10.inf')) {
        & $tool verify /kp /c $catalog $file
        if ($LASTEXITCODE) { throw "Catalog verification failed for $file" }
    }
} finally { Pop-Location }
