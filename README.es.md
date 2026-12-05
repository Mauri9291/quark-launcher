# Quark Launcher

[English](README.md) · **Español**

Un launcher de escritorio para Minecraft: Java Edition en Windows, armado alrededor de perfiles. Cada perfil tiene su propia versión, cargador de mods, mods, mundos y ajustes. Quark baja los archivos oficiales del juego desde los servidores de Mojang e inicia sesión con tu propia cuenta de Microsoft.

**Estado:** versión 0.1.0, en desarrollo activo. Todavía no hay una versión pública para descargar.

![Biblioteca de perfiles](docs/library.png)

## Qué hace

### Perfiles
- Vanilla, Fabric, Quilt, Forge y NeoForge, desde versiones viejas (1.7.10 y anteriores) hasta la última.
- Biblioteca con todos los perfiles, tiempo jugado, estadísticas (mundos, mods, espacio en disco, sesiones) y galería de capturas del juego.
- Color e ícono propio por perfil: ítems y bloques de Minecraft, o una imagen tuya.
- Cambiar la versión de Minecraft de un perfil. Quark revisa antes cada mod, hace copia de los mundos y vuelve atrás si algo falla.
- Importar instancias de Prism Launcher, MultiMC, la Modrinth App y CurseForge. Se copia la carpeta original, nunca se toca.

### Contenido
- Buscar e instalar mods, modpacks, resource packs, shaders y data packs de **Modrinth** y **CurseForge**, con filtros por versión, cargador y categoría.
- Las dependencias obligatorias se instalan solas. Quark lee los metadatos de cada mod y saltea las versiones que chocarían con lo que ya está instalado.
- Búsqueda de actualizaciones, separando las estables de las beta. Se puede elegir cualquier versión de un mod, también una más vieja.
- Los shaders instalan o activan Iris (u Oculus en Forge) si hace falta.

![Explorar contenido](docs/explore.png)

![Contenido de un perfil](docs/content.png)

### Mundos y servidores
- Pestaña Mundos con el modo, la versión y la última vez que se jugó cada mundo. "Entrar" abre un mundo directo desde el launcher (Minecraft 1.20 en adelante).
- Copias de mundos: restaurar como mundo nuevo, pasar a otro perfil o borrar.
- Lista de servidores (el mismo `servers.dat` del juego) con ping y MOTD en vivo, y búsqueda de servidores en Modrinth.

![Mundos](docs/worlds.png)

### Cuenta y personaje
- Inicio de sesión con cuenta de Microsoft, con varias cuentas y cambio rápido.
- "Tu personaje": skin en 3D, skins guardadas y capas que cambian en el juego al toque.

![Tu personaje](docs/character.png)

### Java y ajustes
- Baja la versión de Java que pide cada versión de Minecraft, así que no hace falta tener Java instalado. También se puede usar Temurin, Zulu, GraalVM o un Java que ya esté en la PC.
- Presets de la JVM (básico, equilibrado, optimizado) o argumentos propios, por perfil o generales.
- Interfaz en español y en inglés.

## Cuenta y seguridad

- El inicio de sesión usa OAuth 2.0 (código de autorización con PKCE) en las páginas de Microsoft. La app nunca ve ni guarda contraseñas.
- Antes de lanzar se verifica que la cuenta tenga el juego. No se admiten cuentas offline ni sin licencia.
- Los tokens se guardan en el Administrador de credenciales de Windows.
- Sin telemetría. Los datos de la cuenta solo se mandan a los servicios de Microsoft, Xbox y Minecraft.

Ver la [política de privacidad](PRIVACY.md) (en inglés).

## Compilar

Hace falta Node.js, Rust y los requisitos de Tauri 2 para Windows.

```powershell
npm install
npm run tauri dev
```

El instalador se arma con `npm run release` (target MSVC). Queda en `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`.

CurseForge necesita una API key, que no está en este repositorio. Si se define `CURSEFORGE_API_KEY` en el entorno al compilar, queda incluida. Sin ella, Quark usa solo Modrinth.

## Tecnología

Tauri 2, Rust, SvelteKit (Svelte 5) y TypeScript. Skins en 3D con [skinview3d](https://github.com/bs-community/skinview3d).

## Aviso

NO ES UN PRODUCTO OFICIAL DE MINECRAFT. NO ESTÁ APROBADO POR MOJANG O MICROSOFT NI ASOCIADO CON ELLOS.
