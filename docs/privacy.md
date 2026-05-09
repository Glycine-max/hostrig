---
title: HostRig — Privacy Policy
---

# HostRig Privacy Policy

_Last updated: 2026-05-08_

HostRig is a desktop Minecraft launcher distributed as source code. It runs entirely on your computer. The author of HostRig does not operate any servers, does not collect any data from users, and has no way to identify or track HostRig users.

## Data the application handles locally

When you use HostRig, the application stores the following information on your own computer:

- A configuration file (`config.toml`) with your launcher preferences (RAM allocation, JVM arguments, default mod loader, etc.).
- A list of your Minecraft instance metadata (`instance.toml`) — name, version, mod loader.
- A list of Microsoft accounts you have signed in with (`accounts.toml`) — your Minecraft username, UUID, and the timestamp of your last sign-in. This file is set to `chmod 600` permissions on Unix systems.
- A Microsoft refresh token, used to renew Mojang authentication tokens without prompting you to sign in every time. The refresh token is stored in your operating system's secret store (Apple Keychain on macOS, Windows Credential Manager on Windows, the freedesktop Secret Service on Linux). On Linux systems without a Secret Service implementation, the refresh token is stored in the same `accounts.toml` file with `chmod 600` permissions.
- Cached Minecraft assets, libraries, and version metadata downloaded from Mojang's official servers.
- Cached mod and modpack files downloaded from Modrinth.
- Launch logs from your Minecraft sessions.

All of the above lives in HostRig's data directory (next to the binary in portable mode, or `~/.local/share/hostrig/` on Linux as a fallback). Running HostRig with the `--uninstall` flag deletes the entire data directory and removes the refresh token from the system keyring.

## Data sent to third parties

HostRig communicates directly between your computer and the following services. The author of HostRig does not see, intercept, or relay any of this traffic.

- **Microsoft identity platform** (`login.microsoftonline.com`, `xboxlive.com`, `xsts.auth.xboxlive.com`) — for OAuth device-code authentication and Xbox Live token exchange. Subject to Microsoft's own privacy policy.
- **Mojang authentication services** (`api.minecraftservices.com`) — to exchange the Xbox Live token for a Minecraft access token and to fetch your profile (UUID and username). Subject to Mojang's privacy policy.
- **Mojang asset and library servers** (`launcher.mojang.com`, `piston-meta.mojang.com`, `piston-data.mojang.com`, `resources.download.minecraft.net`, `libraries.minecraft.net`) — to download Minecraft itself and its dependencies. Subject to Mojang's privacy policy.
- **Modrinth** (`api.modrinth.com`, `cdn.modrinth.com`) — to search for mods and modpacks and to download mod files. Subject to Modrinth's privacy policy.
- **Fabric** (`meta.fabricmc.net`, `maven.fabricmc.net`) — to fetch Fabric mod loader version metadata and download Fabric libraries. Subject to FabricMC's privacy policy.

HostRig does not contact any other servers. There is no telemetry, no analytics, no crash reporting, no advertising, no third-party SDKs.

## Data the author can see

The author of HostRig has no servers, no analytics, no usage logs, and no way to see who is using HostRig or what they do with it.

## Children's privacy

HostRig is intended for users who own a valid Minecraft license. Microsoft requires Minecraft accounts for users under 13 years of age to be added to a Family group; HostRig does not perform additional age screening beyond what Microsoft's authentication flow already enforces.

## Changes

If this policy changes, the updated version will appear at this URL with a new "Last updated" date.

## Contact

For privacy questions, file an issue on the [HostRig GitHub repository](https://github.com/Glycine-max/hostrig).
