# Build an unsigned x64 package for Microsoft Partner Center.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $sdk = Get-ChildItem -Path 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe' |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (!$sdk) { throw 'Install the Windows SDK with MakeAppx.exe.' }
    $config = Get-Content -Raw tauri.conf.json | ConvertFrom-Json
    $version = "$($config.version).0"
    $output = Join-Path $root 'target\store'
    $stage = Join-Path $output ("stage-" + [guid]::NewGuid().ToString('N'))
    $assets = Join-Path $stage 'Assets'
    New-Item -ItemType Directory -Path $assets -Force | Out-Null
    $package = Join-Path $output "KeySwitch-Flow_$($version)_x64.msix"

    cargo build --locked --release --features store --offline
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $exe = Join-Path $stage 'KeySwitch.exe'
    Copy-Item -LiteralPath 'target\release\keyswitch.exe' -Destination $exe
    $binary = Get-Item -LiteralPath $exe
    if ($binary.VersionInfo.ProductVersion -ne $config.version) {
        throw "Incorrect executable version: $($binary.VersionInfo.ProductVersion)"
    }
    $mt = Join-Path $sdk.DirectoryName 'mt.exe'
    $embedded = Join-Path $output 'embedded.manifest'
    & $mt -nologo "-inputresource:$exe;#1" "-out:$embedded"
    if ($LASTEXITCODE -or !(Select-String -LiteralPath $embedded -SimpleMatch 'level="asInvoker"' -Quiet)) {
        throw 'Store executable must use asInvoker'
    }
    [xml]$manifest = Get-Content -LiteralPath "$PSScriptRoot\AppxManifest.xml" -Raw
    $manifest.Package.Identity.Version = $version
    $manifest.Save((Join-Path $stage 'AppxManifest.xml'))

    Add-Type -AssemblyName System.Drawing
    $source = [System.Drawing.Image]::FromFile((Join-Path $root 'icons\icon.png'))
    try {
        $icons = @{StoreLogo=50; Square44x44Logo=44; Square150x150Logo=150}
        foreach ($item in $icons.GetEnumerator()) {
            $size = $item.Value
            $name = $item.Key
            $bitmap = [System.Drawing.Bitmap]::new($size,$size)
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            try {
                $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $graphics.DrawImage($source,0,0,$size,$size)
                $bitmap.Save((Join-Path $assets "$name.png"),[System.Drawing.Imaging.ImageFormat]::Png)
            } finally { $graphics.Dispose(); $bitmap.Dispose() }
        }
    } finally { $source.Dispose() }

    & $sdk.FullName pack /d $stage /p $package /o
    if ($LASTEXITCODE) { throw 'MakeAppx pack failed' }
    $verify = Join-Path $output ("verify-" + [guid]::NewGuid().ToString('N'))
    & $sdk.FullName unpack /p $package /d $verify /o
    if ($LASTEXITCODE) { throw 'MakeAppx unpack failed' }
    foreach ($file in Get-ChildItem -LiteralPath $stage -Recurse -File) {
        $copy = Join-Path $verify $file.FullName.Substring($stage.Length + 1)
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
            throw "Unpacked file mismatch: $copy"
        }
    }
    Get-FileHash -LiteralPath $package | Format-List
} finally { Pop-Location }
