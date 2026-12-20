<#
.SYNOPSIS
  Genera el instalador MSI de Kuntur (target\wix\kuntur-<versión>-x86_64.msi) con WiX Toolset v3 y
  cargo-wix. NO lo instala. Con -Check lo extrae con "msiexec /a" (instalación administrativa:
  solo copia archivos a una carpeta temporal, no registra nada) y lista lo que contiene.
.DESCRIPTION
  Requisitos (una vez):
    - WiX Toolset v3.14 (binarios oficiales) en una carpeta con bin\candle.exe y la variable WIX
      apuntando a ella (por ejemplo %LOCALAPPDATA%\Programs\WiX\).
    - cargo install cargo-wix --locked
  Firma (opcional, -Sign): signtool del Windows SDK y un certificado de firma de código en el
  almacén de Windows (CurrentUser\My o LocalMachine\My), elegido por su huella (-CertThumbprint o la
  variable KUNTUR_CERT_THUMBPRINT). Firma kuntur.exe y kuntur-hook.exe ANTES de armar el MSI y
  después el .msi, con SHA-256 y sello de tiempo RFC 3161. Ver docs\FIRMA.md.
.EXAMPLE
  .\scripts\msi.ps1 -Check
.EXAMPLE
  .\scripts\msi.ps1 -Check -Sign -CertThumbprint 0123456789ABCDEF0123456789ABCDEF01234567
#>
param(
    [switch]$Check,
    [switch]$Sign,
    [string]$CertThumbprint = $env:KUNTUR_CERT_THUMBPRINT,
    [string]$TimestampUrl = 'http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')

# signtool: la variable SIGNTOOL o el más nuevo del Windows SDK (x64).
function Find-SignTool {
    if ($env:SIGNTOOL -and (Test-Path $env:SIGNTOOL)) { return $env:SIGNTOOL }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $found = Get-ChildItem -Path $kits -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $found) { throw 'No se encontró signtool.exe (Windows SDK). Instálalo o define la variable SIGNTOOL.' }
    $found.FullName
}

# Firma y verifica archivos con el certificado de la huella dada.
function Invoke-Sign([string[]]$Files) {
    $tool = Find-SignTool
    & $tool sign /sha1 $CertThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 /d 'Kuntur Terminal IA Agente' $Files
    if ($LASTEXITCODE -ne 0) { throw 'signtool sign falló' }
    & $tool verify /pa /q $Files
    if ($LASTEXITCODE -ne 0) { throw 'signtool verify falló: la firma no es válida' }
    "Firmados: $($Files | ForEach-Object { Split-Path $_ -Leaf })"
}

# Idea 18 (0.7.2): ConPTY de Microsoft junto a kuntur.exe (portable-pty prefiere un conpty.dll al lado
# del programa): la terminal se comporta igual en Windows 10 y 11. Paquete NuGet fijado por versión y
# SHA-256; se exige además la firma Authenticode válida de Microsoft en los dos binarios.
$ConPtyVersion = '1.25.261109001'
$ConPtySha256 = '3D77F535DF848E44225C2A8912AC844FECB23F3057732B639F3034B587496F09'
function Copy-ConPty([string]$Dest) {
    $cache = Join-Path $root "target\conpty\$ConPtyVersion"
    $pkg = Join-Path $cache 'conpty.nupkg'
    New-Item -ItemType Directory -Force $cache | Out-Null
    if (-not (Test-Path $pkg) -or (Get-FileHash $pkg -Algorithm SHA256).Hash -ne $ConPtySha256) {
        $url = "https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/$ConPtyVersion/microsoft.windows.console.conpty.$ConPtyVersion.nupkg"
        # Sin la barra de progreso, Invoke-WebRequest de PowerShell 5.1 es mucho más rápido.
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -Uri $url -OutFile $pkg -UseBasicParsing
    }
    if ((Get-FileHash $pkg -Algorithm SHA256).Hash -ne $ConPtySha256) { throw 'El paquete de ConPTY no coincide con el SHA-256 fijado: no se arma el MSI.' }
    $unzip = Join-Path $cache 'x'
    if (Test-Path $unzip) { Remove-Item -Recurse -Force $unzip }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::ExtractToDirectory($pkg, $unzip)
    $files = @(
        @{ From = 'runtimes\win-x64\native\conpty.dll'; To = 'conpty.dll' },
        @{ From = 'build\native\runtimes\x64\OpenConsole.exe'; To = 'x64\OpenConsole.exe' }
    )
    foreach ($f in $files) {
        $src = Join-Path $unzip $f.From
        $sig = Get-AuthenticodeSignature $src
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
            throw "$($f.To) no tiene una firma válida de Microsoft: no se arma el MSI."
        }
        $dst = Join-Path $Dest $f.To
        New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
        Copy-Item $src $dst -Force
    }
    "ConPTY $ConPtyVersion verificado (SHA-256 y firma de Microsoft)."
}

