---
title: HostRig
---

# HostRig

A terminal-GUI Minecraft launcher in the spirit of ATLauncher and PrismLauncher, built in Rust with the ratatui TUI library. Single-folder portable install, no system-wide dependencies, no telemetry.

## What it does

- Installs vanilla Minecraft (any version listed in piston-meta) into a per-instance directory.
- Installs Fabric loader on top of vanilla via the public Fabric meta API.
- Searches and installs mods and modpacks from Modrinth.
- Authenticates Microsoft accounts via the standard OAuth device-code flow and launches Minecraft with the resulting Mojang access token.
- Stores refresh tokens in the OS keyring by default, with a chmod-600 file fallback when no keyring is available.

## What it doesn't do

- No data leaves your machine except the standard requests every launcher makes to Microsoft, Mojang, Fabric, and Modrinth.
- No analytics, no telemetry, no error reporting, no remote configuration.
- No accounts on a HostRig server — there is no HostRig server.

## Status

Personal project, in active development. Source: <https://github.com/Glycine-max/hostrig>

## Contact

Issues and questions: file an issue on the GitHub repository linked above.

- [Privacy policy](privacy.html)
- [Terms of service](terms.html)
