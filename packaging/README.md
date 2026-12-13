# Empaquetado: winget, Scoop, firma y Microsoft Store

Archivos listos para publicar Kuntur en los gestores de paquetes de Windows. **Nada de esto se envía solo**: publicar
es un paso manual que se hace después de cada versión estable.

## winget

`winget/manifests/j/jrsprescott/Kuntur/<versión>/` sigue la estructura del repositorio
[microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs). Para una versión nueva:

1. Copiar la carpeta de la versión anterior con el número nuevo y actualizar `PackageVersion`, la URL del MSI, el
   `InstallerSha256` (`Get-FileHash kuntur-<v>-x86_64.msi`) y `ReleaseNotesUrl`.
2. Validar en una PC con winget: `winget validate --manifest <carpeta>` y probar
   `winget install --manifest <carpeta>`.
3. Enviar con [wingetcreate](https://github.com/microsoft/winget-create):
   `wingetcreate submit <carpeta>` (abre un PR en winget-pkgs; lo revisan los moderadores).

Después, `wingetcreate update jrsprescott.Kuntur -u <url-del-msi> -v <versión> --submit` hace los pasos 1 y 3 juntos.

## Scoop

`scoop/kuntur.json` es un manifiesto con `checkver` y `autoupdate`: sirve para un bucket propio
(`jrsprescott/scoop-kuntur`) o para proponerlo al bucket `extras`. Probar con `scoop install .\scoop\kuntur.json`.
El MSI se extrae sin instalar (Scoop usa lessmsi); los archivos quedan en `PFiles\Kuntur`.

## Firma del código con SignPath Foundation

SignPath Foundation firma gratis proyectos de código abierto con un certificado propio (el editor que ve Windows es
"SignPath Foundation"). Lo que se firma y cómo está en [`CODE_SIGNING_POLICY.md`](../CODE_SIGNING_POLICY.md): solo
`kuntur.exe`, `kuntur-hook.exe` y el MSI que arma GitHub Actions desde una etiqueta `v*`, nunca algo compilado en
una PC. Pasos (los hace el autor; **nada de esto está hecho ni se hace solo**):

1. Pedir el ingreso en <https://signpath.org/apply> con el repositorio público, la licencia (MIT/Apache-2.0) y el
   enlace a `CODE_SIGNING_POLICY.md`. Esperar la aprobación (al 2026-11-25 seguía pendiente).
2. En SignPath: crear el proyecto `kuntur`, la política de firma `release-signing` y un *artifact configuration* que
   describa el MSI con `kuntur.exe` y `kuntur-hook.exe` adentro (se firman los dos y después el MSI).
3. Instalar la GitHub App de SignPath en el repositorio y guardar `SIGNPATH_API_TOKEN` y `SIGNPATH_ORGANIZATION_ID`
   como secretos del repositorio (Settings → Secrets → Actions).
4. En el flujo de publicación, después de `scripts\msi.ps1`, subir el MSI sin firmar como artefacto y llamar a
   `signpath/github-action-submit-signing-request` con `wait-for-completion: true`; la release publica el MSI que
   devuelve SignPath. Cada pedido lo aprueba a mano un aprobador (el autor), como dice la política.
5. Comprobar en una PC limpia: `Get-AuthenticodeSignature kuntur-<v>-x86_64.msi` debe decir `Valid`, y el aviso de
   SmartScreen desaparece cuando el certificado gana reputación.

## Microsoft Store (MSIX)

La Store firma el paquete ella misma (no hace falta certificado) y actualiza la app, así que la variante de la Store
**no lleva el actualizador propio**:

- **Bandera de compilación `store`** (`crates/kuntur-app/Cargo.toml`): `cargo build --release --features
  kuntur-app/store` apaga `kuntur-update` en tiempo de compilación: no busca versiones, no descarga instaladores y
  en Ajustes → Actualizaciones las filas quedan desactivadas con el texto "Versión de la Microsoft Store: la Store la
  mantiene al día". `scripts\msix.ps1` compila siempre con ella.
- **Paquete de prueba:** `.\scripts\msix.ps1` arma `target\msix\paquete\` (los exes, las fuentes y licencias del
  MSI, los íconos generados desde `assets\kuntur-1024.png` y `packaging\msix\AppxManifest.xml` con la versión de
  Cargo + `.0`) y, si está `makeappx.exe` del Windows SDK, `target\msix\kuntur-<v>-x64.msix` **sin firmar**.
  `.\scripts\msix.ps1 -Check` solo valida el manifiesto (con makeappx si está; si no, lo avisa). `kuntur-hook.exe`
  queda en el PATH por un alias de ejecución (`appExecutionAlias`), porque la carpeta del paquete cambia con cada
  versión.

Pasos para publicar (manuales; **no se ha enviado nada**):

1. Registrarse como desarrollador en el [Partner Center](https://partner.microsoft.com/dashboard) (cuenta
   individual; desde 2025 el registro para personas es gratis).
2. Apps y juegos → Nueva app → **reservar el nombre** "Kuntur Terminal IA Agente".
3. En Administración del producto → **Identidad del producto**, copiar `Package/Identity/Name`,
   `Package/Identity/Publisher` (`CN=…`) y `Package/Properties/PublisherDisplayName` y armar el paquete con ellos:
   `.\scripts\msix.ps1 -IdentityName '<Name>' -Publisher 'CN=<…>' -PublisherDisplayName '<nombre>'` (o editar el
   manifiesto, que trae una identidad de **ejemplo**).
4. Crear un envío: precio (gratis), propiedades (categoría Herramientas para desarrolladores), clasificación por
   edad, y en **Paquetes** subir `target\msix\kuntur-<v>-x64.msix`. La capacidad `runFullTrust` (aplicación de
   escritorio completa) pide justificarla: "terminal que abre shells y procesos del usuario".
5. Ficha de la Store en español e inglés (descripción, capturas sin datos reales) y enviar a certificación.
6. Cada versión nueva: subir el MSIX nuevo en un envío nuevo; la Store lo distribuye y actualiza (por eso la bandera
   `store`).

Pendiente antes de publicar en la Store: probar el paquete instalado (firmándolo localmente con un certificado de
prueba, `Add-AppxPackage`) — en especial que el instalador de ganchos de Claude Code escriba el alias
`kuntur-hook.exe` y no la ruta de `WindowsApps`, que cambia con cada versión.