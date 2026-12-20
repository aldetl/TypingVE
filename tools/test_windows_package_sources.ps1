# Focused source-identity regressions; no compilation, installation or publication.
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'windows_package_common.ps1')
$fixture = Join-Path $projectRoot ('target/source-guard-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path (Join-Path $fixture 'src') -Force | Out-Null
$relative = $fixture.Substring($projectRoot.Length+1).Replace('\','/')
$paths = @("$relative/Cargo.lock", "$relative/src", "$relative/build.rs")
[IO.File]::WriteAllText((Join-Path $fixture 'Cargo.lock'), 'locked')
[IO.File]::WriteAllText((Join-Path $fixture 'src/main.rs'), 'original')
function Snapshot { Get-SourceIdentity $projectRoot $paths }
function Must-Fail([scriptblock]$Action, [string]$Expected) {
    try { & $Action } catch { if ($_.Exception.Message -like "*$Expected*") { return }; throw }
    throw "Expected failure: $Expected"
}
$before = Snapshot
Assert-WindowsPackageSourcesStable $before (Snapshot)
[IO.File]::WriteAllText((Join-Path $fixture 'src/main.rs'), 'changed')
Must-Fail { Assert-WindowsPackageSourcesStable $before (Snapshot) } 'Source inputs changed'
[IO.File]::WriteAllText((Join-Path $fixture 'src/main.rs'), 'original')
Assert-WindowsPackageSourcesStable $before (Snapshot)
[IO.File]::WriteAllText((Join-Path $fixture 'src/added.rs'), 'addition')
Must-Fail { Assert-WindowsPackageSourcesStable $before (Snapshot) } 'Source inputs changed'
# Only these exact task-owned fixture files are removed; retain the fixture/log.
Remove-Item -LiteralPath (Join-Path $fixture 'src/added.rs')
Remove-Item -LiteralPath (Join-Path $fixture 'src/main.rs')
Must-Fail { Assert-WindowsPackageSourcesStable $before (Snapshot) } 'Source inputs changed'
[IO.File]::WriteAllText((Join-Path $fixture 'src/main.rs'), 'original')
[IO.File]::WriteAllText((Join-Path $fixture 'build.rs'), 'new build input')
Must-Fail { Assert-WindowsPackageSourcesStable $before (Snapshot) } 'Source inputs changed'
Remove-Item -LiteralPath (Join-Path $fixture 'build.rs')
[IO.File]::WriteAllText((Join-Path $fixture 'Cargo.sync-conflict-test.lock'), 'conflict')
Must-Fail { Snapshot } 'source sync conflicts'
if (-not (Test-Path -LiteralPath (Join-Path $fixture 'Cargo.sync-conflict-test.lock'))) { throw 'Conflict was modified' }
Remove-Item -LiteralPath (Join-Path $fixture 'Cargo.sync-conflict-test.lock')
[IO.File]::WriteAllText((Join-Path $fixture 'src/other.sync-conflict-test.rs'), 'conflict')
Must-Fail { Snapshot } 'source sync conflicts'
Remove-Item -LiteralPath (Join-Path $fixture 'src/other.sync-conflict-test.rs')
# An unrelated conflict outside selected input scopes must not invalidate identity.
[IO.File]::WriteAllText((Join-Path $fixture 'unrelated.sync-conflict-test.md'), 'unrelated')
Assert-WindowsPackageSourcesStable $before (Snapshot)
# Execute the producer's actual preflight statements, stopping before tests/build.
# Mock only cargo metadata and use real source snapshots over disposable inputs.
$storeScript = Join-Path $PSScriptRoot 'package_store.ps1'
$storeText = [IO.File]::ReadAllText($storeScript)
$storeAst = [Management.Automation.Language.Parser]::ParseFile($storeScript, [ref]$null, [ref]$null)
$storeTry = @($storeAst.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.TryStatementAst] })
if ($storeTry.Count -ne 1) { throw 'Cannot locate Store production preflight' }
$preflightStart = $storeTry[0].Body.Extent.StartOffset + 1
$preflightStop = $storeText.IndexOf('    & cargo test -p typing-host', $preflightStart)
if ($preflightStop -lt $preflightStart) { throw 'Cannot bound Store preflight before compilation' }
$storePreflight = [scriptblock]::Create($storeText.Substring($preflightStart, $preflightStop-$preflightStart))
$storeFixture = Join-Path $fixture 'store-preflight'
New-Item -ItemType Directory -Path (Join-Path $storeFixture 'inputsim') -Force | Out-Null
[IO.File]::WriteAllText((Join-Path $storeFixture 'inputsim/Cargo.toml'), 'dependency fixture')
function Invoke-StorePreflightFixture([string]$InitialVersion, [bool]$MutateDuringMetadata) {
    $projectRoot = $storeFixture
    $InputSimManifest = Join-Path $storeFixture 'inputsim/Cargo.toml'
    $OutputRoot = 'candidate'
    $Development = $true
    $versionFile = Join-Path $storeFixture 'Cargo.toml'
    [IO.File]::WriteAllText($versionFile, $InitialVersion)
    function cargo {
        param([Parameter(ValueFromRemainingArguments=$true)][string[]]$Arguments)
        if ($Arguments[0] -ne 'metadata') { throw 'Preflight unexpectedly invoked a build/test command' }
        $readVersion = [IO.File]::ReadAllText($versionFile)
        if ($MutateDuringMetadata) { [IO.File]::WriteAllText($versionFile, '1.7.0') }
        $global:LASTEXITCODE = 0
        @{packages=@(@{name='typing-windows'; version=$readVersion})} | ConvertTo-Json -Depth 5 -Compress
    }
    . $storePreflight
    $after = [ordered]@{typing=(Get-SourceIdentity $projectRoot $typingPaths); inputsim=(Get-SourceIdentity $inputRoot $inputPaths)}
    [pscustomobject]@{version=$version; packageVersion=$packageVersion; before=$sources; after=$after}
}
$stableStore = Invoke-StorePreflightFixture '1.6.0' $false
Assert-WindowsPackageSourcesStable $stableStore.before $stableStore.after
if ($stableStore.version -ne '1.6.0' -or $stableStore.packageVersion -ne '1.6.0.0') { throw 'Stable Store version mismatch' }
$changedStore = Invoke-StorePreflightFixture '1.6.0' $true
Must-Fail { Assert-WindowsPackageSourcesStable $changedStore.before $changedStore.after } 'Source inputs changed'
$newStableStore = Invoke-StorePreflightFixture '1.7.0' $false
Assert-WindowsPackageSourcesStable $newStableStore.before $newStableStore.after
if ($newStableStore.version -ne '1.7.0' -or $newStableStore.packageVersion -ne '1.7.0.0') { throw 'New stable Store version mismatch' }

