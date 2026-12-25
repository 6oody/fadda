# Internal hosted QA for one exact integrated candidate; local portable/installer-input notice staging only.
# Separate QA checkout and frozen product checkout. Build unsigned setup only with already installed trusted compiler.
# Owned disposable hosted lifecycle only; no app launch, signing, publication, actual user drive/file scan, or artifact upload.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$target = 'x86_64-pc-windows-msvc'
$branch = 'refs/heads/dot/fadda-integrated-release-lifecycle-20261225'
$candidate = '7f528b1f7a804b47fdabebfacb7e50d1cf7a4026'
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
# Do not install new compiler. Only the standard preinstalled location from the existing CI recipe is admitted.
$iscc = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
$installerReceipt = [ordered]@{ status='not_built_compiler_unavailable'; compiler_sha256=$null; compiler_version=$null; compiler_signer=$null; compiler_signature_status=$null; engine_version=$null; compiler_inputs=@(); unsigned_exe_sha256=$null; unsigned_exe_bytes=$null }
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
        $outDir = Join-Path $fixture 'setup-output'
        [void](New-Item -ItemType Directory -Path $outDir)
        # Explicitly omit FaddaRelease/signing flags. Never execute the resulting setup.
        $setupLog = @(& $iscc '/DFaddaHostedInternalQA=1' "/DFaddaSourceExe=$(Join-Path $installerInput 'fadda.exe')" "/O$outDir" $qaIss 2>&1 | ForEach-Object { [string]$_ })
        $setupExit = $LASTEXITCODE
        $setupLog | Where-Object { $_ -notmatch '(?i)\A\s*Licensee name:' } | Write-Output
        if ($setupExit -ne 0) { throw 'Trusted preinstalled Inno compiler returned failure.' }
        $setups = @(Get-ChildItem -LiteralPath $outDir -File)
        if ($setups.Count -ne 1 -or $setups[0].Name -cne 'Fadda-Setup-2.0.0-x64os-UNSIGNED.exe') { throw 'Unexpected compiled setup files.' }
        $setup = $setups[0]
        $description = [Diagnostics.FileVersionInfo]::GetVersionInfo($setup.FullName).FileDescription.TrimEnd(' ')
        if ($description -cne 'Fadda Setup (Internal QA)' -or (Get-AuthenticodeSignature -LiteralPath $setup.FullName).Status -ne 'NotSigned') {
            throw 'Expected internal QA unsigned setup.'
        }
        if (-not (Test-Stage $installerInput $manifest)) { throw 'Installer input changed during compile.' }
        $installerReceipt.status = 'built_unsigned_internal_qa_not_launched'
        $installerReceipt.unsigned_exe_sha256 = Hash $setup.FullName
        $installerReceipt.unsigned_exe_bytes = $setup.Length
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
function Invoke-OwnedInstallerLifecycle {
    param([string]$SetupFile,[string]$SetupHash,[object[]]$Expected)
    # Exact pinned template, generated unsigned-only source, no custom post-install execution or deletion sections.
    $sections = @([regex]::Matches((Get-Content -LiteralPath $qaIss -Raw),'(?m)^\[([A-Za-z]+)\]\s*$') | ForEach-Object { $_.Groups[1].Value })
    if (($sections -join ',') -cne 'Setup,Files,Icons,Code' -or
        (Get-Content -LiteralPath $qaIss -Raw) -notmatch '(?m)^PrivilegesRequired=lowest\r?$' -or
        (Get-Content -LiteralPath $qaIss -Raw) -notmatch '(?m)^SignedUninstaller=no\r?$') { throw 'Unreviewed installer sections or privilege/signer settings.' }
    if ((Hash $SetupFile) -cne $SetupHash -or (Get-AuthenticodeSignature -LiteralPath $SetupFile).Status -ne 'NotSigned' -or
        -not (Test-Stage $installerInput $Expected)) { throw 'Setup or byte-proven input identity changed.' }
    if (@(Read-FaddaRegistration).Count) { throw 'Existing product registration is outside this fresh fixture.' }
    $programs = (Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::Programs))).FullName
    $desktop = (Get-PlainFolder ([Environment]::GetFolderPath([Environment+SpecialFolder]::DesktopDirectory))).FullName
    $id = [guid]::NewGuid().ToString('N')
    $groupName = 'FaddaInstallerLifecycleQa-' + $id
    $groupPath = Join-Path $programs $groupName
    $startLeaf = 'فضّي — نضّف جهازك بأمان.lnk'
    $desktopLeaf = 'فضّي.lnk'
    $desktopLink = Join-Path $desktop $desktopLeaf
    if ((Test-Path -LiteralPath $groupPath) -or (Test-Path -LiteralPath $desktopLink)) {
        throw 'Existing shortcut or group outside fresh fixture; stop without install.'
    }
    $ownership = New-OwnedG
    Require-OwnedG $ownership.image $ownership.disk
    $ownedRoot = "G:\FaddaInstallerLifecycleQa-$id"
    $app = Join-Path $ownedRoot 'app'
    if ($app -notmatch '\AG:\\FaddaInstallerLifecycleQa-[0-9a-f]{32}\\app\z' -or (Test-Path -LiteralPath $ownedRoot)) {
        throw 'Installer target is not a fresh owned folder.'
    }
    [void](New-Item -ItemType Directory -Path $ownedRoot)
    [void](Get-PlainFolder $ownedRoot)
    $outside = Join-Path $ownedRoot 'outside-fixture-sentinel.txt'
    [IO.File]::WriteAllText($outside,'synthetic sibling retained')
    $outsideHash = Hash $outside
    if ((Test-Path -LiteralPath $app) -or @(Read-FaddaRegistration).Count -or
        (Test-Path -LiteralPath $groupPath) -or (Test-Path -LiteralPath $desktopLink) -or (Hash $SetupFile) -cne $SetupHash) {
        throw 'Install ownership/absence proof changed.'
    }
    Require-OwnedG $ownership.image $ownership.disk
    $flags = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-','/NOCLOSEAPPLICATIONS','/NORESTARTAPPLICATIONS')
    $installLog = Join-Path $fixture 'owned-install.log'
    $code = Invoke-Bounded $SetupFile ($flags + @("/DIR=$app", "/GROUP=$groupName", "/LOG=$installLog")) 90
    if ($code -ne 0) { throw "Owned install exited $code; do not launch or uninstall without proven receipt." }
    Require-OwnedG $ownership.image $ownership.disk
    [void](Get-PlainFolder $app)
    $all = @(Get-ChildItem -LiteralPath $app -Recurse -Force)
    if (@($all | Where-Object { $_.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) }).Count) {
        throw 'Unexpected installed reparse point; stop.'
    }
    $installedRows = [Collections.Generic.List[object]]::new()
    $known = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($item in $Expected) {
        $path = Join-Path $app (([string]$item.path).Replace('/','\'))
        if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Get-Item -LiteralPath $path).Length -ne $item.bytes -or
            (Hash $path) -cne $item.sha256 -or -not $known.Add($path)) { throw 'Installed byte evidence mismatch; no uninstall without scope proof.' }
        $installedRows.Add([ordered]@{ path=$item.path; bytes=$item.bytes; sha256=$item.sha256 })
    }
    # Official Inno generates unins000.exe, .dat, and optional .msg only for the first fresh install.
    $uninstaller = Join-Path $app 'unins000.exe'
    $uninstallData = Join-Path $app 'unins000.dat'
    $uninstallMsg = Join-Path $app 'unins000.msg'
    if (-not (Test-Path -LiteralPath $uninstaller -PathType Leaf) -or -not (Test-Path -LiteralPath $uninstallData -PathType Leaf)) {
        throw 'Exact fresh uninstaller/exact log absent; no uninstall.'
    }
    $uninstallRows = [Collections.Generic.List[object]]::new()
    foreach ($path in @($uninstaller,$uninstallData,$uninstallMsg)) {
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            $file = Get-Item -LiteralPath $path -Force
            if ($file.Length -le 0 -or -not $known.Add($file.FullName)) { throw 'Invalid owned uninstall file.' }
            $uninstallRows.Add([ordered]@{ path=$file.Name; bytes=$file.Length; sha256=(Hash $file.FullName) })
        }
    }
    $installedFiles = @($all | Where-Object { -not $_.PSIsContainer })
    if ($installedFiles.Count -ne $known.Count -or @($installedFiles | Where-Object { -not $known.Contains($_.FullName) }).Count) {
        throw 'Unexpected installed files; no uninstall without complete owned inventory.'
    }
    if ((Get-AuthenticodeSignature -LiteralPath $uninstaller).Status -ne 'NotSigned') { throw 'Unexpected signed uninstall fixture.' }
    $registration = @(Read-FaddaRegistration)
    $uninstallQuoted = '"' + $uninstaller + '"'
    if ($registration.Count -lt 1 -or $registration.Count -gt 2 -or @($registration | Where-Object {
        $_.hive -cne 'CurrentUser' -or $_.install_location -ine ($app + '\') -or $_.display_version -cne '2.0.0' -or
        $_.display_name -notlike 'Fadda (فضّي)*' -or
        $_.uninstall_string -cnotin @($uninstallQuoted,($uninstallQuoted + ' /LOG')) -or
        $_.quiet_uninstall_string -cnotin @(($uninstallQuoted + ' /SILENT'),($uninstallQuoted + ' /SILENT /LOG'))
    }).Count) { throw 'Exact per-user uninstall registration does not identify this owned fixture.' }
    $installed = Join-Path $app 'fadda.exe'
    $startMismatch = Read-OwnedShortcutMismatch $groupPath $startLeaf $installed
    $desktopMismatch = Read-OwnedShortcutMismatch $desktop $desktopLeaf $installed
    if ($startMismatch -or $desktopMismatch) { throw "Owned shortcut metadata mismatch; no uninstall without scope proof. Start: $startMismatch Desktop: $desktopMismatch" }
    $groupFiles = @(Get-ChildItem -LiteralPath $groupPath -Force)
    if ($groupFiles.Count -ne 1 -or $groupFiles[0].Name -cne $startLeaf) { throw 'Unexpected fixture group entries.' }
    $startLink = Join-Path $groupPath $startLeaf
    $startHash = Hash $startLink
    $desktopHash = Hash $desktopLink
    $retained = Join-Path $app 'qa-retained-sentinel.txt'
    if (Test-Path -LiteralPath $retained) { throw 'Retention fixture collides.' }
    [IO.File]::WriteAllText($retained,'synthetic app-local file retained')
    $retainedHash = Hash $retained
    # Recheck exact scope immediately before invoking only the generated, owned uninstaller.
    Require-OwnedG $ownership.image $ownership.disk
    foreach ($p in @($ownedRoot,$app,$uninstaller,$uninstallData,$startLink,$desktopLink)) {
        if ((Get-Item -LiteralPath $p -Force).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) { throw 'Changed ownership via reparse point.' }
    }
    foreach ($item in $uninstallRows) {
        $p = Join-Path $app $item.path
        if ((Hash $p) -cne $item.sha256) { throw 'Owned uninstall executable/log changed.' }
    }
    if ((Hash $startLink) -cne $startHash -or (Hash $desktopLink) -cne $desktopHash -or
        (ConvertTo-Json -InputObject @(Read-FaddaRegistration) -Compress) -cne (ConvertTo-Json -InputObject $registration -Compress)) {
        throw 'Owned shortcuts or registration changed before uninstall.'
    }
    Write-Host 'OWNED_INSTALL_27_EXACT_FILES_AND_SHORTCUTS_PASS'
    $uninstallLog = Join-Path $fixture 'owned-uninstall.log'
    $code = Invoke-Bounded $uninstaller @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',"/LOG=$uninstallLog") 90
    if ($code -ne 0) { throw "Owned uninstall exited $code; no manual recursive delete." }
    for ($i=0; $i -lt 80 -and ((Test-Path -LiteralPath $uninstaller) -or (Test-Path -LiteralPath $startLink) -or
        (Test-Path -LiteralPath $desktopLink) -or @(Read-FaddaRegistration).Count); $i++) { Start-Sleep -Milliseconds 250 }
    Require-OwnedG $ownership.image $ownership.disk
    foreach ($item in $Expected) {
        if (Test-Path -LiteralPath (Join-Path $app (([string]$item.path).Replace('/','\')))) { throw 'Owned uninstall left a manifest file.' }
    }
    foreach ($item in $uninstallRows) {
        if (Test-Path -LiteralPath (Join-Path $app $item.path)) { throw 'Owned uninstall left generated uninstaller file.' }
    }
    if ((Test-Path -LiteralPath $startLink) -or (Test-Path -LiteralPath $desktopLink) -or @(Read-FaddaRegistration).Count) {
        throw 'Owned uninstall left targeted shortcut or registration.'
    }
    if ((Hash $retained) -cne $retainedHash -or (Hash $outside) -cne $outsideHash) { throw 'Synthetic retained/sibling data was changed or deleted.' }
    $remainingFiles = @(Get-ChildItem -LiteralPath $ownedRoot -Recurse -Force -File)
    if ($remainingFiles.Count -ne 2 -or @($remainingFiles | Where-Object { $_.FullName -cnotin @($retained,$outside) }).Count) {
        throw 'Unexpected remaining owned fixture files.'
    }
    Write-Host 'OWNED_UNINSTALL_PAYLOAD_AND_SHORTCUTS_AND_REGISTRATION_REMOVED_SENTINELS_RETAINED'
    [ordered]@{
        status='owned_hosted_install_uninstall_pass_no_app_launch'; installed_manifest_count=$installedRows.Count
        installed_manifest_sha256=(Hash $manifestPath); installed_exe_sha256=($installedRows | Where-Object { $_.path -ceq 'fadda.exe' }).sha256
        exact_installed_manifest=$installedRows.ToArray(); generated_uninstaller_files=$uninstallRows.ToArray()
        shortcut_start_sha256=$startHash; shortcut_desktop_sha256=$desktopHash; shortcuts_raw_target_and_no_args=$true
        per_user_registration_views=@($registration | ForEach-Object { $_.view })
        uninstalled_manifest_count=$Expected.Count; uninstall_files_removed=$uninstallRows.Count; both_shortcuts_removed=$true
        exact_registration_removed=$true; synthetic_app_local_retained_sha256=$retainedHash; synthetic_sibling_retained_sha256=$outsideHash
        install_log_sha256=(Hash $installLog); uninstall_log_sha256=(Hash $uninstallLog); owned_disk_number=$ownership.disk
        setup_launch_attempted=$true; uninstaller_launch_attempted=$true; app_launch_attempted=$false; manual_delete_attempted=$false
    }
}
$lifecycleReceipt = [ordered]@{status='not_attempted_without_verified_setup'}
if ($installerReceipt.status -ceq 'built_unsigned_internal_qa_not_launched') {
    $lifecycleReceipt = Invoke-OwnedInstallerLifecycle -SetupFile $setup.FullName -SetupHash $installerReceipt.unsigned_exe_sha256 -Expected $manifest
    $installerReceipt.status = 'built_unsigned_internal_qa_executed_only_owned_fixture'
}
Write-Output ('INSTALLER_LIFECYCLE_STATUS=' + $lifecycleReceipt.status)

Write-Output ('SETUP_BUILD_STATUS=' + $installerReceipt.status)
Write-Output ('FROZEN_NATIVE_EXE_SHA256=' + (Hash $exe))
Write-Output ('FROZEN_NATIVE_EXE_BYTES=' + (Get-Item -LiteralPath $exe).Length)
Write-Output ('FROZEN_EXE_MATCHES_PREVIOUS_BUILD=' + ((Hash $exe) -ceq $previousBuildSha256))
[ordered]@{
    schema_version=2; scope='hosted_frozen_native_build_owned_installer_lifecycle_no_app_launch'
    repository=$env:GITHUB_REPOSITORY; commit=$head; gate_commit=$gateHead; run_id=$env:GITHUB_RUN_ID; run_attempt=$env:GITHUB_RUN_ATTEMPT
    lock_blob=$lockBlob; lock_sha256=$lockHash; host=$target; target=$target; cargo_version=$cargo; rustc_verbose=$rust
    release_flags=@('-p','fadda','--release','--bin','fadda','--target',$target,'--frozen')
    metadata_sha256=(Hash $metaPath); tree_sha256=(Hash $treePath); build_ledger_sha256=(Hash $buildPath)
    generated_assets_sha256=(Hash $assets[0].FullName); embedded_assets='generated_none'
    registry_packages=$rows.ToArray(); native_exe_sha256=(Hash $exe); native_exe_bytes=(Get-Item -LiteralPath $exe).Length
    previous_build_sha256=$previousBuildSha256; matches_previous_build=((Hash $exe) -ceq $previousBuildSha256)
    staged_file_manifest_sha256=(Hash $manifestPath); staged_file_manifest=$manifest
    installer_template_blob=$installerBlob; installer_input_manifest_sha256=(Hash $installerManifestPath); installer_qa_source_sha256=(Hash $qaIss)
    installer=$installerReceipt; lifecycle=$lifecycleReceipt
    exclusions=@('app launch, live recovery or other product/user data','toolchain/runtime/native-import inventory','actual network-disabled install','legal compliance','signed/published release')
} | ConvertTo-Json -Depth 12 -Compress | Write-Output
Write-Output 'INTEGRATED_RELEASE_OWNED_LIFECYCLE_QA_COMPLETED'
