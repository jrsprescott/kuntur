# Empaquetado para winget y Scoop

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

## Pendiente (requiere decisión del autor)

- Firma del código con SignPath Foundation (ver `CODE_SIGNING_POLICY.md`).
- Microsoft Store (MSIX): la Store firma el paquete y quita el aviso de SmartScreen.
