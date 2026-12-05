# Quark Launcher

**English** · [Español](README.es.md)

A desktop launcher for Minecraft: Java Edition on Windows, built around game profiles. Each profile has its own version, mod loader, mods, worlds and settings. Quark downloads the official game files from Mojang's servers and signs in with your own Microsoft account.

**Status:** version 0.1.0, in active development. There is no public build yet.

![Profile library](docs/library.png)

## Features

### Profiles
- Vanilla, Fabric, Quilt, Forge and NeoForge, from old releases (1.7.10 and earlier) up to the latest.
- Library with every profile, play time, stats (worlds, mods, disk space, sessions) and a gallery of in-game screenshots.
- Custom color and icon per profile: Minecraft items and blocks, or your own image.
- Change a profile's Minecraft version. Quark checks every mod first, backs up the worlds, and rolls back if something fails.
- Import instances from Prism Launcher, MultiMC, the Modrinth App and CurseForge. The original folder is copied, never touched.

### Content
- Search and install mods, modpacks, resource packs, shaders and data packs from **Modrinth** and **CurseForge**, with filters by version, loader and category.
- Required dependencies are installed automatically. Quark reads each mod's metadata and skips versions that would clash with what is already installed.
- Update checks with stable and beta versions told apart. You can pick any version of a mod, including older ones.
- Shaders install or turn on Iris (or Oculus on Forge) when needed.

![Content browser](docs/explore.png)

![Profile content](docs/content.png)

### Worlds and servers
- Worlds tab with each world's mode, version and last played date. "Enter" opens a world straight from the launcher (Minecraft 1.20 and later).
- World backups: restore as a new world, move to another profile, or delete.
- Server list (the game's own `servers.dat`) with live ping and MOTD, and server search on Modrinth.

![Worlds](docs/worlds.png)

### Account and character
- Sign in with a Microsoft account, with several accounts and quick switching.
- "Your character": 3D skin preview, saved skins, and capes that change in the game right away.

![Your character](docs/character.png)

### Java and settings
- Downloads the Java version each Minecraft release needs, so no Java install is required. You can also use Temurin, Zulu, GraalVM or a Java already on your PC.
- JVM presets (basic, balanced, optimized) or your own arguments, per profile or global.
- Interface in English and Spanish.

## Account and security

- Sign-in uses OAuth 2.0 (authorization code with PKCE) on Microsoft's own pages. The app never sees or stores passwords.
- Game ownership is verified before launching. Offline or unlicensed accounts are not supported.
- Tokens are stored in the Windows Credential Manager.
- No telemetry. Account data is only sent to Microsoft, Xbox and Minecraft services.

See the [privacy policy](PRIVACY.md).

## Building

You need Node.js, Rust and the Tauri 2 prerequisites for Windows.

```powershell
npm install
npm run tauri dev
```

The installer is built with `npm run release` (MSVC target). It ends up in `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`.

CurseForge needs an API key, which is not in this repository. Set `CURSEFORGE_API_KEY` in the environment when building and it is compiled in. Without it, Quark only uses Modrinth.

## Tech

Tauri 2, Rust, SvelteKit (Svelte 5) and TypeScript. 3D skins with [skinview3d](https://github.com/bs-community/skinview3d).

## Disclaimer

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.
