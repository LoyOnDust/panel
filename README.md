<p align="center">
  <img src="docs/banner.png" alt="PANEL — lector de mangas y cómics para Windows y Android" width="100%">
</p>

<p align="center">
  <b>EP.01 — 「始まり」 · un lector de mangas con un diseño fresco, lejos de las apps de siempre</b><br>
  <sub>Windows + Android · gratis · sin publicidad · sin cuentas raras</sub>
</p>

<p align="center">
  <a href="../../releases/latest"><img alt="Descargar" src="https://img.shields.io/badge/%E2%96%B6%20DESCARGAR-ff5a1f?style=for-the-badge&labelColor=111111"></a>
  <img alt="Windows" src="https://img.shields.io/badge/WINDOWS-111111?style=for-the-badge">
  <img alt="Android" src="https://img.shields.io/badge/ANDROID-111111?style=for-the-badge">
  <img alt="Rust" src="https://img.shields.io/badge/hecho%20en-RUST-ff5a1f?style=for-the-badge&labelColor=111111">
</p>

---

## ドン! ¿Qué es esto?

**Panel** es un lector de mangas inspirado en las interfaces de **Persona** y de los **juegos de pelea**. Me cansé de las interfaces tipo Android, todas iguales, y decidí armar algo distinto a lo normal: naranja, negro, letras gordas inclinadas, números huecos que se van llenando a medida que leés y un **COMBO** cada vez que terminás capítulos seguidos.

Lo armé principalmente pensando en la PC, pero también hay una versión para Android.

No trae sitios adentro: **vos elegís de dónde leer** instalando *fuentes* con un clic.

<p align="center">
  <img src="docs/pc-biblioteca.png" alt="Panel en Windows: la biblioteca" width="100%">
</p>
<p align="center">
  <img src="docs/pc-lector.png" alt="Panel en Windows: el lector" width="100%">
</p>

## 第1話 · Lo que hace

| | |
|---|---|
| 📚 **Biblioteca** | Lo que venís leyendo, los capítulos nuevos y lo más popular, todo en la primera pantalla. |
| 🔌 **Fuentes instalables** | MangaDex (con español latino, de España, inglés…) y WeebCentral con un toque. ¿Querés otra? Pegá un repositorio y listo. |
| 📖 **Lector limpio** | Solo la hoja. Arrastrás, pellizcás para hacer zoom, doble toque para acercar. Nada en el medio. |
| 🔥 **Combo** | Terminá capítulos seguidos y sumás ×2, ×3, ×4… Con estadísticas del día y tu racha. |
| 🗂️ **AniList** | Conectalo y cada capítulo que terminás se anota solo en tu lista. |
| 🎵 **Música** *(Windows)* | YouTube, Spotify o tus mp3: un vinilo que gira mientras leés. |
| 🗃️ **Archivos propios** *(Windows)* | CBZ, CBR, PDF y carpetas de imágenes. |

## 第2話 · En el teléfono

<p align="center">
  <img src="docs/movil.png" alt="Panel en Android: primeros pasos, fin de capítulo con combo y ajustes" width="100%">
</p>

## 第3話 · Instalar

1. Andá a **[Releases](../../releases/latest)** y bajá:
   - **`Panel.exe`** para Windows (no se instala: lo abrís y listo).
   - **`Panel.apk`** para Android (el teléfono te va a pedir permiso para instalar apps de fuera de la tienda).
2. La primera vez se abre **PRIMEROS PASOS**: tocá **+ MANGADEX** o **+ WEEBCENTRAL**.
3. Explorá, tocá una portada, **+ AGREGAR**… y a leer. 🔥

> **¿Windows te avisa que no reconoce el programa?** Es porque todavía no está firmado: está en trámite la firma gratuita de [SignPath Foundation](https://signpath.org) ([política de firma](CODE_SIGNING.md)). Mientras tanto: *Más información › Ejecutar de todas formas.*

## 第4話 · Fuentes

Las fuentes viven en un repositorio aparte: **[panel-fuentes](https://github.com/LoyOnDust/panel-fuentes)**. Cada una es un `.json` que le explica a Panel cómo leer un sitio (dónde está el catálogo, los capítulos y las páginas). No hay código para ejecutar: es solo una receta.

**¿Querés sumar un sitio nuevo?**

- **Si alguien ya armó un repositorio de fuentes para Panel:** copiá su dirección de GitHub y pegala en *Ajustes (F3) › Fuentes › Repositorios* (en el teléfono: *Ajustes › Otro repositorio*). Te va a mostrar las fuentes que trae, y las instalás con un clic.
- **Si querés armar la tuya:** copiá `mangadex.json` (si el sitio tiene API) o `weebcentral.json` (si es una página web común), cambiá las direcciones y las reglas, y probala. En el [README de panel-fuentes](https://github.com/LoyOnDust/panel-fuentes#2-armar-tu-propio-repositorio-paso-a-paso) está todo paso a paso: cómo armar tu repositorio, cómo escribir una fuente y cómo compartirla. Si anda bien, mandá un *pull request* y la sumamos para todos.

> Panel usa su propio formato: las extensiones de otros lectores (Tachiyomi, Mihon, etc.) no sirven acá.

## 第5話 · Compilar vos mismo

Necesitás [Rust](https://rustup.rs).

```bash
# Windows
cargo build --release              # → target/release/panel.exe

# Vista del teléfono en la compu (para probar las pantallas)
cd movil && cargo run --bin panel-movil-preview
```

El `.apk` se arma solo en GitHub Actions (mirá `.github/workflows/compilar.yml`): cada tag `v*` publica un Release con los dos archivos. Para que todas las versiones del `.apk` salgan con la misma firma (y el teléfono actualice sin desinstalar), cargá en *Settings › Secrets* `PANEL_KEYSTORE` (tu `.keystore` en base64) y `PANEL_KEYSTORE_PASSWORD`.

```
src/        el programa de Windows
movil/      la app de Android (reusa la red, las fuentes y el estilo de src/)
assets/     las letras: Dela Gothic One, M PLUS 1p y Rampart One
docs/       las imágenes de este README
```

## 最終話 · Aviso

Panel **no aloja ni distribuye** ningún manga: es un lector, como un navegador. Lo que leas depende de las fuentes que instales vos. Apoyá a los autores comprando los tomos y usando los servicios oficiales cuando puedas. 🙇

Panel es software libre con licencia **MIT**. Las letras son de Google Fonts (licencia SIL Open Font License).

<p align="center"><sub>つづく… · hecho en Buenos Aires con mate y openings en loop</sub></p>
