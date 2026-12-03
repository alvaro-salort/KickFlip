# Changelog

## [1.5.1] - 2026-12-03

Objetivo: que conectar y usar KickFlip no necesite instrucciones.

### Agregado

- **Un solo botón "Conectar con Kick"**: autoriza la cuenta, encuentra el canal y conecta. Escribir un canal a mano queda como "Solo ver un canal, sin cuenta".
- **Reconexión al abrir**: la app vuelve a conectarse sola al último canal.
- **Arrastrar a OBS**: el enlace de la escena se puede soltar sobre OBS, que crea la fuente con nombre y tamaño correctos.
- **Estado del directo por la API oficial**: con cuenta conectada, en vivo y espectadores no dependen de Cloudflare.

### Corregido

- **Sesión de Kick**: si Kick rechaza la renovación, la app lo muestra y ofrece volver a conectar en vez de fallar en cada comando. Un 401 renueva el token y reintenta.
- **Login trabado**: si se cerró la pestaña del navegador, se puede volver a abrir sin esperar 10 minutos.
- **"La autorización venció"** ya no aparece cada vez que vence el token de acceso, que se renueva solo.
- **Errores entendibles**: en castellano y sin prefijos técnicos.

### Cambiado

- Desconectar pide un segundo clic; si la conexión falla se muestra el motivo y "Reintentar".
- En vivo: fuera "OAuth" y "Servidor OBS"; OBS solo aparece si las escenas no cargan.
- Alertas: variables con chips ("+ Usuario", "+ Cantidad"), mínimo solo donde aplica.
- Chatbot: "Insertar dato" en castellano, intervalo de anuncios a la vista, aviso si falta la cuenta. "Timers" pasa a "Anuncios".
- Voz: las voces gratis de Microsoft primero; menos textos de ayuda.
- Navegación: "Voz TTS" → "Voz", "Widgets OBS" → "OBS".

### Eliminado

- La Guía y sus imágenes.
- Variables `$(song)` y `$(queue)` del chatbot (la música ya no existe).
- Detección de OBS por WebSocket y el indicador de latencia del servidor local.

## [1.5.0] - 2026-12-03

Esta versión nace de una decisión: **dejar de sumar features a las apuradas y tener una base estable**. La 1.4.0 acumuló música, automod, metas, etiquetas, sesiones legacy y varias formas de reproducir TTS. Cada cosa nueva multiplicaba los caminos posibles y hacía más difícil saber por qué un comando o una alerta no funcionaba. En la 1.5.0 recortamos todo lo que no fuera TTS, overlays o comandos, y arreglamos primero eso.

### Agregado

- **Escena única `/scene`**: una sola fuente 1920×1080 para OBS con alertas arriba y chat en la esquina. Se elige posición de alertas (arriba/centro), posición del chat (cuatro esquinas) y se puede ocultar cada parte sin recargar.
- **Actividad dentro de En vivo**: pestaña con comandos respondidos, alertas omitidas con su motivo y errores de TTS.
- **Guardado por secciones**: alertas, voz, comandos, overlays y red se guardan por separado. Ya no se pisan entre sí ni resetean contadores.

### Corregido

- **TTS una sola vez**: la voz se sintetiza siempre a MP3 y suena únicamente en la app de escritorio. Se eliminó la salida por overlay, Web Speech y el selector “dónde suena”, que eran la causa de audios duplicados y cortes al cambiar de escena.
- **Comandos `!`**: el eco del propio bot ya no confunde al streamer; los comandos omitidos quedan registrados con el motivo (desactivado, rol, cooldown). Los roles se consultan solo cuando el comando los exige y el pipeline no se bloquea.
- **Follows**: el primer sondeo no dispara un follow falso cuando el contador arranca en cero.
- **Puente de Kick**: si falla la ventana que negocia el feed en vivo, se limpia la llamada pendiente.
- **Alineación de alertas**: dentro de `/scene` respeta la posición elegida; suelta sigue centrada como siempre.
- **Onboarding**: dejó de aparecer en cada inicio.

