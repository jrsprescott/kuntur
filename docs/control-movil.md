# Control desde el celular (solo red local)

Fase 3, 2026-12. **Configuración → Agentes → «Control desde el celular»**. Apagado por defecto y el
interruptor **no se guarda**: nunca arranca solo al abrir Kuntur. Ajustes que sí se guardan:
`control_movil_puerto` (8765) y `control_movil_horas` (2; 0 = no se apaga solo).

## Qué hace

Al encenderlo, Kuntur abre un servidor HTTP mínimo (`kuntur-remote`) en la IP privada de la PC y
muestra un **código QR** con `http://IP:puerto/?t=TOKEN`. Con la cámara del celular (en la misma red
Wi-Fi) se abre una página liviana (HTML y JS estáticos embebidos, sin frameworks) que muestra:

- cada agente: nombre, pestaña, estado («trabajando», «pide permiso», «espera respuesta», «terminó») y
  su último mensaje;
- **Permitir / Denegar** cuando un agente pide permiso (Claude Code, Codex);
- **Permitir una vez / Denegar** de los pedidos del guardarraíl de comandos peligrosos;
- un campo para **mandar un texto corto** (hasta 500 caracteres, una línea) a una sesión cuyo agente
  terminó su turno o espera respuesta.

Nada más: no hay terminal remota, ni lectura de archivos, ni escritura arbitraria.

El estado llega por *long-poll*: la página pide `/api/state?since=N` y el servidor responde cuando
Kuntur publica un cambio (o a los 25 s). Kuntur publica desde lecturas que ya hace (el monitor del
workspace y los eventos de los ganchos) y solo si algo cambió; no hay sondeo nuevo. Un temporizador de
60 s, solo con el servidor encendido, lo apaga tras N horas sin uso (cuenta abrir la página y las
acciones; la espera del estado no cuenta).

## Seguridad

- **Solo red local**: escucha en la IP privada (10/8, 172.16/12, 192.168/16) de la ruta de salida,
  nunca en `0.0.0.0` ni en una IP pública. Sin IP privada no arranca.
- **Emparejamiento**: token aleatorio de 128 bits del sistema (`getrandom`), **de un solo uso**. Al
  usarlo, el celular recibe una cookie de sesión de 256 bits `HttpOnly; SameSite=Strict`, que se exige
  en **cada** petición (página, guion, estado y acciones). Como mucho 4 celulares; «Código nuevo»
  empareja otro y «Desconectar celulares» invalida todas las cookies. La página borra el token de la
  barra de direcciones y manda `Referrer-Policy: no-referrer`.
- **Cabeceras**: `Host` debe ser exactamente `IP:puerto` (contra *DNS rebinding*); los POST exigen
  `X-Kuntur: 1`, `Content-Type: application/json` y, si viene, `Origin` de la misma página (contra
  CSRF). CSP estricta (`default-src 'none'`, solo su propio guion), `X-Frame-Options: DENY`,
  `nosniff`, `Cache-Control: no-store`.
- **Límites**: cabeceras 8 KB, cuerpo 4 KB, 12 conexiones a la vez; por IP, ráfaga de 30 peticiones y
  luego una cada 2 s; 8 intentos con token o cookie inválidos bloquean la IP, y 30 fallos en total
  invalidan el token del QR.
- **Acciones validadas** contra el último estado publicado: solo se responde a un permiso que el
  agente está pidiendo, a un pedido del guardarraíl vigente o a una sesión que espera. El texto se
  limpia de caracteres de control (no puede mandar Esc ni Ctrl+C) y se pega como *bracketed paste*.
- **Apagado solo** tras N horas sin uso, y al cerrar Kuntur.

## Riesgos (léelos antes de encenderlo)

- **HTTP sin cifrar**: en la red local, alguien que escuche el tráfico (Wi-Fi abierta o compartida,
  un equipo comprometido en la LAN) puede ver el estado, los mensajes de los agentes y la cookie, y
  con ella **responder por ti**. Úsalo solo en redes de confianza (casa, no un café ni un hotel).
- Quien vea el QR (o la URL) antes que tú puede emparejarse primero. El código sirve una vez: si al
  escanearlo ves la página de «Escanea el código», pide uno nuevo y desconecta a los demás.
- Permitir desde el celular es tan poderoso como hacerlo en la PC: un permiso aceptado deja al agente
  ejecutar ese comando.
- Los mensajes de los agentes pueden contener datos del proyecto; se ven en el celular.
- La primera vez Windows puede preguntar si permite a Kuntur en el firewall para redes privadas: hace
  falta para que el celular llegue a la PC. No lo permitas en redes públicas.

## Probarlo

```powershell
.\scripts\smoke.ps1 -Sessions 3 -Commands 'cls' -AgentEvents scripts\smoke-movil.jsonl -Mobile -MobilePage target\smoke-pagina-movil.png -Settings open -SettingsSection agentes -Out target\smoke-movil.png
```

La prueba escucha en `127.0.0.1` (sin red ni firewall), con datos sintéticos, y abre la página con
Edge sin cabeza en un perfil temporal.
