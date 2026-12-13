<#
.SYNOPSIS
  Genera un paquete MSIX de PRUEBA de Kuntur (target\msix\kuntur-<versión>-x64.msix) para la
  Microsoft Store. NO lo firma, NO lo instala y NO lo sube a ningún lado.
.DESCRIPTION
  1. Compila en release la variante de la Store (`--features store`: sin el actualizador propio,
     las versiones nuevas llegan por la Store). Con -NoBuild usa los binarios que ya estén.
  2. Arma la carpeta del paquete (target\msix\paquete): kuntur.exe, kuntur-hook.exe, las fuentes y
     licencias (como el MSI), los íconos (generados desde assets\kuntur-1024.png) y el manifiesto
     packaging\msix\AppxManifest.xml con la versión de Cargo (0.3.2 -> 0.3.2.0).
  3. Si está makeappx.exe (Windows SDK), empaqueta. makeappx valida el manifiesto al empaquetar.

  La identidad del manifiesto es de EJEMPLO: pasar -IdentityName, -Publisher y
  -PublisherDisplayName con los datos que da el Partner Center al reservar el nombre (ver
  packaging\README.md). Un MSIX sin firmar no se instala con doble clic: para probarlo localmente
  hay que firmarlo con un certificado de prueba (no lo hace este script); la Store lo firma sola.

  -Check solo valida: arma la carpeta (con exes vacíos si todavía no hay compilación), revisa el
  manifiesto (XML, identidad, versión, archivos que nombra) y, si está makeappx, empaqueta en una
  carpeta temporal para que lo valide y la borra. Si makeappx no está instalado, lo dice.
.EXAMPLE
  .\scripts\msix.ps1 -Check
.EXAMPLE
  .\scripts\msix.ps1 -IdentityName 'MiEditor.Kuntur' -Publisher 'CN=0A1B2C3D-...' -PublisherDisplayName 'Mi Editor'
