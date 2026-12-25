# Internal hosted QA for one exact integrated candidate; local portable/installer-input notice staging only.
# Separate QA checkout and frozen product checkout. Build unsigned setup only with already installed trusted compiler.
# Owned disposable R39-to-integrated cross-code upgrade; no app launch, signing, publication, actual user drive/file scan or artifact upload.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$target = 'x86_64-pc-windows-msvc'
$branch = 'refs/heads/dot/fadda-integrated-cross-code-upgrade-20261225'
$candidate = '7f528b1f7a804b47fdabebfacb7e50d1cf7a4026'
$baseline = '73a6a25a08572e412353ad2c81314c156cf68b1a'
$previousBuildSha256 = '27c64743ff471d2f1bde89066fdd57283d8fa9a4329da8c2dc7db37419df9655'
$installerBlob = '3da9a357a5b00485731eb3498f574a81ad4988dc'
$lockBlob = 'f3fb8c045820e8485ea12449016668944ee365ef'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:QA_RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_ARCH -cne 'X64' -or $env:GITHUB_REF -cne $branch -or
    $env:GITHUB_REPOSITORY -cne '6oody/fadda' -or
    $env:GITHUB_SHA -notmatch '\A[0-9a-f]{40}\z' -or
    $env:GITHUB_RUN_ID -notmatch '\A[1-9][0-9]*\z' -or
    $env:GITHUB_RUN_ATTEMPT -notmatch '\A[1-9][0-9]*\z') { throw 'Invalid hosted branch QA identity.' }
$head = (& git rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $head -cne $candidate) { throw 'Pinned product checkout mismatch.' }
$gateHead = (& git -C $PSScriptRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $gateHead -cne $env:GITHUB_SHA -or $gateHead -ceq $candidate) { throw 'Separate gate checkout mismatch.' }
$actualInstaller = (& git rev-parse HEAD:windows-fadda/installer/fadda.iss | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualInstaller -cne $installerBlob) { throw 'Pinned installer source changed.' }
$installerTemplate = Join-Path $PWD.Path 'installer\fadda.iss'
# Clean product checkout below proves working tree matches the pinned template.
$actualLock = (& git rev-parse HEAD:windows-fadda/Cargo.lock | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualLock -cne $lockBlob) { throw 'Pinned lock blob changed.' }

# The two separate product checkouts and exact persisted-schema/installer provenance are required before any build or fixture.
$baselineRoot = Join-Path (Resolve-Path '..\..').Path 'baseline\windows-fadda'
$actualBase = (& git -C $baselineRoot rev-parse HEAD | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualBase -cne $baseline -or
    (& git -C $baselineRoot status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Baseline checkout not exact and clean.' }
$pins = @(
    [ordered]@{path='windows-fadda/Cargo.lock';sha='f3fb8c045820e8485ea12449016668944ee365ef'},
    [ordered]@{path='windows-fadda/Cargo.toml';sha='1af92a2bbffc3813c2d5ef1ecd8e770234261f8e'},
    [ordered]@{path='windows-fadda/installer/fadda.iss';sha='3da9a357a5b00485731eb3498f574a81ad4988dc'},
    [ordered]@{path='windows-fadda/crates/fadda-core/src/types.rs';sha='64057f5cbd4a14f65ccdfeb5a99e9fa321854e8c'},
    [ordered]@{path='windows-fadda/crates/fadda-core/src/audit.rs';sha='e7cfe8313227a9ddb062e5d8cfcb6318a82134f9'},
    [ordered]@{path='windows-fadda/crates/fadda-core/src/storage.rs';sha='ec66cd30d1fe433a7e690985fd487c610be0804e'},
    [ordered]@{path='windows-fadda/crates/fadda-mover/src/folders.rs';sha='e7cd870337bdf255b44336d1c3495c6ed569540d'}
)
foreach ($pin in $pins) {
    foreach ($root in @($PWD.Path,$baselineRoot)) {
        $got = (& git -C $root rev-parse "HEAD:$($pin.path)" | Out-String).Trim()
        if ($LASTEXITCODE -ne 0 -or $got -cne $pin.sha) { throw 'Persisted-schema/installer compatibility blob changed.' }
    }
}
$oldMover = Get-Content -LiteralPath (Join-Path $baselineRoot 'crates\fadda-mover\src\lib.rs') -Raw
$newMover = Get-Content -LiteralPath (Join-Path $PWD.Path 'crates\fadda-mover\src\lib.rs') -Raw
function SourceBlock([string]$Text,[string]$Start,[string]$End) {
    $text = $Text.Replace([string][char]13 + [string][char]10,[string][char]10)
    $a = $text.IndexOf($Start,[StringComparison]::Ordinal)
    $b = $text.IndexOf($End,[Math]::Max($a,0),[StringComparison]::Ordinal)
    if ($a -lt 0 -or $b -le $a -or $text.IndexOf($Start,$a+$Start.Length,[StringComparison]::Ordinal) -ge 0) { throw 'Mover source anchor not exact.' }
    $text.Substring($a,$b-$a)
}
$schemaBlocks = [Collections.Generic.List[object]]::new()
foreach ($pair in @(
    [ordered]@{start='pub struct MovedAppRecord {';end='const MOVE_BLOCKED_EXACT:'},
    [ordered]@{start='pub struct AppMover {';end='    /// Scans Windows Uninstall Registry hives'}
)) {
    $oldBlock=SourceBlock $oldMover $pair.start $pair.end
    $newBlock=SourceBlock $newMover $pair.start $pair.end
    if ($oldBlock -cne $newBlock) { throw 'Moved app record/constructor/parser/writer compatibility changed.' }
    $schemaBlocks.Add([ordered]@{start=$pair.start; end=$pair.end; utf16_units=$oldBlock.Length
        sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($oldBlock))).ToLowerInvariant()})
}
$compatibilityReceipt = [ordered]@{identical_blobs=$pins; identical_moved_apps_source_blocks=$schemaBlocks.ToArray()
    settings_schema_identical=$true; audit_jsonl_writer_identical=$true; moved_folder_writer_identical=$true; moved_app_tsv_schema_and_parser_identical=$true
    implicit_installer_app_id_identical=$true; record_import_or_restore_not_attempted=$true}
Write-Output 'CROSS_CODE_PINNED_SCHEMA_AND_INSTALLER_SOURCE_COMPATIBILITY_PASS'

