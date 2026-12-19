<#
.SYNOPSIS
Verify Setup/portable inventories; optionally test an isolated installation lifecycle.
.DESCRIPTION
-Runtime temporarily registers the real per-user product only if no installation,
startup entry or Start menu shortcut exists. Program/data fixtures stay in the
workspace, LOCALAPPDATA is scoped to test children, and normal uninstall cleans
owned integration. It never removes existing user data or terminates another app.
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Report, [string]$UpgradeReport,
    [switch]$Runtime, [switch]$SkipApplicationLaunch, [switch]$MaintenanceActions,
    [switch]$DesktopShortcutChecks, [string]$OutputRoot)
$ErrorActionPreference='Stop'
$projectRoot=Split-Path -Parent $PSScriptRoot
function Read-Candidate([string]$Path) {
    $candidate=Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    if ((Get-FileHash -LiteralPath $candidate.archive -Algorithm SHA256).Hash -ne $candidate.archiveSha256) {throw 'Setup archive changed.'}
    foreach($file in $candidate.files) {
        if((Get-FileHash -LiteralPath (Join-Path $candidate.payload $file.path) -Algorithm SHA256).Hash -ne $file.sha256) {throw "Payload changed: $($file.path)"}
    }
    $portable=Get-Content -LiteralPath $candidate.portableReport -Raw | ConvertFrom-Json
    if($candidate.unsignedRelease){
        if($candidate.development -or $candidate.productionSigning -or $candidate.releaseMode -ne 'unsigned-release' -or
            $candidate.signatureStatus -ne 'NotSigned' -or -not $portable.unsignedRelease -or
            $portable.development -or $portable.productionSigning -or $portable.releaseMode -ne 'unsigned-release' -or
            $portable.signatureStatus -ne 'NotSigned'){
            throw 'Unsigned release mode is inconsistent with the paired manifests.'
        }
        foreach($pe in @($candidate.archive,(Join-Path $candidate.payload 'TypingVE.exe'),(Join-Path $candidate.payload 'inputsim.dll'),
            (Join-Path $portable.extractedPackage 'TypingVE.exe'),(Join-Path $portable.extractedPackage 'inputsim.dll'))){
            if((Get-AuthenticodeSignature -LiteralPath $pe).Status -ne 'NotSigned'){throw "Unexpected Authenticode signature: $pe"}
        }
    }
    if((Get-FileHash -LiteralPath $portable.archive -Algorithm SHA256).Hash -ne $portable.archiveSha256) {throw 'Portable ZIP changed.'}
    foreach($file in $portable.files) {
        if((Get-FileHash -LiteralPath (Join-Path $portable.extractedPackage $file.path) -Algorithm SHA256).Hash -ne $file.sha256) {throw "Portable payload changed: $($file.path)"}
    }
    if($candidate.suitableForPublicRelease) {throw 'Artifact production cannot establish public release readiness.'}
    $candidate
}
$candidate=Read-Candidate $Report
$upgrade=if($UpgradeReport){Read-Candidate $UpgradeReport}else{$candidate}
if(-not $Runtime){[pscustomobject]@{result='PASS';scope='Setup and portable artifact integrity';installer=$candidate.archive};return}