if ($Sign) {
    $CertThumbprint = ($CertThumbprint -replace '[^0-9A-Fa-f]', '')
    if ($CertThumbprint.Length -ne 40) { throw '-Sign necesita -CertThumbprint (40 dígitos hexadecimales) o KUNTUR_CERT_THUMBPRINT.' }
}
if (-not $env:WIX) { $env:WIX = [Environment]::GetEnvironmentVariable('WIX', 'User') }
if (-not $env:WIX -or -not (Test-Path (Join-Path $env:WIX 'bin\candle.exe'))) {
    throw 'No se encontró WiX Toolset v3: la variable WIX debe apuntar a la carpeta que contiene bin\candle.exe.'
}
Push-Location $root
# Privacidad (ajustes v0.2): Rust guarda en el .exe las rutas de los fuentes (las de las dependencias
# están bajo la carpeta del usuario, en .cargo\registry). Se reemplazan por rutas neutras al compilar
# y, antes de armar el MSI, se comprueba que no quede el nombre ni la carpeta del usuario.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$remap = @(
    "--remap-path-prefix=$HOME=~"
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$root=kuntur"
) -join ' '
$savedFlags = $env:RUSTFLAGS
$env:RUSTFLAGS = (@($savedFlags, $remap) | Where-Object { $_ }) -join ' '
try {
    cargo build -p kuntur-app -p kuntur-hook -p kuntur-tmux --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build falló' }
    # Carpeta donde compila Cargo: respeta CARGO_TARGET_DIR (si no, se revisaría el exe viejo de
    # target\release del repo y no el que va al MSI).
    $release = Join-Path (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory 'release'
    $leaks = @($env:USERNAME, $HOME, "$root") | Where-Object { $_ -and $_.Length -ge 3 } | Select-Object -Unique
    foreach ($exe in 'kuntur.exe', 'kuntur-hook.exe', 'kuntur-tmux.exe') {
        $bytes = [System.IO.File]::ReadAllBytes((Join-Path $release $exe))
        # 28591 = Latin-1; [Encoding]::Latin1 solo existe en PowerShell 7 (.NET 5+), no en Windows PowerShell 5.1.
        $text = [System.Text.Encoding]::GetEncoding(28591).GetString($bytes)
        foreach ($leak in $leaks) {
            if ($text.IndexOf($leak, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "$exe contiene una ruta o el nombre de usuario de esta PC: no se arma el MSI."
            }
        }
    }
    'Binarios revisados: sin rutas ni nombre de usuario de esta PC.'
    Copy-ConPty $release
    if ($Sign) {
        Invoke-Sign @((Join-Path $release 'kuntur.exe'), (Join-Path $release 'kuntur-hook.exe'), (Join-Path $release 'kuntur-tmux.exe'))
    }
    $version = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).packages |
        Where-Object { $_.name -eq 'kuntur-app' } | ForEach-Object { $_.version }
    $out = Join-Path $root "target\wix\kuntur-$version-x86_64.msi"
    # ICE60 (ajustes v0.2.5): los .ttf tienen versión pero no van a la tabla Font (Kuntur los carga solo
    # para sí; no se registran en Windows). MajorUpgrade quita la versión anterior antes de copiar.
    cargo wix -p kuntur-app --no-build --nocapture --output $out -L '-sice:ICE60'
    if ($LASTEXITCODE -ne 0) { throw 'cargo wix falló' }
    if ($Sign) { Invoke-Sign @($out) }
} finally {
    $env:RUSTFLAGS = $savedFlags
    Pop-Location
}

$msi = Get-Item $out
"MSI: $($msi.FullName) ($([Math]::Round($msi.Length / 1MB, 1)) MB)"
# Tablas que importan: archivos, acceso directo con su AUMID y registro.
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.GetType().InvokeMember('OpenDatabase', 'InvokeMethod', $null, $installer, @($msi.FullName, 0))
foreach ($q in "SELECT FileName, FileSize FROM File", "SELECT Name, Target FROM Shortcut",
    'SELECT `PropertyKey`, `PropVariantValue` FROM `MsiShortcutProperty`', 'SELECT `Root`, `Key`, `Name`, `Value` FROM `Registry`',
    "SELECT Property, Value FROM Property WHERE Property='ProductVersion' OR Property='ProductName' OR Property='UpgradeCode'") {
    $view = $db.GetType().InvokeMember('OpenView', 'InvokeMethod', $null, $db, @($q))
    $view.GetType().InvokeMember('Execute', 'InvokeMethod', $null, $view, $null) | Out-Null
    "-- $q"
    while ($rec = $view.GetType().InvokeMember('Fetch', 'InvokeMethod', $null, $view, $null)) {
        $n = $rec.GetType().InvokeMember('FieldCount', 'GetProperty', $null, $rec, $null)
        '   ' + ((1..$n | ForEach-Object { $rec.GetType().InvokeMember('StringData', 'GetProperty', $null, $rec, @([int]$_)) }) -join ' | ')
    }
    $view.GetType().InvokeMember('Close', 'InvokeMethod', $null, $view, $null) | Out-Null
}
[System.Runtime.InteropServices.Marshal]::ReleaseComObject($db) | Out-Null

if ($Check) {
    $dest = Join-Path ([System.IO.Path]::GetTempPath()) ("kuntur-msi-" + [guid]::NewGuid().ToString('N'))
    $p = Start-Process msiexec.exe -ArgumentList '/a', "`"$($msi.FullName)`"", '/qn', "TARGETDIR=`"$dest`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "msiexec /a terminó con $($p.ExitCode)" }
    'Contenido (instalación administrativa, nada se registró en el sistema):'
    Get-ChildItem -Recurse -File $dest | Where-Object { $_.Extension -ne '.msi' } | ForEach-Object {
        '  {0,-60} {1,10:N0} bytes' -f $_.FullName.Substring($dest.Length + 1), $_.Length
    }
    Remove-Item -Recurse -Force $dest
}