$lockPath = Join-Path $PWD.Path 'Cargo.lock'
function Hash([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
$lockHash = Hash $lockPath
$status = (& git status --porcelain --untracked-files=all | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $status.Length -ne 0) { throw 'Expected clean checkout.' }
$dist = Join-Path (Resolve-Path '..').Path 'artifacts\fadda\dist\public'
if (Test-Path -LiteralPath $dist) { throw 'Unexpected developer web asset directory.' }
$rust = (& rustc -vV | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or ($rust -split '\r?\n') -cnotcontains 'host: x86_64-pc-windows-msvc' -or
    ($rust -split '\r?\n') -cnotcontains 'release: 1.101.0' -or
    $rust -notmatch '(?m)^rustc 1\.101\.0 \(4fe83d837 2026-12-22\)\r?$') { throw 'Expected pinned x64 MSVC Rust.' }
$cargo = (& cargo --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Cargo version failed.' }
if (@(@($env:RUSTFLAGS,$env:CARGO_ENCODED_RUSTFLAGS,$env:CARGO_BUILD_TARGET,$env:RUSTC_WRAPPER) |
    Where-Object { -not [string]::IsNullOrEmpty($_) }).Count) { throw 'Unexpected Rust flag/config environment.' }
$tempRoot = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $tempRoot.PSIsContainer -or $tempRoot.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $tempRoot.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary hosted temporary directory.' }
$fixture = Join-Path $tempRoot.FullName ('fadda-integrated-notices-' + [Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $fixture) { throw 'Fixture already exists.' }
$cargoHome = Join-Path $fixture 'cargo-home'
$targetDir = Join-Path $fixture 'target'
$stage = Join-Path $fixture 'stage'
[void](New-Item -ItemType Directory -Path $fixture)
[void](New-Item -ItemType Directory -Path $cargoHome,$targetDir,$stage)
[void](New-Item -ItemType Directory -Path (Join-Path $stage 'licenses'))
$env:CARGO_HOME = $cargoHome
$env:CARGO_TARGET_DIR = $targetDir
# Hydrate only the existing lockfile on this hosted runner; no new package/provider.
& cargo fetch --locked --target $target
if ($LASTEXITCODE -ne 0) { throw 'Locked dependency hydration failed.' }
$env:CARGO_NET_OFFLINE = 'true'
$metaPath = Join-Path $fixture 'metadata.json'
& cargo metadata --manifest-path crates/fadda-cli/Cargo.toml --format-version 1 --filter-platform $target --frozen |
    Set-Content -LiteralPath $metaPath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen metadata failed.' }
$treePath = Join-Path $fixture 'tree.txt'
& cargo tree -p fadda --target $target --edges normal,build --no-dedupe --frozen |
    Set-Content -LiteralPath $treePath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen tree failed.' }
$buildPath = Join-Path $fixture 'build.jsonl'
& cargo build -p fadda --release --bin fadda --target $target --frozen --message-format=json |
    Set-Content -LiteralPath $buildPath -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) { throw 'Frozen native build failed.' }
if ((Hash $lockPath) -cne $lockHash) { throw 'Lock hash changed during QA.' }
$metadata = Get-Content -LiteralPath $metaPath -Raw | ConvertFrom-Json
$msgs = @(Get-Content -LiteralPath $buildPath | Where-Object { $_.StartsWith('{') } | ForEach-Object { $_ | ConvertFrom-Json })
$finish = @($msgs | Where-Object { $_.reason -ceq 'build-finished' })
if ($finish.Count -ne 1 -or -not $finish[0].success) { throw 'Missing successful build-finished record.' }
$arts = @($msgs | Where-Object { $_.reason -ceq 'compiler-artifact' })
$packages = @{}
foreach ($p in $metadata.packages) { $packages[[string]$p.id] = $p }
$built = @{}
foreach ($a in $arts) {
    $id = [string]$a.package_id
    if (-not $packages.ContainsKey($id)) { throw 'Unknown artifact package identity.' }
    if ($null -ne $packages[$id].source) {
        if (-not $built.ContainsKey($id)) { $built[$id] = @() }
        $built[$id] += $a
    }
}
$expected = @'
[
  {
    "name": "proc-macro2",
    "version": "1.0.107",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "985e7ec9bb745e6ce6535b544d84d6cd6f7ad8bd711c398938ae983b91a766d9",
    "role": "host-transitive",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE"
    ]
  },
  {
    "name": "quote",
    "version": "1.0.47",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "1fbf4db142a473a8d80c26bbf18454ed458bf8d26c8219c331daecfdbd079001",
    "role": "host-transitive",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE"
    ]
  },
  {
    "name": "syn",
    "version": "2.0.119",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "872831b642d1a07999a962a351ed35b955ea2cfc8f3862091e2a240a84f17297",
    "role": "host-transitive",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE"
    ]
  },
  {
    "name": "unicode-ident",
    "version": "1.0.27",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "a2c754d6c33795a1c324727428e5a7dedb5b06195f9890bdbcba760d3e246563",
    "role": "host-transitive",
    "license": "(MIT OR Apache-2.0) AND Unicode-3.0",
    "license_names": [
      "LICENSE-MIT",
      "LICENSE-APACHE",
      "LICENSE-UNICODE"
    ]
  },
  {
    "name": "windows",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "dd04d41d93c4992d421894c18c8b43496aa748dd4c081bac0dc93eb0489272b6",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-core",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "6ba6d44ec8c2591c134257ce647b7ea6b20335bf6379a27dac5f1641fcf59f99",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-implement",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "2bbd5b46c938e506ecbce286b6628a02171d56153ba733b6c741fc627ec9579b",
    "role": "host-proc-macro",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-interface",
    "version": "0.58.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "053c4c462dc91d3b1504c6fe5a726dd15e216ba718e84a0e46a88fbe5ded3515",
    "role": "host-proc-macro",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-result",
    "version": "0.2.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "1d1043d8214f791817bab27572aaa8af63732e11bf84aa21a45a78d6c317ae0e",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-strings",
    "version": "0.1.0",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "4cd9b125c486025df0eabcb585e62173c6c9eddcec5d117d3b6e8c30e2ee4d10",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows-targets",
    "version": "0.52.6",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "9b724f72796e036ab90c1021d4780d4d3d648aca59e491e6b98e725b84e99973",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  },
  {
    "name": "windows_x86_64_msvc",
    "version": "0.52.6",
    "source": "registry+https://github.com/rust-lang/crates.io-index",
    "checksum": "589f6da84c646204747d1270a2a5661ea66ed1cced2631d546fdfb155959f9ec",
    "role": "target-link-input",
    "license": "MIT OR Apache-2.0",
    "license_names": [
      "license-mit",
      "license-apache-2.0"
    ]
  }
]
'@ | ConvertFrom-Json
if ($expected.Count -ne 12 -or $built.Count -ne 12) { throw "Expected 12 actual registry identities; observed $($built.Count)." }
$targetPrefix = (Join-Path $targetDir "$target\release") + '\'
$hostPrefix = (Join-Path $targetDir 'release') + '\'
$cache = Join-Path $cargoHome 'registry\cache'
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
$rows = [Collections.Generic.List[object]]::new()
$entries = [Collections.Generic.List[object]]::new()
$notices = [Collections.Generic.List[string]]::new()
$notices.Add('Fadda native package — internal QA source and notice provenance, not a legal-compliance certification.')
$notices.Add('Host build inputs and target-link inputs are separate; listing is not a claim about literal redistributed machine code.')
$names = [Collections.Generic.List[string]]::new()
$expectedByName = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
foreach ($row in $expected) { $names.Add([string]$row.name); $expectedByName.Add([string]$row.name,$row) }
$names.Sort([StringComparer]::Ordinal)
foreach ($name in $names) {
    $r = $expectedByName[$name]
    $ids = @($built.Keys | Where-Object {
        $p = $packages[$_]
        $p.name -ceq $r.name -and $p.version -ceq $r.version -and $p.source -ceq $r.source
    })
    if ($ids.Count -ne 1) { throw "Registry identity mismatch: $($r.name)." }
    $id = [string]$ids[0]
    $pkg = $packages[$id]
    if ($pkg.license -cne $r.license -or $null -ne $pkg.license_file) { throw "License metadata mismatch: $($r.name)." }
    $libs = @($built[$id] | Where-Object { $_.target.kind -contains 'lib' -or $_.target.kind -contains 'proc-macro' })
    if ($libs.Count -eq 0) { throw "Missing compiled library artifact: $($r.name)." }
    $prefix = if ($r.role -ceq 'target-link-input') { $targetPrefix } else { $hostPrefix }
    $files = @($libs | ForEach-Object { $_.filenames })
    if ($files.Count -eq 0 -or @($files | Where-Object { -not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase) }).Count) {
        throw "Unexpected host/target artifact location: $($r.name)."
    }
    if ($r.role -ceq 'host-proc-macro' -and @($libs | Where-Object { $_.target.kind -contains 'proc-macro' }).Count -eq 0) {
        throw "No observed proc-macro for $($r.name)."
    }
    $rootName = "{0}-{1}" -f $r.name,$r.version
    $archives = @(Get-ChildItem -LiteralPath $cache -Directory | ForEach-Object { Join-Path $_.FullName ($rootName+'.crate') } |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
    if ($archives.Count -ne 1 -or (Hash $archives[0]) -cne $r.checksum) { throw "Locked archive checksum mismatch: $($r.name)." }
    $relDir = 'licenses/' + $rootName
    $dest = Join-Path $stage ($relDir.Replace('/','\'))
    [void](New-Item -ItemType Directory -Path $dest)
    $texts = @(Read-Licenses $archives[0] $rootName $r.license_names $dest)
    $sourceDir = Split-Path -Parent $pkg.manifest_path
    foreach ($t in $texts) {
        $cached = Join-Path $sourceDir $t.name
        if (-not (Test-Path -LiteralPath $cached -PathType Leaf) -or (Hash $cached) -cne $t.sha256) {
            throw "Unpacked license differs from checked archive: $($r.name)."
        }
        $entries.Add([ordered]@{ path=($relDir+'/'+$t.name); bytes=$t.bytes; sha256=$t.sha256 })
    }
    $notices.Add('')
    $notices.Add("$rootName — $($r.role) — $($r.license)")
    foreach ($t in $texts) { $notices.Add($relDir+'/'+$t.name) }
    $rows.Add([ordered]@{
        package_id=$id; name=$r.name; version=$r.version; role=$r.role; source=$r.source
        archive_sha256=$r.checksum; license_expression=$r.license
        observed_features=@($libs | ForEach-Object { $_.features } | Sort-Object -Unique)
        notice_files=$texts
    })
}
$assets = @(Get-ChildItem -LiteralPath $targetDir -File -Recurse -Filter 'embedded_assets.rs')
if ($assets.Count -ne 1) { throw 'Missing or ambiguous generated web asset source.' }
$assetText = Get-Content -LiteralPath $assets[0].FullName -Raw
if ($assetText -match 'include_bytes!' -or $assetText -notmatch 'let _ = path;' -or $assetText -notmatch 'None') {
    throw 'Unexpected native embedded web assets require independent inventory.'
}
$native = @($arts | Where-Object { $_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable })
if ($native.Count -ne 1) { throw 'Expected exact native executable artifact.' }
$exe = [string]$native[0].executable
if ($exe -ine (Join-Path $targetPrefix 'fadda.exe') -or -not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Unexpected native executable.' }
Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'fadda.exe')
$entries.Add([ordered]@{ path='fadda.exe'; bytes=(Get-Item -LiteralPath $exe).Length; sha256=(Hash $exe) })
$notice = Join-Path $stage 'THIRD_PARTY_NOTICES.txt'
$notices | Set-Content -LiteralPath $notice -Encoding utf8NoBOM
$entries.Add([ordered]@{ path='THIRD_PARTY_NOTICES.txt'; bytes=(Get-Item -LiteralPath $notice).Length; sha256=(Hash $notice) })
function Test-Stage([string]$Root,[object[]]$Expected) {
    if (@(Get-ChildItem -LiteralPath $Root -File -Recurse).Count -ne $Expected.Count) { return $false }
    $known = @{}
    foreach ($e in $Expected) {
        if ($known.ContainsKey($e.path)) { return $false }
        $known[$e.path] = $true
        $file = Join-Path $Root (([string]$e.path).Replace('/','\'))
        if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Get-Item -LiteralPath $file).Length -ne $e.bytes -or
            (Hash $file) -cne $e.sha256) { return $false }
    }
    return $true
}
function Sort-StageManifest([object[]]$Items) {
    $paths = [Collections.Generic.List[string]]::new()
    $byPath = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    foreach ($item in $Items) {
        $path = [string]$item.path
        $byPath.Add($path,$item)
        $paths.Add($path)
    }
    $paths.Sort([StringComparer]::Ordinal)
    foreach ($path in $paths) { $byPath[$path] }
}
$manifest = @(Sort-StageManifest ($entries.ToArray()))
if (-not (Test-Stage $stage $manifest)) { throw 'Local staged byte inventory mismatch.' }
$reversed = $entries.ToArray()
[Array]::Reverse($reversed)
$reordered = @(Sort-StageManifest $reversed)
$manifestText = ConvertTo-Json -InputObject $manifest -Depth 4 -Compress
if ($manifestText -cne (ConvertTo-Json -InputObject $reordered -Depth 4 -Compress)) {
    throw 'Canonical manifest changes when its input order is reversed.'
}
$manifestPath = Join-Path $fixture 'stage_manifest.json'
Set-Content -LiteralPath $manifestPath -Value $manifestText -Encoding utf8NoBOM -NoNewline
Write-Output 'NOTICE_MANIFEST_ORDINAL_ORDER_STABILITY_PASS'
$unicode = 'licenses/unicode-ident-1.0.27/LICENSE-UNICODE'
if (@($manifest | Where-Object { $_.path -ceq $unicode }).Count -ne 1) { throw 'Missing conjunctive Unicode notice.' }
$missing = @($manifest | Where-Object { $_.path -cne $unicode })
if (Test-Stage $stage $missing) { throw 'Missing notice manifest negative control did not fail.' }
$wrong = @($manifest | ForEach-Object {
    if ($_.path -ceq $unicode) { [ordered]@{ path=$_.path; bytes=$_.bytes; sha256=('0'*64) } } else { $_ }
})
if (Test-Stage $stage $wrong) { throw 'Changed license hash negative control did not fail.' }
Write-Output 'NOTICE_STAGE_MANIFEST_POSITIVE_AND_NEGATIVE_CONTROLS_PASS'

# Separate exact byte-identical installer inputs and explicit per-file source declarations.
$installerInput = Join-Path $fixture 'installer-input'
[void](New-Item -ItemType Directory -Path $installerInput)
foreach ($item in $manifest) {
    $relative = ([string]$item.path).Replace('/','\')
    if ($relative -notmatch '\A(?:fadda\.exe|THIRD_PARTY_NOTICES\.txt|licenses\\[A-Za-z0-9_.-]+\\[A-Za-z0-9_.-]+)\z') { throw 'Unexpected installer manifest path.' }
    $src = Join-Path $stage $relative
    $dest = Join-Path $installerInput $relative
    $parent = Split-Path -Parent $dest
    if (-not (Test-Path -LiteralPath $parent)) { [void](New-Item -ItemType Directory -Path $parent -Force) }
    Copy-Item -LiteralPath $src -Destination $dest
}
if (-not (Test-Stage $installerInput $manifest)) { throw 'Installer staging inventory differs from portable inventory.' }
foreach ($root in @($stage,$installerInput)) {
    if (@(Get-ChildItem -LiteralPath $root -Recurse -Force | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count) {
        throw 'Unexpected staged reparse point.'
    }
}
$installerManifestPath = Join-Path $fixture 'installer_input_manifest.json'
Set-Content -LiteralPath $installerManifestPath -Value $manifestText -Encoding utf8NoBOM -NoNewline
if ((Hash $installerManifestPath) -cne (Hash $manifestPath)) { throw 'Portable/installer manifest mismatch.' }
$extraFiles = [Collections.Generic.List[string]]::new()
foreach ($item in $manifest) {
    if ($item.path -ceq 'fadda.exe') { continue }
    $relative = ([string]$item.path).Replace('/','\')
    $dest = '{app}'
    $relativeParent = Split-Path -Parent $relative
    if ($relativeParent) { $dest += '\' + $relativeParent }
    $extraFiles.Add(('Source: "installer-input\{0}"; DestDir: "{1}"; Flags: ignoreversion' -f $relative,$dest))
}
$issText = Get-Content -LiteralPath $installerTemplate -Raw
if ([regex]::Matches($issText,'(?m)^\[Icons\]\r?$').Count -ne 1) { throw 'Unexpected installer template anchor.' }
$qaIss = Join-Path $fixture 'fadda-notice-qa.iss'
$qaText = $issText.Replace('[Icons]',(($extraFiles -join [Environment]::NewLine) + [Environment]::NewLine + [Environment]::NewLine + '[Icons]'))
$unsignedAnchor = 'OutputBaseFilename=Fadda-Setup-{#FaddaVersion}-{#FaddaArchitecture}-UNSIGNED'
if ([regex]::Matches($qaText,[regex]::Escape($unsignedAnchor)).Count -ne 1) { throw 'Unexpected unsigned template anchor.' }
$qaText = $qaText.Replace($unsignedAnchor,($unsignedAnchor + [Environment]::NewLine + 'SignedUninstaller=no'))
Set-Content -LiteralPath $qaIss -Value $qaText -Encoding utf8BOM -NoNewline
if ($manifest.Count -ne 27 -or $extraFiles.Count -ne ($manifest.Count-1) -or
    @(Get-Content -LiteralPath $qaIss | Where-Object { $_.StartsWith('Source: "installer-input\',[StringComparison]::Ordinal) }).Count -ne $extraFiles.Count) {
    throw 'Installer source declaration count mismatch.'
}
Write-Output 'PORTABLE_INSTALLER_INPUT_MANIFESTS_BYTE_IDENTICAL'

# Independent frozen baseline build, using the exact same checked lock and checked archive cache;
# separate target directory and actual artifact ledger prove old dependencies, feature identities and binary.
$oldTarget = Join-Path $fixture 'baseline-target'
$oldMetaPath = Join-Path $fixture 'baseline-metadata.json'
$oldTreePath = Join-Path $fixture 'baseline-tree.txt'
$oldBuildPath = Join-Path $fixture 'baseline-build.jsonl'
[void](New-Item -ItemType Directory -Path $oldTarget)
$originalTarget = $env:CARGO_TARGET_DIR
$env:CARGO_TARGET_DIR = $oldTarget
Push-Location $baselineRoot
try {
    $oldLockPath = Join-Path $PWD.Path 'Cargo.lock'
    if ((Hash $oldLockPath) -cne $lockHash -or (Test-Path -LiteralPath (Join-Path (Resolve-Path '..').Path 'artifacts\fadda\dist\public'))) {
        throw 'Baseline lock bytes differ or developer assets present.'
    }
    & cargo metadata --manifest-path crates/fadda-cli/Cargo.toml --format-version 1 --filter-platform $target --frozen |
        Set-Content -LiteralPath $oldMetaPath -Encoding utf8NoBOM
    if ($LASTEXITCODE -ne 0) { throw 'Frozen baseline metadata failed.' }
    & cargo tree -p fadda --target $target --edges normal,build --no-dedupe --frozen |
        Set-Content -LiteralPath $oldTreePath -Encoding utf8NoBOM
    if ($LASTEXITCODE -ne 0) { throw 'Frozen baseline tree failed.' }
    & cargo build -p fadda --release --bin fadda --target $target --frozen --message-format=json |
        Set-Content -LiteralPath $oldBuildPath -Encoding utf8NoBOM
    if ($LASTEXITCODE -ne 0 -or (Hash $oldLockPath) -cne $lockHash -or
        (& git status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Frozen baseline build failed or changed checkout.' }
} finally {
    Pop-Location
    $env:CARGO_TARGET_DIR = $originalTarget
}
$oldMeta = Get-Content -LiteralPath $oldMetaPath -Raw | ConvertFrom-Json
$oldMessages = @(Get-Content -LiteralPath $oldBuildPath | Where-Object { $_.StartsWith('{') } | ForEach-Object { $_ | ConvertFrom-Json })
$oldFinish = @($oldMessages | Where-Object {$_.reason -ceq 'build-finished'})
if ($oldFinish.Count -ne 1 -or -not $oldFinish[0].success) { throw 'Baseline build-finished record missing.' }
$oldArts = @($oldMessages | Where-Object {$_.reason -ceq 'compiler-artifact'})
$oldPackages = @{}
foreach ($p in $oldMeta.packages) { $oldPackages[[string]$p.id]=$p }
$oldBuilt = @{}
foreach ($a in $oldArts) {
    $id=[string]$a.package_id
    if (-not $oldPackages.ContainsKey($id)) { throw 'Unknown baseline compiler package identity.' }
    if ($null -ne $oldPackages[$id].source) {
        if (-not $oldBuilt.ContainsKey($id)) { $oldBuilt[$id]=@() }
        $oldBuilt[$id]+=$a
    }
}
if ($oldBuilt.Count -ne $rows.Count -or $oldBuilt.Count -ne 12) { throw 'Baseline registry input count changed.' }
$oldTargetPrefix=(Join-Path $oldTarget "$target\release")+'\'
$oldHostPrefix=(Join-Path $oldTarget 'release')+'\'
$oldRegistry = [Collections.Generic.List[object]]::new()
foreach ($r in $rows) {
    $matches=@($oldBuilt.Keys | Where-Object { $p=$oldPackages[$_]; $p.name -ceq $r.name -and $p.version -ceq $r.version -and $p.source -ceq $r.source })
    if ($matches.Count -ne 1) { throw 'Baseline compiled registry identity differs.' }
    $id=[string]$matches[0]; $p=$oldPackages[$id]
    if ($p.license -cne $r.license_expression -or $null -ne $p.license_file) { throw 'Baseline license metadata differs.' }
    $libs=@($oldBuilt[$id] | Where-Object {$_.target.kind -contains 'lib' -or $_.target.kind -contains 'proc-macro'})
    $prefix=if ($r.role -ceq 'target-link-input') {$oldTargetPrefix} else {$oldHostPrefix}
    $filenames=@($libs | ForEach-Object {$_.filenames})
    $features=@($libs | ForEach-Object {$_.features} | Sort-Object -Unique)
    if ($libs.Count -eq 0 -or $filenames.Count -eq 0 -or @($filenames | Where-Object {-not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)}).Count -or
        ($features -join '|') -cne (@($r.observed_features) -join '|') -or
        ($r.role -ceq 'host-proc-macro' -and @($libs | Where-Object {$_.target.kind -contains 'proc-macro'}).Count -eq 0)) {
        throw 'Baseline actual role/feature set differs from candidate.'
    }
    $oldRegistry.Add([ordered]@{name=$r.name;version=$r.version;source=$r.source;role=$r.role;license_expression=$r.license_expression;features=$features;archive_sha256=$r.archive_sha256})
}
$oldAssets=@(Get-ChildItem -LiteralPath $oldTarget -File -Recurse -Filter 'embedded_assets.rs')
if ($oldAssets.Count -ne 1) { throw 'Baseline generated asset source not unique.' }
$oldAssetText=Get-Content -LiteralPath $oldAssets[0].FullName -Raw
if ($oldAssetText -match 'include_bytes!' -or $oldAssetText -notmatch 'let _ = path;' -or $oldAssetText -notmatch 'None') { throw 'Baseline generated assets not empty.' }
$oldNative=@($oldArts | Where-Object {$_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable})
if ($oldNative.Count -ne 1 -or $oldNative[0].executable -ine (Join-Path $oldTargetPrefix 'fadda.exe')) { throw 'Baseline native executable provenance mismatch.' }
$oldExe=Get-Item -LiteralPath $oldNative[0].executable -Force
if ($oldExe.PSIsContainer -or $oldExe.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $oldExe.Length -le 0 -or
    (Hash $oldExe.FullName) -ceq (Hash $exe)) { throw 'Baseline binary identity not distinct and ordinary.' }
$oldPackageRoot=Join-Path $fixture 'baseline-package'
$oldInstallerInput=Join-Path $oldPackageRoot 'installer-input'
[void](New-Item -ItemType Directory -Path $oldPackageRoot)
[void](New-Item -ItemType Directory -Path $oldInstallerInput)
$oldEntries=[Collections.Generic.List[object]]::new()
foreach ($item in $manifest) {
    $relative=([string]$item.path).Replace('/','\')
    $destination=Join-Path $oldInstallerInput $relative
    $parent=Split-Path -Parent $destination
    if (-not (Test-Path -LiteralPath $parent)) { [void](New-Item -ItemType Directory -Path $parent -Force) }
    if ($item.path -ceq 'fadda.exe') {
        Copy-Item -LiteralPath $oldExe.FullName -Destination $destination
        $oldEntries.Add([ordered]@{path='fadda.exe';bytes=$oldExe.Length;sha256=(Hash $oldExe.FullName)})
    } else {
        Copy-Item -LiteralPath (Join-Path $installerInput $relative) -Destination $destination
        $oldEntries.Add([ordered]@{path=$item.path;bytes=$item.bytes;sha256=$item.sha256})
    }
}
$oldManifest=@(Sort-StageManifest ($oldEntries.ToArray()))
if (-not (Test-Stage $oldInstallerInput $oldManifest) -or $oldManifest.Count -ne 27 -or
    (ConvertTo-Json -InputObject @($oldManifest | Where-Object {$_.path -cne 'fadda.exe'}) -Depth 4 -Compress) -cne
    (ConvertTo-Json -InputObject @($manifest | Where-Object {$_.path -cne 'fadda.exe'}) -Depth 4 -Compress)) { throw 'Baseline package notice inventory differs.' }
$oldManifestPath=Join-Path $oldPackageRoot 'installer_input_manifest.json'
Set-Content -LiteralPath $oldManifestPath -Value (ConvertTo-Json -InputObject $oldManifest -Depth 4 -Compress) -Encoding utf8NoBOM -NoNewline
$oldQaIss=Join-Path $oldPackageRoot 'fadda-notice-qa.iss'
Copy-Item -LiteralPath $qaIss -Destination $oldQaIss
if ((Hash $oldQaIss) -cne (Hash $qaIss)) { throw 'Baseline and candidate QA installer sources differ.' }
$baselineReceipt=[ordered]@{commit=$baseline;native_exe_sha256=(Hash $oldExe.FullName);native_exe_bytes=$oldExe.Length
    metadata_sha256=(Hash $oldMetaPath);tree_sha256=(Hash $oldTreePath);build_ledger_sha256=(Hash $oldBuildPath)
    generated_assets_sha256=(Hash $oldAssets[0].FullName);embedded_assets='generated_none';registry_packages=$oldRegistry.ToArray()
    installer_input_manifest=$oldManifest;installer_input_manifest_sha256=(Hash $oldManifestPath);qa_installer_source_sha256=(Hash $oldQaIss)}
Write-Output 'CROSS_CODE_BASELINE_FROZEN_BUILD_AND_IDENTICAL_NOTICE_INPUTS_PASS'

# Do not install new compiler. Only the standard preinstalled location from the existing CI recipe is admitted.
$iscc = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
$qaBuilds = [Collections.Generic.List[object]]::new()
$installerReceipt = [ordered]@{ status='not_built_compiler_unavailable'; compiler_sha256=$null; compiler_version=$null; compiler_signer=$null; compiler_signature_status=$null; engine_version=$null; compiler_inputs=@(); qa_versions=@() }
if (Test-Path -LiteralPath $iscc -PathType Leaf) {
    $compilerFile = Get-Item -LiteralPath $iscc
    $signature = Get-AuthenticodeSignature -LiteralPath $iscc
    $compilerInfo = [Diagnostics.FileVersionInfo]::GetVersionInfo($iscc)
    $installerReceipt.compiler_sha256 = Hash $iscc
    $installerReceipt.compiler_version = $compilerInfo.FileVersion
    $installerReceipt.compiler_signature_status = $signature.Status.ToString()
    $installerReceipt.compiler_signer = if ($signature.SignerCertificate) { $signature.SignerCertificate.Subject } else { $null }
    # Source: https://jrsoftware.org/inno-setup/downloads/verify identifies Pyrsys B.V.
    # ISCC 6.5.4 source identifies engine separately and supports /O- (no output).
    # The previous admitted runner's wrapper hash was recorded but its PE version was 0.0.0.0.
    # Require the same signed wrapper, exact certificate name, and verify fixed engine/preprocessor/compression siblings.
    $compilerDir = Get-Item -LiteralPath (Split-Path -Parent $iscc)
    $publisherOK = $signature.SignerCertificate -and
        ($signature.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -ceq 'Pyrsys B.V.')
    $trusted = -not $compilerDir.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and
        -not $compilerFile.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and
        $signature.Status -eq 'Valid' -and $publisherOK -and
        $installerReceipt.compiler_sha256 -ceq 'eb6f4410c8db367a5f74127e8025ad2ccacc0afabbe783959d237df3050f97fb'
    $compilerInputs = [Collections.Generic.List[object]]::new()
    $expectedCompilerHashes = @{
        'ISCmplr.dll'='1a6ff68241e7f3b18543bb875283788913abbdd7b9d7403ac094598d044def7a'
        'ISPP.dll'='903729fce54ece07623c8eb795320614929ad2693d3b814e3da0ab23f9d494d2'
        'islzma.dll'='8af307ce3738ab1d37cc7e76b2f76615e2045597d4367c3e40d52b5f2fbd353d'
        'islzma32.exe'='fd977c3ac44c56997d2b4fd6647e97e2457c43991a6ae26a4b2252c0eabdfebb'
        'islzma64.exe'='87a50495aff580b78cad57906a765d3cf28ca508cfa95c24c1247c286ddf71b2'
    }
    if ($trusted) {
        foreach ($name in @('ISCmplr.dll','ISPP.dll','islzma.dll','islzma32.exe','islzma64.exe')) {
            $path = Join-Path $compilerDir.FullName $name
            if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { $trusted = $false; break }
            $file = Get-Item -LiteralPath $path
            $sig = Get-AuthenticodeSignature -LiteralPath $path
            $nameOK = $sig.SignerCertificate -and
                ($sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -ceq 'Pyrsys B.V.')
            $compilerInputs.Add([ordered]@{ name=$name; sha256=(Hash $path); signature_status=$sig.Status.ToString(); publisher_verified=[bool]$nameOK })
            if ($file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $sig.Status -ne 'Valid' -or -not $nameOK -or
                (Hash $path) -cne $expectedCompilerHashes[$name]) {
                $trusted = $false; break
            }
        }
    }
    $installerReceipt.compiler_inputs = $compilerInputs.ToArray()
    $compilerVersion = $null
    if ($trusted) {
        $probeDir = Join-Path $fixture 'compiler-version-probe'
        [void](New-Item -ItemType Directory -Path $probeDir)
        # Source: Compiler.SetupCompiler.pas creates OutputDir even if Output=no, and clears prior setup names there.
        # Own an explicit fresh, empty directory. No actual setup may be written; the script must remain unchanged.
        $probeOut = Join-Path $probeDir 'Output'
        [void](New-Item -ItemType Directory -Path $probeOut)
        if (@(Get-ChildItem -LiteralPath $probeOut -Force).Count) { throw 'Fresh probe output is not empty.' }
        $probe = Join-Path $probeDir 'version.iss'
        @'
[Setup]
AppName=Fadda compiler version probe
AppVersion=0.0.1
DefaultDirName={tmp}\FaddaCompilerProbe
Output=no
OutputDir=Output
Uninstallable=no
SignedUninstaller=no
PrivilegesRequired=lowest
'@ | Set-Content -LiteralPath $probe -Encoding utf8BOM
        $probeHash = Hash $probe
        $probeLog = @(& $iscc '/O-' "/O$probeOut" $probe 2>&1 | ForEach-Object { [string]$_ })
        $probeExit = $LASTEXITCODE
        # Deliberately do not log licensee name or other installed-tool configuration.
        $engineRows = @($probeLog | Where-Object { $_ -match '\ACompiler engine version: Inno Setup (6\.[0-9]+\.[0-9]+(?:\.[0-9]+)?)\s*\z' })
        if ($probeExit -eq 0 -and $engineRows.Count -eq 1 -and
            $engineRows[0] -match '\ACompiler engine version: Inno Setup (6\.[0-9]+\.[0-9]+(?:\.[0-9]+)?)\s*\z') {
            $compilerVersion = [Version]$Matches[1]
            $installerReceipt.engine_version = $compilerVersion.ToString()
        }
        $probeEntries = @(Get-ChildItem -LiteralPath $probeDir -Force -Recurse)
        if ($probeEntries.Count -ne 2 -or
            @($probeEntries | Where-Object { $_.FullName -ceq $probe -and -not $_.PSIsContainer }).Count -ne 1 -or
            @($probeEntries | Where-Object { $_.FullName -ceq $probeOut -and $_.PSIsContainer }).Count -ne 1 -or
            @($probeEntries | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count -or
            @(Get-ChildItem -LiteralPath $probeOut -Force).Count -or (Hash $probe) -cne $probeHash) {
            throw 'No-output probe must preserve exact script and empty owned output directory.'
        }
        Write-Output 'OWNED_COMPILER_PROBE_EMPTY_OUTPUT_AND_SCRIPT_UNCHANGED'
    }
    if (-not $trusted -or $null -eq $compilerVersion -or $compilerVersion -ne [Version]'6.7.1') {
        $installerReceipt.status = 'not_built_compiler_trust_or_version_not_verified'
    } else {
        # Distinct exact source binaries; QA-only version labels exercise the same implicit AppId.
        foreach ($qaVersion in @('2.0.0.201','2.0.0.202')) {
            $isOld = $qaVersion -ceq '2.0.0.201'
            $inputDir = if ($isOld) {$oldInstallerInput} else {$installerInput}
            $iss = if ($isOld) {$oldQaIss} else {$qaIss}
            $packageManifest = if ($isOld) {$oldManifest} else {$manifest}
            $packageManifestPath = if ($isOld) {$oldManifestPath} else {$manifestPath}
            $productSha = if ($isOld) {$baseline} else {$candidate}
            $outDir = Join-Path $fixture ('setup-' + $qaVersion)
            [void](New-Item -ItemType Directory -Path $outDir)
            $setupLog = @(& $iscc '/DFaddaHostedInternalQA=1' "/DFaddaVersion=$qaVersion" "/DFaddaSourceExe=$(Join-Path $inputDir 'fadda.exe')" "/O$outDir" $iss 2>&1 | ForEach-Object { [string]$_ })
            $setupExit = $LASTEXITCODE
            $setupLog | Where-Object { $_ -notmatch '(?i)\A\s*Licensee name:' } | Write-Host
            if ($setupExit -ne 0) { throw 'Trusted preinstalled Inno compiler returned failure.' }
            $setups = @(Get-ChildItem -LiteralPath $outDir -Force)
            if ($setups.Count -ne 1 -or $setups[0].PSIsContainer -or $setups[0].Name -cne ("Fadda-Setup-$qaVersion-x64os-UNSIGNED.exe") -or
                $setups[0].Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Unexpected compiled QA setup files.' }
            $setup = $setups[0]
            $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($setup.FullName)
            $actualVersion = "{0}.{1}.{2}.{3}" -f $info.FileMajorPart,$info.FileMinorPart,$info.FileBuildPart,$info.FilePrivatePart
            if ($info.FileDescription.TrimEnd(' ') -cne 'Fadda Setup (Internal QA)' -or $actualVersion -cne $qaVersion -or
                (Get-AuthenticodeSignature -LiteralPath $setup.FullName).Status -ne 'NotSigned') {
                throw 'Expected exact unsigned QA metadata version.'
            }
            if (-not (Test-Stage $inputDir $packageManifest)) { throw 'Installer input changed during compile.' }
            $qaBuilds.Add([ordered]@{ version=$qaVersion; product_commit=$productSha; full_name=$setup.FullName;
                sha256=(Hash $setup.FullName); bytes=$setup.Length; manifest_sha256=(Hash $packageManifestPath);
                payload_exe_sha256=($packageManifest | Where-Object {$_.path -ceq 'fadda.exe'}).sha256 })
        }
        if ($qaBuilds.Count -ne 2 -or $qaBuilds[0].sha256 -ceq $qaBuilds[1].sha256 -or
            $qaBuilds[0].payload_exe_sha256 -ceq $qaBuilds[1].payload_exe_sha256) { throw 'Expected distinct source binaries and two private setups.' }
        $installerReceipt.status='two_unsigned_cross_code_versions_built_not_launched'
        $installerReceipt.qa_versions=@($qaBuilds | ForEach-Object { [ordered]@{version=$_.version;product_commit=$_.product_commit;sha256=$_.sha256;bytes=$_.bytes
            manifest_sha256=$_.manifest_sha256;payload_exe_sha256=$_.payload_exe_sha256} })
    }
}
function Invoke-Bounded([string]$Exe, [string[]]$Arguments, [int]$Seconds) {
    $start = [Diagnostics.ProcessStartInfo]::new($Exe)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $fixture
    foreach ($argument in $Arguments) { $start.ArgumentList.Add($argument) }
    $p = [Diagnostics.Process]::Start($start)
    try {
        if (-not $p.WaitForExit($Seconds * 1000)) {
            try { $p.Kill($true) } catch { Write-Warning "Could not stop timed-out process: $_" }
            throw "Timed out after $Seconds seconds: $Exe"
        }
        return $p.ExitCode
    } finally { $p.Dispose() }
}

function Get-StartShortcutMismatch([string]$ExpectedTarget, [string]$ActualTarget, [string]$ActualArguments) {
    $issues = @(
        if ($ActualTarget -ine $ExpectedTarget) {
            $expected = ConvertTo-Json -InputObject $ExpectedTarget -Compress
            $actual = ConvertTo-Json -InputObject $ActualTarget -Compress
            "target mismatch: expected $expected; COM returned $actual"
        }
        if ($ActualArguments.Length -ne 0) {
            "arguments mismatch: expected empty; COM returned $($ActualArguments.Length) characters"
        }
    )
    return ($issues -join '; ')
}

function Read-OwnedShortcutMismatch([string]$Group, [string]$Leaf, [string]$Installed) {
    $groupInfo = Get-Item -LiteralPath $Group -Force
    if (-not $groupInfo.PSIsContainer -or ($groupInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Installer did not create a plain fixture Start menu group'
    }
    $linkInfo = Get-Item -LiteralPath (Join-Path $Group $Leaf) -Force
    if ($linkInfo.PSIsContainer -or ($linkInfo.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected one plain fixture Start menu shortcut'
    }
    if (-not ('FaddaCiNativeShortcut' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Threading;

public static class FaddaCiNativeShortcut
{
    private const uint SlgpRawPath = 4;
    private const int StgmRead = 0;

    [DllImport("ole32.dll")]
    private static extern int CoInitializeEx(IntPtr reserved, uint apartment);

    [DllImport("ole32.dll")]
    private static extern void CoUninitialize();

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellLinkW
    {
        [PreserveSig] int GetPath(IntPtr path, int chars, IntPtr findData, uint flags);
        [PreserveSig] int GetIDList(out IntPtr idList);
        [PreserveSig] int SetIDList(IntPtr idList);
        [PreserveSig] int GetDescription(IntPtr description, int chars);
        [PreserveSig] int SetDescription([MarshalAs(UnmanagedType.LPWStr)] string description);
        [PreserveSig] int GetWorkingDirectory(IntPtr directory, int chars);
        [PreserveSig] int SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string directory);
        [PreserveSig] int GetArguments(IntPtr arguments, int chars);
    }

    private static string ReadText(Func<IntPtr, int, int> read, int capacity, string field)
    {
        IntPtr buffer = Marshal.AllocHGlobal(checked(capacity * sizeof(char)));
        try
        {
            for (int i = 0; i < capacity; ++i)
                Marshal.WriteInt16(buffer, i * sizeof(char), -1);
            int hr = read(buffer, capacity);
            // S_FALSE from GetPath is not success: no valid path was retrieved.
            if (hr != 0)
                throw new COMException(field + " failed (HRESULT 0x" + hr.ToString("X8") + ")", hr);
            for (int i = 0; i < capacity - 1; ++i)
                if (Marshal.ReadInt16(buffer, i * sizeof(char)) == 0)
                    return Marshal.PtrToStringUni(buffer, i);
            throw new InvalidOperationException(field + " was not terminated within the bounded buffer");
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    private static string[] ReadOnSta(string path)
    {
        int hr = CoInitializeEx(IntPtr.Zero, 2); // COINIT_APARTMENTTHREADED
        if (hr < 0) Marshal.ThrowExceptionForHR(hr);
        object instance = null;
        try
        {
            var clsid = new Guid("00021401-0000-0000-C000-000000000046");
            instance = Activator.CreateInstance(Type.GetTypeFromCLSID(clsid, true));
            ((IPersistFile)instance).Load(path, StgmRead);
            var link = (IShellLinkW)instance;
            string target = ReadText((buffer, chars) =>
                link.GetPath(buffer, chars, IntPtr.Zero, SlgpRawPath), 260, "GetPath(SLGP_RAWPATH)");
            if (String.IsNullOrEmpty(target))
                throw new InvalidOperationException("Native Shell Link returned an empty raw target");
            string arguments = ReadText(link.GetArguments, 32768, "GetArguments");
            return new[] { target, arguments };
        }
        finally
        {
            try
            {
                if (instance != null) Marshal.FinalReleaseComObject(instance);
            }
            finally
            {
                CoUninitialize();
            }
        }
    }

    public static string[] Read(string path)
    {
        string[] result = null;
        ExceptionDispatchInfo failure = null;
        var thread = new Thread(() =>
        {
            try { result = ReadOnSta(path); }
            catch (Exception e) { failure = ExceptionDispatchInfo.Capture(e); }
        });
        thread.IsBackground = true;
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        if (!thread.Join(TimeSpan.FromSeconds(10)))
            throw new TimeoutException("Native shortcut metadata read did not finish");
        if (failure != null) failure.Throw();
        return result;
    }
}
'@
    }
    try {
        # Read only the exact verified file. Never resolve, save, or launch the shortcut.
        $fields = [FaddaCiNativeShortcut]::Read($linkInfo.FullName)
    } catch {
        return "native metadata unavailable: $($_.Exception.Message)"
    }
    return (Get-StartShortcutMismatch $Installed $fields[0] $fields[1])
}



function Read-FaddaRegistration {
    # Read only the exact expected product key, not registry enumeration or unrelated installations.
    $subkey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Fadda (فضّي)_is1'
    foreach ($hive in @('CurrentUser','LocalMachine')) {
        foreach ($view in @('Registry64','Registry32')) {
            $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]$hive,[Microsoft.Win32.RegistryView]$view)
            try {
                $key = $base.OpenSubKey($subkey,$false)
                if ($null -ne $key) {
                    try {
                        [ordered]@{
                            hive=$hive; view=$view; install_location=$key.GetValue('InstallLocation',$null)
                            display_name=$key.GetValue('DisplayName',$null); display_version=$key.GetValue('DisplayVersion',$null)
                            uninstall_string=$key.GetValue('UninstallString',$null); quiet_uninstall_string=$key.GetValue('QuietUninstallString',$null)
                        }
                    } finally { $key.Dispose() }
                }
            } finally { $base.Dispose() }
        }
    }
}
function Get-PlainFolder([string]$Folder) {
    $dir = Get-Item -LiteralPath $Folder -Force
    if (-not $dir.PSIsContainer -or $dir.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
        $dir.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected an ordinary local folder.' }
    $dir
}
function Require-OwnedG([string]$Image,[int]$DiskNumber) {
    $ownedImage = Get-DiskImage -ImagePath $Image -ErrorAction Stop
    $ownedDisks = @($ownedImage | Get-Disk -ErrorAction Stop)
    if (-not $ownedImage.Attached -or $ownedDisks.Count -ne 1 -or $ownedDisks[0].Number -ne $DiskNumber -or
        $ownedDisks[0].IsSystem -or $ownedDisks[0].IsBoot -or $ownedDisks[0].IsReadOnly -or $ownedDisks[0].IsOffline) {
        throw 'Owned image identity not current.'
    }
    $assigned = Get-Partition -DriveLetter G -ErrorAction Stop
    if ($assigned.DiskNumber -ne $DiskNumber -or (Get-Volume -DriveLetter G -ErrorAction Stop).FileSystem -ne 'NTFS') {
        throw 'G is not the known owned NTFS fixture.'
    }
}
function New-OwnedG {
    # Preserve prior integrated VHDX gate; never select or format a preexisting physical/user disk.
    if ($env:SystemDrive -ieq 'G:' -or (Test-Path 'G:\') -or
        @(Get-PSDrive -Name G -ErrorAction SilentlyContinue).Count -or
        @([IO.DriveInfo]::GetDrives() | Where-Object { $_.Name -ieq 'G:\' }).Count -or
        @(Get-Partition -DriveLetter G -ErrorAction SilentlyContinue).Count) { throw 'G is not vacant; stop.' }
    $vhdx = Join-Path $fixture 'owned-installer-lifecycle.vhdx'
    $diskScript = Join-Path $fixture 'owned-vhdx.txt'
    if ((Test-Path -LiteralPath $vhdx) -or (Test-Path -LiteralPath $diskScript)) { throw 'Owned fixture names already exist.' }
    @"
create vdisk file="$vhdx" maximum=1024 type=expandable
select vdisk file="$vhdx"
attach vdisk
"@ | Set-Content -LiteralPath $diskScript -Encoding ascii
    & diskpart /s $diskScript | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'Fresh owned VHDX creation or attach failed.' }
    $file = Get-Item -LiteralPath $vhdx
    if ($file.PSIsContainer -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Not an ordinary owned image file.' }
    $image = Get-DiskImage -ImagePath $vhdx -ErrorAction Stop
    $disks = @($image | Get-Disk -ErrorAction Stop)
    if (-not $image.Attached -or $disks.Count -ne 1) { throw 'Owned image does not identify exactly one attached disk.' }
    $disk = $disks[0]
    if ($disk.IsBoot -or $disk.IsSystem -or $disk.IsReadOnly -or $disk.PartitionStyle -ne 'RAW') {
        throw 'Refusing initialization of anything other than fresh owned RAW image.'
    }
    $number = $disk.Number
    if ($disk.IsOffline) { Set-Disk -Number $number -IsOffline $false -ErrorAction Stop }
    $recheck = @((Get-DiskImage -ImagePath $vhdx -ErrorAction Stop) | Get-Disk -ErrorAction Stop)
    if ($recheck.Count -ne 1 -or $recheck[0].Number -ne $number -or $recheck[0].IsSystem -or $recheck[0].IsBoot -or
        $recheck[0].PartitionStyle -ne 'RAW' -or $recheck[0].IsOffline -or $recheck[0].IsReadOnly) { throw 'Owned disk identity changed.' }
    Initialize-Disk -Number $number -PartitionStyle GPT -ErrorAction Stop | Out-Null
    $part = New-Partition -DiskNumber $number -UseMaximumSize -DriveLetter G -ErrorAction Stop
    $ownedAfter = @((Get-DiskImage -ImagePath $vhdx -ErrorAction Stop) | Get-Disk -ErrorAction Stop)
    $assigned = Get-Partition -DriveLetter G -ErrorAction Stop
    if ($ownedAfter.Count -ne 1 -or $ownedAfter[0].Number -ne $number -or $ownedAfter[0].IsSystem -or $ownedAfter[0].IsBoot -or
        $part.DiskNumber -ne $number -or $assigned.DiskNumber -ne $number -or $assigned.PartitionNumber -ne $part.PartitionNumber) {
        throw 'G partition identity changed before format.'
    }
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel 'FaddaLifecycleOwned' -Confirm:$false -ErrorAction Stop | Out-Null
    Require-OwnedG $vhdx $number
    Write-Host "Owned VHDX NTFS fixture attached as G; disk=$number"
    [ordered]@{ image=$vhdx; disk=$number }
}

function Read-OwnedInstalledState {
    param([string]$App,[string]$Version,[object[]]$Expected,[string]$GroupPath,[string]$StartLeaf,
          [string]$Desktop,[string]$DesktopLeaf,[string]$RetainedAppFile,[string]$RetainedAppHash)
    [void](Get-PlainFolder $App)
    $all = @(Get-ChildItem -LiteralPath $App -Recurse -Force)
    if (@($all | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count) {
        throw 'Unexpected installed reparse point; stop.'
    }
    $installedRows = [Collections.Generic.List[object]]::new()
    $known = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($item in $Expected) {
        $path = Join-Path $App (([string]$item.path).Replace('/','\'))
        if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Get-Item -LiteralPath $path).Length -ne $item.bytes -or
            (Hash $path) -cne $item.sha256 -or -not $known.Add($path)) { throw 'Installed byte evidence mismatch.' }
        $installedRows.Add([ordered]@{ path=$item.path; bytes=$item.bytes; sha256=$item.sha256 })
    }
    $uninstaller = Join-Path $App 'unins000.exe'
    $uninstallData = Join-Path $App 'unins000.dat'
    $uninstallMsg = Join-Path $App 'unins000.msg'
    if (-not (Test-Path -LiteralPath $uninstaller -PathType Leaf) -or -not (Test-Path -LiteralPath $uninstallData -PathType Leaf)) {
        throw 'Exact fresh uninstaller/exact log absent.'
    }
    $uninstallRows = [Collections.Generic.List[object]]::new()
    foreach ($path in @($uninstaller,$uninstallData,$uninstallMsg)) {
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            $file = Get-Item -LiteralPath $path -Force
            if ($file.Length -le 0 -or -not $known.Add($file.FullName)) { throw 'Invalid owned uninstall file.' }
            $uninstallRows.Add([ordered]@{ path=$file.Name; bytes=$file.Length; sha256=(Hash $file.FullName) })
        }
    }
    if ($RetainedAppFile) {
        if (-not (Test-Path -LiteralPath $RetainedAppFile -PathType Leaf) -or
            (Hash $RetainedAppFile) -cne $RetainedAppHash -or -not $known.Add($RetainedAppFile)) { throw 'App-local synthetic file not retained.' }
    }
    $installedFiles = @($all | Where-Object { -not $_.PSIsContainer })
    if ($installedFiles.Count -ne $known.Count -or @($installedFiles | Where-Object { -not $known.Contains($_.FullName) }).Count) {
        throw 'Unexpected installed files; no upgrade/uninstall without complete owned inventory.'
    }
    if ((Get-AuthenticodeSignature -LiteralPath $uninstaller).Status -ne 'NotSigned') { throw 'Unexpected signed uninstall fixture.' }
    $registration = @(Read-FaddaRegistration)
    $uninstallQuoted = '"' + $uninstaller + '"'
    if ($registration.Count -lt 1 -or $registration.Count -gt 2 -or @($registration | Where-Object {
        $_.hive -cne 'CurrentUser' -or $_.install_location -ine ($App + '\') -or $_.display_version -cne $Version -or
        $_.display_name -notlike 'Fadda (فضّي)*' -or
        $_.uninstall_string -cnotin @($uninstallQuoted,($uninstallQuoted + ' /LOG')) -or
        $_.quiet_uninstall_string -cnotin @(($uninstallQuoted + ' /SILENT'),($uninstallQuoted + ' /SILENT /LOG'))
    }).Count) { throw 'Exact per-user uninstall registration does not identify owned version and target.' }
    $installed = Join-Path $App 'fadda.exe'
    $startMismatch = Read-OwnedShortcutMismatch $GroupPath $StartLeaf $installed
    $desktopMismatch = Read-OwnedShortcutMismatch $Desktop $DesktopLeaf $installed
    if ($startMismatch -or $desktopMismatch) { throw "Owned shortcut metadata mismatch. Start: $startMismatch Desktop: $desktopMismatch" }
    $groupFiles = @(Get-ChildItem -LiteralPath $GroupPath -Force)
    if ($groupFiles.Count -ne 1 -or $groupFiles[0].Name -cne $StartLeaf) { throw 'Unexpected fixture group entries.' }
    [ordered]@{
        version=$Version; manifest=$installedRows.ToArray(); manifest_count=$installedRows.Count
        installed_exe_sha256=(Hash $installed); uninstaller_files=$uninstallRows.ToArray()
        registry=$registration; start_link_sha256=(Hash (Join-Path $GroupPath $StartLeaf)); desktop_link_sha256=(Hash (Join-Path $Desktop $DesktopLeaf))
    }
}
function Test-OwnedPersistedSchemas {
    param([string]$SourceRoot,[string]$Label,[string]$SettingsPath,[string]$TsvPath,[string]$SettingsHash,[string]$TsvHash)
    # Exact owned file copies and actual two-version parser paths only: AppMover constructor does not resolve/scan/move.
    if ($Label -cnotin @('baseline','candidate') -or (Hash $SettingsPath) -cne $SettingsHash -or (Hash $TsvPath) -cne $TsvHash) {
        throw 'Synthetic settings/TSV decoder input changed.'
    }
    $crate = Join-Path $fixture ('schema-decoder-' + $Label)
    $src = Join-Path $crate 'src'
    $data = Join-Path $crate 'fixture-data'
    [void](New-Item -ItemType Directory -Path $crate)
    [void](New-Item -ItemType Directory -Path $src,$data)
    $core = (Join-Path $SourceRoot 'crates\fadda-core').Replace('\','/')
    $mover = (Join-Path $SourceRoot 'crates\fadda-mover').Replace('\','/')
    if ($core -notmatch '\A[A-Za-z]:/[A-Za-z0-9_/.-]+\z' -or $mover -notmatch '\A[A-Za-z]:/[A-Za-z0-9_/.-]+\z') {
        throw 'Unexpected exact product crate path.'
    }
    $manifestFile = Join-Path $crate 'Cargo.toml'
    @"
[package]
name = "owned-fadda-persisted-schema-only-qa"
version = "0.0.0"
edition = "2021"
[workspace]
[dependencies]
fadda-core = { path = "$core" }
fadda-mover = { path = "$mover" }
"@ | Set-Content -LiteralPath $manifestFile -Encoding utf8NoBOM
    $settingsCopy=Join-Path $data 'settings.json'
    $tsvCopy=Join-Path $data 'moved_apps.tsv'
    Copy-Item -LiteralPath $SettingsPath -Destination $settingsCopy
    Copy-Item -LiteralPath $TsvPath -Destination $tsvCopy
    if ((Hash $settingsCopy) -cne $SettingsHash -or (Hash $tsvCopy) -cne $TsvHash) { throw 'Schema fixture copies differ.' }
    @'
#[test]
fn qa_settings_and_moved_apps_decode_without_engine_or_move() {
    let raw = include_str!("../fixture-data/settings.json");
    let expected = fadda_core::FaddaSettings {
        refpack_enabled: false,
        live_query_opt_in: false,
        shadow_mode: true,
        quarantine_days: 17,
        language_ar: true,
        critical_free_mb: 768,
        dark_mode: true,
    };
    let decoded = fadda_core::FaddaSettings::from_json(raw);
    assert_eq!(decoded, expected);
    assert_eq!(decoded.to_json(), raw);
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixture-data");
    let mover = fadda_mover::AppMover::new(fadda_core::StorageRoot { root });
    // Only the record reader; no discover, move, restore, registry, resolver or device API.
    let records = mover.load_moved_records();
    assert_eq!(records.len(), 1);
    let r = &records[0];
    assert_eq!(r.id, "qa-record-only");
    assert_eq!(r.name, "برنامج تجريبي");
    assert_eq!(r.publisher, "fixture publisher");
    assert_eq!(r.category, "qa-category");
    assert_eq!(r.original_path, r"Q:\FaddaSynthetic\original");
    assert_eq!(r.original_drive, "Q:");
    assert_eq!(r.moved_to_path, r"G:\FaddaSynthetic\moved");
    assert_eq!(r.current_drive, "G:");
    assert_eq!(r.size_bytes, 12345);
    assert_eq!(r.file_count, 3);
    assert_eq!(r.moved_at, "2026-12-25T00:00:00Z");
}
'@ | Set-Content -LiteralPath (Join-Path $src 'lib.rs') -Encoding utf8NoBOM
    $oldEnvTarget=$env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR=Join-Path $crate 'target'
    try {
        & cargo generate-lockfile --offline --manifest-path $manifestFile | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'Offline schema fixture lock failed.' }
        $name='qa_settings_and_moved_apps_decode_without_engine_or_move'
        $result = @(& cargo test --frozen --manifest-path $manifestFile --target $target --lib $name -- --exact 2>&1 | ForEach-Object {[string]$_})
        $exit = $LASTEXITCODE
        $result | Write-Host
        $resultText=$result -join [Environment]::NewLine
        if ($exit -ne 0 -or $resultText -notmatch 'running 1 test' -or $resultText -notmatch 'test result: ok\. 1 passed; 0 failed; 0 ignored') {
            throw 'Exact schema parser test failed.'
        }
    } finally { $env:CARGO_TARGET_DIR=$oldEnvTarget }
    if ((Hash $SettingsPath) -cne $SettingsHash -or (Hash $TsvPath) -cne $TsvHash -or
        (Hash $settingsCopy) -cne $SettingsHash -or (Hash $tsvCopy) -cne $TsvHash -or
        (& git -C $SourceRoot status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Schema fixture mutated bytes or product checkout.' }
    Write-Host "CROSS_CODE_SCHEMA_PARSER_1_PASS $Label"
    [ordered]@{product_commit=if ($Label -ceq 'baseline') {$baseline} else {$candidate};label=$Label
        selector=$name;passed=1;failed=0;ignored=0;settings_sha256=$SettingsHash;moved_apps_tsv_sha256=$TsvHash;engine_move_restore_or_app_launched=$false}
}
function Invoke-OwnedInstallerUpgrade {
    param([object[]]$Builds,[object[]]$OldExpected,[object[]]$Expected)
    $sections = @([regex]::Matches((Get-Content -LiteralPath $qaIss -Raw),'(?m)^\[([A-Za-z]+)\]\s*$') | ForEach-Object { $_.Groups[1].Value })
    if (($sections -join ',') -cne 'Setup,Files,Icons,Code' -or
        (Get-Content -LiteralPath $qaIss -Raw) -notmatch '(?m)^PrivilegesRequired=lowest\r?$' -or
        (Get-Content -LiteralPath $qaIss -Raw) -notmatch '(?m)^SignedUninstaller=no\r?$' -or
        (Get-Content -LiteralPath $qaIss -Raw) -notmatch '(?m)^AppName=Fadda \(فضّي\)\r?$' -or
        (Get-Content -LiteralPath $qaIss -Raw) -match '(?m)^AppId=') { throw 'Unreviewed installer sections, privilege, signer or implicit product identity.' }
    if ($Builds.Count -ne 2 -or $Builds[0].version -cne '2.0.0.201' -or $Builds[1].version -cne '2.0.0.202' -or
        $Builds[0].product_commit -cne $baseline -or $Builds[1].product_commit -cne $candidate -or
        -not (Test-Stage $oldInstallerInput $OldExpected) -or -not (Test-Stage $installerInput $Expected)) { throw 'Expected exact cross-code source builds and manifests.' }
    foreach ($build in $Builds) {
        if ((Hash $build.full_name) -cne $build.sha256 -or (Get-AuthenticodeSignature -LiteralPath $build.full_name).Status -ne 'NotSigned') {
            throw 'Setup byte identity or unsigned state changed.'
        }
    }
    if (@(Read-FaddaRegistration).Count) { throw 'Existing product registration is outside this fresh fixture.' }
    $programs = (Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::Programs))).FullName
    $desktop = (Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::DesktopDirectory))).FullName
    $id = [guid]::NewGuid().ToString('N')
    $groupName = 'FaddaCrossCodeUpgradeQa-' + $id
    $groupPath = Join-Path $programs $groupName
    $startLeaf = 'فضّي — نضّف جهازك بأمان.lnk'
    $desktopLeaf = 'فضّي.lnk'
    $startLink = Join-Path $groupPath $startLeaf
    $desktopLink = Join-Path $desktop $desktopLeaf
    if ((Test-Path -LiteralPath $groupPath) -or (Test-Path -LiteralPath $desktopLink)) { throw 'Existing shortcuts outside fresh fixture.' }
    $ownership = New-OwnedG
    Require-OwnedG $ownership.image $ownership.disk
    $ownedRoot = "G:\FaddaCrossCodeUpgradeQa-$id"
    $app = Join-Path $ownedRoot 'app'
    if ($app -notmatch '\AG:\\FaddaCrossCodeUpgradeQa-[0-9a-f]{32}\\app\z' -or (Test-Path -LiteralPath $ownedRoot)) { throw 'Target not fresh owned folder.' }
    [void](New-Item -ItemType Directory -Path $ownedRoot)
    [void](Get-PlainFolder $ownedRoot)
    if ((Test-Path -LiteralPath $app) -or @(Read-FaddaRegistration).Count -or
        (Test-Path -LiteralPath $groupPath) -or (Test-Path -LiteralPath $desktopLink) -or
        (Hash ($Builds[0].full_name)) -cne $Builds[0].sha256) { throw 'First install ownership evidence changed.' }
    Require-OwnedG $ownership.image $ownership.disk
    $flags = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-','/NOCLOSEAPPLICATIONS','/NORESTARTAPPLICATIONS')
    $firstLog = Join-Path $fixture 'owned-first-install.log'
    $exit = Invoke-Bounded ($Builds[0].full_name) ($flags + @("/DIR=$app","/GROUP=$groupName","/LOG=$firstLog")) 90
    if ($exit -ne 0) { throw "Owned first install exited $exit." }
    Require-OwnedG $ownership.image $ownership.disk
    $first = Read-OwnedInstalledState -App $app -Version ($Builds[0].version) -Expected $OldExpected -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile '' -RetainedAppHash ''
    Write-Host 'CROSS_CODE_OLD_INSTALL_VERSION_AND_27_EXACT_BYTES_PASS'
    # Explicit inert fixture workspace, not resolved by or passed to an Engine.
    $workspace = Join-Path $ownedRoot 'workspace'
    [void](New-Item -ItemType Directory -Path $workspace)
    [void](Get-PlainFolder $workspace)
    $settings = Join-Path $workspace 'settings.json'
    $audit = Join-Path $workspace 'audit.jsonl'
    $moves = Join-Path $workspace 'moved_folders.json'
    $tsv = Join-Path $workspace 'moved_apps.tsv'
    $retained = Join-Path $app 'qa-retained-sentinel.txt'
    $outside = Join-Path $ownedRoot 'outside-fixture-sentinel.txt'
    $lf = [string][char]10
    $settingsText = (@(
        '{',
        '  "refpack_enabled": false,',
        '  "live_query_opt_in": false,',
        '  "shadow_mode": true,',
        '  "quarantine_days": 17,',
        '  "language_ar": true,',
        '  "critical_free_mb": 768,',
        '  "dark_mode": true',
        '}'
    ) -join $lf) + $lf
    $tab=[string][char]9
    $tsvText=(@('qa-record-only','برنامج تجريبي','fixture publisher','qa-category','Q:\FaddaSynthetic\original','Q:','G:\FaddaSynthetic\moved','G:','12345','3','2026-12-25T00:00:00Z') -join $tab) + $lf
    $auditText='{"ts":0,"event":"qa-only-event","target":"synthetic-target","verdict":"review","detail":"inert test record, not operational audit"}' + $lf
    $folderText='{"id":"qa-only-folder","from":"Q:\\FaddaSynthetic\\folder","to":"G:\\FaddaSynthetic\\folder","bytes":456}' + $lf
    $seeds = @(
        [ordered]@{path=$settings; text=$settingsText},
        [ordered]@{path=$audit; text=$auditText},
        [ordered]@{path=$moves; text=$folderText},
        [ordered]@{path=$tsv; text=$tsvText},
        [ordered]@{path=$retained; text='synthetic app-local file retained through upgrade and uninstall'},
        [ordered]@{path=$outside; text='synthetic sibling retained through upgrade and uninstall'}
    )
    $seedRows = [Collections.Generic.List[object]]::new()
    foreach ($seed in $seeds) {
        if (Test-Path -LiteralPath $seed.path) { throw 'Synthetic fixture path already exists.' }
        [IO.File]::WriteAllText($seed.path,$seed.text)
        $seedRows.Add([ordered]@{path=$seed.path; bytes=(Get-Item -LiteralPath $seed.path).Length; sha256=(Hash $seed.path)})
    }
    $seedHash = ($seedRows | Where-Object { $_.path -ceq $settings }).sha256
    $tsvHash = ($seedRows | Where-Object { $_.path -ceq $tsv }).sha256
    $auditObject=Get-Content -LiteralPath $audit -Raw | ConvertFrom-Json
    $folderObject=Get-Content -LiteralPath $moves -Raw | ConvertFrom-Json
    if ($auditObject.event -cne 'qa-only-event' -or $auditObject.ts -ne 0 -or $folderObject.id -cne 'qa-only-folder' -or $folderObject.bytes -ne 456) { throw 'Inert JSONL schema fixture shape mismatch.' }
    $oldDecoder=Test-OwnedPersistedSchemas -SourceRoot $baselineRoot -Label baseline -SettingsPath $settings -TsvPath $tsv -SettingsHash $seedHash -TsvHash $tsvHash
    $retainedHash = ($seedRows | Where-Object { $_.path -ceq $retained }).sha256
    # Re-read first exact registration, links and generated files before any second setup execution.
    Require-OwnedG $ownership.image $ownership.disk
    $current = Read-OwnedInstalledState -App $app -Version ($Builds[0].version) -Expected $OldExpected -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile $retained -RetainedAppHash $retainedHash
    if ((ConvertTo-Json -InputObject $first -Depth 8 -Compress) -cne (ConvertTo-Json -InputObject $current -Depth 8 -Compress) -or
        (Hash ($Builds[1].full_name)) -cne $Builds[1].sha256 -or (Get-AuthenticodeSignature -LiteralPath ($Builds[1].full_name)).Status -ne 'NotSigned') {
        throw 'First installation or second setup identity changed.'
    }
    foreach ($seed in $seedRows) {
        if (-not (Test-Path -LiteralPath $seed.path -PathType Leaf) -or (Hash $seed.path) -cne $seed.sha256 -or
            (Get-Item -LiteralPath $seed.path -Force).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Pre-upgrade seed ownership changed.' }
    }
    $secondLog = Join-Path $fixture 'owned-second-upgrade.log'
    $exit = Invoke-Bounded ($Builds[1].full_name) ($flags + @("/DIR=$app","/GROUP=$groupName","/LOG=$secondLog")) 90
    if ($exit -ne 0) { throw "Owned cross-code upgrade exited $exit." }
    Require-OwnedG $ownership.image $ownership.disk
    $second = Read-OwnedInstalledState -App $app -Version ($Builds[1].version) -Expected $Expected -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile $retained -RetainedAppHash $retainedHash
    if ($first.installed_exe_sha256 -cne $Builds[0].payload_exe_sha256 -or $second.installed_exe_sha256 -cne $Builds[1].payload_exe_sha256 -or
        $first.installed_exe_sha256 -ceq $second.installed_exe_sha256 -or
        (ConvertTo-Json -InputObject @($first.manifest | Where-Object {$_.path -cne 'fadda.exe'}) -Depth 4 -Compress) -cne
        (ConvertTo-Json -InputObject @($second.manifest | Where-Object {$_.path -cne 'fadda.exe'}) -Depth 4 -Compress)) {
        throw 'Cross-code upgrade did not replace exact old executable with exact candidate while preserving verified notice entries.'
    }
    foreach ($seed in $seedRows) {
        if (-not (Test-Path -LiteralPath $seed.path -PathType Leaf) -or
            (Get-Item -LiteralPath $seed.path).Length -ne $seed.bytes -or (Hash $seed.path) -cne $seed.sha256 -or
            (Get-Item -LiteralPath $seed.path -Force).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Synthetic upgrade continuity failure.' }
    }
    Write-Host 'CROSS_CODE_UPGRADE_OLD_EXE_REPLACED_27_EXACT_BYTES_6_SENTINELS_PASS'
    $newDecoder=Test-OwnedPersistedSchemas -SourceRoot $PWD.Path -Label candidate -SettingsPath $settings -TsvPath $tsv -SettingsHash $seedHash -TsvHash $tsvHash
    $currentSecond = Read-OwnedInstalledState -App $app -Version ($Builds[1].version) -Expected $Expected -GroupPath $groupPath -StartLeaf $startLeaf -Desktop $desktop -DesktopLeaf $desktopLeaf -RetainedAppFile $retained -RetainedAppHash $retainedHash
    if ((ConvertTo-Json -InputObject $second -Depth 8 -Compress) -cne (ConvertTo-Json -InputObject $currentSecond -Depth 8 -Compress)) {
        throw 'Upgraded installed identity changed before uninstall.'
    }
    Require-OwnedG $ownership.image $ownership.disk
    [void](Get-PlainFolder $ownedRoot)
    [void](Get-PlainFolder $app)
    [void](Get-PlainFolder $workspace)
    foreach ($seed in $seedRows) {
        if (-not (Test-Path -LiteralPath $seed.path -PathType Leaf) -or (Hash $seed.path) -cne $seed.sha256 -or
            (Get-Item -LiteralPath $seed.path -Force).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Pre-uninstall seed ownership changed.' }
    }
    $uninstaller = Join-Path $app 'unins000.exe'
    $uninstallLog = Join-Path $fixture 'owned-upgrade-uninstall.log'
    $exit = Invoke-Bounded $uninstaller @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',"/LOG=$uninstallLog") 90
    if ($exit -ne 0) { throw "Owned upgraded uninstaller exited $exit; no manual delete." }
    for ($i=0; $i -lt 80 -and ((Test-Path -LiteralPath $uninstaller) -or (Test-Path -LiteralPath $startLink) -or
        (Test-Path -LiteralPath $desktopLink) -or @(Read-FaddaRegistration).Count); $i++) { Start-Sleep -Milliseconds 250 }
    Require-OwnedG $ownership.image $ownership.disk
    foreach ($item in $Expected) {
        if (Test-Path -LiteralPath (Join-Path $app (([string]$item.path).Replace('/','\')))) { throw 'Owned uninstall left a manifest file.' }
    }
    foreach ($item in $second.uninstaller_files) {
        if (Test-Path -LiteralPath (Join-Path $app $item.path)) { throw 'Owned uninstall left generated uninstaller file.' }
    }
    if ((Test-Path -LiteralPath $startLink) -or (Test-Path -LiteralPath $desktopLink) -or @(Read-FaddaRegistration).Count) { throw 'Owned uninstall left shortcut or registration.' }
    foreach ($seed in $seedRows) {
        if (-not (Test-Path -LiteralPath $seed.path -PathType Leaf) -or
            (Get-Item -LiteralPath $seed.path).Length -ne $seed.bytes -or (Hash $seed.path) -cne $seed.sha256 -or
            (Get-Item -LiteralPath $seed.path -Force).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Synthetic uninstall continuity failure.' }
    }
    $remaining = @(Get-ChildItem -LiteralPath $ownedRoot -Recurse -Force -File)
    if ($remaining.Count -ne $seedRows.Count -or @($remaining | Where-Object { $_.FullName -cnotin @($seedRows | ForEach-Object {$_.path}) }).Count) {
        throw 'Unexpected remaining owned fixture files.'
    }
    Write-Host 'CROSS_CODE_UPGRADED_UNINSTALL_27_PAYLOAD_AND_SHORTCUTS_AND_REGISTRATION_REMOVED_6_SENTINELS_RETAINED'
    [ordered]@{
        status='owned_hosted_cross_code_upgrade_and_uninstall_pass_no_app_launch'
        exact_distinct_source_binary_replacement_verified=$true; runtime_semantic_migration_verified=$false; same_implicit_app_id=$true
        first_product_commit=$baseline; second_product_commit=$candidate; first_version=$first.version; second_version=$second.version
        first_installed_manifest_count=$first.manifest_count; second_installed_manifest_count=$second.manifest_count
        exact_first_manifest=$first.manifest; exact_second_manifest=$second.manifest; first_manifest_sha256=(Hash $oldManifestPath); second_manifest_sha256=(Hash $manifestPath)
        first_installed_exe_sha256=$first.installed_exe_sha256; second_installed_exe_sha256=$second.installed_exe_sha256
        first_uninstaller_files=$first.uninstaller_files; second_uninstaller_files=$second.uninstaller_files
        first_shortcut_start_sha256=$first.start_link_sha256; first_shortcut_desktop_sha256=$first.desktop_link_sha256
        second_shortcut_start_sha256=$second.start_link_sha256; second_shortcut_desktop_sha256=$second.desktop_link_sha256
        both_version_shortcuts_raw_target_and_no_args=$true; first_registration_views=@($first.registry | ForEach-Object {$_.view})
        second_registration_views=@($second.registry | ForEach-Object {$_.view})
        exact_seed_hashes=@($seedRows | ForEach-Object { [ordered]@{name=$_.path.Substring($ownedRoot.Length+1);bytes=$_.bytes;sha256=$_.sha256} })
        seeds_retained_after_upgrade=$seedRows.Count; seeds_retained_after_uninstall=$seedRows.Count; baseline_schema_decoder=$oldDecoder; candidate_schema_decoder=$newDecoder
        audit_and_moved_folder_writer_schema_identical_only_no_reader_or_import_exercised=$true
        uninstalled_manifest_count=$Expected.Count; uninstall_files_removed=$second.uninstaller_files.Count
        both_shortcuts_removed=$true; exact_registration_removed=$true
        first_install_log_sha256=(Hash $firstLog); second_upgrade_log_sha256=(Hash $secondLog); uninstall_log_sha256=(Hash $uninstallLog)
        owned_disk_number=$ownership.disk; setup_launch_attempts=2; uninstaller_launch_attempted=$true; app_launch_attempted=$false; manual_delete_attempted=$false
    }
}
$upgradeReceipt = [ordered]@{status='not_attempted_without_verified_two_setups'}
if ($installerReceipt.status -ceq 'two_unsigned_cross_code_versions_built_not_launched') {
    $upgradeReceipt = Invoke-OwnedInstallerUpgrade -Builds ($qaBuilds.ToArray()) -OldExpected $oldManifest -Expected $manifest
    $installerReceipt.status = 'two_unsigned_distinct_source_versions_executed_only_owned_fixture'
}
Write-Output ('INSTALLER_UPGRADE_STATUS=' + $upgradeReceipt.status)
Write-Output ('SETUP_BUILD_STATUS=' + $installerReceipt.status)
Write-Output ('FROZEN_NATIVE_EXE_SHA256=' + (Hash $exe))
Write-Output ('FROZEN_NATIVE_EXE_BYTES=' + (Get-Item -LiteralPath $exe).Length)
Write-Output ('FROZEN_EXE_MATCHES_PREVIOUS_BUILD=' + ((Hash $exe) -ceq $previousBuildSha256))
[ordered]@{
    schema_version=2; scope='hosted_frozen_two_source_build_owned_cross_code_upgrade_no_app_launch'
    repository=$env:GITHUB_REPOSITORY; commit=$head; gate_commit=$gateHead; run_id=$env:GITHUB_RUN_ID; run_attempt=$env:GITHUB_RUN_ATTEMPT
    lock_blob=$lockBlob; lock_sha256=$lockHash; host=$target; target=$target; cargo_version=$cargo; rustc_verbose=$rust
    release_flags=@('-p','fadda','--release','--bin','fadda','--target',$target,'--frozen')
    metadata_sha256=(Hash $metaPath); tree_sha256=(Hash $treePath); build_ledger_sha256=(Hash $buildPath)
    generated_assets_sha256=(Hash $assets[0].FullName); embedded_assets='generated_none'
    registry_packages=$rows.ToArray(); native_exe_sha256=(Hash $exe); native_exe_bytes=(Get-Item -LiteralPath $exe).Length
    previous_build_sha256=$previousBuildSha256; matches_previous_build=((Hash $exe) -ceq $previousBuildSha256)
    staged_file_manifest_sha256=(Hash $manifestPath); staged_file_manifest=$manifest
    installer_template_blob=$installerBlob; installer_input_manifest_sha256=(Hash $installerManifestPath); installer_qa_source_sha256=(Hash $qaIss)
    baseline=$baselineReceipt; persisted_schema_compatibility=$compatibilityReceipt; installer=$installerReceipt; upgrade=$upgradeReceipt
    exclusions=@('app launch, live recovery or other product/user data','toolchain/runtime/native-import inventory','actual network-disabled install','legal compliance','signed/published release')
} | ConvertTo-Json -Depth 12 -Compress | Write-Output
Write-Output 'INTEGRATED_RELEASE_OWNED_CROSS_CODE_UPGRADE_QA_COMPLETED'