$view=if([Environment]::Is64BitOperatingSystem){[Microsoft.Win32.RegistryView]::Registry64}else{[Microsoft.Win32.RegistryView]::Registry32}
$registry=[Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::CurrentUser,$view)
$installKey='Software\Aldetl\TypingVE\Install'
$runKey='Software\Microsoft\Windows\CurrentVersion\Run'
$shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) 'TypingVE.lnk'
$desktop=Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'TypingVE.lnk'
if($DesktopShortcutChecks -and (Test-Path -LiteralPath $desktop)){throw 'Existing desktop shortcut must be preserved; desktop checks require a free TypingVE.lnk name.'}
$existing=$registry.OpenSubKey($installKey)
if($existing){$existing.Dispose();throw 'An installed TypingVE product exists. This test will not touch it.'}
$run=$registry.OpenSubKey($runKey)
$existingRun=if($run){$run.GetValue('TypingVEInstalled',$null)}else{$null}
$portableRun=if($run){$run.GetValue('Typing',$null)}else{$null}
if($run){$run.Dispose()}
if($null -ne $existingRun -or (Test-Path -LiteralPath $shortcut)){throw 'Existing startup integration or shortcut must be preserved; use another test account.'}
$baselineProcesses=@(Get-Process -Name TypingVE,Typing -ErrorAction SilentlyContinue | Select-Object Id,StartTime)
if($baselineProcesses.Count -and -not $SkipApplicationLaunch){throw 'Close other TypingVE copies normally, or use -SkipApplicationLaunch for installation-only checks.'}
if(-not $OutputRoot){$OutputRoot='target/installer-checks/'+(Get-Date -Format 'yyyyMMdd-HHmmss')}
$output=[IO.Path]::GetFullPath($(if([IO.Path]::IsPathRooted($OutputRoot)){$OutputRoot}else{Join-Path $projectRoot $OutputRoot}))
if(-not $output.StartsWith($projectRoot.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Test output must stay in the project.'}
if(Test-Path -LiteralPath $output){throw 'Select a fresh test output directory.'}
New-Item -ItemType Directory -Path $output | Out-Null
$base=Join-Path $output 'program'
$local=Join-Path $output 'local'
New-Item -ItemType Directory -Path $local | Out-Null
$savedLocal=$env:LOCALAPPDATA
$env:LOCALAPPDATA=$local
$checks=[Collections.Generic.List[string]]::new()
$owned=$false
$foreignHash=$null
$app=$null
$result=[ordered]@{startedUtc=[DateTime]::UtcNow.ToString('o');candidate=$candidate.archiveSha256;upgrade=$upgrade.archiveSha256;
    checks=@();result='FAILED';cleanup='pending';ownerUse='pending';cleanMachines='not run';uiAccessibility='not run';
    applicationLaunch=$(if($SkipApplicationLaunch){'not run: competing portable host preserved'}else{'requested'})}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class TypingInstallerProbe {
  public delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f,IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder s,int n);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h,EnumProc f,IntPtr p);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  public static IntPtr Find(int pid,string cls) {
    IntPtr result=IntPtr.Zero;
    EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);var b=new StringBuilder(256);GetClassName(h,b,b.Capacity);
      if((pid==0||id==pid)&&b.ToString()==cls){result=h;return false;}return true;},IntPtr.Zero);return result;
  }
  public static void Click(IntPtr root,string caption) {
    IntPtr found=IntPtr.Zero;
    EnumChildWindows(root,(h,p)=>{var b=new StringBuilder(512);GetWindowText(h,b,b.Capacity);
      if(b.ToString().Replace("&","").Equals(caption,StringComparison.OrdinalIgnoreCase)){found=h;return false;}return true;},IntPtr.Zero);
    if(found==IntPtr.Zero)throw new Exception("Button not found: "+caption);
    PostMessage(found,0x00F5,IntPtr.Zero,IntPtr.Zero);
  }
}
'@

