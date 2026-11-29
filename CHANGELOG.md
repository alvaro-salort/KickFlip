# Changelog

## [1.1.2] - 2026-11-29

### Corregido
- **Timeout al resolver el canal (`timeout resolving kick channel`)**: las consultas HTTP a Kick ahora usan el TLS nativo de Windows (Schannel) y, si Cloudflare las rechaza, un respaldo con `curl.exe` oculto (API v2 y v1), tanto para resolver el canal como para negociar la clave de Pusher. Se amplían los permisos del puente `kick-bridge` a todas las rutas de `kick.com`.

## [1.1.1] - 2026-11-29

### Corregido
- **Conexión a Kick tras rotación de clave Pusher**: negociación automática de `app_key` y `cluster` activos vía `POST https://web.kick.com/api/v1/realtime/channels/{channel_id}/chat/connection`, clave por defecto actualizada a `34bf7a0ff419a2a775b9` y migración automática de configuraciones previas.
- **Canales con guion bajo / URL sin `https://`**: resolución automática `_` ↔ `-` (`Tomas_kj4` → `tomas-kj4`), soporte para URLs como `kick.com/canal`, espera real a `DOMContentLoaded`/carga en WebView y parseo de fecha `created_at` de Kick para el uptime.
- **Estado y errores visibles en el sidebar**: el indicador pasa a conectado recién al confirmar handshake/suscripción de Pusher y muestra en pantalla cualquier error de conexión debajo del campo del canal.

## [1.1.0] - 2026-11-28

### Agregado
- Nuevo overlay **BRB / Ya empezamos** (`/brb`) con estilo graffiti, loop animado WebP, título editable, cuenta regresiva y pastillas de redes sociales, además de vista previa estática optimizada en la app.
- Ícono de actualización estilo Discord (flecha entrando en bandeja con punto verde y tooltip al pasar el mouse) sobre Ajustes en la barra lateral cuando hay una nueva versión disponible.
- Color de acento verde neón (`#53FC18`) por defecto en alertas para unificar la estética con toda la app.

### Corregido y mejorado
- **Audio y TTS sin ecos ni fugas**: salida de TTS configurada en `OverlayOnly` por defecto para evitar audio doble, cola secuencial con limpieza de elementos `<audio>`/`<video>` y `speechSynthesis`, corte inmediato al mutear (`ttsSkip`), silencio real con volumen en `0`, y `Notify` reactivo + poda asíncrona de caché en disco.
- **Segundo plano y foco**: las ventanas ocultas de sesión de Kick ya no roban foco ni aparecen en la barra de tareas; serialización segura de evals, permisos `kick-bridge` por origen y cierre ordenado de servidor/conexiones al salir o actualizar.
- **Estabilidad de Kick, AutoMod y Backups**: `Drop` en el socket de Pusher, IDs determinísticos SHA-256 para evitar alertas duplicadas, regex multi-label y caché de patrones en AutoMod, respaldo `.corrupt` en `config.json` y guardado directo a disco al exportar respaldos.
- **Rendimiento y OBS ≤ 30**: reemplazo de `color-mix()` por `--accent-rgb`, desactivación de filtros SVG pesados en vista previa, streaming de medios por bloques, eliminación de `backdrop-filter` en la app principal y reproductor de YouTube persistente en segundo plano para la cola `!sr`.

## [1.0.0] - 2026-11-28

### Agregado
- Conexión 100% local a Kick.com sin servidores externos (chat, follows, suscripciones, gift subs, Kicks, raids y canjes de puntos) con sesiones opcionales de Streamer y Bot.
- Alertas visuales con estilo graffiti animado en aerosol, sonidos integrados o locales y botón de prueba sin duplicaciones.
- Voz TTS gratuita con Edge Neural (sin API key) y soporte para Fish Audio en español, con cola anti-spam, caché local y lectura de todo el chat por defecto.
- Chatbot con comandos personalizados, 11 variables dinámicas y timers automáticos.
- Automoderación local con filtros de palabras, enlaces con `!permit`, mayúsculas y spam.
- Servidor local de widgets para OBS (`/alerts`, `/chat`, `/goals`, `/labels`, `/nowplaying`) autenticado por token y archivos `.txt` opcionales.
- Música en vivo opcional con detección local de Windows (SMTC) y cola de YouTube `!sr` (desactivada por defecto).
- Actualizador automático para el instalador de Windows (GitHub Releases + firma Ed25519) y modo portable con carpeta `kickflip-data`.
