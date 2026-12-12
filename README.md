<p align="center">
  <img src="docs/banner.png" alt="PANEL — lector de mangas y cómics para Windows y Android" width="100%">
</p>

<p align="center">
  <b>EP.01 — 「始まり」 · un lector de mangas con un diseño fresco, lejos de las apps de siempre</b><br>
  <sub>Windows + Android · español e inglés · gratis · sin publicidad · sin cuentas raras</sub>
</p>

<p align="center">
  <a href="../../releases/latest"><img alt="Descargar" src="https://img.shields.io/badge/%E2%96%B6%20DESCARGAR-ff5a1f?style=for-the-badge&labelColor=111111"></a>
  <img alt="Windows" src="https://img.shields.io/badge/WINDOWS-111111?style=for-the-badge">
  <img alt="Android" src="https://img.shields.io/badge/ANDROID-111111?style=for-the-badge">
  <img alt="Español e inglés" src="https://img.shields.io/badge/ESPA%C3%91OL%20%C2%B7%20ENGLISH-111111?style=for-the-badge">
  <img alt="Rust" src="https://img.shields.io/badge/hecho%20en-RUST-ff5a1f?style=for-the-badge&labelColor=111111">
</p>

---

## ドン! ¿Qué es esto?

**Panel** es un lector de mangas inspirado en las interfaces de **Persona** y de los **juegos de pelea**. Me cansé de las interfaces tipo Android, todas iguales, y decidí armar algo distinto a lo normal.

Lo armé principalmente pensando en la PC, pero también hay una versión para Android.

No trae sitios adentro: **vos elegís de dónde leer** instalando *fuentes* con un clic.

<p align="center">
  <img src="docs/pc-biblioteca.png" alt="Panel en Windows: la biblioteca" width="100%">
</p>
<p align="center">
  <img src="docs/pc-lector.png" alt="Panel en Windows: el lector" width="100%">
</p>

## 第1話 · En el teléfono

<p align="center">
  <img src="docs/movil-inicio.jpg" alt="Panel en Android: la pantalla de inicio" width="45%">
  &nbsp;&nbsp;
  <img src="docs/movil-lector.jpg" alt="Panel en Android: el lector" width="45%">
</p>

## 第2話 · Lo que hace

| | |
|---|---|
| 🏠 **Inicio** | Lo que venís leyendo en grande, los capítulos que te faltan, lo popular, lo recién salido y una fila **Para vos** armada con tus géneros favoritos. |
| 📚 **Tu biblioteca** | Ordenada por estado: leyendo, releyendo, planeado, en pausa, completado y abandonado. Con buscador. |
| 🔎 **Explorar** | Cada fuente con sus filtros: tipo, estado y géneros para incluir o sacar. |
| 🔌 **Fuentes instalables** | MangaDex (con español latino, de España, inglés…), WeebCentral y MANGA Plus Creators con un toque. ¿Querés otra? Pegá un repositorio, o armá la tuya con la plantilla. |
| 📖 **Lector** | Vertical o por páginas, como manga o como cómic. Al pasar de hoja, elegís cómo: la hoja se da vuelta como un tomo de papel, se desliza o cambia de una. Pellizcás o tocás dos veces para el zoom. |
| 🗂️ **AniList** | Trae tu lista, y desde la ficha cambiás el estado, la nota y el progreso. Cada capítulo que terminás se anota solo. |
| 📴 **Sin internet** | Baja solo los capítulos que te faltan de lo que estás leyendo, y vos decidís cuánto espacio usa (en el teléfono, también si baja solo con Wi-Fi). |
| 🗃️ **Tus archivos** | En Windows: CBZ, CBR, PDF y carpetas de imágenes. En Android: CBZ, PDF y carpetas de imágenes. |
| 🔥 **Combo** | Terminá capítulos seguidos y sumás ×2, ×3, ×4… |
| 🌐 **Español e inglés** | Elegís el idioma en Primeros pasos y lo cambiás cuando quieras en Ajustes. |
| 🎵 **Música** *(Windows)* | YouTube, Spotify o tus mp3: un vinilo que gira mientras leés. |

