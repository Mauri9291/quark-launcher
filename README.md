# Quark Launcher

A desktop launcher for Minecraft: Java Edition (Windows), built around game profiles.

**Status:** in early development. There is no public build yet.

## Design concept

These are mockups of the planned interface (the UI is in Spanish), with sample data.

![Profile library](docs/library.png)

![Content browser](docs/explore.png)

![Accounts and security](docs/account.png)

## What it will do

- Create and manage separate profiles: Vanilla, Fabric, Quilt, Forge and NeoForge.
- Search and install mods, modpacks, shaders and resource packs from Modrinth and CurseForge.
- Sign in with the user's own Microsoft account and launch the official game files downloaded from Mojang's servers.

## Account and security

- Sign-in uses OAuth 2.0 (authorization code with PKCE, or device code) on Microsoft's own pages. The app never sees or stores passwords.
- Game ownership is verified before launching. Offline or unlicensed accounts are not supported.
- Tokens are stored in the Windows Credential Manager.
- No telemetry. Account data is only sent to Microsoft, Xbox and Minecraft services.

See the [privacy policy](PRIVACY.md).

## Tech

Tauri 2, Rust and Svelte.

CurseForge needs an API key, which is not in this repository. Set `CURSEFORGE_API_KEY` in the environment when building and it is compiled in; without it, Quark only uses Modrinth.

## Disclaimer

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.