# Check both repositories, empty/original extensions, multiple dots and case.
foreach ($case in @(
    @{root=$fixture; source='LICENSE'; conflict='LICENSE.sync-conflict-test'},
    @{root=$fixture; source='NOTICE'; conflict='NOTICE.sync-conflict-test'},
    @{root=(Join-Path $storeFixture 'inputsim'); source='LICENSE'; conflict='LICENSE.sync-conflict-test'},
    @{root=$fixture; source='archive.tar.gz'; conflict='archive.tar.sync-conflict-test.gz'},
    @{root=$fixture; source='build.rs'; conflict='BUILD.sync-conflict-test.RS'}
)) {
    $selected = Join-Path $case.root $case.source
    $conflict = Join-Path $case.root $case.conflict
    [IO.File]::WriteAllText($selected, 'selected input')
    $caseBefore = Get-SourceIdentity $case.root @($case.source)
    [IO.File]::WriteAllText($conflict, 'unresolved alternative')
    Must-Fail { Get-SourceIdentity $case.root @($case.source) } 'source sync conflicts'
    if ([IO.File]::ReadAllText($conflict) -ne 'unresolved alternative') { throw 'Conflict was modified' }
    Remove-Item -LiteralPath $conflict
    Assert-WindowsPackageSourcesStable $caseBefore (Get-SourceIdentity $case.root @($case.source))
}
# A conflict for LICENSE.md is outside a scope selecting only LICENSE.
[IO.File]::WriteAllText((Join-Path $fixture 'LICENSE.sync-conflict-test.md'), 'different original extension')
$null = Get-SourceIdentity $fixture @('LICENSE')

# Windows source-name matching must not change with the caller's UI culture.
$cultureConflict = Join-Path $fixture 'license_culture.sync-conflict-test'
[IO.File]::WriteAllText((Join-Path $fixture 'LICENSE_CULTURE'), 'selected input')
[IO.File]::WriteAllText($cultureConflict, 'culture-independent conflict')
$savedCulture = [Globalization.CultureInfo]::CurrentCulture
try {
    [Globalization.CultureInfo]::CurrentCulture = [Globalization.CultureInfo]::GetCultureInfo('tr-TR')
    Must-Fail { Get-SourceIdentity $fixture @('LICENSE_CULTURE') } 'source sync conflicts'
    if ([IO.File]::ReadAllText($cultureConflict) -ne 'culture-independent conflict') { throw 'Conflict was modified' }
} finally { [Globalization.CultureInfo]::CurrentCulture = $savedCulture }
Remove-Item -LiteralPath $cultureConflict

$result = [ordered]@{result='passed'; checks=@('stable','edit','addition','removal','optional-build-script-addition','root-sibling-conflict','nested-conflict','unrelated-conflict','store-stable-metadata','store-metadata-race','store-changed-baseline-version','extensionless-license-conflict','extensionless-notice-conflict','dependency-extensionless-conflict','multi-extension-conflict','case-insensitive-conflict','unrelated-extension-conflict','culture-independent-conflict'); fixture=$fixture}
$result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $fixture 'results.json') -Encoding utf8
$result | ConvertTo-Json -Depth 5
