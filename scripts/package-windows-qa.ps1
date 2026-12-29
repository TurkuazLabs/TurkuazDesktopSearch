# SPDX-License-Identifier: MPL-2.0
# Dosya Yolu: REPO_ROOT/scripts/package-windows-qa.ps1
# Amac: Tam kaynak commit'ine bagli Windows x64 portable QA paketi.
# Modul - PowerShell
# Version: 0.1.0
# Aciklama: Imzasiz test paketi; kurulum veya production release yapmaz.
# Bagimli Oldugu Katman: Build / CI

[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9a-f]{40}$')]
    [string]$ExpectedSha
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$target = 'x86_64-pc-windows-msvc'
$toolchain = '1.85.1'
$app = 'turkuaz-desktop-search'
$core = 'turkuaz-search-core'
$exeName = "$app.exe"
$channel = 'QA-TEST-ONLY'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path

function Assert-NativeSuccess([string]$Operation) {
    if ($LASTEXITCODE -ne 0) {
        throw "$Operation failed (exit $LASTEXITCODE)."
    }
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-X64Gui([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    try {
        $reader = [IO.BinaryReader]::new($stream)
        if ($stream.Length -lt 256 -or $reader.ReadUInt16() -ne 0x5a4d) {
            throw 'Invalid DOS header.'
        }
        $stream.Position = 0x3c
        $peOffset = $reader.ReadInt32()
        if ($peOffset -lt 64 -or $peOffset -gt ($stream.Length - 96)) {
            throw 'Invalid PE offset.'
        }
        $stream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw 'Expected x64 PE executable.'
        }
        $stream.Position = $peOffset + 20
        $optionalSize = $reader.ReadUInt16()
        $characteristics = $reader.ReadUInt16()
        if ($optionalSize -lt 70 -or ($peOffset + 24 + $optionalSize) -gt $stream.Length -or
            ($characteristics -band 0x0002) -eq 0 -or ($characteristics -band 0x2000) -ne 0) {
            throw 'Invalid PE executable characteristics.'
        }
        $stream.Position = $peOffset + 24
        if ($reader.ReadUInt16() -ne 0x20b) {
            throw 'Expected PE32+.'
        }
        $stream.Position = $peOffset + 24 + 68
        if ($reader.ReadUInt16() -ne 2) {
            throw 'Expected Windows GUI subsystem.'
        }
    }
    finally {
        $stream.Dispose()
    }
}

if (-not $IsWindows -or $env:RUNNER_ARCH -ne 'X64' -or $env:GITHUB_ACTIONS -ne 'true' -or
    $env:GITHUB_RUN_ID -notmatch '^[1-9][0-9]*$' -or $env:GITHUB_RUN_ATTEMPT -notmatch '^[1-9][0-9]*$' -or
    [string]::IsNullOrWhiteSpace($env:GITHUB_OUTPUT)) {
    throw 'This package builder requires an x64 Windows GitHub Actions job.'
}

Push-Location -LiteralPath $root
try {
    $sha = (git rev-parse HEAD).Trim()
    Assert-NativeSuccess 'Git source identity'
    if ($sha -cne $ExpectedSha) { throw 'Checkout does not match the expected source commit.' }
    $dirty = @(git status --porcelain --untracked-files=all)
    Assert-NativeSuccess 'Git status'
    if ($dirty.Count -ne 0) { throw 'Source checkout is not clean.' }

    $metadataRaw = cargo "+$toolchain" metadata --locked --offline --format-version 1
    Assert-NativeSuccess 'Locked metadata'
    $metadata = ($metadataRaw -join [Environment]::NewLine) | ConvertFrom-Json
    $desktopPackage = $metadata.packages | Where-Object name -eq $app
    $corePackage = $metadata.packages | Where-Object name -eq $core
    $desktopNode = $metadata.resolve.nodes | Where-Object id -eq $desktopPackage.id
    $coreNode = $metadata.resolve.nodes | Where-Object id -eq $corePackage.id
    if ($null -eq $desktopPackage -or $null -eq $corePackage -or
        $desktopPackage.license -ne 'MPL-2.0' -or $corePackage.license -ne 'MPL-2.0' -or
        $null -ne $desktopPackage.source -or $null -ne $corePackage.source -or
        $metadata.workspace_members -notcontains $desktopPackage.id -or
        $metadata.workspace_members -notcontains $corePackage.id -or
        @($desktopNode.dependencies).Count -ne 1 -or $desktopNode.dependencies[0] -ne $corePackage.id -or
        @($coreNode.dependencies).Count -ne 0) {
        throw 'Unexpected shipped application crate graph.'
    }

    $version = $desktopPackage.version
    if ($version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Unexpected application version.' }
    $shortSha = $sha.Substring(0, 12)
    $runKey = "$env:GITHUB_RUN_ID-$env:GITHUB_RUN_ATTEMPT"
    $work = Join-Path $root "target/windows-qa/$runKey"
    if (Test-Path -LiteralPath $work) { throw 'Refusing to overwrite an existing QA staging directory.' }
    $stage = Join-Path $work 'payload'
    $output = Join-Path $work 'artifact'
    $relocated = Join-Path $work 'portable test folder'
    New-Item -ItemType Directory -Path $stage, $output, $relocated | Out-Null

    rustup target add $target --toolchain $toolchain
    Assert-NativeSuccess 'Rust Windows x64 target'
    cargo "+$toolchain" build --release --locked --offline -p $app --bin $app --target $target --target-dir (Join-Path $work 'build')
    Assert-NativeSuccess 'Windows x64 release-profile build'
    $builtExe = Join-Path $work "build/$target/release/$exeName"
    Assert-X64Gui $builtExe
    $signature = (Get-AuthenticodeSignature -LiteralPath $builtExe).Status.ToString()
    if ($signature -ne 'NotSigned') { throw 'Expected an unsigned QA executable.' }
    $exeHash = Get-Sha256 $builtExe
    Copy-Item -LiteralPath $builtExe -Destination (Join-Path $stage $exeName)
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination $stage

    $sourceZip = Join-Path $stage 'source.zip'
    git archive --format=zip "--output=$sourceZip" $sha
    Assert-NativeSuccess 'Exact MPL source archive'
    $sourceUrl = "https://github.com/TurkuazLabs/TurkuazDesktopSearch/tree/$sha"
    $readme = @"
TURKUAZ DESKTOP SEARCH $version - WINDOWS x64
QA-TEST-ONLY / İMZASIZ TEST PAKETİ

1. ZIP içeriğini yeni bir klasöre çıkarın.
2. turkuaz-desktop-search.exe dosyasını normal kullanıcı olarak açın.
   Yönetici olarak çalıştırmayın. Windows güvenlik uyarılarını atlamayın.
3. Doğrudan dosya adını yazın. İlk genel aramada erişilebilir yerel sabit
   diskler sınırlı olarak dizinlenir; ilerleme gösterilir. Yeni dosyalar
   için Yenile / Tara kullanın. Örnek: rapor ext:pdf veya *.xlsx
   Klasör seç… ile isteğe bağlı olarak arama alanını daraltın.
   Görünüm menüsünden tema, Araçlar menüsünden klasör ayarlarını seçin.
4. Varsayılan indeks bellektedir. İsteğe bağlı şifreli önbellek ve
   görünüm ayarları mevcut kullanıcıya ait uygulama verileri kullanabilir.
   Klasör önbelleğini Araçlar menüsünden kaldırabilirsiniz.
5. Uygulamayı kapatıp yalnızca çıkardığınız klasörü kaldırabilirsiniz.
   Bu işlem kullanıcı profili ayarlarını otomatik olarak silmez.

Bu sürüm genel yerel disk adaylarını veya seçilen klasörü arar; kapsam
sınırlı olabilir, genel indeks yalnız bellektedir. Yönetici erişimi, hizmet,
ham tam disk NTFS indeksleme, otomatik kurulum veya güncelleme içermez.
İnteraktif normal kullanıcı kabul testi henüz yapılmadı.
Ağ klasörleri açık izin gerektirir; dış kaynaklar elle yenilenir.
Büyük klasörler ve eski önbellekler eksik sonuç verebilir.

Kaynak: $sourceUrl
MPL-2.0 lisans metni LICENSE, tam kaynak source.zip içindedir.
SBOM.cdx.json sadece gönderilen uygulama ve Rust çalışma alanı crate'lerini
kapsar; Windows ve Rust standart kitaplığı/derleyici envanteri değildir.
SHA-256 ve QA kanıtı dış GitHub Actions paketindeki dosyalardadır.
"@
    Set-Content -LiteralPath (Join-Path $stage 'README-QA.txt') -Value $readme -Encoding utf8

    $compiler = (rustc "+$toolchain" --version).Trim()
    Assert-NativeSuccess 'Rust compiler version'
    $appRef = "$app@$version"
    $coreRef = "$core@$($corePackage.version)"
    $sbom = [ordered]@{
        bomFormat = 'CycloneDX'
        specVersion = '1.5'
        version = 1
        metadata = @{
            component = @{
                type = 'application'; 'bom-ref' = $appRef; name = $app; version = $version
                licenses = @(@{ license = @{ id = 'MPL-2.0' } })
                hashes = @(@{ alg = 'SHA-256'; content = $exeHash })
            }
            properties = @(
                @{ name = 'turkuaz:source-commit'; value = $sha }
                @{ name = 'turkuaz:scope'; value = 'Shipped application and workspace crates only; excludes OS and toolchain components' }
                @{ name = 'turkuaz:target'; value = $target }
                @{ name = 'turkuaz:compiler'; value = $compiler }
            )
        }
        components = @(@{
            type = 'library'; 'bom-ref' = $coreRef; name = $core; version = $corePackage.version
            licenses = @(@{ license = @{ id = 'MPL-2.0' } })
        })
        dependencies = @(
            @{ ref = $appRef; dependsOn = @($coreRef) }
            @{ ref = $coreRef; dependsOn = @() }
        )
    }
    Set-Content -LiteralPath (Join-Path $stage 'SBOM.cdx.json') -Encoding utf8 -Value ($sbom | ConvertTo-Json -Depth 12)
    $expected = @($exeName, 'LICENSE', 'README-QA.txt', 'SBOM.cdx.json', 'source.zip')
    $inventory = @(
        foreach ($name in $expected) {
            $path = Join-Path $stage $name
            @{ name = $name; size_bytes = (Get-Item -LiteralPath $path).Length; sha256 = Get-Sha256 $path }
        }
    )
    $zipName = "TurkuazDesktopSearch-Windows-x64-QA-$shortSha.zip"
    $zipPath = Join-Path $output $zipName
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $zipPath, [IO.Compression.CompressionLevel]::Optimal, $false)
    $archive = [IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        if ($archive.Entries.Count -ne $expected.Count -or
            @(Compare-Object -ReferenceObject $expected -DifferenceObject @($archive.Entries.FullName) -CaseSensitive).Count -ne 0) {
            throw 'Unexpected portable archive entry inventory.'
        }
    }
    finally { $archive.Dispose() }
    [IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $relocated)
    foreach ($file in $inventory) {
        $path = Join-Path $relocated $file.name
        if ((Get-Item -LiteralPath $path).Length -ne $file.size_bytes -or (Get-Sha256 $path) -cne $file.sha256) {
            throw "Portable extraction verification failed: $($file.name)"
        }
    }
    Assert-X64Gui (Join-Path $relocated $exeName)
    $sourceArchive = [IO.Compression.ZipFile]::OpenRead((Join-Path $relocated 'source.zip'))
    try {
        foreach ($name in @('Cargo.toml', 'Cargo.lock', 'LICENSE', 'crates/desktop-app/src/main.rs', 'scripts/package-windows-qa.ps1')) {
            if ($null -eq $sourceArchive.GetEntry($name)) { throw "Missing source entry: $name" }
        }
    }
    finally { $sourceArchive.Dispose() }

    $receipt = [ordered]@{
        schema = 1
        product = 'Turkuaz Desktop Search'
        version = $version
        channel = $channel
        source_commit = $sha
        source_url = $sourceUrl
        workflow_run_id = $env:GITHUB_RUN_ID
        workflow_run_attempt = $env:GITHUB_RUN_ATTEMPT
        builder = 'GitHub Actions Windows X64'
        built_utc = [DateTime]::UtcNow.ToString('o')
        target = $target
        compiler = $compiler
        authenticode = $signature
        archive = @{ name = $zipName; size_bytes = (Get-Item -LiteralPath $zipPath).Length; sha256 = Get-Sha256 $zipPath }
        files = $inventory
        gates = @{
            locked_offline_build = 'PASS'
            pe_x64_gui = 'PASS'
            exact_source_archive = 'PASS'
            archive_inventory = 'PASS'
            static_relocation_and_hashes = 'PASS'
            normal_user_interactive_launch = 'NOT_RUN'
            installer_upgrade_uninstall = 'NOT_RUN'
            publisher_signature = 'NOT_SIGNED'
            sbom_scope = 'Application workspace crates only'
        }
    }
    $receiptPath = Join-Path $output 'qa-receipt.json'
    Set-Content -LiteralPath $receiptPath -Value ($receipt | ConvertTo-Json -Depth 12) -Encoding utf8
    Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding ascii -Value @(
        "$($receipt.archive.sha256) *$zipName"
        "$(Get-Sha256 $receiptPath) *qa-receipt.json"
    )
    Write-Output "TDS_QA_COMMIT=$sha"
    Write-Output "TDS_QA_ZIP=$zipName bytes=$($receipt.archive.size_bytes) sha256=$($receipt.archive.sha256)"
    Write-Output "TDS_QA_EXE=$exeName bytes=$((Get-Item -LiteralPath $builtExe).Length) sha256=$exeHash signature=$signature"
    Write-Output 'TDS_QA_PACKAGE=PASS static_relocation=PASS normal_user_runtime=NOT_RUN installer=NOT_RUN'
    Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8 -Value @(
        "short_sha=$shortSha"
        "artifact_path=target/windows-qa/$runKey/artifact"
    )
}
finally { Pop-Location }