function Assert([bool]$Condition,[string]$Name){if(-not $Condition){throw "FAIL: $Name"};$checks.Add($Name)}
function Active { $key=$registry.OpenSubKey($installKey);try{if($key){[string]$key.GetValue('Path')}}finally{if($key){$key.Dispose()}} }
function Run-Setup($Artifact,[string]$Name,[string]$Action='auto',[string]$Desktop='keep') {
    $arguments=@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER','/LANG=english',('/DIR="'+$base+'"'),('/LOG="'+(Join-Path $output "$Name.log")+'"'))
    $arguments += '/ACTION='+$Action
    if($Desktop -ne 'keep'){$arguments += '/DESKTOPSHORTCUT='+$Desktop}
    $process=Start-Process -FilePath $Artifact.archive -ArgumentList $arguments -WindowStyle Hidden -PassThru -Wait
    if($process.ExitCode -ne 0){throw "Setup failed ($Name): $($process.ExitCode)"}
    $script:owned=$true
}
function Reject-Setup($Artifact,[string]$Name,[string]$Action='auto',[string]$Desktop='keep') {
    $before=Active
    $arguments=@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CURRENTUSER','/LANG=english',('/DIR="'+$base+'"'),('/LOG="'+(Join-Path $output "$Name.log")+'"'))
    $arguments += '/ACTION='+$Action
    if($Desktop -ne 'keep'){$arguments += '/DESKTOPSHORTCUT='+$Desktop}
    $process=Start-Process -FilePath $Artifact.archive -ArgumentList $arguments -WindowStyle Hidden -PassThru -Wait
    Assert ($process.ExitCode -ne 0) ("rejected "+$Name)
    Assert ((Active) -eq $before) ("active payload preserved after "+$Name)
}
function Verify-Desktop([bool]$Expected) {
    $key=$registry.OpenSubKey($installKey)
    try{Assert ($key.GetValue('DesktopShortcut') -eq $(if($Expected){'1'}else{'0'})) 'desktop choice recorded'}finally{$key.Dispose()}
    Assert ((Test-Path -LiteralPath $desktop) -eq $Expected) 'desktop shortcut follows choice'
    if($Expected){
        $shell=New-Object -ComObject WScript.Shell
        $link=$shell.CreateShortcut($desktop)
        Assert ($link.TargetPath -eq (Join-Path $base 'TypingVE.exe') -and $link.Arguments -eq '' -and $link.WorkingDirectory -eq $base) 'desktop shortcut launches installed runtime'
    }
}
function Verify-Installed($Artifact) {
    $path=Active
    $expected=if($Artifact.layout -eq 'flat-v2'){$base}else{Join-Path (Join-Path $base 'versions') $Artifact.versionFolder}
    Assert ($path -eq $expected) 'active registered payload'
    foreach($file in $Artifact.files){Assert ((Get-FileHash -LiteralPath (Join-Path $path $file.path) -Algorithm SHA256).Hash -eq $file.sha256) ("installed "+$file.path)}
    if($Artifact.unsignedRelease){
        foreach($pe in @('TypingVE.exe','inputsim.dll','unins000.exe')){
            Assert ((Get-AuthenticodeSignature -LiteralPath (Join-Path $base $pe)).Status -eq 'NotSigned') ("release signature state "+$pe)
        }
    }
    $path
}
function Launch([string]$Path,[switch]$Startup) {
    $arguments=if($Startup){@('--startup')}else{@()}
    $process=if($arguments.Count){Start-Process -FilePath (Join-Path $Path 'TypingVE.exe') -ArgumentList $arguments -WindowStyle Hidden -PassThru}
        else{Start-Process -FilePath (Join-Path $Path 'TypingVE.exe') -WindowStyle Hidden -PassThru}
    $limit=[DateTime]::UtcNow.AddSeconds(15)
    do {
        $window=[TypingInstallerProbe]::Find($process.Id,'TypingWindowsClient')
        if($window -ne [IntPtr]::Zero){break}
        if($process.HasExited){throw "Installed runtime exited before readiness: $($process.ExitCode)"}
        Start-Sleep -Milliseconds 50
    }while([DateTime]::UtcNow -lt $limit)
    Assert ($window -ne [IntPtr]::Zero) 'installed runtime ready'
    $limit=[DateTime]::UtcNow.AddSeconds(3)
    while(-not $Startup -and -not [TypingInstallerProbe]::IsWindowVisible($window) -and [DateTime]::UtcNow -lt $limit){Start-Sleep -Milliseconds 30}
    Assert ([TypingInstallerProbe]::IsWindowVisible($window) -eq (-not [bool]$Startup)) 'explicit versus sign-in visibility'
    $process
}
function Quit([string]$Path) {
    $helper=Start-Process -FilePath (Join-Path $Path 'TypingVE.exe') -ArgumentList '--prepare-install' -WindowStyle Hidden -PassThru -Wait
    Assert ($helper.ExitCode -eq 0) 'normal Quit maintenance handshake'
}
function Uninstall {
    $uninstaller=Join-Path $base 'unins000.exe'
    if(Test-Path -LiteralPath $uninstaller){
        $process=Start-Process -FilePath $uninstaller -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/LOG="'+(Join-Path $output 'uninstall.log')+'"')) -WindowStyle Hidden -PassThru -Wait
        if($process.ExitCode -ne 0){throw "Uninstall failed: $($process.ExitCode)"}
    }
}
try {
    if($MaintenanceActions){
        Reject-Setup $candidate 'no-product-repair' 'repair'
        Reject-Setup $candidate 'no-product-uninstall' 'uninstall'
        Assert (-not(Test-Path -LiteralPath (Join-Path $base 'TypingVE.exe'))) 'unavailable fresh-install actions do not install files'
    }
    Run-Setup $candidate 'install'
    $active=Verify-Installed $candidate
    $unknownProgram=Join-Path $base 'user-owned.txt'
    Set-Content -LiteralPath $unknownProgram -Value 'retain this unowned file'
    $unknownRecovery=$null
    if($candidate.layout -eq 'flat-v2'){
        $firstSnapshot=Get-ChildItem -LiteralPath (Join-Path $base '.setup/recovery') -Directory|Select-Object -First 1
        $unknownRecovery=Join-Path $firstSnapshot.FullName 'user-owned.txt'
        Set-Content -LiteralPath $unknownRecovery -Value 'retain this unowned recovery file'
    }
    Assert (Test-Path -LiteralPath $shortcut) 'Start menu shortcut created'
    $data=Join-Path $local 'xdetail/typing'
    Assert (-not (Test-Path -LiteralPath $data)) 'Setup does not initialize user data or launch the application'
    Quit $active
    Assert (-not (Test-Path -LiteralPath $data)) 'maintenance helper does not initialize user data'
    if($DesktopShortcutChecks){
        Verify-Desktop $false
        Reject-Setup $candidate 'invalid-desktop-choice' 'repair' 'invalid'
        Run-Setup $candidate 'desktop-opt-in' 'repair' 'yes'
        Verify-Desktop $true
        Run-Setup $candidate 'desktop-choice-preserved' 'repair'
        Verify-Desktop $true
        Run-Setup $candidate 'desktop-opt-out' 'repair' 'no'
        Verify-Desktop $false
        $shell=New-Object -ComObject WScript.Shell
        $foreign=$shell.CreateShortcut($desktop)
        $foreign.TargetPath=Join-Path $env:WINDIR 'notepad.exe';$foreign.Save()
        $foreignHash=(Get-FileHash -LiteralPath $desktop).Hash
        Reject-Setup $candidate 'desktop-unrelated-collision' 'repair' 'yes'
        Assert ((Get-FileHash -LiteralPath $desktop).Hash -eq $foreignHash) 'selected collision preserves unrelated desktop shortcut'
        Run-Setup $candidate 'desktop-unrelated-opt-out' 'repair' 'no'
        Assert ((Get-FileHash -LiteralPath $desktop).Hash -eq $foreignHash) 'unchecked option preserves unrelated desktop shortcut'
        Remove-Item -LiteralPath $desktop
        Run-Setup $candidate 'desktop-before-upgrade' 'repair' 'yes'
        Verify-Desktop $true
        $desktopLock=[IO.File]::Open($desktop,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
        try{
            Reject-Setup $candidate 'desktop-in-use' 'repair'
            $refused=Start-Process -FilePath (Join-Path $base 'unins000.exe') -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/LOG="'+(Join-Path $output 'desktop-locked-uninstall.log')+'"')) -WindowStyle Hidden -PassThru -Wait
            Assert ($refused.ExitCode -ne 0) 'uninstall refuses locked desktop integration'
            Assert (Test-Path -LiteralPath (Join-Path $base 'TypingVE.exe')) 'locked desktop refusal preserves runnable payload'
        }finally{$desktopLock.Dispose()}
        Verify-Desktop $true
        $desktopHash=(Get-FileHash -LiteralPath $desktop).Hash
    }
    if($MaintenanceActions){
        foreach($action in @('unknown','upgrade','switch')){Reject-Setup $candidate ('same-version-'+$action) $action}
        $key=$registry.OpenSubKey($installKey,$true)
        try{$key.SetValue('Version','1.5.0')}finally{$key.Dispose()}
        Run-Setup $candidate 'explicit-version-upgrade' 'upgrade'
        Verify-Installed $candidate | Out-Null
        $damaged=Join-Path $base 'README.txt'
        Set-Content -LiteralPath $damaged -Value 'damaged shipped file'
        Run-Setup $candidate 'explicit-repair' 'repair'
        Verify-Installed $candidate | Out-Null
        Assert (-not(Test-Path -LiteralPath $data)) 'upgrade and repair do not initialize user data'
        $key=$registry.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall\Aldetl.TypingVE.Installed_is1',$true)
        $command=$key.GetValue('UninstallString')
        try{
            $key.SetValue('UninstallString','"C:\Windows\notepad.exe"')
            Reject-Setup $candidate 'unowned-uninstaller' 'uninstall'
        }finally{$key.SetValue('UninstallString',$command);$key.Dispose()}
        Assert (Test-Path -LiteralPath (Join-Path $active 'TypingVE.exe')) 'unowned removal command leaves runtime intact'
    }
    $created=$false
    $gate=[Threading.Mutex]::new($false,('Global\TypingVE.Maintenance.'+$local.TrimEnd('\','/').Replace('\','/')),[ref]$created)
    try { Assert $created 'isolated maintenance gate'; Reject-Setup $upgrade 'maintenance-gate' } finally {$gate.Dispose()}
    $key=$registry.OpenSubKey($installKey,$true)
    try {
        $oldVersion=$key.GetValue('Version')
        try {$key.SetValue('Version','99.0.0'); Reject-Setup $upgrade 'downgrade'} finally {$key.SetValue('Version',$oldVersion)}
        foreach($invalidVersion in @('1.0.bad','1.6.0.1')){
            try {$key.SetValue('Version',$invalidVersion); Reject-Setup $upgrade ('invalid-version-'+$invalidVersion)}finally{$key.SetValue('Version',$oldVersion)}
        }
        $oldPath=$key.GetValue('Path')
        try {$key.DeleteValue('Path'); Reject-Setup $upgrade 'incomplete-registration'} finally {$key.SetValue('Path',$oldPath)}
    }finally{$key.Dispose()}
    $locked=[IO.File]::Open((Join-Path $active 'inputsim.dll'),[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
    try {Reject-Setup $upgrade 'runtime-in-use'}finally{$locked.Dispose()}
    if($SkipApplicationLaunch){
        New-Item -ItemType Directory -Path (Join-Path $data 'profiles') -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $active 'Defaults/configuration.ini') -Destination (Join-Path $data 'configuration.ini')
        Copy-Item -LiteralPath (Join-Path $active 'Defaults/profiles/default.typing.ini') -Destination (Join-Path $data 'profiles/default.typing.ini')
    }else{$app=Launch $active}
    Assert (Test-Path -LiteralPath (Join-Path $data 'profiles/default.typing.ini')) $(if($SkipApplicationLaunch){'preserved-data fixture prepared'}else{'first-use complete data initialization'})
    Quit $active
    if($app){Assert ($app.WaitForExit(3000)) 'primary exited after cleanup'}
    Add-Content -LiteralPath (Join-Path $data 'configuration.ini') -Value ';installer validation preserved edit'
    New-Item -ItemType Directory -Path (Join-Path $data 'backups') | Out-Null
    Set-Content -LiteralPath (Join-Path $data 'backups/user.txt') -Value 'retain this user file'
    $configHash=(Get-FileHash -LiteralPath (Join-Path $data 'configuration.ini')).Hash
    $profileHash=(Get-FileHash -LiteralPath (Join-Path $data 'profiles/default.typing.ini')).Hash
    $run=$registry.CreateSubKey($runKey)
    try{$run.SetValue('TypingVEInstalled',('"'+(Join-Path $active 'TypingVE.exe')+'" --startup'),[Microsoft.Win32.RegistryValueKind]::String)}finally{$run.Dispose()}
    # Deny only SetValue on this test-owned product key. Reads and ACL restoration
    # remain available, so staging completes but activation fails deterministically.
    if($DesktopShortcutChecks){$desktopHash=(Get-FileHash -LiteralPath $desktop).Hash}
    $aclKey=$registry.OpenSubKey($installKey,[Microsoft.Win32.RegistryKeyPermissionCheck]::ReadWriteSubTree,
        [Security.AccessControl.RegistryRights]::ReadPermissions -bor [Security.AccessControl.RegistryRights]::ChangePermissions)
    $originalAcl=[Microsoft.Win32.RegistryAclExtensions]::GetAccessControl($aclKey)
    $originalSddl=$originalAcl.GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]::Access)
    $deniedAcl=[Microsoft.Win32.RegistryAclExtensions]::GetAccessControl($aclKey)
    $rule=[Security.AccessControl.RegistryAccessRule]::new([Security.Principal.WindowsIdentity]::GetCurrent().User,
        [Security.AccessControl.RegistryRights]::SetValue,[Security.AccessControl.AccessControlType]::Deny)
    $deniedAcl.AddAccessRule($rule)
    try {
        [Microsoft.Win32.RegistryAclExtensions]::SetAccessControl($aclKey,$deniedAcl)
        Reject-Setup $upgrade 'activation-write-denied' $(if($candidate.architecture -ne $upgrade.architecture){'switch'}else{'auto'})
        $removal=Start-Process -FilePath (Join-Path $base 'unins000.exe') -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') -WindowStyle Hidden -PassThru -Wait
        Assert ($removal.ExitCode -ne 0) 'uninstall refuses denied integration writes'
        Assert (Test-Path -LiteralPath (Join-Path $active 'TypingVE.exe')) 'refused uninstall preserves runnable payload'
    }finally{
        $restoreAcl=[Microsoft.Win32.RegistryAclExtensions]::GetAccessControl($aclKey)
        $restoreAcl.SetSecurityDescriptorSddlForm($originalSddl,[Security.AccessControl.AccessControlSections]::Access)
        [Microsoft.Win32.RegistryAclExtensions]::SetAccessControl($aclKey,$restoreAcl)
        $aclKey.Dispose()
    }
    $shell=New-Object -ComObject WScript.Shell
    Assert ($shell.CreateShortcut($shortcut).TargetPath -eq (Join-Path $active 'TypingVE.exe')) 'failed activation restores previous shortcut'
    Assert ((Get-FileHash -LiteralPath (Join-Path $data 'configuration.ini')).Hash -eq $configHash) 'failed activation preserves user data'
    Verify-Installed $candidate | Out-Null
    if($DesktopShortcutChecks){
        Verify-Desktop $true
        Assert ((Get-FileHash -LiteralPath $desktop).Hash -eq $desktopHash) 'failed activation restores desktop shortcut bytes'
    }
    if($candidate.layout -eq 'flat-v2'){
        $snapshot=Get-ChildItem -LiteralPath (Join-Path $base '.setup/recovery') -Directory|
            Where-Object {Test-Path -LiteralPath (Join-Path $_.FullName 'TypingVE.exe')}|Sort-Object Name -Descending|Select-Object -First 1
        $journal=Join-Path $base '.setup/transaction.ini'
        $incomingFile=Join-Path $base '.setup/transaction.files'
        $transaction=@('[Transaction]','State=prepared',('Base='+$base),('Recovery='+$snapshot.Name),
            'HadProduct=1','HadRun=1',('Path='+$base),('Version='+$candidate.applicationVersion),
            ('Architecture='+$candidate.architecture),('Run="'+(Join-Path $base 'TypingVE.exe')+'" --startup'))
        if($DesktopShortcutChecks){
            $transaction+=@('DesktopProtocol=1','HadDesktopChoice=1','DesktopChoice=1','HadDesktopLink=1','DesktopChanged=1')
            Assert (Test-Path -LiteralPath (Join-Path $snapshot.FullName 'desktop.before.lnk')) 'desktop shortcut included in recovery snapshot'
            $key=$registry.OpenSubKey($installKey,$true)
            try{$key.SetValue('DesktopShortcut','0')}finally{$key.Dispose()}
            $shell=New-Object -ComObject WScript.Shell
            $changed=$shell.CreateShortcut($desktop);$changed.Description='injected interrupted shortcut';$changed.Save()
        }
        [IO.File]::WriteAllLines($journal,$transaction,[Text.UnicodeEncoding]::new($false,$true))
        [IO.File]::WriteAllLines($incomingFile,@('..\outside.txt'),[Text.UTF8Encoding]::new($false))
        Reject-Setup $candidate 'invalid-recovery-path'
        Copy-Item -LiteralPath (Join-Path $candidate.payload 'typingve.files') -Destination $incomingFile
        Set-Content -LiteralPath (Join-Path $base 'README.txt') -Value 'injected interrupted file replacement'
        $helper=Start-Process -FilePath (Join-Path $base 'TypingVE.exe') -ArgumentList '--prepare-install' -WindowStyle Hidden -PassThru -Wait
        Assert ($helper.ExitCode -ne 0) 'pending transaction refuses runtime admission before capture'
        Run-Setup $candidate 'recover-interrupted'
        Verify-Installed $candidate | Out-Null
        if($DesktopShortcutChecks){Verify-Desktop $true}
        Assert (-not(Test-Path -LiteralPath $journal)) 'repair restores and clears interrupted transaction'
        Assert ((Get-FileHash -LiteralPath (Join-Path $data 'configuration.ini')).Hash -eq $configHash) 'interrupted recovery preserves user data'
    }
    if(-not $SkipApplicationLaunch){$app=Launch $active -Startup}
    $replacementAction=if($candidate.architecture -ne $upgrade.architecture){'switch'}else{'auto'}
    if($MaintenanceActions -and $replacementAction -eq 'switch'){
        Reject-Setup $upgrade 'implicit-architecture-switch'
        Reject-Setup $upgrade 'repair-cannot-switch' 'repair'
    }
    Run-Setup $upgrade 'upgrade' $replacementAction
    if($app){Assert ($app.WaitForExit(3000)) 'upgrade requested normal application Quit'}
    $next=Verify-Installed $upgrade
    if($DesktopShortcutChecks){Verify-Desktop $true}
    Assert ((Get-FileHash -LiteralPath (Join-Path $data 'configuration.ini')).Hash -eq $configHash) 'upgrade preserves edited configuration'
    Assert ((Get-FileHash -LiteralPath (Join-Path $data 'profiles/default.typing.ini')).Hash -eq $profileHash) 'upgrade preserves profile bytes'
    $run=$registry.OpenSubKey($runKey)
    try{Assert ($run.GetValue('TypingVEInstalled') -eq ('"'+(Join-Path $next 'TypingVE.exe')+'" --startup')) 'upgrade preserves startup choice with active path'}finally{$run.Dispose()}
    if($upgrade.layout -eq 'flat-v2'){
        $previousExe=($candidate.files|Where-Object path -eq 'TypingVE.exe').sha256
        $previousDll=($candidate.files|Where-Object path -eq 'inputsim.dll').sha256
        $copies=@(Get-ChildItem -LiteralPath (Join-Path $base '.setup/recovery') -Filter 'TypingVE.exe' -Recurse -File |
            Where-Object {(Get-FileHash -LiteralPath $_.FullName).Hash -eq $previousExe -and
                (Get-FileHash -LiteralPath (Join-Path $_.DirectoryName 'inputsim.dll')).Hash -eq $previousDll})
        Assert ($copies.Count -gt 0 -or $candidate.layout -ne 'flat-v2') 'previous matched runtime remains recoverable'
        Assert (-not(Test-Path -LiteralPath (Join-Path $base '.setup/transaction.ini'))) 'commit clears transaction marker'
    }else{Assert (Test-Path -LiteralPath $active) 'previous matched runtime remains recoverable'}
    if(-not $SkipApplicationLaunch){$app=Launch $next}
    Quit $next
    Run-Setup $upgrade 'reinstall' $(if($MaintenanceActions){'repair'}else{'auto'})
    Assert ((Get-FileHash -LiteralPath (Join-Path $data 'configuration.ini')).Hash -eq $configHash) 'reinstall preserves data'
    if($MaintenanceActions){
        # Removal also works through an older package and never becomes a downgrade.
        $key=$registry.OpenSubKey($installKey,$true)
        try{$key.SetValue('Version','99.0.0')}finally{$key.Dispose()}
        Run-Setup $upgrade 'explicit-uninstall-from-older-setup' 'uninstall'
        Assert (-not(Test-Path -LiteralPath (Join-Path $base 'TypingVE.exe'))) 'maintenance removal does not reinstall payload'
        Assert (-not(Test-Path -LiteralPath (Join-Path $base 'unins000.dat'))) 'maintenance removal does not create uninstall metadata'
    }else{Uninstall}
    $owned=$false
    Assert (-not (Active)) 'uninstall removes owned registration'
    Assert (-not (Test-Path -LiteralPath $shortcut)) 'uninstall removes owned shortcut'
    if($DesktopShortcutChecks){Assert (-not(Test-Path -LiteralPath $desktop)) 'uninstall removes owned desktop shortcut'}
    $run=$registry.OpenSubKey($runKey)
    try {
        Assert ($null -eq $run.GetValue('TypingVEInstalled',$null)) 'uninstall removes matching installed startup only'
        Assert ($run.GetValue('Typing',$null) -eq $portableRun) 'portable startup registration preserved'
    }finally{$run.Dispose()}
    Assert ((Get-FileHash -LiteralPath (Join-Path $data 'configuration.ini')).Hash -eq $configHash) 'uninstall retains configuration'
    Assert (Test-Path -LiteralPath (Join-Path $data 'backups/user.txt')) 'uninstall retains user backups'
    Assert (Test-Path -LiteralPath $unknownProgram) 'uninstall retains unknown program-folder files'
    if($unknownRecovery){Assert (Test-Path -LiteralPath $unknownRecovery) 'uninstall retains unknown recovery-folder files'}
    if($DesktopShortcutChecks){
        Run-Setup $upgrade 'desktop-removal-ownership-install' 'auto' 'yes'
        Verify-Desktop $true
        $shell=New-Object -ComObject WScript.Shell
        $foreign=$shell.CreateShortcut($desktop);$foreign.TargetPath=Join-Path $env:WINDIR 'notepad.exe';$foreign.Save()
        $foreignHash=(Get-FileHash -LiteralPath $desktop).Hash
        Run-Setup $upgrade 'desktop-removal-preserves-unrelated' 'uninstall'
        $owned=$false
        Assert ((Get-FileHash -LiteralPath $desktop).Hash -eq $foreignHash) 'uninstall preserves replaced unrelated desktop shortcut'
        Remove-Item -LiteralPath $desktop
        Assert (-not(Active)) 'desktop ownership removal leaves no product registration'
    }
    foreach($previous in $baselineProcesses){
        $process=Get-Process -Id $previous.Id -ErrorAction Stop
        Assert ($process.StartTime -eq $previous.StartTime) 'pre-existing portable process preserved'
    }
    $result.result='PASS'
} finally {
    try{if($owned){Uninstall;if(Active){throw 'Owned product registration remains after uninstall.'};$owned=$false};$result.cleanup='owned installation removed; isolated data retained as evidence'}
    catch{$result.cleanup="BLOCKED: $($_.Exception.Message)"}
    if($DesktopShortcutChecks -and $foreignHash -and (Test-Path -LiteralPath $desktop) -and
        (Get-FileHash -LiteralPath $desktop).Hash -eq $foreignHash){Remove-Item -LiteralPath $desktop}
    $env:LOCALAPPDATA=$savedLocal
    $registry.Dispose()
    $result.checks=$checks.ToArray()
    $result.finishedUtc=[DateTime]::UtcNow.ToString('o')
    $result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $output 'results.json') -Encoding utf8
}
[pscustomobject]@{result=$result.result;checks=$checks.Count;report=(Join-Path $output 'results.json')}