### Cambiado

- **Navegación a 5 secciones + Ajustes**: En vivo (Inicio + feed + chat), Voz TTS, Alertas, Overlays OBS y Comandos.
- **Overlays OBS** ahora muestra la escena completa primero y deja `/alerts`, `/chat` y `/brb` como fuentes individuales.
- **Guía recortada a tres temas**: conectar Kick, pegar `/scene` en OBS y configurar la voz con Fish Audio.
- **Integración de requests con un `reqwest::Client` compartido** en OAuth y API oficial.

### Eliminado

- Música, SMTC, pedidos `!sr`, YouTube y el overlay de canción.
- AutoMod, `!permit`, timeout/ban por WebView y sus registros.
- Metas y etiquetas (`/goals`, `/labels`) y los archivos `.txt` para OBS.
- Sesiones legacy de Kick por WebView: quedó solo OAuth oficial. El puente anti-Cloudflare se conserva intacto.
- Respaldo Pusher; el feed en vivo usa Centrifugo.
- Buscador Ctrl K, modo simple, onboarding y tooltips redundantes.

> **Nota:** los `config.json` de la 1.4.0 cargan sin errores; las secciones eliminadas se ignoran y `webSpeech` pasa a Edge Neural.

## [1.4.0] - 2026-12-02

### Agregado

- **Panel «¿Por qué no funcionó?»** en Inicio: muestra si el servidor de widgets responde, cuántos overlays de chat y alertas hay conectados y un registro de actividad con las últimas alertas mostradas, omitidas y errores de TTS. Cada omisión incluye el motivo: regla inexistente, regla desactivada, mínimo no alcanzado, canje sin coincidencia, cooldown, TTS muteado o texto vacío.
- **Descripciones debajo de cada ajuste** en Voz, Alertas, Widgets, Chatbot, Automod y Música. Explican qué hace el campo y qué efecto tiene cambiarlo.
- **Onboarding con configuración real**: el nuevo paso «Elegí qué usar» permite activar Voz TTS, Alertas, Chatbot y Música. Al terminar, guarda esos cambios en la configuración; «Saltar» no toca nada.
- **Guía de OBS con imágenes**: tres ilustraciones propias muestran el botón `+`, el diálogo de la fuente de Navegador y el mezclador con una fuente duplicada. Se ven desde Guía → Widgets para OBS.
- **Copiar ancho y alto en Widgets**: además de «Copiar para OBS», cada widget tiene botones para copiar el ancho y el alto recomendados, con el tamaño exacto a la vista.
- **Enlace de BRB en Inicio**: «Pantalla de espera / BRB» aparece junto a los demás enlaces de OBS. El widget BRB ya existía y sigue disponible en la lista.

### Corregido

- **Catálogo de voces**: las filas se aplastaban cuando la lista era larga y el texto se superponía. Ahora cada fila conserva su altura, la descripción se limita a dos líneas y el idioma no rompe el layout.
- **Tooltips del menú lateral**: el globo de ayuda se recortaba contra el sidebar. Ahora se posiciona de forma fija, se limita al viewport y aparece arriba o abajo según el espacio disponible.
- **Dependencias de fuentes**: el entorno de desarrollo fallaba con `@fontsource-variable/red-hat-display` porque faltaban los paquetes en `node_modules`. Se instalaron las fuentes declaradas en `package.json`.
- **Alertas y Widgets**: se aclaró en la UI que Alertas configura los eventos y Widgets es solo la fuente de OBS que los dibuja. No son alertas duplicadas ni hace falta agregar otra fuente.

### Cambiado

- **Actualizaciones silenciosas**: el instalador pasa de modo pasivo a modo silencioso (`quiet`). No aparece el asistente NSIS y, al terminar, el instalador reabre KickFlip.
- **Actualizar durante el stream**: la actualización se bloquea mientras el canal está en vivo, tanto en la UI como en el backend. El botón muestra «Actualizar al terminar» y no se corta la transmisión.