#>
param(
    [switch]$Check,
    [switch]$NoBuild,
    [string]$IdentityName = '',
    [string]$Publisher = '',
    [string]$PublisherDisplayName = ''
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

# makeappx: la variable MAKEAPPX o el más nuevo del Windows SDK (x64). $null si no está.
function Find-MakeAppx {
    if ($env:MAKEAPPX -and (Test-Path $env:MAKEAPPX)) { return $env:MAKEAPPX }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $found = Get-ChildItem -Path $kits -Filter makeappx.exe -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
    if ($found) { $found.FullName } else { $null }
}

# Ícono cuadrado (o apaisado, centrado) de WxH desde el PNG grande, con fondo transparente.
function New-Logo([string]$Source, [string]$Dest, [int]$W, [int]$H) {
    Add-Type -AssemblyName System.Drawing
    $src = [System.Drawing.Image]::FromFile($Source)
    try {
        $bmp = New-Object System.Drawing.Bitmap $W, $H
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $g.Clear([System.Drawing.Color]::Transparent)
        $side = [Math]::Min($W, $H)
        $g.DrawImage($src, [int](($W - $side) / 2), [int](($H - $side) / 2), $side, $side)
        $g.Dispose()
        $bmp.Save($Dest, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
    } finally {
        $src.Dispose()
    }
}

Push-Location $root
try {
    $meta = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    $version = ($meta.packages | Where-Object { $_.name -eq 'kuntur-app' }).version
    # Cargo respeta CARGO_TARGET_DIR: se usan los binarios de ahí.
    $release = Join-Path $meta.target_directory 'release'
    if (-not $NoBuild -and -not $Check) {
        cargo build -p kuntur-app -p kuntur-hook -p kuntur-tmux --release --features kuntur-app/store
        if ($LASTEXITCODE -ne 0) { throw 'cargo build falló' }
    }

    $out = Join-Path $root 'target\msix'
    $stage = Join-Path $out 'paquete'
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory -Force (Join-Path $stage 'Assets') | Out-Null

    # Binarios (con -Check y sin compilación: archivos vacíos, solo para validar el manifiesto).
    $placeholders = $false
    foreach ($exe in 'kuntur.exe', 'kuntur-hook.exe', 'kuntur-tmux.exe') {
        $built = Join-Path $release $exe
        if (Test-Path $built) {
            Copy-Item $built (Join-Path $stage $exe)
        } elseif ($Check) {
            New-Item -ItemType File (Join-Path $stage $exe) | Out-Null
            $placeholders = $true
        } else {
            throw "No está ${built}: compila primero (sin -NoBuild)."
        }
    }
    # Fase 3: la misma copia como tmux\tmux.exe (compatibilidad tmux para los agent teams).
    $tmuxDir = Join-Path $stage 'tmux'
    New-Item -ItemType Directory -Force $tmuxDir | Out-Null
    Copy-Item (Join-Path $stage 'kuntur-tmux.exe') (Join-Path $tmuxDir 'tmux.exe')
    if ($placeholders) { 'Sin compilación release: se validan el manifiesto y la carpeta con exes vacíos.' }

    # Lo mismo que lleva el MSI: ícono, licencias y fuentes (fonts\<familia>\*.ttf).
    Copy-Item (Join-Path $root 'assets\kuntur.ico') $stage
    Copy-Item (Join-Path $root 'LICENSE-MIT') (Join-Path $stage 'LICENSE-MIT.txt')
    Copy-Item (Join-Path $root 'LICENSE-APACHE') (Join-Path $stage 'LICENSE-APACHE.txt')
    Copy-Item (Join-Path $root 'crates\kuntur-app\assets\agents\LICENSE-lobe-icons.txt') $stage
    Copy-Item -Recurse (Join-Path $root 'assets\fonts') (Join-Path $stage 'fonts')

    # Íconos del paquete desde el PNG grande.
    $png = Join-Path $root 'assets\kuntur-1024.png'
    $logos = @{ 'StoreLogo.png' = @(50, 50); 'Square44x44Logo.png' = @(44, 44);
        'Square150x150Logo.png' = @(150, 150); 'Wide310x150Logo.png' = @(310, 150) }
    foreach ($name in $logos.Keys) {
        New-Logo $png (Join-Path $stage "Assets\$name") $logos[$name][0] $logos[$name][1]
    }

    # Manifiesto: versión de Cargo con cuarto número 0 (la Store lo exige) e identidad pedida.
    [xml]$manifest = Get-Content -Raw -Encoding UTF8 (Join-Path $root 'packaging\msix\AppxManifest.xml')
    $ns = New-Object System.Xml.XmlNamespaceManager $manifest.NameTable
    $ns.AddNamespace('m', 'http://schemas.microsoft.com/appx/manifest/foundation/windows10')
    $identity = $manifest.SelectSingleNode('/m:Package/m:Identity', $ns)
    $identity.SetAttribute('Version', "$version.0")
    if ($IdentityName) { $identity.SetAttribute('Name', $IdentityName) }
    if ($Publisher) { $identity.SetAttribute('Publisher', $Publisher) }
    if ($PublisherDisplayName) {
        $manifest.SelectSingleNode('/m:Package/m:Properties/m:PublisherDisplayName', $ns).InnerText = $PublisherDisplayName
    }
    $manifestPath = Join-Path $stage 'AppxManifest.xml'
    $manifest.Save($manifestPath)

    # Revisión propia (sirve aunque no esté makeappx).
    $problems = @()
    if ($identity.GetAttribute('Version') -notmatch '^\d+\.\d+\.\d+\.0$') { $problems += "Versión inválida: $($identity.GetAttribute('Version'))" }
    if ($identity.GetAttribute('Publisher') -notmatch '^CN=') { $problems += 'Publisher debe empezar con CN=' }
    if ($identity.GetAttribute('Name') -notmatch '^[A-Za-z0-9.\-]{3,50}$') { $problems += 'Identity/@Name: 3 a 50 letras, números, puntos o guiones' }
    foreach ($node in $manifest.SelectNodes('//@Executable | //@Logo | //@Square150x150Logo | //@Square44x44Logo | //@Wide310x150Logo | //m:Logo', $ns)) {
        $rel = if ($node.Value) { $node.Value } else { $node.InnerText }
        if (-not (Test-Path (Join-Path $stage $rel))) { $problems += "Falta en el paquete: $rel" }
    }
    if ($problems) { throw ("Manifiesto con problemas:`n  " + ($problems -join "`n  ")) }
    "Manifiesto: $($identity.GetAttribute('Name')) $($identity.GetAttribute('Version')) ($($identity.GetAttribute('Publisher')))"
    if ($identity.GetAttribute('Publisher') -eq 'CN=00000000-0000-0000-0000-000000000000') {
        'Aviso: identidad de EJEMPLO. Para la Store, usa la del Partner Center (-IdentityName, -Publisher, -PublisherDisplayName).'
    }

    $makeappx = Find-MakeAppx
    if (-not $makeappx) {
        'makeappx.exe no está instalado (viene con el Windows SDK): no se pudo validar con él ni empaquetar.'
        "Carpeta del paquete lista: $stage"
        return
    }
    if ($Check) {
        $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("kuntur-msix-" + [guid]::NewGuid().ToString('N') + '.msix')
        $log = & $makeappx pack /d $stage /p $tmp /o 2>&1
        $ok = $LASTEXITCODE -eq 0
        Remove-Item $tmp -ErrorAction SilentlyContinue
        if (-not $ok) {
            $log | Where-Object { "$_" -match 'error|MakeAppx' } | ForEach-Object { "  $_" }
            throw 'makeappx rechazó el paquete (ver los mensajes de arriba).'
        }
        'makeappx: el manifiesto y la carpeta del paquete son válidos.'
        return
    }
    $msix = Join-Path $out "kuntur-$version-x64.msix"
    & $makeappx pack /d $stage /p $msix /o
    if ($LASTEXITCODE -ne 0) { throw 'makeappx pack falló' }
    $item = Get-Item $msix
    "MSIX (sin firmar): $($item.FullName) ($([Math]::Round($item.Length / 1MB, 1)) MB)"
} finally {
    Pop-Location
}
