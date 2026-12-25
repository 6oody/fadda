# Exact same source x64 MSVC ordinary vs official target-static CRT local frozen build comparison.
# No application launch, install, package, signing, publication, user/device, or artifact upload.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$target = 'x86_64-pc-windows-msvc'
$branch = 'refs/heads/dot/fadda-integrated-x64-static-crt-20261225'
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
$actualConfig=(& git rev-parse HEAD:windows-fadda/.cargo/config.toml | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $actualConfig -cne '9b6fe723f1415d966533f894a1061481f8010fcd') { throw 'Exact ordinary product Cargo config changed.' }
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
if (@(@($env:RUSTFLAGS,$env:CARGO_ENCODED_RUSTFLAGS,$env:CARGO_BUILD_TARGET,$env:RUSTC_WRAPPER,$env:RUSTC_WORKSPACE_WRAPPER,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS,$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER) |
    Where-Object { -not [string]::IsNullOrEmpty($_) }).Count) { throw 'Unexpected Rust flag/config environment.' }
$tempRoot = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $tempRoot.PSIsContainer -or $tempRoot.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or $tempRoot.FullName -notmatch '^[A-Za-z]:\\') { throw 'Expected ordinary hosted temporary directory.' }

# Verify official existing x64 MSVC/SDK toolset and both CRT forms; never install VC/SDK or change product linker.
function Stop-CrtBlocker([string]$Reason) { Write-Output ('X64_CRT_COMPARISON_BLOCKER='+$Reason); throw 'Exact CRT comparison blocked; no application launched or packaged.' }
function PlainNonzero([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $i=Get-Item -LiteralPath $Path -Force
    return (-not $i.PSIsContainer -and -not $i.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -and $i.Length -gt 0)
}
$programFilesX86=[Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFilesX86)
$vswhere=Join-Path $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (PlainNonzero $vswhere)) { Stop-CrtBlocker 'preinstalled_vswhere_absent' }
$vSig=Get-AuthenticodeSignature -LiteralPath $vswhere
$vName=if ($vSig.SignerCertificate) {$vSig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false)} else {$null}
if ($vSig.Status -ne 'Valid' -or $vName -cne 'Microsoft Corporation') { Stop-CrtBlocker 'preinstalled_vswhere_signature_unverified' }
$vsPath=@(& $vswhere -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -latest -property installationPath)
if ($LASTEXITCODE -ne 0 -or $vsPath.Count -ne 1) { Stop-CrtBlocker 'preinstalled_MSVC_x64_component_missing' }
$vsRoot=Get-Item -LiteralPath $vsPath[0] -Force
$allowed=@([Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles),$programFilesX86)
if (-not $vsRoot.PSIsContainer -or $vsRoot.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
    @($allowed | Where-Object {$vsRoot.FullName.StartsWith((Join-Path $_ 'Microsoft Visual Studio')+'\',[StringComparison]::OrdinalIgnoreCase)}).Count -eq 0) {
    Stop-CrtBlocker 'preinstalled_VS_location_unverified'
}
$vcRoot=Join-Path $vsRoot.FullName 'VC\Tools\MSVC\14.52.37025'
$x64Link=Join-Path $vcRoot 'bin\Hostx64\x64\link.exe'
$vcLib=Join-Path $vcRoot 'lib\x64'
$vcNames=@('libcmt.lib','msvcrt.lib','libvcruntime.lib','vcruntime.lib')
if (-not (PlainNonzero $x64Link) -or @($vcNames | Where-Object {-not (PlainNonzero (Join-Path $vcLib $_))}).Count) {
    Stop-CrtBlocker 'preinstalled_expected_x64_linker_or_static_dynamic_CRT_libraries_missing'
}
$x64Sig=Get-AuthenticodeSignature -LiteralPath $x64Link
$x64Name=if ($x64Sig.SignerCertificate) {$x64Sig.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false)} else {$null}
if ($x64Sig.Status -ne 'Valid' -or $x64Name -cne 'Microsoft Corporation') { Stop-CrtBlocker 'preinstalled_x64_linker_publisher_unverified' }
$vcReceipt=[ordered]@{component='Microsoft.VisualStudio.Component.VC.Tools.x86.x64';toolset_version='14.52.37025';linker_sha256=(Hash $x64Link);linker_signature=$x64Sig.Status.ToString();linker_publisher=$x64Name
    libraries=@($vcNames | ForEach-Object { $path=Join-Path $vcLib $_; [ordered]@{name=$_;bytes=(Get-Item -LiteralPath $path).Length;sha256=(Hash $path)} })}
$kitRoot=Join-Path $programFilesX86 'Windows Kits\10'
$sdkRoot=Join-Path $kitRoot 'Lib\10.0.26100.0'
$sdkNames=@('ucrt\x64\ucrt.lib','ucrt\x64\libucrt.lib','um\x64\kernel32.lib','um\x64\user32.lib','um\x64\d2d1.lib','um\x64\dwrite.lib','um\x64\windowscodecs.lib','um\x64\advapi32.lib','um\x64\ole32.lib','um\x64\shell32.lib')
if (@($sdkNames | Where-Object {-not (PlainNonzero (Join-Path $sdkRoot $_))}).Count) { Stop-CrtBlocker 'preinstalled_expected_x64_SDK_or_both_UCRT_forms_missing' }
$sdkReceipt=[ordered]@{version='10.0.26100.0';architecture='x64';libraries=@($sdkNames | ForEach-Object {$path=Join-Path $sdkRoot $_;[ordered]@{name=$_.Replace('\','/');bytes=(Get-Item -LiteralPath $path).Length;sha256=(Hash $path)}})}
$defaultCfg=@(& rustc --print cfg --target $target)
if ($LASTEXITCODE -ne 0 -or $defaultCfg -cnotcontains 'target_arch="x86_64"' -or $defaultCfg -cnotcontains 'target_env="msvc"' -or
    $defaultCfg -ccontains 'target_feature="crt-static"') { Stop-CrtBlocker 'ordinary_target_cfg_not_expected_dynamic_default' }
$staticCfg=@(& rustc --print cfg --target $target -C target-feature=+crt-static)
if ($LASTEXITCODE -ne 0 -or $staticCfg -cnotcontains 'target_feature="crt-static"' -or $staticCfg -cnotcontains 'target_arch="x86_64"') {
    Stop-CrtBlocker 'official_static_CRT_target_feature_not_supported'
}
Write-Output ('X64_CRT_PREINSTALLED_TOOLCHAIN_EVIDENCE='+(ConvertTo-Json -InputObject ([ordered]@{vc=$vcReceipt;sdk=$sdkReceipt;ordinary_cfg=$defaultCfg;static_cfg=$staticCfg}) -Depth 8 -Compress))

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
$buildPath = Join-Path $fixture 'ordinary-build.jsonl'
$ordinaryStderr=Join-Path $fixture 'ordinary-build-stderr.txt'
& cargo build -p fadda --release --bin fadda --target $target --frozen -vv --message-format=json 2> $ordinaryStderr |
    Set-Content -LiteralPath $buildPath -Encoding utf8NoBOM
$ordinaryExit=$LASTEXITCODE
if ($ordinaryExit -ne 0) {
    Get-Content -LiteralPath $buildPath | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json} |
        Where-Object {$_.reason -eq 'compiler-message' -and $_.message.level -eq 'error'} | ForEach-Object {$_.message.rendered} | Write-Output
    Stop-CrtBlocker 'ordinary_frozen_native_release_failed'
}
$ordinaryCommand=@(Get-Content -LiteralPath $ordinaryStderr | Where-Object {$_ -match '--crate-name fadda(?:\s|")' -and $_ -match '--crate-type bin' -and $_.Contains($target)})
if ($ordinaryCommand.Count -ne 1 -or $ordinaryCommand[0] -match 'target-feature=\+crt-static') {
    throw 'Ordinary baseline final compiler command did not prove untouched target default.'
}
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

# Separate target directory, identical locked cache/source, official Cargo target-only static CRT feature.
# Rust reference https://doc.rust-lang.org/reference/linkage.html and Cargo target rustflags docs.
$staticTarget=Join-Path $fixture 'static-crt-target'
[void](New-Item -ItemType Directory -Path $staticTarget)
$staticConfig=Join-Path $fixture 'static-crt-config.toml'
@'
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
'@ | Set-Content -LiteralPath $staticConfig -Encoding utf8NoBOM
$configHash=Hash $staticConfig
$staticBuild=Join-Path $fixture 'static-build.jsonl'
$staticStderr=Join-Path $fixture 'static-build-stderr.txt'
$originalTarget=$env:CARGO_TARGET_DIR
$env:CARGO_TARGET_DIR=$staticTarget
try {
    & cargo --config $staticConfig build -p fadda --release --bin fadda --target $target --frozen -vv --message-format=json 2> $staticStderr |
        Set-Content -LiteralPath $staticBuild -Encoding utf8NoBOM
    $staticExit=$LASTEXITCODE
    if ($staticExit -ne 0) {
        Get-Content -LiteralPath $staticBuild | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json} |
            Where-Object {$_.reason -eq 'compiler-message' -and $_.message.level -eq 'error'} | ForEach-Object {$_.message.rendered} | Write-Output
        Stop-CrtBlocker 'official_static_CRT_frozen_link_failed_no_tool_or_dependency_changes'
    }
} finally { $env:CARGO_TARGET_DIR=$originalTarget }
$staticCommand=@(Get-Content -LiteralPath $staticStderr | Where-Object {$_ -match '--crate-name fadda(?:\s|")' -and $_ -match '--crate-type bin' -and $_.Contains($target)})
if ($staticCommand.Count -ne 1 -or $staticCommand[0] -notmatch 'target-feature=\+crt-static' -or (Hash $staticConfig) -cne $configHash) {
    throw 'Static final compiler invocation did not prove the exact official target-only CRT flag.'
}
$staticMsgs=@(Get-Content -LiteralPath $staticBuild | Where-Object {$_.StartsWith('{')} | ForEach-Object {$_ | ConvertFrom-Json})
$staticFinish=@($staticMsgs | Where-Object {$_.reason -ceq 'build-finished'})
if ($staticFinish.Count -ne 1 -or -not $staticFinish[0].success -or (Hash $lockPath) -cne $lockHash -or
    (& git status --porcelain --untracked-files=all | Out-String).Trim()) { throw 'Static completion, lock or source identity changed.' }
$staticArts=@($staticMsgs | Where-Object {$_.reason -ceq 'compiler-artifact'})
$staticBuilt=@{}
foreach ($a in $staticArts) {
    $id=[string]$a.package_id
    if (-not $packages.ContainsKey($id)) { throw 'Unknown static compiler package identity.' }
    if ($null -ne $packages[$id].source) {
        if (-not $staticBuilt.ContainsKey($id)) {$staticBuilt[$id]=@()}
        $staticBuilt[$id]+=$a
    }
}
$staticTargetPrefix=(Join-Path $staticTarget "$target\release")+'\'
$staticHostPrefix=(Join-Path $staticTarget 'release')+'\'
if ($staticBuilt.Count -ne $rows.Count -or $staticBuilt.Count -ne 12) { throw 'Static registry input count differs; no assumption of equivalent notices.' }
$staticRegistry=[Collections.Generic.List[object]]::new()
foreach ($r in $rows) {
    $matchIds=@($staticBuilt.Keys | Where-Object { $p=$packages[$_]; $p.name -ceq $r.name -and $p.version -ceq $r.version -and $p.source -ceq $r.source })
    if ($matchIds.Count -ne 1) { throw 'Static compiled dependency identity differs.' }
    $id=[string]$matchIds[0]; $p=$packages[$id]
    if ($p.license -cne $r.license_expression -or $null -ne $p.license_file) { throw 'Static license metadata differs.' }
    $libs=@($staticBuilt[$id] | Where-Object {$_.target.kind -contains 'lib' -or $_.target.kind -contains 'proc-macro'})
    $prefix=if ($r.role -ceq 'target-link-input') {$staticTargetPrefix} else {$staticHostPrefix}
    $filenames=@($libs | ForEach-Object {$_.filenames})
    $features=@($libs | ForEach-Object {$_.features} | Sort-Object -Unique)
    if ($libs.Count -eq 0 -or $filenames.Count -eq 0 -or @($filenames | Where-Object {-not ([string]$_).StartsWith($prefix,[StringComparison]::OrdinalIgnoreCase)}).Count -or
        ($features -join '|') -cne (@($r.observed_features) -join '|') -or
        ($r.role -ceq 'host-proc-macro' -and @($libs | Where-Object {$_.target.kind -contains 'proc-macro'}).Count -eq 0)) {
        throw 'Static actual dependency host/target role or feature set differs.'
    }
    # Same locked .crate archive and license metadata; original license file bytes verified again from stage and unpacked locked cache.
    $archiveRoot=$r.name+'-'+$r.version
    $sameArchive=@(Get-ChildItem -LiteralPath $cache -Directory | ForEach-Object {Join-Path $_.FullName ($archiveRoot+'.crate')} | Where-Object {Test-Path -LiteralPath $_ -PathType Leaf})
    if ($sameArchive.Count -ne 1 -or (Hash $sameArchive[0]) -cne $r.archive_sha256) { throw 'Static shared official crate archive checksum changed.' }
    foreach ($noticeFile in $r.notice_files) {
        $rootName=$r.name+'-'+$r.version
        $path=Join-Path $stage ('licenses\'+$rootName+'\'+$noticeFile.name)
        $cached=Join-Path (Split-Path -Parent $p.manifest_path) $noticeFile.name
        if ((Hash $path) -cne $noticeFile.sha256 -or (Hash $cached) -cne $noticeFile.sha256) { throw 'Verified license bytes changed before static comparison.' }
    }
    $staticRegistry.Add([ordered]@{name=$r.name;version=$r.version;source=$r.source;role=$r.role;license_expression=$r.license_expression
        archive_sha256=$r.archive_sha256;observed_features=$features;notice_files=$r.notice_files})
}
$staticAssets=@(Get-ChildItem -LiteralPath $staticTarget -File -Recurse -Filter 'embedded_assets.rs')
if ($staticAssets.Count -ne 1) { throw 'Static generated developer assets source not unique.' }
$staticAssetText=Get-Content -LiteralPath $staticAssets[0].FullName -Raw
if ($staticAssetText -match 'include_bytes!' -or $staticAssetText -notmatch 'let _ = path;' -or $staticAssetText -notmatch 'None') { throw 'Static unexpectedly embeds developer assets.' }
$staticNative=@($staticArts | Where-Object {$_.target.name -ceq 'fadda' -and $_.target.kind -contains 'bin' -and $null -ne $_.executable})
if ($staticNative.Count -ne 1 -or $staticNative[0].executable -ine (Join-Path $staticTargetPrefix 'fadda.exe')) { throw 'Static native artifact identity mismatch.' }
$staticExe=Get-Item -LiteralPath $staticNative[0].executable -Force
$ordinaryExe=Get-Item -LiteralPath $exe -Force
$ordinaryHash=Hash $ordinaryExe.FullName
$staticHash=Hash $staticExe.FullName
$ordinaryExpected=($manifest | Where-Object {$_.path -ceq 'fadda.exe'}).sha256
if ($ordinaryHash -cne $ordinaryExpected -or $staticHash -ceq $ordinaryHash -or -not (PlainNonzero $staticExe.FullName) -or
    (Get-AuthenticodeSignature -LiteralPath $staticExe.FullName).Status -ne 'NotSigned' -or (Get-AuthenticodeSignature -LiteralPath $ordinaryExe.FullName).Status -ne 'NotSigned') {
    throw 'Native variants not byte-distinct, changed, or unexpectedly signed.'
}
# Verify complete actual local target crate sets for both (host proc-macros omitted from application set).
$localExpected=@('fadda','fadda-core','fadda-guard','fadda-proof','fadda-index','fadda-usn','fadda-ai','fadda-netref','fadda-exec','fadda-mover','fadda-undelete','fadda-server','fadda-ui')
function Read-LocalTargetSet([object[]]$Artifacts,[string]$TargetPrefix) {
    $local=[Collections.Generic.List[string]]::new()
    foreach ($a in $Artifacts) {
        $p=$packages[[string]$a.package_id]
        if ($null -eq $p.source -and $p.name -cin $localExpected -and ($a.target.kind -contains 'bin' -or $a.target.kind -contains 'lib')) {
            $names=@($a.filenames)
            if ($names.Count -and @($names | Where-Object {-not ([string]$_).StartsWith($TargetPrefix,[StringComparison]::OrdinalIgnoreCase)}).Count -eq 0) {$local.Add([string]$p.name)}
        }
    }
    @($local | Sort-Object -Unique)
}
$ordinaryLocal=@(Read-LocalTargetSet $arts $targetPrefix)
$staticLocal=@(Read-LocalTargetSet $staticArts $staticTargetPrefix)
if ($ordinaryLocal.Count -ne $localExpected.Count -or $staticLocal.Count -ne $localExpected.Count -or
    @($localExpected | Where-Object {$_ -cnotin $ordinaryLocal -or $_ -cnotin $staticLocal}).Count) { throw 'Exact local native crate sets not complete.' }
Write-Output 'X64_BOTH_FROZEN_RELEASE_VARIANTS_13_LOCAL_AND_12_REGISTRY_INPUTS_MATCH'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
public sealed class FaddaX64PeReceipt
{
    public string machine; public string magic; public int subsystem;
    public int section_count; public uint size_of_image; public uint entrypoint_rva;
    public bool executable_not_dll; public bool certificate_directory_absent;
    public int import_symbol_count; public int regular_dll_count; public int delay_dll_count;
    public List<ImportRow> imports=new List<ImportRow>();
    public sealed class ImportRow {
        public string kind; public string dll; public List<string> symbols=new List<string>();
    }
}
public sealed class FaddaX64StaticPe
{
    private readonly byte[] b;
    private uint sizeOfHeaders;
    private readonly List<Section> sections=new List<Section>();
    private int countSymbols;
    private sealed class Section {public uint va,virtualSize,rawSize,rawStart;}
    private FaddaX64StaticPe(byte[] input) {b=input;}
    private void Bounds(long off,long size) {
        if(off<0 || size<0 || off>b.LongLength || size>b.LongLength-off) throw new InvalidDataException("PE range outside owned file");
    }
    private ushort U16(long off) {Bounds(off,2);return BitConverter.ToUInt16(b,(int)off);}
    private uint U32(long off) {Bounds(off,4);return BitConverter.ToUInt32(b,(int)off);}
    private ulong U64(long off) {Bounds(off,8);return BitConverter.ToUInt64(b,(int)off);}
    private uint Add(uint a,uint offset) {ulong v=(ulong)a+offset;if(v>uint.MaxValue)throw new InvalidDataException("RVA overflow");return (uint)v;}
    private long Map(uint rva,uint size) {
        if(size==0)throw new InvalidDataException("zero mapped length");
        ulong end=(ulong)rva+size;
        if(end>uint.MaxValue+1UL)throw new InvalidDataException("RVA range overflow");
        long found=-1;
        if(rva<sizeOfHeaders && end<=sizeOfHeaders) {Bounds(rva,size);found=rva;}
        foreach(var s in sections) {
            if(rva<s.va)continue;
            ulong delta=(ulong)rva-s.va;
            if(delta+size>s.rawSize)continue;
            if(delta+size>Math.Max(s.virtualSize,s.rawSize))continue;
            long off=(long)s.rawStart+(long)delta;Bounds(off,size);
            if(found>=0)throw new InvalidDataException("ambiguous RVA mapping");
            found=off;
        }
        if(found<0)throw new InvalidDataException("unmapped RVA");
        return found;
    }
    private string Text(uint rva,int max) {
        StringBuilder s=new StringBuilder();
        for(uint i=0;i<(uint)max;i++){
            byte c=b[(int)Map(Add(rva,i),1)];
            if(c==0) {
                if(s.Length==0)throw new InvalidDataException("empty import name");
                return s.ToString();
            }
            if(c<32 || c>126)throw new InvalidDataException("nonprintable static import name");
            s.Append((char)c);
        }
        throw new InvalidDataException("static import string exceeds bound");
    }
    private List<string> Thunks(uint rva) {
        var result=new List<string>();
        if(rva==0)throw new InvalidDataException("missing import thunk");
        for(uint idx=0;idx<=2048;idx++){
            ulong x=U64(Map(Add(rva,checked(idx*8)),8));
            if(x==0)return result;
            if(++countSymbols>2048)throw new InvalidDataException("import symbol budget exceeded");
            if((x&0x8000000000000000UL)!=0){
                if((x&0x7FFFFFFFFFFF0000UL)!=0)throw new InvalidDataException("invalid ordinal thunk");
                result.Add("ordinal:"+((ushort)x).ToString());
            }else{
                if(x>uint.MaxValue-2)throw new InvalidDataException("invalid import name RVA");
                uint nameRva=(uint)x; Map(nameRva,2);result.Add(Text(Add(nameRva,2),512));
            }
        }
        throw new InvalidDataException("unterminated thunk table");
    }
    private void ReadDirectory(FaddaX64PeReceipt r,uint rva,uint size,bool delay) {
        if(rva==0 && size==0)return;
        uint stride=delay?32u:20u;
        if(rva==0 || size<stride || size>262144)throw new InvalidDataException("invalid import directory size");
        for(uint i=0;i<128;i++){
            uint offset=checked(i*stride);
            if((ulong)offset+stride>size)throw new InvalidDataException("import directory terminator not within declared range");
            long d=Map(Add(rva,offset),stride);
            bool zero=true;for(uint k=0;k<stride;k+=4)if(U32(d+k)!=0)zero=false;
            if(zero)return;
            uint name,thunk;
            if(delay) {
                if(U32(d)!=1)throw new InvalidDataException("unsupported non-RVA delay import descriptor");
                name=U32(d+4);thunk=U32(d+16);
            }else{
                name=U32(d+12);thunk=U32(d);
                if(U32(d+16)==0)throw new InvalidDataException("regular import missing IAT");
                if(thunk==0)thunk=U32(d+16);
            }
            if(name==0)throw new InvalidDataException("missing import DLL name");
            string dll=Text(name,260);
            if(!Regex.IsMatch(dll,@"\A[A-Za-z0-9_.-]+\.dll\z",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant))throw new InvalidDataException("invalid static DLL leaf");
            r.imports.Add(new FaddaX64PeReceipt.ImportRow{kind=delay?"delay":"regular",dll=dll,symbols=Thunks(thunk)});
            if(delay)r.delay_dll_count++;else r.regular_dll_count++;
        }
        throw new InvalidDataException("import descriptor budget exceeded");
    }
    public static FaddaX64PeReceipt Inspect(string path) {
        FileInfo file=new FileInfo(path);
        if(file.Length<512 || file.Length>64L*1024*1024)throw new InvalidDataException("owned PE file size outside bound");
        byte[] raw=File.ReadAllBytes(path);
        if(raw.LongLength!=file.Length)throw new InvalidDataException("owned PE changed length");
        return new FaddaX64StaticPe(raw).Parse();
    }
    private FaddaX64PeReceipt Parse(){
        if(!BitConverter.IsLittleEndian || U16(0)!=0x5A4D)throw new InvalidDataException("MZ invalid");
        uint pe=U32(0x3c);if(pe<64 || U32(pe)!=0x00004550)throw new InvalidDataException("PE signature invalid");
        long coff=(long)pe+4;
        ushort machine=U16(coff), num=U16(coff+2), optSize=U16(coff+16), characteristics=U16(coff+18);
        if(machine!=0x8664 || num<1 || num>96 || (characteristics&2)==0 || (characteristics&0x2000)!=0)throw new InvalidDataException("not a native x64 executable image");
        long opt=coff+20; Bounds(opt,optSize);
        if(optSize<112 || U16(opt)!=0x20B)throw new InvalidDataException("not PE32+");
        uint dirs=U32(opt+108);
        if(dirs<14 || dirs>16 || 112L+8L*dirs>optSize)throw new InvalidDataException("PE data directory bound");
        sizeOfHeaders=U32(opt+60);Bounds(0,sizeOfHeaders);
        long sectionBase=opt+optSize;Bounds(sectionBase,40L*num);
        if(sectionBase+40L*num>sizeOfHeaders)throw new InvalidDataException("section headers beyond SizeOfHeaders");
        for(int i=0;i<num;i++){
            long h=sectionBase+40L*i;
            var s=new Section{virtualSize=U32(h+8),va=U32(h+12),rawSize=U32(h+16),rawStart=U32(h+20)};
            if(s.rawSize>0){Bounds(s.rawStart,s.rawSize);if(s.rawStart<sizeOfHeaders)throw new InvalidDataException("section raw data overlaps headers");}
            sections.Add(s);
        }
        var r=new FaddaX64PeReceipt{machine="0x8664",magic="0x020B",subsystem=U16(opt+68),section_count=num,
            size_of_image=U32(opt+56),entrypoint_rva=U32(opt+16),executable_not_dll=true,
            certificate_directory_absent=(U32(opt+112+4*8)==0 && U32(opt+116+4*8)==0)};
        if(r.subsystem!=2 || r.size_of_image==0 || r.entrypoint_rva==0 || !r.certificate_directory_absent)throw new InvalidDataException("unexpected GUI/subsystem/image/signing metadata");
        Map(r.entrypoint_rva,1);
        ReadDirectory(r,U32(opt+112+1*8),U32(opt+116+1*8),false);
        ReadDirectory(r,U32(opt+112+13*8),U32(opt+116+13*8),true);
        if(r.regular_dll_count==0 || countSymbols==0)throw new InvalidDataException("static import evidence absent");
        r.import_symbol_count=countSymbols;
        return r;
    }
}
'@

$ordinaryPe=[FaddaX64StaticPe]::Inspect($ordinaryExe.FullName)
$staticPe=[FaddaX64StaticPe]::Inspect($staticExe.FullName)
if ((Hash $ordinaryExe.FullName) -cne $ordinaryHash -or (Hash $staticExe.FullName) -cne $staticHash) { throw 'Native variants changed during static inspection.' }
$ordinaryDlls=@($ordinaryPe.imports | ForEach-Object {$_.dll.ToLowerInvariant()} | Sort-Object -Unique)
$staticDlls=@($staticPe.imports | ForEach-Object {$_.dll.ToLowerInvariant()} | Sort-Object -Unique)
$removed=@($ordinaryDlls | Where-Object {$_ -cnotin $staticDlls})
$added=@($staticDlls | Where-Object {$_ -cnotin $ordinaryDlls})
$runtimePattern='^(?:vcruntime[0-9][a-z0-9_]*|msvcp[0-9][a-z0-9_]*|msvcr[0-9][a-z0-9_]*|concrt[0-9][a-z0-9_]*|ucrtbase[d]?|api-ms-win-crt-[a-z0-9_-]+)\.dll$'
$ordinaryRuntime=@($ordinaryDlls | Where-Object {$_ -match $runtimePattern})
$staticRuntime=@($staticDlls | Where-Object {$_ -match $runtimePattern})
$ordinaryVc=@($ordinaryDlls | Where-Object {$_ -match '^vcruntime[0-9][a-z0-9_]*\.dll$'})
$staticVc=@($staticDlls | Where-Object {$_ -match '^vcruntime[0-9][a-z0-9_]*\.dll$'})
$licenseEntries=@($manifest | Where-Object {$_.path.StartsWith('licenses/',[StringComparison]::Ordinal)})
if ($licenseEntries.Count -ne 25) { throw 'Original crate license text inventory not exact.' }
[ordered]@{
    schema_version=1;product_commit=$head;gate_commit=$gateHead;run_id=$env:GITHUB_RUN_ID;run_attempt=$env:GITHUB_RUN_ATTEMPT
    lock_blob=$lockBlob;lock_sha256=$lockHash;host=$target;target=$target;rustc_verbose=$rust;installer_template_unchanged=$installerBlob
    official_preinstalled_x64_msvc=$vcReceipt;official_preinstalled_x64_sdk=$sdkReceipt;metadata_sha256=(Hash $metaPath)
    ordinary=[ordered]@{flags=@('cargo','build','-p','fadda','--bin','fadda','--release','--target',$target,'--frozen');explicit_crt_static=$false;target_cfg=$defaultCfg
        final_compiler_command_verified=$true;build_ledger_sha256=(Hash $buildPath);build_stderr_sha256=(Hash $ordinaryStderr)
        exe_sha256=$ordinaryHash;exe_bytes=$ordinaryExe.Length;embedded_assets='generated_none';generated_assets_sha256=(Hash $assets[0].FullName)
        local_packages=$ordinaryLocal;registry_packages=$rows.ToArray();pe=$ordinaryPe;direct_runtime_dlls=$ordinaryRuntime;direct_vcruntime_dlls=$ordinaryVc}
    static=[ordered]@{flags=@('cargo','--config','owned-static-config','build','-p','fadda','--bin','fadda','--release','--target',$target,'--frozen')
        target_only_rustflags=@('-C','target-feature=+crt-static');explicit_crt_static=$true;target_cfg=$staticCfg;config_sha256=$configHash
        final_compiler_command_verified=$true;build_ledger_sha256=(Hash $staticBuild);build_stderr_sha256=(Hash $staticStderr)
        exe_sha256=$staticHash;exe_bytes=$staticExe.Length;embedded_assets='generated_none';generated_assets_sha256=(Hash $staticAssets[0].FullName)
        local_packages=$staticLocal;registry_packages=$staticRegistry.ToArray();pe=$staticPe;direct_runtime_dlls=$staticRuntime;direct_vcruntime_dlls=$staticVc}
    comparison=[ordered]@{bytes_delta=($staticExe.Length-$ordinaryExe.Length);direct_dlls_removed=$removed;direct_dlls_added=$added
        direct_vcruntime_removed=($ordinaryVc.Count -gt 0 -and $staticVc.Count -eq 0);all_direct_classified_vc_ucrt_imports_removed=($ordinaryRuntime.Count -gt 0 -and $staticRuntime.Count -eq 0)
        remaining_legacy_msvcrt_os_import=($staticDlls -ccontains 'msvcrt.dll');ordinary_dll_count=$ordinaryDlls.Count;static_dll_count=$staticDlls.Count}
    notice_evidence=[ordered]@{same_observed_12_registry_inputs_roles_and_features=$true;original_25_registry_license_files_same_hashes=$true;original_registry_license_files=$licenseEntries
        ordinary_notice_index_sha256=($manifest | Where-Object {$_.path -ceq 'THIRD_PARTY_NOTICES.txt'}).sha256
        registry_notice_equivalence_only=$true;microsoft_static_runtime_embedded_code_license_servicing_review_required=$true;legal_compliance_verified=$false}
    application_runtime_launched=$false;installer_built=$false;packaging_changed=$false;artifact_upload_attempted=$false;signing_attempted=$false;release_publication_attempted=$false
    exclusions=@('transitive/dynamic DLL dependencies and API availability','actual offline installation or runtime','Windows client compatibility','performance','runtime/toolchain redistribution permission or notice completeness','release')
} | ConvertTo-Json -Depth 16 -Compress | Write-Output
Write-Output 'X64_OFFICIAL_DYNAMIC_DEFAULT_VS_STATIC_CRT_EXACT_PE_IMPORT_COMPARISON_PASS_NO_RUNTIME'