## [1.3.3] - 2026-12-02

### Corregido

- **TTS en un solo lugar**: nuevo modo **Automático** (por defecto). Suena en el overlay si hay uno conectado (chat primero, alertas después) y en la app si no hay ninguno, nunca en los dos. Se agregó un reproductor compartido (`tts-player.js`) que usan los overlays de chat y de alertas, así el TTS no muere cuando la escena de alertas está oculta.
- **TTS perdido**: si no hay ningún overlay conectado, las líneas se guardan hasta 30 s y se entregan al primero que aparezca. El cliente que deja de responder (cambio de escena) se degrada y recupera el turno al volver.
- **Audio duplicado**: la vista de Widgets muestra cuántas fuentes de alertas hay conectadas y avisa si son dos. El servidor elige un solo cliente para el TTS y otro para las alertas.
- **Alertas**: cola con prioridad (raid/gift sub grandes saltan), descarte por menor prioridad, separación mínima entre alertas y dedupe por id. El sonido de la alerta se silencia cuando la alerta va a hablar, y vuelve a sonar si el TTS está muteado.
- **Follows**: el filtro contra el contador descartaba **todos** los follows del sondeo (el contador se actualizaba antes de emitir el evento). Ahora los del sondeo pasan, y además se acepta `FollowEvent` con nombre.
- **Comandos `!`**: si Kick rechaza la respuesta, la app muestra el motivo (`Chatbot: ...`) en vez de fallar en silencio; y si la página del canal no trae `user_id`, se resuelve con la cuenta autorizada.
- **Instancia única**: una segunda instancia de KickFlip enfoca la existente en lugar de abrir otra conexión a Kick y otro servidor de overlays.
- **Voz**: longitud mínima, ventana para no repetir mensajes y modo de emotes (omitir / decir «emote» / leer el nombre).


## [1.3.2] - 2026-11-30

### Corregido

- **Feed en vivo (Centrifugo)**: se procesan los frames con varios mensajes por línea, se responde al ping/pong de Centrifugo v5 (`{"ping":{}}`), los errores de canales secundarios ya no cortan la conexión y el watchdog de inactividad queda siempre activo.
- **Alertas de Follow**: el parser acepta el contador sin nombre (`FollowersUpdated`), filtra unfollows comparando el total y el cooldown usa el id del evento para que dos seguidores sin nombre no se pisen.
- **Comandos `!`**: la API oficial recibe `broadcaster_user_id` (el `user_id` del streamer), no el id del canal. Los mensajes manuales de la cuenta OAuth ya no se descartan como si fueran del bot.
- **Comandos y tildes**: triggers, alias, `!tts`, `!sr`, términos bloqueados y nombres de canjes usan `to_lowercase()`, así `!MÚSICA` coincide con `!música`.
- **Chatbot**: los timers esperan su primer intervalo, los triggers sin `!` se normalizan al guardar, se pueden editar los alias y el contador `$(count)` no se pisa al guardar.
- **OAuth**: el refresh conserva `user_id`/`user_name`; el callback atiende conexiones de preconnect en paralelo; el secreto también se lee del entorno en desarrollo; el estado OAuth se refleja en Inicio, Ajustes y el compositor de En vivo.
- **TTS**: la cola del overlay descarta mensajes viejos (máx. 8 y 20 s), la cola en vivo muestra los mensajes, se puede vaciar de verdad, el switch sigue al topbar, “Voz del sistema” queda seleccionada, `max_queue_size` llega a 50, las alertas respetan el apagado general y se corrigió el timestamp de Edge TTS.
- **Fish Audio**: cliente con TLS nativo y mensajes de error con el detalle de la API.
- **Automod**: palabras prohibidas con límites de palabra, emotes ignorados, dominios sueltos en español sin falsos positivos, mensajes cortos repetidos ya no silencian y el probador usa las mismas reglas que el filtro real.
- **Música**: `!sr` acepta canciones con duración desconocida, usa la cookie de consentimiento en la búsqueda, tiene fallback cuando oEmbed devuelve 401/403 y pausar ya no reinicia el video.
- **UI**: cancelar “Guardar copia” no pisa el portapapeles; los presets/colores/redes del BRB se autoguardan; el menú “Probar” se cierra; el diagnóstico usa el puerto real; cambiar de canal limpia el feed y los contadores; los assets de overlays ya no quedan cacheados una hora.
- **Parser**: se aceptan `KicksGiftedEvent` y `ChannelSubscriptionEvent`; los timeouts con `expires_at` ya no se muestran como ban permanente; los roles de seguidor se completan consultando el canal para comandos y TTS.

