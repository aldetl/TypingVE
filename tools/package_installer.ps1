<#
.SYNOPSIS
Build matching portable ZIP and per-user Setup artifacts without installation.
.DESCRIPTION
Provision Inno Setup 6.7.4 first. -UnsignedRelease creates the approved direct
release candidates; -Development is a separate local-test mode. Without either
switch, signing requires a valid CurrentUser\My certificate. Packaging alone
never establishes public-release readiness.
#>
[CmdletBinding()]
param(
    [ValidateSet('x64','x86')][string]$Architecture = 'x64',
    [string]$InputSimManifest = '../inputsim/Cargo.toml',
    [string]$CompilerPath,
    [string]$OutputRoot,
    [switch]$Development,
    [switch]$UnsignedRelease,
    [string]$CertificateThumbprint,
    [string]$TimestampUrl = 'https://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
if ($Development -and $UnsignedRelease) { throw '-Development and -UnsignedRelease are mutually exclusive.' }
if (($Development -or $UnsignedRelease) -and $CertificateThumbprint) { throw 'A non-signing mode cannot select -CertificateThumbprint.' }
$productionSigning = -not ($Development -or $UnsignedRelease)
$releaseMode = if ($Development) { 'development' } elseif ($UnsignedRelease) { 'unsigned-release' } else { 'signed-release' }
$projectRoot = Split-Path -Parent $PSScriptRoot
if (-not $CompilerPath) { $CompilerPath = Join-Path $projectRoot 'target/tool-cache/inno-6.7.4/compiler/ISCC.exe' }
$CompilerPath = (Resolve-Path -LiteralPath $CompilerPath).Path
$compilerPin = Get-Content -LiteralPath (Join-Path $projectRoot 'packaging/windows/compiler.json') -Raw | ConvertFrom-Json
$compilerVersion = $compilerPin.version
if ((Get-FileHash -LiteralPath (Join-Path $projectRoot 'packaging/windows/ChineseSimplified.isl')).Hash -ne $compilerPin.chineseTranslation.sha256) { throw 'Installer translation does not match its pinned source.' }
foreach ($file in $compilerPin.files.PSObject.Properties) {
    $path = Join-Path (Split-Path -Parent $CompilerPath) $file.Name
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $file.Value) { throw "Compiler does not match the Inno Setup $compilerVersion pin: $($file.Name)" }
}
$signTool = $null
if ($productionSigning) {
    if ($CertificateThumbprint -notmatch '^[0-9A-Fa-f]{40}$') { throw 'Production requires -CertificateThumbprint for signing. Use -UnsignedRelease for approved direct candidates or -Development for local tests.' }
    $certificate = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
    if (-not $certificate.HasPrivateKey -or $certificate.NotAfter -le (Get-Date) -or
        $certificate.EnhancedKeyUsageList.ObjectId.Value -notcontains '1.3.6.1.5.5.7.3.3') { throw 'Select a valid code-signing certificate with a private key.' }
    if ($TimestampUrl -notmatch '^https://[A-Za-z0-9.-]+(?:/[^\s"]*)?$') { throw 'TimestampUrl must be an HTTPS timestamp service.' }
    $sdk = Get-ChildItem -LiteralPath (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin') -Directory |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'x64/signtool.exe') } | Sort-Object Name | Select-Object -Last 1
    if (-not $sdk) { throw 'Windows SDK SignTool is required for production.' }
    $signTool = Join-Path $sdk.FullName 'x64/signtool.exe'
}

if (-not $OutputRoot) {
    $channel = if ($Development) { 'installer-development' } elseif ($UnsignedRelease) { 'installer-unsigned-release' } else { 'installer' }
    $OutputRoot = "target/dist/$channel/$((Get-Date).ToString('yyyyMMdd-HHmmss'))-$Architecture"
}
$output = [IO.Path]::GetFullPath($(if ([IO.Path]::IsPathRooted($OutputRoot)) { $OutputRoot } else { Join-Path $projectRoot $OutputRoot }))
if (-not $output.StartsWith($projectRoot.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Installer outputs must stay inside the project.' }
if (Test-Path -LiteralPath $output) { throw 'This candidate directory already exists. Preserve it and select a fresh output root.' }
$inputManifest = (Resolve-Path -LiteralPath $(if ([IO.Path]::IsPathRooted($InputSimManifest)) { $InputSimManifest } else { Join-Path $projectRoot $InputSimManifest })).Path
New-Item -ItemType Directory -Path $output | Out-Null

function Get-Inventory {
    param([string]$Root)
    @(Get-ChildItem -LiteralPath $Root -Recurse -File | Sort-Object FullName | ForEach-Object {
        [ordered]@{path=$_.FullName.Substring($Root.Length+1).Replace('\','/'); bytes=$_.Length;
            sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}
    })
}

function Get-SourceIdentity {
    param([string]$Root, [string[]]$Paths)
    $files = foreach ($path in $Paths) {
        $item = Get-Item -LiteralPath (Join-Path $Root $path)
        if ($item.PSIsContainer) { Get-ChildItem -LiteralPath $item.FullName -Recurse -File }
        else { $item }
    }
    @($files | Where-Object { $_.Extension -ne '.pyc' } | Sort-Object FullName -Unique | ForEach-Object {
        [ordered]@{path=$_.FullName.Substring($Root.Length+1).Replace('\','/');
            bytes=$_.Length; sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}
    })
}

function Invoke-Sign {
    param([string]$Path)
    & $signTool sign /sha1 $CertificateThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) { throw "Signing failed: $Path" }
    if ((Get-AuthenticodeSignature -LiteralPath $Path).Status -ne 'Valid') { throw "Signature verification failed: $Path" }
}

Push-Location -LiteralPath $projectRoot
try {
    $portableRoot = Join-Path $output 'portable'
    & (Join-Path $PSScriptRoot 'package_windows.ps1') -Architecture $Architecture -InputSimManifest $inputManifest -OutputRoot $portableRoot *> (Join-Path $output 'portable-build.log')
    $portableReportPath = @(Get-ChildItem -LiteralPath $portableRoot -Filter '*.manifest.json' -File)
    if ($portableReportPath.Count -ne 1) { throw 'Expected one matching portable candidate report.' }
    $portable = Get-Content -LiteralPath $portableReportPath[0].FullName -Raw | ConvertFrom-Json
    $version = $portable.version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Installer currently requires numeric major.minor.patch.' }
    if ((Get-FileHash -LiteralPath $portable.archive -Algorithm SHA256).Hash -ne $portable.archiveSha256) { throw 'Portable candidate hash changed.' }
    if ($productionSigning) {
        Invoke-Sign (Join-Path $portable.extractedPackage 'TypingVE.exe')
        Invoke-Sign (Join-Path $portable.extractedPackage 'inputsim.dll')
        $portable.files = Get-Inventory $portable.extractedPackage
        Compress-Archive -LiteralPath $portable.extractedPackage -DestinationPath $portable.archive -CompressionLevel Optimal -Force
        $roundTrip = Join-Path $output 'signed-portable-roundtrip'
        Expand-Archive -LiteralPath $portable.archive -DestinationPath $roundTrip
        $portable.extractedPackage = Join-Path $roundTrip (Split-Path -Leaf $portable.extractedPackage)
        foreach ($entry in $portable.files) {
            if ((Get-FileHash -LiteralPath (Join-Path $portable.extractedPackage $entry.path)).Hash -ne $entry.sha256) { throw "Signed ZIP round-trip mismatch: $($entry.path)" }
        }
        $portable.archiveBytes = (Get-Item -LiteralPath $portable.archive).Length
        $portable.archiveSha256 = (Get-FileHash -LiteralPath $portable.archive).Hash
        $portable.unpackedBytes = ($portable.files | ForEach-Object { $_.bytes } | Measure-Object -Sum).Sum
        $portable | Add-Member -NotePropertyName signatureStatus -NotePropertyValue 'Valid' -Force
        $portable | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $portableReportPath[0].FullName -Encoding utf8
    }
    $runtimeSignatures = @('TypingVE.exe','inputsim.dll' | ForEach-Object {
        [string](Get-AuthenticodeSignature -LiteralPath (Join-Path $portable.extractedPackage $_)).Status
    })
    if ($UnsignedRelease -and @($runtimeSignatures | Where-Object { $_ -ne 'NotSigned' }).Count) {
        throw 'Unsigned direct-release runtime files must have no Authenticode signature.'
    }
    foreach ($property in @{
        releaseMode=$releaseMode; development=[bool]$Development; unsignedRelease=[bool]$UnsignedRelease
        productionSigning=$productionSigning; signatureStatus=($runtimeSignatures | Select-Object -Unique) -join ','
    }.GetEnumerator()) { $portable | Add-Member -NotePropertyName $property.Key -NotePropertyValue $property.Value -Force }
    $portable | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $portableReportPath[0].FullName -Encoding utf8
    $payload = Join-Path $output 'payload'
    New-Item -ItemType Directory -Path $payload | Out-Null
    foreach ($entry in $portable.files) {
        $source = Join-Path $portable.extractedPackage $entry.path
        if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $entry.sha256) { throw "Portable payload changed: $($entry.path)" }
        $relative = if ($entry.path -eq 'configuration.ini' -or $entry.path.StartsWith('profiles/')) { 'Defaults/' + $entry.path } else { $entry.path }
        $destination = Join-Path $payload $relative
        New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force | Out-Null
        Copy-Item -LiteralPath $source -Destination $destination
    }
    [IO.File]::WriteAllText((Join-Path $payload 'typingve.install'), "TypingVE.Installed.v1`n", [Text.UTF8Encoding]::new($false))
    Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $CompilerPath) 'license.txt') -Destination (Join-Path $payload 'licenses/InnoSetup-LICENSE.txt')
    $readme = @"
TypingVE $version - current-user Windows $Architecture installation

Setup lets you choose a program folder, defaulting to
%LOCALAPPDATA%\Programs\TypingVE. TypingVE.exe and its resources are directly
inside that folder. Upgrades retain the selected location.
Configuration, profiles, language/window preferences and optional logs belong to
%LOCALAPPDATA%\xdetail\typing. Existing data is preserved on upgrade/reinstall
and retained on uninstall. Portable/MSIX data is not imported automatically.
The Start menu entry shows the application. Sign-in startup is off initially;
enable it explicitly in Settings. Setup does not launch the application.
Updates are manual: Check for Updates opens a release page; download and run
the matching Setup package. Quit normally and resolve any unsaved-data or
cleanup warning before upgrade/removal. Prior program snapshots are retained
for recovery; profile-format compatibility still governs any downgrade.
Select Create a desktop shortcut on Setup's Ready page if wanted. The choice
is initially off and is remembered on upgrade; uninstall removes its owned link.
The runtime requires no separately installed framework. See USER_GUIDE.md and
licenses/Typing for instructions and required license/notice material.
Windows 11 is the installer target. Clean-system, legacy OS and full hardware/
accessibility qualification are not established by package creation.
$(if ($Development) { 'Development candidate for local testing only.' }
  elseif ($UnsignedRelease) { 'Direct-download candidate without an Authenticode signature. Windows may show an unknown-publisher or SmartScreen warning.' }
  else { 'Certificate-signed direct-download candidate.' })
Package creation does not establish release qualification or owner acceptance.
"@
    [IO.File]::WriteAllText((Join-Path $payload 'README.txt'), $readme, [Text.UTF8Encoding]::new($false))
    $programFiles = @((Get-Inventory $payload | ForEach-Object { $_.path }); 'typingve.files') | Sort-Object
    [IO.File]::WriteAllLines((Join-Path $payload 'typingve.files'), $programFiles, [Text.UTF8Encoding]::new($false))
    $inventory = Get-Inventory $payload
    $identityBytes = [Text.Encoding]::UTF8.GetBytes(($inventory | ConvertTo-Json -Depth 4 -Compress))
    $hasher = [Security.Cryptography.SHA256]::Create()
    try { $payloadId = ([BitConverter]::ToString($hasher.ComputeHash($identityBytes))).Replace('-','').Substring(0,16).ToLowerInvariant() }
    finally { $hasher.Dispose() }
    $versionFolder = "$version-$Architecture-$payloadId"
    $compilerArguments = @('/Q', ('/DPayload='+$payload), ('/DVersion='+$version), ('/DArchitecture='+$Architecture),
        ('/DPayloadId='+$payloadId), ('/DIcon='+(Join-Path $projectRoot 'typing-windows/res/main.ico')), ('/O'+$output))
    if ($Development) { $compilerArguments += '/DDevelopment=1' }
    elseif ($UnsignedRelease) { $compilerArguments += '/DUnsignedRelease=1' }
    else {
        $signedCache = Join-Path $output 'signed-uninstallers'
        New-Item -ItemType Directory -Path $signedCache | Out-Null
        $compilerArguments += '/DSignedUninstallerDir=' + $signedCache
        $compilerArguments += '/Srelease="' + $signTool + '" sign /sha1 ' + $CertificateThumbprint + ' /fd SHA256 /tr ' + $TimestampUrl + ' /td SHA256 $f'
    }
    $script = Join-Path $projectRoot 'packaging/windows/typingve.iss'
    & $CompilerPath @compilerArguments $script *> (Join-Path $output 'compiler.log')
    if ($LASTEXITCODE -ne 0) { throw "Inno compilation failed; see $output/compiler.log" }
    $archive = Join-Path $output "TypingVE-$version-win-$Architecture-setup.exe"
    $signatureStatus = [string](Get-AuthenticodeSignature -LiteralPath $archive).Status
    if ($productionSigning -and $signatureStatus -ne 'Valid') { throw 'Final Setup signature is not valid.' }
    if ($UnsignedRelease -and $signatureStatus -ne 'NotSigned') { throw 'Unsigned direct-release Setup must have no Authenticode signature.' }
    $typingPaths = @('Cargo.toml','Cargo.lock','typing-core','typing-host','typing-windows','resources',
        'tools','packaging/windows','licenses','LICENSE','NOTICE','ARTWORK-LICENSE.md','THIRD_PARTY_NOTICES.md',
        'docs/USER_GUIDE.md','docs/assets/command-mode-movement.png')
    $report = [ordered]@{
        applicationVersion=$version; architecture=$Architecture; target=$portable.target
        productId='Aldetl.TypingVE.Installed'; builtUtc=[DateTime]::UtcNow.ToString('o')
        releaseMode=$releaseMode; development=[bool]$Development; unsignedRelease=[bool]$UnsignedRelease
        productionSigning=$productionSigning; suitableForPublicRelease=$false
        signatureStatus=$signatureStatus
        archive=$archive; archiveBytes=(Get-Item -LiteralPath $archive).Length
        archiveSha256=(Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
        payload=$payload; payloadId=$payloadId; versionFolder=$versionFolder; layout='flat-v2'; files=$inventory
        unpackedBytes=($inventory | ForEach-Object {$_.bytes} | Measure-Object -Sum).Sum
        portableReport=$portableReportPath[0].FullName
        compiler=@{path=$CompilerPath; version=$compilerVersion; sha256=(Get-FileHash -LiteralPath $CompilerPath).Hash}
        scriptSha256=(Get-FileHash -LiteralPath $script).Hash
        typingInputs=(Get-SourceIdentity $projectRoot $typingPaths)
        inputSimInputs=(Get-SourceIdentity (Split-Path -Parent $inputManifest) @('Cargo.toml','Cargo.lock','src','include','LICENSE'))
        verification=@{payload='inventoried'; installation='not run'; ownerUse='pending'; cleanMachines='not run'; publication='not performed'}
    }
    $reportPath = Join-Path $output "TypingVE-$version-win-$Architecture-setup.manifest.json"
    $report | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $reportPath -Encoding utf8
    [pscustomobject]@{installer=$archive; portable=$portable.archive; report=$reportPath; releaseMode=$releaseMode; development=[bool]$Development}
} finally { Pop-Location }
