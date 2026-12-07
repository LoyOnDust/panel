# Política de firma de código

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

*(Firma de código gratuita provista por SignPath.io, certificado de SignPath Foundation. Mientras la solicitud está en trámite, los `.exe` se publican sin firmar.)*

## Qué se firma

- `Panel.exe`, el programa de Windows de cada [Release](../../releases).

El `.apk` de Android se firma aparte, con la llave propia del proyecto.

## Cómo se arma

- Todo lo que se publica sale de este repositorio público, compilado por GitHub Actions (`.github/workflows/compilar.yml`) a partir del tag de la versión (`v0.1.0`, `v0.2.0`…).
- No se firma nada compilado a mano ni fuera de GitHub Actions.
- Panel no incluye programas de terceros cerrados: solo el código de este repositorio y bibliotecas de código abierto de Rust.

## Quiénes

| Rol | Quién |
|---|---|
| Autor y revisor | [LoyOnDust](https://github.com/LoyOnDust) |
| Aprueba cada firma | [LoyOnDust](https://github.com/LoyOnDust) |

Cada pedido de firma se aprueba a mano en SignPath antes de publicarse.

## Privacidad

Panel no manda datos tuyos a ningún lado por su cuenta. Solo se conecta a lo que vos elegís: las fuentes de manga que instalás, AniList si lo conectás, y YouTube o Spotify si los usás para la música (solo en la PC).
