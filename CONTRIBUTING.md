# Contribuir a KickFlip

Las contribuciones son bienvenidas. KickFlip está hecho con **Tauri v2 (Rust)** y **Svelte 5 (TypeScript)**.

## Requisitos locales
- Node.js 22+
- Rust (`stable`)
- Windows 10 u 11 con Microsoft C++ Build Tools (para WebView2 y Tauri)

## Flujo recomendado
1. Hacé fork del repositorio y creá una rama desde `main`.
2. Corré las validaciones antes de abrir el Pull Request:

```bash
npm install
npm run check
npm test
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

3. Mantené commits pequeños y claros (ej. `fix(tts): ...`, `feat(ui): ...`).
4. Todo código nuevo debe conservar la filosofía del proyecto: gratuito, 100% local y bajo licencia GPL-3.0-or-later.
