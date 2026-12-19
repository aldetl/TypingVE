<#
.SYNOPSIS
Provision the pinned, signed Inno compiler in the project's private tool cache.
.DESCRIPTION
Run before offline packaging. Reuses matching files, verifies the official
download hash/signature, and requests no shortcuts or file associations.
Never replaces another current-user Inno Setup 6 installation.
#>
[CmdletBinding()]
param([string]$CompilerRoot = 'target/tool-cache/inno-6.7.4/compiler')
$ErrorActionPreference='Stop'
$projectRoot=Split-Path -Parent $PSScriptRoot
$pin=Get-Content -LiteralPath (Join-Path $projectRoot 'packaging/windows/compiler.json') -Raw | ConvertFrom-Json
$root=[IO.Path]::GetFullPath($(if([IO.Path]::IsPathRooted($CompilerRoot)){$CompilerRoot}else{Join-Path $projectRoot $CompilerRoot}))
if(-not $root.StartsWith($projectRoot.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Compiler cache must remain in the project.'}
function Verify-Compiler {
    foreach($file in $pin.files.PSObject.Properties){
        if((Get-FileHash -LiteralPath (Join-Path $root $file.Name) -Algorithm SHA256).Hash -ne $file.Value){throw "Compiler pin mismatch: $($file.Name)"}
    }
}
$compiler=Join-Path $root 'ISCC.exe'
if(Test-Path -LiteralPath $compiler){Verify-Compiler;Write-Output $compiler;return}
foreach($view in @([Microsoft.Win32.RegistryView]::Registry64,[Microsoft.Win32.RegistryView]::Registry32)){
    $registry=[Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::CurrentUser,$view)
    try{
        $key=$registry.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1')
        if($key){try{if(([string]$key.GetValue('InstallLocation')).TrimEnd('\') -ine $root.TrimEnd('\')){throw 'Another current-user Inno Setup 6 installation exists. Supply a matching compiler explicitly rather than replacing it.'}}finally{$key.Dispose()}}
    }finally{$registry.Dispose()}
}
$cache=Split-Path -Parent $root
New-Item -ItemType Directory -Path $cache -Force | Out-Null
$download=Join-Path $cache 'innosetup-6.7.4.exe'
if(-not(Test-Path -LiteralPath $download)){Invoke-WebRequest -Uri $pin.source -OutFile $download -TimeoutSec 60}
if((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $pin.sourceSha256){throw 'Compiler download hash mismatch; preserved for inspection.'}
if((Get-AuthenticodeSignature -LiteralPath $download).Status -ne 'Valid'){throw 'Compiler download signature is not valid.'}
$arguments=@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER','/NOICONS','/TASKS=',('/DIR="'+$root+'"'),('/LOG="'+(Join-Path $cache 'provision.log')+'"'))
$process=Start-Process -FilePath $download -ArgumentList $arguments -WindowStyle Hidden -PassThru -Wait
if($process.ExitCode -ne 0){throw "Compiler provisioning failed ($($process.ExitCode)); see $cache/provision.log"}
Verify-Compiler
Write-Output $compiler
