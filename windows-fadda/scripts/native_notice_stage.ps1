# Build and verify exact native x64 MSVC registry notice staging.
# No network hydration, no install/launch/sign/release; caller separately supplies an already hydrated locked Cargo cache.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Build','Verify')][string]$Mode,
    [Parameter(Mandatory)][string]$WorkRoot
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$target='x86_64-pc-windows-msvc'
$source=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
function PlainFile([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $f=Get-Item -LiteralPath $Path -Force
    return (-not $f.PSIsContainer -and -not $f.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and $f.Length -gt 0)
}
function OrdinaryDirectory([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
    $d=Get-Item -LiteralPath $Path -Force
    while ($null -ne $d) {
        if (-not $d.PSIsContainer -or $d.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { return $false }
        $d=$d.Parent
    }
    return $true
}
if (-not (OrdinaryDirectory $WorkRoot)) { throw 'Explicit staging workspace must exist and be an ordinary local directory, not a reparse path.' }
$work=(Get-Item -LiteralPath $WorkRoot).FullName
if ($work -notmatch '^[A-Za-z]:\\[^\\]+') { throw 'Expected explicit local non-volume-root workspace.' }
if (-not (OrdinaryDirectory $source)) { throw 'Source checkout must be ordinary.' }
$buildRoot=Join-Path $work 'build'
$stageRoot=Join-Path $work 'stage'
$payload=Join-Path $stageRoot 'payload'
$audit=Join-Path $stageRoot 'audit'
$pinPath=Join-Path $source 'installer\registry-notice-pins.json'
$lockPath=Join-Path $source 'Cargo.lock'
if (-not (PlainFile $pinPath) -or -not (PlainFile $lockPath)) { throw 'Missing pinned notice metadata or Cargo.lock.' }
$pins=Get-Content -LiteralPath $pinPath -Raw | ConvertFrom-Json
$pinHash=Hash $pinPath
$lockHash=Hash $lockPath
if ($pins.schema_version -ne 1 -or $pins.target -cne $target -or $pins.lock_sha256 -cne $lockHash -or
    $lockHash -cne 'bfc0a214ce87156b8ed62822be1bb2c0140c389a9e68f39f3e4e1e083f9ca7e7' -or
    $pins.registry_packages.Count -ne 12 -or $pins.license_files.Count -ne 25) {
    throw 'Registry notice pins/locked target changed; independent notice review required.'
}
function AssertClean {
    $status=(& git -C $source status --porcelain --untracked-files=all | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $status.Length -ne 0 -or (Hash $lockPath) -cne $lockHash -or (Hash $pinPath) -cne $pinHash) {
        throw 'Expected clean and unchanged pinned source/lock/notice inventory.'
    }
}
$sourceCommit=(& git -C $source rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $sourceCommit -notmatch '\A[0-9a-f]{40}\z') { throw 'Exact source commit not available.' }
AssertClean
$pinByPath=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
foreach ($x in $pins.license_files) {
    if ($x.path -notmatch '\Alicenses/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\z' -or $x.sha256 -notmatch '\A[0-9a-f]{64}\z' -or $x.bytes -le 0) { throw 'Invalid notice path/hash/size pin.' }
    $pinByPath.Add([string]$x.path,$x)
}
# The exact production [Files] rows must carry each original's static hash; no wildcard/skip.
$installer=Get-Content -LiteralPath (Join-Path $source 'installer\fadda.iss') -Raw
foreach ($x in $pins.license_files) {
    $rel=$x.path.Replace('/','\')
    $parent=$rel.Substring(0,$rel.LastIndexOf('\'))
    $row='Source: "{#FaddaNoticeRoot}\'+$rel+'"; DestDir: "{app}\'+$parent+'"; Flags: ignoreversion; Hash: "'+$x.sha256+'"'
    if ([regex]::Matches($installer,[regex]::Escape($row)).Count -ne 1) { throw ('Production installer notice row differs: '+$x.path) }
}
if ([regex]::Matches($installer,'(?m)^Source: "\{#FaddaNoticeRoot\}\\').Count -ne 26 -or
    [regex]::Matches($installer,'(?m)^Source: "\{#FaddaSourceExe\}".*; Hash: "\{#FaddaVerifiedPayloadSHA256\}"\r?$').Count -ne 2) {
    throw 'Expected exact 26 production notice rows and hash-bound native file branches.'
}
function Sorted-Manifest([object[]]$Items) {
    $keys=[Collections.Generic.List[string]]::new()
    $map=[Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach($item in $Items){$key=[string]$item.path;$keys.Add($key);$map.Add($key,$item)}
    $keys.Sort([StringComparer]::Ordinal)
    foreach($key in $keys){$map[$key]}
}
function Get-PayloadManifest([string]$Root) {
    if (-not (OrdinaryDirectory $Root)) { throw 'Payload root not ordinary.' }
    $entries=[Collections.Generic.List[object]]::new()
    $directories=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($item in @(Get-ChildItem -LiteralPath $Root -Force -Recurse)) {
        if ($item.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Payload has unsafe reparse point.' }
        $rel=$item.FullName.Substring($Root.Length+1).Replace('\','/')
        if ($item.PSIsContainer) {
            if ($rel -cne 'licenses' -and $rel -notmatch '\Alicenses/[A-Za-z0-9_.-]+\z') { throw 'Unexpected payload directory.' }
            [void]$directories.Add($rel)
            continue
        }
        if ($rel -cnotin @('fadda.exe','THIRD_PARTY_NOTICES.txt') -and -not $pinByPath.ContainsKey($rel)) { throw ('Unexpected payload file: '+$rel) }
        if (-not (PlainFile $item.FullName)) { throw 'Payload file is empty, missing or reparse.' }
        $entry=[ordered]@{path=$rel;bytes=$item.Length;sha256=(Hash $item.FullName)}
        if ($pinByPath.ContainsKey($rel)) {
            $p=$pinByPath[$rel]
            if ($entry.bytes -ne $p.bytes -or $entry.sha256 -cne $p.sha256) { throw ('Pinned original license mismatch: '+$rel) }
        }
        $entries.Add($entry)
    }
    if ($entries.Count -ne 27 -or $directories.Count -ne 13) { throw 'Exact 27-file payload and license directory inventory not present.' }
    $paths=@($entries | ForEach-Object {$_.path})
    if ($paths -cnotcontains 'fadda.exe' -or $paths -cnotcontains 'THIRD_PARTY_NOTICES.txt' -or
        @($pins.license_files | Where-Object {$paths -cnotcontains $_.path}).Count) { throw 'Missing expected payload path.' }
    @(Sorted-Manifest ($entries.ToArray()))
}
function IndexText([string]$NativeSHA,[object[]]$Registry) {
    $lines=[Collections.Generic.List[string]]::new()
    $lines.Add('Fadda native package — third-party registry dependency notices.')
    $lines.Add('Native unsigned build SHA-256: '+$NativeSHA)
    $lines.Add('Source commit: '+$sourceCommit)
    $lines.Add('Cargo.lock SHA-256: '+$lockHash)
    $lines.Add('Native target: '+$target)
    $lines.Add('Host build inputs and target-link inputs are listed separately; this is not a claim about literal redistributed machine code.')
    $lines.Add('This registry notice index is not an exhaustive Microsoft/OS/compiler/installer license or legal-compliance certification.')
    foreach($p in $Registry) {
        $root=$p.name+'-'+$p.version
        $lines.Add('')
        $lines.Add("$root — $($p.role) — $($p.license_expression)")
        foreach($n in $p.notice_files) {$lines.Add('licenses/'+$root+'/'+$n.name)}
    }
    return (($lines.ToArray() -join [string][char]10)+[string][char]10)
}
function CompilerReceiptText([object]$Receipt,[string]$AuditSHA) {
    return (@('[Build]','Schema=fadda-native-notice-stage-v1',('Target='+$target),('LockSHA256='+$lockHash),
        ('SourceCommit='+$sourceCommit),('NativeSHA256='+$Receipt.native_sha256),
        ('NoticeIndexSHA256='+$Receipt.notice_index_sha256),('RegistryPinsSHA256='+$pinHash),('AuditReceiptSHA256='+$AuditSHA)) -join ([string][char]13+[string][char]10))+([string][char]13+[string][char]10)
}
function AssertRegistryEqual([object[]]$Rows) {
    if ($Rows.Count -ne $pins.registry_packages.Count) { throw 'Compiled registry count mismatch.' }
    foreach($expected in $pins.registry_packages) {
        $m=@($Rows | Where-Object {$_.package_id -ceq $expected.package_id})
        if ($m.Count -ne 1) { throw 'Registry package identity absent/duplicate.' }
        $a=$m[0]
        foreach($field in @('package_id','name','version','role','source','archive_sha256','license_expression')) {
            if ($a.$field -cne $expected.$field) { throw ('Registry identity/role/license changed: '+$expected.name+'/'+$field) }
        }
        if ((@($a.observed_features) -join '|') -cne (@($expected.observed_features) -join '|') -or
            $a.notice_files.Count -ne $expected.notice_files.Count) { throw ('Registry features/license names changed: '+$expected.name) }
        foreach($n in $expected.notice_files) {
            $q=@($a.notice_files|Where-Object {$_.name -ceq $n.name})
            if ($q.Count -ne 1 -or $q[0].bytes -ne $n.bytes -or $q[0].sha256 -cne $n.sha256) { throw ('Registry license original differs: '+$expected.name+'/'+$n.name) }
        }
    }
}
function Read-BuildRegistry([object]$Metadata,[object[]]$Messages,[string]$OutputRoot) {
    $finish=@($Messages|Where-Object {$_.reason -ceq 'build-finished'})
    if ($finish.Count -ne 1 -or -not $finish[0].success) { throw 'Successful frozen build receipt missing.' }
    $arts=@($Messages|Where-Object {$_.reason -ceq 'compiler-artifact'})
    $packages=@{}
    foreach($p in $Metadata.packages){$packages[[string]$p.id]=$p}
    $built=@{}
    foreach($a in $arts){
        $id=[string]$a.package_id
        if(-not $packages.ContainsKey($id)){throw 'Unknown compiled package identity.'}
        if($null -ne $packages[$id].source){
            if(-not $built.ContainsKey($id)){$built[$id]=@()}
            $built[$id]+=$a
        }
    }
    if($built.Count -ne 12){throw 'Unexpected actual compiled registry inventory.'}
    $targetPrefix=(Join-Path $OutputRoot "$target\release")+'\'
    $hostPrefix=(Join-Path $OutputRoot 'release')+'\'
    $registryInputs=[Collections.Generic.List[object]]::new()
    foreach($r in $pins.registry_packages) {
        if(-not $built.ContainsKey([string]$r.package_id)){throw ('Missing compiled crate: '+$r.name)}
        $id=[string]$r.package_id;$pkg=$packages[$id]
        if($pkg.name -cne $r.name -or $pkg.version -cne $r.version -or $pkg.source -cne $r.source -or
            $pkg.license -cne $r.license_expression -or $null -ne $pkg.license_file) { throw ('Metadata license/identity mismatch: '+$r.name) }
        $libs=@($built[$id]|Where-Object {$_.target.kind -contains 'lib' -or $_.target.kind -contains 'proc-macro'})
        if(-not $libs.Count){throw 'Missing compiled library artifact.'}
        $prefix=if($r.role -ceq 'target-link-input'){$targetPrefix}else{$hostPrefix}
        $files=@($libs|ForEach-Object {$_.filenames})
        if(-not $files.Count -or @($files|Where-Object {-not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)}).Count) {
            throw ('Compiled host/target role differs: '+$r.name)
        }
        if($r.role -ceq 'host-proc-macro' -and -not @($libs|Where-Object {$_.target.kind -contains 'proc-macro'}).Count){throw 'Expected proc macro.'}
        $features=@($libs|ForEach-Object {$_.features}|Sort-Object -Unique)
        if(($features -join '|') -cne (@($r.observed_features) -join '|')){throw ('Compiled registry feature set changed: '+$r.name)}
        $registryInputs.Add([ordered]@{pin=$r;manifest_path=$pkg.manifest_path;observed_features=$features})
    }
    $native=@($arts|Where-Object {$_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable})
    $exe=Join-Path $targetPrefix 'fadda.exe'
    if($native.Count -ne 1 -or $native[0].fresh -or $native[0].executable -ine $exe) {throw 'Exact fresh locked native artifact absent.'}
    [pscustomobject]@{inputs=$registryInputs.ToArray();native_path=$exe;artifact_count=$arts.Count}
}
function VerifyStage {
    if (-not (OrdinaryDirectory $stageRoot) -or -not (OrdinaryDirectory $audit) -or -not (OrdinaryDirectory $payload)) { throw 'Staging receipt/payload directories absent.' }
    $receiptPath=Join-Path $audit 'native-stage.json'
    $iniPath=Join-Path $audit 'compiler-pins.ini'
    foreach($file in @($receiptPath,$iniPath,(Join-Path $audit 'build.jsonl'),(Join-Path $audit 'metadata.json'),(Join-Path $audit 'dependency-tree.txt'),(Join-Path $audit 'build-verbose.txt'))){
        if(-not (PlainFile $file)){throw 'Missing or unsafe bound audit file.'}
    }
    $receipt=Get-Content -LiteralPath $receiptPath -Raw|ConvertFrom-Json
    if($receipt.schema_version -ne 1 -or $receipt.source_commit -cne $sourceCommit -or $receipt.target -cne $target -or
        $receipt.lock_sha256 -cne $lockHash -or $receipt.registry_pins_sha256 -cne $pinHash -or
        $receipt.build_ledger_sha256 -cne (Hash (Join-Path $audit 'build.jsonl')) -or
        $receipt.metadata_sha256 -cne (Hash (Join-Path $audit 'metadata.json')) -or
        $receipt.dependency_tree_sha256 -cne (Hash (Join-Path $audit 'dependency-tree.txt')) -or
        $receipt.verbose_sha256 -cne (Hash (Join-Path $audit 'build-verbose.txt'))) {throw 'Build/lock/source/audit receipt does not match exact stage.'}
    AssertRegistryEqual $receipt.registry_packages
    $metadata=Get-Content -LiteralPath (Join-Path $audit 'metadata.json') -Raw|ConvertFrom-Json
    $messages=@(Get-Content -LiteralPath (Join-Path $audit 'build.jsonl')|Where-Object {$_.StartsWith('{')}|ForEach-Object {$_|ConvertFrom-Json})
    $observed=Read-BuildRegistry $metadata $messages $receipt.build_output_root
    if($observed.native_path -cne $receipt.original_build_executable -or $observed.artifact_count -ne $receipt.artifact_count){throw 'Audit native/compiled artifact ledger mismatch.'}
    $manifest=@(Get-PayloadManifest $payload)
    $received=@(Sorted-Manifest $receipt.payload_manifest)
    if($manifest.Count -ne $received.Count){throw 'Receipt payload count differs.'}
    for($i=0;$i -lt $manifest.Count;$i++){
        if($manifest[$i].path -cne $received[$i].path -or $manifest[$i].bytes -ne $received[$i].bytes -or $manifest[$i].sha256 -cne $received[$i].sha256){throw 'Exact stage manifest verification failed.'}
    }
    $nativePath=Join-Path $payload 'fadda.exe';$indexPath=Join-Path $payload 'THIRD_PARTY_NOTICES.txt'
    if((Hash $nativePath) -cne $receipt.native_sha256 -or (Get-Item -LiteralPath $nativePath).Length -ne $receipt.native_bytes -or
        (Hash $indexPath) -cne $receipt.notice_index_sha256 -or
        [IO.File]::ReadAllText($indexPath,[Text.UTF8Encoding]::new($false,$true)) -cne (IndexText $receipt.native_sha256 $receipt.registry_packages)){throw 'Exact native or index receipt mismatch.'}
    $receiptHash=Hash $receiptPath
    if([IO.File]::ReadAllText($iniPath,[Text.UTF8Encoding]::new($false,$true)) -cne (CompilerReceiptText $receipt $receiptHash)){throw 'Compiler build receipt differs from verified source/native/index/audit.'}
    AssertClean
    [pscustomobject]@{
        payload_root=$payload;native_path=$nativePath;native_sha256=$receipt.native_sha256;notice_index_sha256=$receipt.notice_index_sha256
        compiler_receipt=$iniPath;compiler_receipt_sha256=(Hash $iniPath);audit_receipt=$receiptPath;audit_receipt_sha256=$receiptHash
        payload_manifest=$manifest;registry_packages=$receipt.registry_packages;source_commit=$sourceCommit;lock_sha256=$lockHash
        actual_install_payload_observed=$false;legal_compliance_certified=$false
    }
}
if($Mode -ceq 'Verify'){VerifyStage;return}
# Build mode consumes only an already hydrated lock/cache and writes into fresh named children.
if(@(Get-ChildItem -LiteralPath $work -Force).Count){throw 'Build work root must be fresh and empty.'}
if(@(@($env:RUSTFLAGS,$env:CARGO_ENCODED_RUSTFLAGS,$env:CARGO_BUILD_TARGET,$env:RUSTC_WRAPPER,$env:RUSTC_WORKSPACE_WRAPPER,
    $env:CARGO_BUILD_RUSTC_WRAPPER,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS,$env:LINK,$env:_LINK_)|Where-Object {-not [string]::IsNullOrEmpty($_)}).Count){
    throw 'Unsupported product flag/cache override for known notice inventory.'
}
$cargoHome=if($env:CARGO_HOME){$env:CARGO_HOME}else{Join-Path ([Environment]::GetFolderPath('UserProfile')) '.cargo'}
$cache=Join-Path $cargoHome 'registry\cache'
if(-not (OrdinaryDirectory $cache)){throw 'Existing locked Cargo archive cache unavailable.'}
# Validate actual Rust target; product config is GNU-only CRT override, not this MSVC target.
$rust=(& rustc -vV|Out-String).Trim()
if($LASTEXITCODE -ne 0 -or ($rust-split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc'){throw 'Expected x64 MSVC Rust host.'}
$cfg=@(& rustc --print cfg --target $target)
if($LASTEXITCODE -ne 0 -or $cfg -cnotcontains 'target_arch="x86_64"' -or $cfg -cnotcontains 'target_env="msvc"' -or $cfg -ccontains 'target_feature="crt-static"'){throw 'Expected default x64 dynamic CRT target.'}
if($env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER){
    $link=$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER
    if($link -notmatch '^[A-Za-z]:\\' -or -not (PlainFile $link) -or [IO.Path]::GetFileName($link) -ine 'link.exe'){throw 'Explicit linker override must be ordinary official link.exe.'}
    $sig=Get-AuthenticodeSignature -LiteralPath $link
    if($sig.Status -ne 'Valid' -or -not $sig.SignerCertificate -or $sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -cne 'Microsoft Corporation'){throw 'Explicit linker signature not verified.'}
}
[void](New-Item -ItemType Directory -Path $buildRoot,$stageRoot)
[void](New-Item -ItemType Directory -Path $payload,$audit)
[void](New-Item -ItemType Directory -Path (Join-Path $payload 'licenses'))
$oldTarget=[Environment]::GetEnvironmentVariable('CARGO_TARGET_DIR')
$oldOffline=[Environment]::GetEnvironmentVariable('CARGO_NET_OFFLINE')
Push-Location -LiteralPath $source
try {
    $env:CARGO_TARGET_DIR=$buildRoot
    $env:CARGO_NET_OFFLINE='true'
    $metaPath=Join-Path $audit 'metadata.json'
    & cargo metadata --manifest-path crates/fadda-cli/Cargo.toml --format-version 1 --filter-platform $target --frozen|Set-Content -LiteralPath $metaPath -Encoding utf8NoBOM
    if($LASTEXITCODE -ne 0){throw 'Frozen Cargo metadata failed; no dependency download.'}
    $treePath=Join-Path $audit 'dependency-tree.txt'
    & cargo tree -p fadda --target $target --edges normal,build --no-dedupe --frozen|Set-Content -LiteralPath $treePath -Encoding utf8NoBOM
    if($LASTEXITCODE -ne 0){throw 'Frozen Cargo tree failed.'}
    $buildPath=Join-Path $audit 'build.jsonl'
    $verbosePath=Join-Path $audit 'build-verbose.txt'
    & cargo build -p fadda --release --bin fadda --target $target --frozen -vv --message-format=json 2> $verbosePath|Set-Content -LiteralPath $buildPath -Encoding utf8NoBOM
    if($LASTEXITCODE -ne 0){throw 'Frozen native build failed; no package stage accepted.'}
    AssertClean
    $metadata=Get-Content -LiteralPath $metaPath -Raw|ConvertFrom-Json
    $messages=@(Get-Content -LiteralPath $buildPath|Where-Object {$_.StartsWith('{')}|ForEach-Object {$_|ConvertFrom-Json})
    $obs=Read-BuildRegistry $metadata $messages $buildRoot
    if(-not(PlainFile $obs.native_path)){throw 'Exact native build executable absent.'}
    $exeInfo=Get-Item -LiteralPath $obs.native_path
    $nativeHash=Hash $obs.native_path
    $assets=@(Get-ChildItem -LiteralPath $buildRoot -File -Recurse -Filter 'embedded_assets.rs')
    if($assets.Count -ne 1){throw 'Expected exact absent native developer web assets.'}
    $assetText=Get-Content -LiteralPath $assets[0].FullName -Raw
    if($assetText -match 'include_bytes!' -or $assetText -notmatch 'let _ = path;' -or $assetText -notmatch 'None'){throw 'Unexpected native embedded assets require independent notice inventory.'}
    $finalRust=@(Get-Content -LiteralPath $verbosePath|Where-Object {$_ -match 'Running ' -and $_ -match '(?:^|\s)--crate-name fadda(?:\s|$)' -and $_ -match '(?:^|\s)--crate-type bin(?:\s|$)'})
    if($finalRust.Count -ne 1 -or -not $finalRust[0].Contains(('--target '+$target),[StringComparison]::Ordinal)){throw 'Exact final target compile command not observed.'}
    if($env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER -and -not $finalRust[0].Contains(('linker='+$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER),[StringComparison]::OrdinalIgnoreCase)){throw 'Explicit linker not observed in actual final command.'}
    $registry=[Collections.Generic.List[object]]::new()
    Add-Type -AssemblyName System.Formats.Tar
function Read-Licenses([string]$Archive,[string]$ArchiveRoot,[string[]]$Names,[string]$Dest) {
    $found = @{}
    $prefix = $ArchiveRoot + '/'
    $file = [IO.File]::OpenRead($Archive)
    try {
        $gzip = [IO.Compression.GZipStream]::new($file,[IO.Compression.CompressionMode]::Decompress)
        try {
            $tar = [System.Formats.Tar.TarReader]::new($gzip,$true)
            try {
                while ($null -ne ($entry = $tar.GetNextEntry($false))) {
                    $name = [string]$entry.Name
                    if (-not $name.StartsWith($prefix,[StringComparison]::Ordinal)) { continue }
                    $rel = $name.Substring($prefix.Length)
                    if ($rel.Contains('/') -or $rel.Contains('\')) { continue }
                    if ($rel -cnotin $Names) {
                        if ($rel -match '\A(?:LICENSE|LICENCE|NOTICE|COPYRIGHT)(?:[-_.].*)?\z') {
                            throw 'Unexpected root notice requires review.'
                        }
                        continue
                    }
                    if ($found.ContainsKey($rel) -or $entry.EntryType.ToString() -notin @('RegularFile','V7RegularFile') -or
                        $null -eq $entry.DataStream -or $entry.Length -le 0 -or $entry.Length -gt 131072) {
                        throw 'Invalid/duplicate expected license entry.'
                    }
                    $destFile = Join-Path $Dest $rel
                    $out = [IO.File]::Open($destFile,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write)
                    try { $entry.DataStream.CopyTo($out) } finally { $out.Dispose() }
                    if ((Get-Item -LiteralPath $destFile).Length -ne $entry.Length) { throw 'License entry length mismatch.' }
                    $found[$rel] = [ordered]@{ name=$rel; bytes=$entry.Length; sha256=(Hash $destFile) }
                }
            } finally { $tar.Dispose() }
        } finally { $gzip.Dispose() }
    } finally { $file.Dispose() }
    if ($found.Count -ne $Names.Count -or @($Names | Where-Object { -not $found.ContainsKey($_) }).Count) {
        throw 'Required locked license text missing.'
    }
    foreach ($name in $Names) { $found[$name] }
}

    foreach($registryInput in $obs.inputs){
        $p=$registryInput.pin;$rootName=$p.name+'-'+$p.version
        $archivePaths=@(Get-ChildItem -LiteralPath $cache -Directory|ForEach-Object {if(-not (OrdinaryDirectory $_.FullName)){throw 'Registry cache contains an unsafe directory.'};Join-Path $_.FullName ($rootName+'.crate')}|Where-Object {Test-Path -LiteralPath $_ -PathType Leaf})
        if($archivePaths.Count -ne 1 -or -not (PlainFile $archivePaths[0]) -or (Hash $archivePaths[0]) -cne $p.archive_sha256){throw ('Locked registry archive differs: '+$p.name)}
        $dest=Join-Path (Join-Path $payload 'licenses') $rootName
        [void](New-Item -ItemType Directory -Path $dest)
        $texts=@(Read-Licenses $archivePaths[0] $rootName ([string[]]@($p.notice_files|ForEach-Object {$_.name})) $dest)
        $sourceDir=Split-Path -Parent $registryInput.manifest_path
        if(-not(OrdinaryDirectory $sourceDir)){throw 'Unpacked registry source directory not ordinary.'}
        foreach($t in $texts){
            $actual=@($p.notice_files|Where-Object {$_.name -ceq $t.name})
            $cached=Join-Path $sourceDir $t.name
            if($actual.Count -ne 1 -or $t.bytes -ne $actual[0].bytes -or $t.sha256 -cne $actual[0].sha256 -or
                -not (PlainFile $cached) -or (Hash $cached) -cne $t.sha256){throw ('Original verified license text differs: '+$p.name+'/'+$t.name)}
        }
        if((Hash $archivePaths[0]) -cne $p.archive_sha256){throw 'Locked archive changed during extraction.'}
        $registry.Add([ordered]@{package_id=$p.package_id;name=$p.name;version=$p.version;role=$p.role;source=$p.source;archive_sha256=$p.archive_sha256;
            license_expression=$p.license_expression;observed_features=$registryInput.observed_features;notice_files=$texts})
    }
    AssertRegistryEqual ($registry.ToArray())
    Copy-Item -LiteralPath $obs.native_path -Destination (Join-Path $payload 'fadda.exe')
    if((Hash (Join-Path $payload 'fadda.exe')) -cne $nativeHash -or (Hash $obs.native_path) -cne $nativeHash){throw 'Native build/staging byte hash mismatch.'}
    $indexPath=Join-Path $payload 'THIRD_PARTY_NOTICES.txt'
    [IO.File]::WriteAllText($indexPath,(IndexText $nativeHash ($registry.ToArray())),[Text.UTF8Encoding]::new($false))
    $manifest=@(Get-PayloadManifest $payload)
    $receipt=[ordered]@{
        schema_version=1;source_commit=$sourceCommit;target=$target;lock_sha256=$lockHash;registry_pins_sha256=$pinHash
        build_output_root=$buildRoot;original_build_executable=$obs.native_path;native_sha256=$nativeHash;native_bytes=$exeInfo.Length
        notice_index_sha256=(Hash $indexPath);build_ledger_sha256=(Hash $buildPath);metadata_sha256=(Hash $metaPath)
        dependency_tree_sha256=(Hash $treePath);verbose_sha256=(Hash $verbosePath);artifact_count=$obs.artifact_count
        rustc_verbose=$rust;default_dynamic_target=$true;generated_assets_sha256=(Hash $assets[0].FullName);embedded_assets='generated_none'
        registry_packages=$registry.ToArray();payload_manifest=$manifest
    }
    $receiptPath=Join-Path $audit 'native-stage.json'
    $receipt|ConvertTo-Json -Depth 12|Set-Content -LiteralPath $receiptPath -Encoding utf8NoBOM
    $iniPath=Join-Path $audit 'compiler-pins.ini'
    [IO.File]::WriteAllText($iniPath,(CompilerReceiptText $receipt (Hash $receiptPath)),[Text.UTF8Encoding]::new($false))
} finally {
    Pop-Location
    [Environment]::SetEnvironmentVariable('CARGO_TARGET_DIR',$oldTarget)
    [Environment]::SetEnvironmentVariable('CARGO_NET_OFFLINE',$oldOffline)
}
VerifyStage