## [1.3.1] - 2026-11-30

### Corregido

- **Chat y comandos en vivo**: Kick migró su feed de Pusher a Centrifugo en octubre de 2026. KickFlip ahora negocia el feed nuevo, pide el token de invitado y se suscribe a las cinco salas del chat. Los mensajes vuelven a disparar comandos como `!hola`, subs, Kicks, raids y canjes.
- **Alertas de Follow**: Kick dejó de enviar `FollowersUpdated` por el feed en vivo. KickFlip sondea el contador público cada 15 s y dispara la alerta cuando sube, con el nombre genérico «Nuevo seguidor».
- **Reconexión del feed**: el token se renueva antes de vencer y la conexión se renegocia sola si Kick cierra la sala.
- **Ajustes**: se quitó el campo manual «Servidor de conexión» (Pusher); el feed en vivo ahora es automático.

## [1.3.0] - 2026-11-30

### Agregado

- **Puesta en marcha guiada en Inicio**: 4 pasos (canal, probar alerta, elegir voz, chat en OBS) con progreso, que se colapsa en “Todo listo para salir en vivo”. Se integró al panel “Tu KickFlip de un vistazo”.
- **Plantillas de alertas**: Follow, Kicks y Subs ya configuradas, con vista previa dentro de la app (texto, subtítulo, color y animación) antes de probarlas en OBS.
- **Buscador de ajustes (`Ctrl K`)**: encuentra páginas y controles, navega y resalta el campo; incluye estado “sin coincidencias”.
- **Guía rápida lateral**: 9 temas con búsqueda, pasos concretos y acceso directo a cada sección; los `?` de la app enlazan al tema correspondiente.
- **Onboarding de primer arranque**: 3 pasos que se muestran una sola vez.
- **Autoguardado con deshacer**: Alertas, Voz, Chatbot, Automod, Widgets y Música guardan solos; al borrar reglas o comandos aparece “Deshacer”.
- **Diagnóstico del servidor local**: Widgets comprueba el servidor cada 15 s y avisa si el puerto no responde, con acceso a “Puerto y red”. En Ajustes se suma una sonda de OBS por WebSocket (4455).
- **Modo simple**: oculta las opciones avanzadas de todas las secciones desde Ajustes.
- **Fuentes del design system**: Red Hat Display, Commissioner y Spline Sans Mono.

### Mejorado

- **Nueva jerarquía visual**: estados neutros con puntos verdes/ámbar/gris, botones primarios en verde profundo y neón reservado para logo, foco y acentos mínimos.
- **Alertas**: editor con etiquetas, duración en segundos, nombres únicos y estado vacío real.
- **Voz**: el topbar y la página comparten el mismo estado; botón ▶ por voz; sliders propios; cola deshabilitada cuando está vacía.
- **Chatbot**: etiquetas “Si escriben / El bot responde”, simulador de chat, inserción de variables por comando y estados vacíos.
- **Automod**: modos Apagado/Relajado/Normal/Estricto/Personalizado y probador de mensajes con veredicto (“Se borraría”, “Se silenciaría X min”).
- **Widgets OBS**: un solo “Copiar para OBS”, guía de 3 pasos desplegable, estados de carga/error de la vista previa y switches unificados.
- **Ajustes**: una conexión principal, sesiones alternativas colapsadas, restaurar copia desde archivo (sin pegar JSON) y guardar deshabilitado cuando no hay cambios.
- **En vivo**: menú “Probar” único, estado vacío con CTA y compositor bloqueado con acceso a Ajustes.
- **Legibilidad**: se corrigió la raíz tipográfica (el cuerpo se renderizaba a 12,25 px; ahora 14 px), foco visible y objetivos de click más grandes.

