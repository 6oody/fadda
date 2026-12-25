# Reviewed four generated-file mutations, one exact disposable 262k NTFS source.
# No arbitrary target or cache path; no user/system/physical source.
param([Parameter(Mandatory)][string]$RunnerEnvironment)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
if (-not $IsWindows -or $RunnerEnvironment -cne 'github-hosted' -or
    $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:RUNNER_OS -cne 'Windows' -or $env:RUNNER_ARCH -cne 'X64' -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or $env:GITHUB_EVENT_NAME -cne 'push' -or
    $env:GITHUB_REF -cne 'refs/heads/dot/fadda-candidate-coverage-owned-262k-20261225' -or
    $env:GITHUB_WORKFLOW_REF -cne "$env:GITHUB_REPOSITORY/.github/workflows/r39-candidate-coverage-owned-262k.yml@$env:GITHUB_REF" -or
    $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or $env:GITHUB_WORKFLOW_SHA -cne $env:GITHUB_SHA -or
    $env:GITHUB_RUN_ID -cnotmatch '^[1-9][0-9]*$' -or $env:GITHUB_RUN_ATTEMPT -cnotmatch '^[1-9][0-9]*$' -or
    $env:SystemDrive -notmatch '^[A-Za-z]:$' -or -not $env:RUNNER_TEMP) {
    throw 'Reviewed warm mutation context refused'
}
$checkout=Split-Path -Parent $PSScriptRoot
$head=(& git -C $checkout rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $env:GITHUB_SHA) { throw 'Reviewed checkout changed' }
$parent=(& git -C $checkout rev-parse 'HEAD^' | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $parent -cne 'babdc673429f95b68dd988c56131306a47d20d45') {
    throw 'Reviewed warm mutation test not directly based on exact prior 262k parent'
}
foreach ($name in @('FADDA_DATA_DIR','FADDA_CAPTURE_ANALYZE_METRICS','FADDA_CAPTURE_USN_FIXTURE',
    'FADDA_CI_WALK_PROFILE','FADDA_CI_WALK_GUID','FADDA_CI_WALK_VARIANT','FADDA_CI_WALK_REPEAT_SLOT','FADDA_CI_MFT_PROFILE','FADDA_CI_MFT_CHUNK','FADDA_CI_USN_MUTATION_PROOF')) {
    if (Test-Path -LiteralPath "Env:$name") { throw 'Unexpected inherited fixture environment' }
}
foreach ($letter in @('G','X')) {
    if ((Get-PSDrive -Name $letter -ErrorAction SilentlyContinue) -or
        (Test-Path -LiteralPath ('{0}:\' -f $letter)) -or "$($letter):" -eq $env:SystemDrive) {
        throw 'G or X already occupied/system; no fixture provisioned'
    }
}
$temp=Get-Item -LiteralPath $env:RUNNER_TEMP -Force
$tempRoot=[IO.Path]::GetPathRoot($temp.FullName)
if (-not $temp.PSIsContainer -or ($temp.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $tempRoot -cnotmatch '^[A-Z]:\\$' -or $tempRoot.Substring(0,2) -eq $env:SystemDrive) {
    throw 'Reviewed phase fixture requires local non-system runner-temp'
}
$tempDrive=[IO.DriveInfo]::new($tempRoot)
if (-not $tempDrive.IsReady -or $tempDrive.DriveType -ne [IO.DriveType]::Fixed -or
    $tempDrive.AvailableFreeSpace -lt 12GB) { throw 'Reviewed 262k runner-temp capacity refused' }
$tempFree=$tempDrive.AvailableFreeSpace
. (Join-Path $PSScriptRoot 'assert_r39_owned_perf_scope.ps1')
$script:stageClock=[Diagnostics.Stopwatch]::StartNew()
function Assert-Budget([switch]$Setup,[switch]$BeforeChild) {
    $seconds=$script:stageClock.Elapsed.TotalSeconds
    if ($seconds -ge 1080 -or ($Setup -and $seconds -ge 420) -or ($BeforeChild -and $seconds -ge 950)) {
        throw 'Reviewed 262k phase fixture deadline exhausted'
    }
}
# Exact original reviewed provisioner, with its identity-rebinding path fixed on.
$VerifyOwnedRepeatBenchmark=$true
$VerifyRecommendations=$false
function Get-VerifiedFixtureVolume([string]$imagePath, [string]$label) {
    $image = Get-DiskImage -ImagePath $imagePath
    if (-not $image.Attached) { throw "Fixture image is no longer attached: $label" }
    $disks = @($image | Get-Disk)
    if ($disks.Count -ne 1 -or $disks[0].IsBoot -or $disks[0].IsSystem) {
        throw "Cannot uniquely identify a non-system disk for fixture $label"
    }
    $partitions = @(Get-Partition -DiskNumber $disks[0].Number |
        Where-Object { $_.DriveLetter -match '^[D-Z]$' })
    if ($partitions.Count -ne 1) { throw "Fixture $label lacks a unique drive letter" }
    $volume = Get-Volume -Partition $partitions[0]
    if ($volume.FileSystemLabel -ne $label -or $volume.FileSystem -ne 'NTFS' -or
        -not $volume.UniqueId -or $volume.DriveLetter -notmatch '^[D-Z]$' -or
        ("{0}:" -f $volume.DriveLetter) -eq $env:SystemDrive) {
        throw "Fixture $label is not a verified non-system NTFS volume"
    }
    return $volume
}

function New-DisposableNtfsVolume([string]$imagePath, [int]$sizeMiB, [string]$label, [string]$requiredLetter = '') {
    if (Test-Path -LiteralPath $imagePath) { throw 'Refusing to reuse an image' }
    $dp = "$imagePath.diskpart"
    @(
        ('create vdisk file="{0}" maximum={1} type=expandable' -f $imagePath, $sizeMiB)
        ('select vdisk file="{0}"' -f $imagePath)
        'attach vdisk'
    ) | Set-Content -LiteralPath $dp -Encoding ascii
    $diskpartOutput = & diskpart.exe /s $dp
    $diskpartExit = $LASTEXITCODE
    if (-not $VerifyRecommendations) { $diskpartOutput | Out-Host }
    if ($diskpartExit -ne 0) { throw "DiskPart could not attach $label" }

    $image = Get-DiskImage -ImagePath $imagePath
    $disks = @($image | Get-Disk)
    # No volume operations until the exact new image resolves to one fresh RAW disk.
    if (-not $image.Attached -or $disks.Count -ne 1 -or
        $disks[0].IsBoot -or $disks[0].IsSystem -or $disks[0].PartitionStyle -ne 'RAW' -or
        $disks[0].Size -ne ($sizeMiB * 1MB)) {
        throw "Fresh disposable image identity was not verified: $label"
    }
    $disk = Initialize-Disk -InputObject $disks[0] -PartitionStyle GPT -PassThru
    if ($VerifyOwnedRepeatBenchmark) {
        # Rebind to the exact invocation-owned image before using a disk number.
        $image = Get-DiskImage -ImagePath $imagePath
        $liveDisks = @($image | Get-Disk)
        if (-not $image.Attached -or $liveDisks.Count -ne 1 -or
            $liveDisks[0].IsBoot -or $liveDisks[0].IsSystem -or $liveDisks[0].Size -ne ($sizeMiB * 1MB) -or
            $liveDisks[0].PartitionStyle -ne 'GPT' -or $liveDisks[0].Number -ne $disk.Number) {
            throw 'Reviewed fresh image identity changed after initialization'
        }
    }
    $partition = if ($requiredLetter) {
        New-Partition -DiskNumber $disk.Number -UseMaximumSize -DriveLetter $requiredLetter
    } else {
        New-Partition -DiskNumber $disk.Number -UseMaximumSize -AssignDriveLetter
    }
    if ($VerifyOwnedRepeatBenchmark) {
        $image = Get-DiskImage -ImagePath $imagePath
        $liveDisks = @($image | Get-Disk)
        if (-not $image.Attached -or $liveDisks.Count -ne 1 -or
            $liveDisks[0].IsBoot -or $liveDisks[0].IsSystem -or $liveDisks[0].Size -ne ($sizeMiB * 1MB) -or
            $liveDisks[0].PartitionStyle -ne 'GPT' -or $liveDisks[0].Number -ne $disk.Number -or
            $partition.DiskNumber -ne $disk.Number -or -not $partition.PartitionNumber) {
            throw 'Reviewed image identity changed before format'
        }
        $livePartition = @(Get-Partition -DiskNumber $disk.Number -PartitionNumber $partition.PartitionNumber)
        if ($livePartition.Count -ne 1 -or -not $partition.Guid -or
            $livePartition[0].Guid -cne $partition.Guid -or $livePartition[0].Size -ne $partition.Size -or
            $livePartition[0].DriveLetter -cne $partition.DriveLetter -or
            $livePartition[0].DriveLetter -cnotmatch '^[D-Z]$' -or
            ("{0}:" -f $livePartition[0].DriveLetter) -eq $env:SystemDrive -or
            ($requiredLetter -and $livePartition[0].DriveLetter -cne $requiredLetter)) {
            throw 'Reviewed exact image partition could not be re-verified'
        }
    }
    [void](Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel $label -Confirm:$false)
    Get-VerifiedFixtureVolume $imagePath $label
}

$work=Join-Path $env:RUNNER_TEMP ('fadda-mft-phase-'+[guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $work) { throw 'Refusing reused fixture directory' }
[void](New-Item -Path $work -ItemType Directory -ErrorAction Stop)
$dataImage=Join-Path $work 'cache.vhdx'
$scanImage=Join-Path $work 'source.vhdx'
$exe=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\release\fadda.exe')).Path
$item=Get-Item -LiteralPath $exe -Force
if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Reviewed binary not ordinary' }
$groups=16384
$filesPerGroup=16
$payload=[byte[]]::new(1024)
$payload[0]=97
$script:reviewGuardChecks=0
$script:reviewWitnessChecks=0
$data=$null;$scan=$null
$report=[ordered]@{
    commit_sha=$env:GITHUB_SHA;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    scope='one owned X: synthetic NTFS source, four known generated-file operations only, independent pre/post witness; warm versus fresh CLI Analyze'
    fixture_initial_files=262144;fixture_final_files=262144;fixture_initial_logical_bytes=268435456;fixture_final_logical_bytes=268698624;fixture_scoped_dirs=16385
    source_image_mib=4096;cache_image_mib=256;runner_temp_available_bytes_at_preflight=$tempFree
    setup_deadline_seconds=420;stage_deadline_seconds=1080;before_child_reserve_seconds=130
    runner_image=$env:ImageOS;runner_image_version=$env:ImageVersion;cpu=[Environment]::GetEnvironmentVariable('PROCESSOR_IDENTIFIER')
    logical_processors=[Environment]::ProcessorCount;rustc=(& rustc --version | Out-String).Trim()
    executable_sha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    setup_elapsed_ms=$null;guarded_stage_elapsed_ms=$null;pair_rechecks=0;seed_witness_checks=0;detached_images_verified=0
    os_cache_state='uncontrolled; generated fixture and witnesses may populate OS cache; no cache flushing'
    manifest_scope='exact scoped generated filenames and logical lengths, not full payload or whole volume'
    memory_scope='process lifetime peaks through post-Analyze projection'; timing_scope='wall includes diagnostic; Analyze clock excludes digest projection'
    mutations_completed=0;rows=@();witnesses=@();aggregate_qualified=$false;warm_unknown_qualified=$false
    warm_base_index_unchanged=$null;fresh_bounded_candidate_qualified=$false;candidate_parity_proven=$false;evidence_valid=$false;reason=$null
}
$rows=[Collections.Generic.List[object]]::new()
$witnesses=[Collections.Generic.List[object]]::new()
$passed=$false
function Assert-OwnedReviewedPerfVolumes {
    Assert-Budget
    $liveCache=Get-VerifiedFixtureVolume $dataImage 'FaddaPerfCache'
    $liveSource=Get-VerifiedFixtureVolume $scanImage 'FaddaPerfScan'
    Assert-R39ReviewedPerfPair $data $scan $liveCache $liveSource $env:SystemDrive
    if ([string]$liveSource.DriveLetter -cne 'X') { throw 'Reviewed source letter changed' }
    $script:reviewGuardChecks++
}
function Assert-OrdinaryDirectory([string]$Path) {
    $item=Get-Item -LiteralPath $Path -Force
    if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Reviewed fixture directory not ordinary'
    }
}
try {
    Assert-Budget -Setup
    $data=New-DisposableNtfsVolume $dataImage 256 'FaddaPerfCache' 'G'
    Assert-Budget -Setup
    $scan=New-DisposableNtfsVolume $scanImage 4096 'FaddaPerfScan' 'X'
    Assert-Budget -Setup
    Assert-OwnedReviewedPerfVolumes
    & fsutil.exe usn createjournal m=33554432 a=8388608 'X:' | Out-Host
    $created=$LASTEXITCODE
    Assert-OwnedReviewedPerfVolumes
    & fsutil.exe usn queryjournal 'X:' | Out-Host
    $queried=$LASTEXITCODE
    if ($created -ne 0 -or $queried -ne 0) { throw 'Reviewed source USN unavailable' }
    Assert-OwnedReviewedPerfVolumes
    $fixture='X:\synthetic'
    if (Test-Path -LiteralPath $fixture) { throw 'Refusing reused seed fixture root' }
    [void](New-Item -Path $fixture -ItemType Directory -ErrorAction Stop)
    Assert-OrdinaryDirectory $fixture
    for ($group=0; $group -lt $groups; $group++) {
        if ($group%128 -eq 0) { Assert-Budget -Setup; Assert-OwnedReviewedPerfVolumes }
        $dir=Join-Path $fixture ('group-{0:D4}' -f $group)
        if (Test-Path -LiteralPath $dir) { throw 'Refusing reused group' }
        [void][IO.Directory]::CreateDirectory($dir)
        Assert-OrdinaryDirectory $dir
        for ($file=0; $file -lt $filesPerGroup; $file++) {
            $filePath=Join-Path $dir ('item-{0:D2}.bin' -f $file)
            $handle=[IO.File]::Open($filePath,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
            try { $handle.Write($payload,0,$payload.Length) } finally { $handle.Dispose() }
        }
    }
    Assert-OwnedReviewedPerfVolumes
    Assert-Budget -Setup

    function Get-ManifestDigest([Text.StringBuilder]$Builder) {
        [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Builder.ToString())))
    }
    function Get-ExpectedGroup([int]$Group,[bool]$Post) {
        $map=[Collections.Generic.SortedDictionary[string,long]]::new([StringComparer]::Ordinal)
        for ($f=0;$f -lt 16;$f++) { $map.Add(('item-{0:D2}.bin' -f $f),1024) }
        if ($Post) {
            switch ($Group) {
                0 { $map.Add('changed-log.log',262144) }
                4096 { $map['item-00.bin']=3072 }
                8192 { if (-not $map.Remove('item-01.bin')) { throw 'Reviewed rename plan missing' } }
                8193 { $map.Add('item-renamed.bin',1024) }
                16383 { if (-not $map.Remove('item-15.bin')) { throw 'Reviewed delete plan missing' } }
            }
        }
        return ,$map
    }
    function Assert-SeedTruth([bool]$Post) {
        Assert-OwnedReviewedPerfVolumes
        Assert-OrdinaryDirectory $fixture
        $names=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($fixture)) {
            if (-not $names.Add([IO.Path]::GetFileName($entry))) { throw 'Duplicate generated group' }
        }
        if ($names.Count -ne 16384) { throw 'Owned fixture group count mismatch' }
        $manifest=[Text.StringBuilder]::new()
        [long]$n=0;[long]$bytes=0
        for ($g=0;$g -lt 16384;$g++) {
            if ($g%128 -eq 0) { Assert-Budget }
            $groupName='group-{0:D4}' -f $g
            if (-not $names.Remove($groupName)) { throw 'Expected group missing' }
            $dir=Join-Path $fixture $groupName
            $info=[IO.DirectoryInfo]::new($dir)
            if (-not $info.Exists -or ($info.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Group not ordinary' }
            $expected=Get-ExpectedGroup $g $Post
            $actual=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            foreach ($entry in [IO.Directory]::EnumerateFileSystemEntries($dir)) {
                if (-not $actual.Add([IO.Path]::GetFileName($entry))) { throw 'Duplicate generated name' }
            }
            if ($actual.Count -ne $expected.Count) { throw 'Generated group file count mismatch' }
            foreach ($kv in $expected.GetEnumerator()) {
                if (-not $actual.Remove($kv.Key)) { throw 'Expected generated filename missing' }
                $f=[IO.FileInfo]::new((Join-Path $dir $kv.Key))
                if (-not $f.Exists -or ($f.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                    $f.Length -ne $kv.Value) { throw 'Generated file length or type mismatch' }
                [void]$manifest.Append(('{0}/{1}:{2}' -f $groupName,$kv.Key,$f.Length))
                [void]$manifest.Append([char]10)
                $n++;$bytes+=$f.Length
            }
            if ($actual.Count -ne 0) { throw 'Unexpected generated files' }
        }
        $digest=Get-ManifestDigest $manifest
        $expectedDigest=if ($Post) { 'B1C796F634F8D53AA8CF331B2A5C855A84AA3666612DA2DBE6FE84ADEA2EE51A' } else { '5AB5225FAAD2E8D27F3D561E6F8B489A559410C57E973FD6DA494B3509726297' }
        $expectedBytes=if ($Post) { 268698624 } else { 268435456 }
        if ($names.Count -ne 0 -or $n -ne 262144 -or $bytes -ne $expectedBytes -or
            $digest -cne $expectedDigest) { throw 'Independent generated manifest mismatch' }
        Assert-OwnedReviewedPerfVolumes
        $script:reviewWitnessChecks++
        $witnesses.Add([ordered]@{post=$Post;files=$n;logical_bytes=$bytes;dirs=16385;manifest_sha256=$digest})
    }

    function Assert-MutationParent([string]$Path) {
        Assert-OwnedReviewedPerfVolumes
        if ($Path -cnotin @('X:\synthetic\group-0000','X:\synthetic\group-4096',
            'X:\synthetic\group-8192','X:\synthetic\group-8193','X:\synthetic\group-16383')) {
            throw 'Mutation parent not fixed owned group'
        }
        Assert-OrdinaryDirectory 'X:\synthetic'
        Assert-OrdinaryDirectory $Path
    }
    function Assert-MutationFile([string]$Path,[long]$Length,[string]$Sha) {
        if ($Path -cnotin @('X:\synthetic\group-0000\changed-log.log',
            'X:\synthetic\group-4096\item-00.bin','X:\synthetic\group-8192\item-01.bin',
            'X:\synthetic\group-8193\item-renamed.bin','X:\synthetic\group-16383\item-15.bin')) {
            throw 'Mutation leaf outside fixed generated set'
        }
        Assert-MutationParent ([IO.Path]::GetDirectoryName($Path))
        $info=Get-Item -LiteralPath $Path -Force
        if ($info.PSIsContainer -or ($info.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $info.Length -ne $Length -or (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -cne $Sha) {
            throw 'Fixed generated leaf identity/hash/length mismatch'
        }
        Assert-OwnedReviewedPerfVolumes
    }
    function Invoke-FourGeneratedMutations {
        $add='X:\synthetic\group-0000\changed-log.log'
        Assert-MutationParent ([IO.Path]::GetDirectoryName($add))
        if (Test-Path -LiteralPath $add) { throw 'Fixed add destination occupied' }
        $new=[byte[]]::new(262144);$new[0]=98
        $handle=[IO.File]::Open($add,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        try { $handle.Write($new,0,$new.Length) } finally { $handle.Dispose() }
        Assert-MutationFile $add 262144 'CDA3EC7D3CCD73C6E8BC81F9888238E28C7C20E6D6735EC4B7FC0233E6CDC1CD'
        $report.mutations_completed++

        $mod='X:\synthetic\group-4096\item-00.bin'
        Assert-MutationFile $mod 1024 '502A8E52C7006559B0CFA3C7B1A4DCD8F8552DBA983CFEAFCE6AB386697B3292'
        $modified=[byte[]]::new(3072);$modified[0]=99
        $handle=[IO.File]::Open($mod,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
        try {
            if ($handle.Length -ne 1024 -or
                [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($handle)) -cne '502A8E52C7006559B0CFA3C7B1A4DCD8F8552DBA983CFEAFCE6AB386697B3292') {
                throw 'Same-handle original generated payload mismatch'
            }
            $handle.Position=0;$handle.Write($modified,0,$modified.Length)
        } finally { $handle.Dispose() }
        Assert-MutationFile $mod 3072 'EEA8E76DA30E97B9EB4DDBB8674BFDF49DFC25D72A4911C584C797F8BD1868C3'
        $report.mutations_completed++

        $old='X:\synthetic\group-8192\item-01.bin'
        $dest='X:\synthetic\group-8193\item-renamed.bin'
        Assert-MutationFile $old 1024 '502A8E52C7006559B0CFA3C7B1A4DCD8F8552DBA983CFEAFCE6AB386697B3292'
        Assert-MutationParent ([IO.Path]::GetDirectoryName($dest))
        if (Test-Path -LiteralPath $dest) { throw 'Fixed move destination occupied' }
        [IO.File]::Move($old,$dest)
        if (Test-Path -LiteralPath $old) { throw 'Generated move prior path persists' }
        Assert-MutationFile $dest 1024 '502A8E52C7006559B0CFA3C7B1A4DCD8F8552DBA983CFEAFCE6AB386697B3292'
        $report.mutations_completed++

        $del='X:\synthetic\group-16383\item-15.bin'
        Assert-MutationFile $del 1024 '502A8E52C7006559B0CFA3C7B1A4DCD8F8552DBA983CFEAFCE6AB386697B3292'
        [IO.File]::Delete($del)
        Assert-MutationParent ([IO.Path]::GetDirectoryName($del))
        if (Test-Path -LiteralPath $del) { throw 'Generated deleted file remains' }
        $report.mutations_completed++
    }

    function Prepare-Cache([string]$Cache,[bool]$Cold) {
        Assert-OwnedReviewedPerfVolumes
        if ($Cache -cnotin @('G:\FaddaWarmMutationBase','G:\FaddaWarmMutationFresh')) {
            throw 'Cache outside reviewed fixed paths'
        }
        if ($Cold) {
            if (Test-Path -LiteralPath $Cache) { throw 'Refusing reused cold index cache' }
            [void](New-Item -Path $Cache -ItemType Directory -ErrorAction Stop)
            Assert-OrdinaryDirectory $Cache
            if (@([IO.Directory]::EnumerateFileSystemEntries($Cache)).Count -ne 0) { throw 'Cold cache not empty' }
        } else {
            Assert-OrdinaryDirectory $Cache
            $index=@(Get-ChildItem -LiteralPath $Cache -Filter 'index-*.db' -File -Force)
            if ($index.Count -ne 1 -or ($index[0].Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Warm base index unavailable'
            }
            foreach ($leaf in @('last_scan_completeness.json','analyze_benchmark.json')) {
                $old=Join-Path $Cache $leaf
                $info=Get-Item -LiteralPath $old -Force
                if ($info.PSIsContainer -or ($info.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    throw 'Cannot retire prior ordinary generated receipt'
                }
                $retired=Join-Path $Cache ($leaf+'.retired-'+$rows.Count)
                if (Test-Path -LiteralPath $retired) { throw 'Receipt retirement destination occupied' }
                [IO.File]::Move($old,$retired)
            }
        }
        if (([IO.DriveInfo]::new('G:\')).AvailableFreeSpace -lt 32MB) { throw 'Cache reserve refused' }
        Assert-OwnedReviewedPerfVolumes
    }
    function Run-Scoped([string]$Slot,[string]$Cache,[bool]$Cold,[bool]$Post) {
        Assert-SeedTruth $Post
        Prepare-Cache $Cache $Cold
        if ($Slot -eq 'initial') { Assert-Budget -Setup;$report.setup_elapsed_ms=$script:stageClock.ElapsedMilliseconds }
        Assert-Budget -BeforeChild
        $psi=[Diagnostics.ProcessStartInfo]::new()
        $psi.FileName=$exe;$psi.UseShellExecute=$false;$psi.WorkingDirectory=$PSScriptRoot
        $psi.ArgumentList.Add('--analyze');$psi.ArgumentList.Add('X:\')
        $psi.Environment['FADDA_DATA_DIR']=$Cache
        $psi.Environment['FADDA_CAPTURE_ANALYZE_METRICS']='1'
        $psi.Environment['FADDA_CI_USN_MUTATION_PROOF']='1'
        $wall=[Diagnostics.Stopwatch]::StartNew()
        $child=[Diagnostics.Process]::Start($psi)
        if ($null -eq $child) { throw 'Reviewed child launch failed' }
        try {
            if (-not $child.WaitForExit(120000)) {
                $child.Kill();$child.WaitForExit();throw 'Reviewed child exceeded timeout'
            }
            $wall.Stop()
            if ($child.ExitCode -ne 0) { throw 'Reviewed Analyze child failed' }
        } finally { $child.Dispose() }
        Assert-SeedTruth $Post
        Assert-OwnedReviewedPerfVolumes
        Assert-OrdinaryDirectory $Cache
        $scanPath=Join-Path $Cache 'last_scan_completeness.json'
        $metricPath=Join-Path $Cache 'analyze_benchmark.json'
        foreach ($path in @($scanPath,$metricPath)) {
            $receipt=Get-Item -LiteralPath $path -Force
            if ($receipt.PSIsContainer -or ($receipt.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Reviewed receipt not ordinary'
            }
        }
        $scanReport=Get-Content -LiteralPath $scanPath -Raw | ConvertFrom-Json
        $metrics=Get-Content -LiteralPath $metricPath -Raw | ConvertFrom-Json
        $proof=$metrics.ci_usn_mutation_proof
        $row=[ordered]@{
            slot=$Slot;mode=$scanReport.scan_mode;base_mode=$scanReport.base_index_mode
            usn_records=$scanReport.usn_records_applied;fallback_reason_present=($null -ne $scanReport.mft_fallback_reason)
            whole_index_files=$scanReport.indexed_files;whole_index_dirs=$scanReport.indexed_dirs
            whole_index_logical_bytes=$scanReport.indexed_logical_bytes;mft_records_read=$scanReport.mft_records_read
            mft_total_records=$scanReport.mft_total_records;index_db_bytes=$scanReport.index_db_bytes
            wall_ms=$wall.ElapsedMilliseconds;analyze_ms=$metrics.analyze_elapsed_ms
            inventory_return_ns=$metrics.inventory_return_ns;terminal_return_ns=$metrics.terminal_return_ns
            peak_working_set_bytes=$metrics.peak_working_set_bytes;peak_private_commit_bytes=$metrics.peak_private_commit_bytes
            proof=$proof;persisted_index_sha256=$null
        }
        $rows.Add($row)
        $wantedMode=if ($Cold) { 'MFT_DIRECT' } else { 'USN_INCREMENTAL' }
        if ($scanReport.target_root -cne 'X:\' -or $row.mode -cne $wantedMode -or
            $row.base_mode -cne 'MFT_DIRECT' -or $row.fallback_reason_present -or $null -eq $row.usn_records -or
            $row.usn_records -lt 0 -or $row.usn_records -gt 256 -or
            ($Cold -and ($row.usn_records -ne 0 -or $null -eq $row.mft_total_records -or
                $row.mft_total_records -le 0 -or $row.mft_records_read -ne $row.mft_total_records)) -or
            ($Slot -eq 'warm1' -and $row.usn_records -le 0) -or
            $null -eq $row.analyze_ms -or $null -eq $row.inventory_return_ns -or
            $null -eq $row.terminal_return_ns -or $row.inventory_return_ns -gt $row.terminal_return_ns -or
            $null -eq $row.peak_working_set_bytes -or $null -eq $row.peak_private_commit_bytes) {
            throw 'Actual scan mode, bounded records, full cold coverage or timing receipt unqualified'
        }
        $keys=@('schema_version','projected_dirs','projected_files','projected_logical_bytes','projection_sha256',
            'dir_identity_sha256','file_candidate_coverage','retained_candidates','candidate_count','candidate_sha256',
            'root_mixed_tracked_count','changed_group_mixed_tracked_count','raw_scoped_rows_absent',
            'root_file_rows_visible','changed_group_file_rows_visible','scoped_largest_file_rows_visible',
            'scoped_smart_file_rows_visible','added_log_review_member',
            'volume_serial_sha256','journal_id_sha256','volume_serial_nonzero','journal_id_nonzero','last_usn',
            'fixture_safe_items','fixture_selected_items','fixture_safe_tokens')
        $actualKeys=@($proof.PSObject.Properties.Name)
        if ($null -eq $proof -or $actualKeys.Count -ne $keys.Count -or
            @($actualKeys|Where-Object { $_ -cnotin $keys }).Count -ne 0) { throw 'Path-free V2 proof schema unavailable' }
        $expectedProjection=if ($Post) { '15d276d9aa76e48c25e721a3e662e6b5d9ebf36b4f7a30fc6977fa1fa1cc71d4' } else { '6458ca7ff3e7b328db13b65914e70fdad2e0f88e1b4e652ff3833b8da3607ab6' }
        $expectedBytes=if ($Post) { 268698624 } else { 268435456 }
        if ($proof.schema_version -ne 2 -or $proof.projected_dirs -ne 16385 -or
            $proof.projected_files -ne 262144 -or $proof.projected_logical_bytes -ne $expectedBytes -or
            $proof.projection_sha256 -cne $expectedProjection -or $proof.last_usn -le 0 -or
            $proof.volume_serial_nonzero -ne $true -or $proof.journal_id_nonzero -ne $true) {
            throw 'Actual directory projection or current cursor not proven'
        }
        foreach ($key in @('dir_identity_sha256','volume_serial_sha256','journal_id_sha256')) {
            if ($proof.$key -cnotmatch '^[0-9a-f]{64}$') { throw 'Path-free digest unavailable' }
        }
        foreach ($key in @('root_file_rows_visible','changed_group_file_rows_visible','scoped_largest_file_rows_visible',
            'scoped_smart_file_rows_visible','fixture_safe_items','fixture_selected_items','fixture_safe_tokens')) {
            if ($null -eq $proof.$key -or $proof.$key -lt 0) { throw 'Observed row count unavailable' }
        }
        if ($proof.fixture_safe_items -ne 0 -or $proof.fixture_selected_items -ne 0 -or
            $proof.fixture_safe_tokens -ne 0) { throw 'Unexpected fixture actionability; stop without action' }
        if (-not $Cold) {
            if ($proof.file_candidate_coverage -cne 'REQUIRES_FULL_ANALYSIS' -or
                $null -ne $proof.retained_candidates -or $null -ne $proof.candidate_count -or
                $null -ne $proof.candidate_sha256 -or $null -ne $proof.root_mixed_tracked_count -or
                $null -ne $proof.changed_group_mixed_tracked_count -or
                $proof.raw_scoped_rows_absent -ne $true -or
                $proof.root_file_rows_visible -ne 0 -or $proof.changed_group_file_rows_visible -ne 0 -or
                $proof.scoped_largest_file_rows_visible -ne 0 -or $proof.scoped_smart_file_rows_visible -ne 0 -or
                $proof.added_log_review_member -ne $false) {
                throw 'Warm aggregate candidate status not truthful Unknown/no stale row'
            }
        } else {
            $expectedCandidateCount=if ($Post) { 1 } else { 0 }
            $expectedCandidateDigest=if ($Post) { 'c01847e54a55f918a7769b7c110d77618775828631dc1d994f8ccebff61436a3' } else { 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855' }
            if ($proof.file_candidate_coverage -cne 'RECORDED_BOUNDED' -or
                $null -eq $proof.retained_candidates -or $proof.retained_candidates -lt $expectedCandidateCount -or
                $null -eq $proof.candidate_count -or $proof.candidate_count -ne $expectedCandidateCount -or
                $proof.candidate_sha256 -cne $expectedCandidateDigest -or
                $null -eq $proof.root_mixed_tracked_count -or
                $null -eq $proof.changed_group_mixed_tracked_count -or
                $proof.changed_group_mixed_tracked_count -ne $expectedCandidateCount -or
                $proof.changed_group_file_rows_visible -ne $expectedCandidateCount -or
                $proof.raw_scoped_rows_absent -ne (-not $Post) -or
                $proof.added_log_review_member -ne $Post -or
                $proof.scoped_smart_file_rows_visible -ne 0) {
                throw 'Cold bounded candidate or changed-group observation mismatch'
            }
        }
        if ($Slot -ne 'initial') {
            $initial=$rows[0].proof
            if ($proof.dir_identity_sha256 -cne $initial.dir_identity_sha256 -or
                $proof.volume_serial_sha256 -cne $initial.volume_serial_sha256 -or
                $proof.journal_id_sha256 -cne $initial.journal_id_sha256 -or $proof.last_usn -le $initial.last_usn) {
                throw 'Directory identity or journal continuity diverged'
            }
        }
        Assert-OwnedReviewedPerfVolumes
        $index=@(Get-ChildItem -LiteralPath $Cache -Filter 'index-*.db' -File -Force)
        if ($index.Count -ne 1 -or ($index[0].Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $index[0].Length -ne $row.index_db_bytes) { throw 'Reviewed ordinary persisted index unavailable' }
        $row.persisted_index_sha256=(Get-FileHash -LiteralPath $index[0].FullName -Algorithm SHA256).Hash
        Assert-OwnedReviewedPerfVolumes
        return $row
    }

    $initial=Run-Scoped 'initial' 'G:\FaddaWarmMutationBase' $true $false
    Invoke-FourGeneratedMutations
    if ($report.mutations_completed -ne 4) { throw 'Exact four generated mutations not verified' }
    $warm=Run-Scoped 'warm1' 'G:\FaddaWarmMutationBase' $false $true
    $fresh=Run-Scoped 'fresh' 'G:\FaddaWarmMutationFresh' $true $true
    if ($fresh.proof.last_usn -ne $warm.proof.last_usn) {
        throw 'Fresh current journal boundary differs from changed warm'
    }
    $report.warm_base_index_unchanged=$initial.persisted_index_sha256 -ceq $warm.persisted_index_sha256
    if (-not $report.warm_base_index_unchanged) { throw 'Reviewed base index reuse not proven' }
    if ($rows.Count -ne 3 -or $script:reviewWitnessChecks -ne 6) { throw 'Reviewed three-slot evidence incomplete' }
    $report.aggregate_qualified=$true
    $report.warm_unknown_qualified=$true
    $report.fresh_bounded_candidate_qualified=$true
    $report.reason='Current directory/journal parity independently proven. Warm file candidate coverage explicitly unknown with no stale rows; fresh bounded candidate confirmed. Candidate parity is NOT proven.'
    Assert-OwnedReviewedPerfVolumes
    $passed=$true
} catch {
    $report.reason=$_.Exception.Message
} finally {
    $detached=0
    try {
        if (-not $passed -or $null -eq $data -or $null -eq $scan) { throw 'Reviewed pair or benchmark not fully qualified' }
        Assert-OwnedReviewedPerfVolumes
        foreach ($lease in @(
            @{image=$scanImage;expected=$scan;label='FaddaPerfScan'},
            @{image=$dataImage;expected=$data;label='FaddaPerfCache'}
        )) {
            $live=Get-VerifiedFixtureVolume $lease.image $lease.label
            Assert-R39ReviewedPerfVolume $lease.expected $live $lease.label $env:SystemDrive
            Dismount-DiskImage -ImagePath $lease.image -ErrorAction Stop | Out-Null
            $after=Get-DiskImage -ImagePath $lease.image -ErrorAction Stop
            if ($after.Attached) { throw 'Reviewed image detach not confirmed' }
            $detached++
        }
    } catch { Write-Warning 'Reviewed image cleanup not fully verified; no further detach attempted' }
    $report.detached_images_verified=$detached
    $report.pair_rechecks=$script:reviewGuardChecks
    $report.seed_witness_checks=$script:reviewWitnessChecks
    $report.guarded_stage_elapsed_ms=$script:stageClock.ElapsedMilliseconds
    $report.rows=$rows.ToArray()
    $report.witnesses=$witnesses.ToArray()
    $report.evidence_valid=$passed -and $detached -eq 2
    Write-Output ('R39_OWNED_CANDIDATE_STATUS_JSON='+($report|ConvertTo-Json -Depth 7 -Compress))
    if (-not $report.evidence_valid) { throw 'Reviewed warm mutation evidence did not qualify' }
    Write-Output 'R39_OWNED_CANDIDATE_STATUS_EVIDENCE_VALID'
}