## 第3話 · Instalar

1. Andá a **[Releases](../../releases/latest)** y bajá:
   - **`Panel.exe`** para Windows (no se instala: lo abrís y listo).
   - **`Panel.apk`** para Android (el teléfono te va a pedir permiso para instalar apps de fuera de la tienda).
2. La primera vez se abre **PRIMEROS PASOS**: tocá **+ MANGADEX** o **+ WEEBCENTRAL**.
3. Explorá, tocá una portada, **+ AGREGAR**… y a leer. 🔥

> **¿Windows te avisa que no reconoce el programa?** Es porque todavía no está firmado: está en trámite la firma gratuita de [SignPath Foundation](https://signpath.org) ([política de firma](CODE_SIGNING.md)). Mientras tanto: *Más información › Ejecutar de todas formas.*
>
> **Android:** Panel está registrada en el Android Developer Console de Google (paquete `ar.panel.lector`, firmada con una llave verificada). Si igual tu teléfono muestra un aviso de seguridad (algunas marcas, como Xiaomi, tienen su propio escáner), tocá *Más detalles › Instalar de todas formas.*

## 第4話 · Fuentes

Las fuentes viven en un repositorio aparte: **[panel-fuentes](https://github.com/LoyOnDust/panel-fuentes)**. Cada una es un `.json` que le explica a Panel cómo leer un sitio (dónde está el catálogo, los capítulos y las páginas). No hay código para ejecutar: es solo una receta.

**¿Querés sumar un sitio nuevo?**

- **Si alguien ya armó un repositorio de fuentes para Panel:** copiá su dirección de GitHub y pegala en *Ajustes (F3) › Fuentes › Repositorios* (en el teléfono: *Ajustes › Otro repositorio*). Te va a mostrar las fuentes que trae, y las instalás con un clic.
- **Si querés armar la tuya:** usá la **[plantilla de fuentes](https://github.com/LoyOnDust/panel-fuentes-plantilla)**: tocás *Use this template* y en un minuto tenés tu repositorio. Copiás la fuente modelo, la completás y la probás en Panel con *F3 › Fuentes › PROBAR UNA FUENTE…*, que te muestra paso a paso qué encuentra y qué no. Al subirla, GitHub la revisa, le pone la versión y arma el `index.json` solo. El tutorial completo está en el README de la plantilla.

> Panel usa su propio formato: las extensiones de otros lectores (Tachiyomi, Mihon, etc.) no sirven acá.

## 番外編 · Para aburridos: sumá tu sitio a Panel

¿Tenés una tarde libre y un sitio que te gustaría leer en Panel? Armá una fuente: no hace falta programar, alcanza con saber tocar **Inspeccionar** en el navegador.

1. **Creá tu repo.** Entrá a la **[plantilla de fuentes](https://github.com/LoyOnDust/panel-fuentes-plantilla)** y tocá **Use this template**. En un minuto tenés tu propio repositorio, con una fuente de ejemplo que funciona y otra en blanco para completar.
2. **Escribí la fuente.** Copiás la de ejemplo y le cambiás las direcciones y los selectores del sitio. Si usás VS Code, te va sugiriendo cada campo con su explicación.
3. **Probala.** En Panel: *F3 › Fuentes › PROBAR UNA FUENTE…*. Te muestra paso a paso qué encuentra (catálogo, búsqueda, capítulos, páginas) y, si algo falla, qué campo revisar.
4. **Subila.** GitHub la revisa solo, le pone la versión y arma la lista. Si algo está mal, te dice qué y dónde.
5. **Compartila.** Pasá la dirección de tu repo: cualquiera la pega en *F3 › Fuentes* (o *Ajustes › Otro repositorio* en el teléfono) y la instala con un clic.

El paso a paso completo, con todos los campos explicados, está en el **[tutorial de la plantilla](https://github.com/LoyOnDust/panel-fuentes-plantilla#readme)**. Si tu fuente anda bien y es de un sitio que tiene permiso para lo que publica, mandá un *pull request* a [panel-fuentes](https://github.com/LoyOnDust/panel-fuentes) y la sumamos para todos. 🙌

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
