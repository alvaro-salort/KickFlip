<p align="center">
  <img src="docs/banner.png" alt="KickFlip - Suite gratuita de streaming para Kick.com y OBS Studio" width="600" />
</p>

<p align="center">
  <strong>Alternativa gratuita y open source para streamers de Kick.com: alertas animadas, TTS, chatbot, moderación y overlays para OBS desde tu PC.</strong>
</p>

<p align="center">
  <a href="https://github.com/alvaro-salort/KickFlip/releases/latest">
    <img src="https://img.shields.io/github/v/release/alvaro-salort/KickFlip?style=for-the-badge&color=53FC18&label=Versi%C3%B3n" alt="Última versión" />
  </a>
  <a href="https://github.com/alvaro-salort/KickFlip/releases">
    <img src="https://img.shields.io/github/downloads/alvaro-salort/KickFlip/total?style=for-the-badge&color=22C55E&label=Descargas" alt="Descargas totales" />
  </a>
  <a href="https://github.com/alvaro-salort/KickFlip/releases/latest">
    <img src="https://img.shields.io/badge/Windows_10%2F11-x64-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10 y 11 x64" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/alvaro-salort/KickFlip?style=for-the-badge&color=18181B&label=Licencia" alt="Licencia GPL v3" />
  </a>
</p>

---

KickFlip corre localmente en Windows con Rust, Tauri v2 y Svelte. Se conecta directo al chat y eventos de tu canal de Kick.com y levanta un servidor local para usar tus escenas en OBS Studio, Streamlabs o Meld sin suscripciones ni límites de mensajes.

<p align="center">
  <img src="docs/home.png" alt="Pantalla de inicio de KickFlip" width="900" />
</p>

## Qué incluye

- **Alertas para OBS:** seguidores, suscripciones, subs regaladas, Kicks y eventos personalizados con sonido, texto, animaciones CSS y overlay estilo graffiti listo para usar.
- **Text-to-Speech (TTS) gratis:** lectura de mensajes y eventos en vivo con voces locales de Microsoft Edge, cola con prioridades, filtros de usuario y caché de audio en disco.
- **Chatbot y comandos:** respuestas automáticas, variables dinámicas, cooldowns por usuario/global y temporizadores periódicos en el chat.
- **AutoMod:** filtros por palabras prohibidas, exceso de mayúsculas, spam de enlaces y emotes repetidos, con timeouts o advertencias automáticas.
- **Overlays locales para OBS:** URLs protegidas por token para alertas (`/alerts`), chat en pantalla (`/chat`) y canción actual (`/nowplaying`).
- **Sesiones Streamer + Bot:** conecta tu cuenta principal y, si querés, una cuenta secundaria aparte para responder como bot del canal.

## Descarga e instalación

Entrá a [Releases](https://github.com/alvaro-salort/KickFlip/releases/latest) y elegí la opción que prefieras:

- **Instalador (`KickFlip_1.0.0_x64-setup.exe`):** recomendado para el día a día. Incluye soporte de actualizaciones automáticas dentro de la app (`Configuración` o barra superior).
- **Versión portable (`KickFlip_1.0.0_x64-portable.zip`):** descomprimí la carpeta donde quieras y abrí `KickFlip.exe`. Incluye `portable.flag` para guardar toda la configuración junto al ejecutable sin escribir en `%AppData%`.

> **Nota sobre Windows SmartScreen:** al ser un proyecto open source sin certificado pago de firma comercial, Windows puede mostrar un aviso la primera vez que ejecutás el instalador. Tocá **Más información** y luego **Ejecutar de todas formas**. Podés revisar todo el código y los workflows de compilación pública en este repositorio.

## Desarrollo

Requisitos: [Node.js](https://nodejs.org/) 20+, [Rust](https://www.rust-lang.org/) estable y WebView2 en Windows.

```bash
git clone https://github.com/alvaro-salort/KickFlip.git
cd KickFlip
npm install
npm run dev
```

Para generar el ejecutable y el instalador firmado localmente:

```bash
npm run build
```

Podés revisar el historial de cambios en [CHANGELOG.md](CHANGELOG.md) y cómo colaborar en [CONTRIBUTING.md](CONTRIBUTING.md).

## Licencia

Distribuido bajo licencia [GNU GPL v3](LICENSE).