### Corregido

- Los errores globales se muestran como error (rojo) y no como éxito con tilde verde.
- “TTS activo” en el topbar ya no contradice a “TTS deshabilitado” en la página.
- El editor de Alertas ya no colapsa a una franja al borrar la última regla.
- Las reglas nuevas ya no comparten el nombre “Nueva alerta”.
- Ajustes ya no lanza `Cannot read properties of undefined (reading 'connected')` en el build web.
- Los sliders y switches dejaron de usar el azul/blanco del sistema.
- La vista previa de Widgets avisa cuando el servidor local no responde en vez de mostrar un damero vacío.

### Compatibilidad

- El formato de `config.json` no cambia; las alertas, comandos y ajustes existentes se conservan.

## [1.2.0] - 2026-11-29

### Agregado

- **Autorización con la API oficial de Kick**: el login ahora se hace en tu navegador con OAuth 2.1 y PKCE, sin ventanas de Kick embebidas. Los tokens se renuevan solos y se guardan aparte de `config.json`, así que no terminan en los respaldos.
- **Chat y borrado de mensajes por la API oficial**: con una cuenta autorizada, las respuestas del bot y los borrados salen por `api.kick.com` en vez de reutilizar una sesión web. La cuenta que autorizás (streamer o bot) es la que habla.
- **Tarjeta "API oficial de Kick" en Ajustes**: muestra la cuenta autorizada y permite reautorizar o quitar el acceso.
- **Política de seguridad de contenido (CSP)**: la ventana principal ahora tiene una política explícita; antes no tenía ninguna.

### Corregido y mejorado

- **El TTS leía las pruebas de alerta aunque la regla tuviera la voz apagada**: los eventos de prueba ignoraban el modo de disparo configurado. Ahora respetan tanto la regla como los ajustes globales.
- **Audio doble al abrir la vista previa de un overlay**: "Abrir vista previa" cargaba el widget sin silenciar y competía con el browser source de OBS.
- **El TTS podía trabarse 15 segundos por mensaje en OBS**: si fallaba la síntesis se intentaba Web Speech, que no existe en el navegador de OBS y nunca termina. Ahora se descarta el mensaje y se avisa en la app.
- **Los mensajes borrados desaparecían del overlay pero no del feed de la app**.
- **Overlays colgados tras cambiar de escena en OBS**: las conexiones muertas se cierran a los 75 segundos y el overlay se reconecta solo.
- **Un pico de chat ya no puede desconectar el canal**: si la cola interna se satura se descarta el evento sobrante en vez de bloquear el socket.
- **Sesión de Kick vencida**: en lugar de un `403` críptico, la app marca la sesión como caída y pide volver a iniciar sesión.
- **El login de Kick ya no puede quedarse esperando 10 minutos**: el navegador abre una conexión previa al puerto de callback y la app se quedaba esperando ahí.
- **Un segundo intento de autorización ya no reporta "puerto ocupado"**.
- **El bot ya no se lee a sí mismo**: reconoce sus propios mensajes por la cuenta autorizada, no solo por el texto.
- **El almacén de audio del TTS cubre la cola máxima** (guardaba 32 audios con una cola configurable de hasta 50).
- **Superficie del servidor local reducida**: se quitó el CORS abierto y la webview de Kick ya no tiene permisos de ventana ni menú.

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
