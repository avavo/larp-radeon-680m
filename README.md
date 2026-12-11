# LARP Radeon 680M

A Radeon 680M-focused build of [larp](https://github.com/larpcity/larp), with AMD compatibility fixes, shader workarounds and settings aimed at systems where the integrated GPU shares system memory with the CPU.

This repository contains the runtime and its source code. It does not contain game files, game assets or copyrighted title data. You must provide your own files. This project is not affiliated with or endorsed by any game developer or publisher.

[Download the latest release](https://github.com/avavo/larp-radeon-680m/releases/latest) · [Radeon 680M setup guide](docs/radeon-680m.md) · [Report a problem](https://github.com/avavo/larp-radeon-680m/issues)

## Why this fork exists

The Radeon 680M is an integrated RDNA 2 GPU. It uses system memory instead of a large dedicated VRAM pool, so the best settings are different from those used on a desktop RX 6800 or RX 7900.

This fork keeps the AMD-specific work already present in larp-amd and combines it with selected runtime fixes from [larpcity/larp](https://github.com/larpcity/larp). The integration branch preserves the AMD shader, Wave32/Wave64, descriptor heap, BVH, FSR and frame-generation changes.

## Quick start

1. Download a release and unpack it into a new folder.
2. Open `launcher.cmd`.
3. On the **Start** tab, select the folder containing your own game files.
4. Choose the Series S profile as the starting point.
5. Start with 720p or 900p output, FSR enabled and a 30 or 40 FPS cap.
6. Keep **Streamed resource budget** at the manual 2000 MB Radeon 680M starting point in **Problems** or under **LARP stream budget (MB)** in F10; choose Automatic only if you explicitly want the game's limit. F10 changes apply on the next start.
7. Raise resolution or texture detail only after the first area runs without memory pressure.

The first launch compiles shaders for the GPU and can take several minutes. Later launches reuse the shader and pipeline caches.

Press **F10** in-game for graphics settings. The clearly named **LARP stream budget (MB)** entry is on the Picture page and takes effect on the next start. Press **F9** for the performance and memory overlay. The launcher's **Graphics** tab mirrors the in-game graphics settings, and **Problems** exposes the same budget; 2000 MB is the manual starting point for the 680M, and limits that are too low can make textures reload repeatedly.

## Starting profile for Radeon 680M

Use these values as a baseline. The right setting depends on the amount of system RAM, the laptop's power mode and the memory reserved by the firmware for the iGPU.

| Setting | Starting value |
|---|---|
| Console profile | Series S |
| Resolution | 1280×720 or 1600×900 |
| Upscaler | FSR Quality at 900p; Balanced at 720p if needed |
| Frame rate | 30 FPS first; try 40 FPS on a fast dual-channel system |
| Texture detail | Default, then `-1` if the system starts paging |
| Stream budget | `1500`–`2500` MB, depending on system RAM |
| Frame generation | Off while diagnosing performance; enable it after the base frame rate is stable |

Dual-channel memory and a current AMD driver matter on the 680M. Close browsers and overlays while testing. A page file managed by Windows prevents memory-allocation failures during shader compilation.

## Common problems

| Symptom | First step |
|---|---|
| Stutter while entering a new area | Use 720p, lower texture detail by one level and set `stream_budget = 1500` or `2000`. |
| Memory allocation failure | Leave the Windows page file enabled and close memory-heavy applications. |
| Black or unstable frame generation | Disable frame generation, confirm the base image is stable, then test FSR frame generation again. |
| Device removed during shader compilation | Update the AMD driver, keep the AMD shader workarounds enabled and rebuild the shader cache. |
| Image is too soft | Move from 720p Balanced to 900p Quality before increasing texture detail. |

For a bug report, use **Zip logs for a report** in the launcher. Include the Radeon driver version, processor model, installed RAM, memory-channel configuration and the selected console profile.

## Building from source

Builds require Windows 10/11 x64, the Rust toolchain selected by `rust-toolchain.toml`, Visual Studio 2022 C++ build tools, the Windows SDK and `dxc.exe`.

```powershell
cargo build --release -p larp
```

Copy `target\release\larp.exe` into a release package's `bin\` folder. The available environment variables are listed in [docs/environment-variables.md](docs/environment-variables.md).

## Project documentation

- [Radeon 680M setup guide](docs/radeon-680m.md)
- [Environment variables](docs/environment-variables.md)
- [Controls and input](docs/controls-and-input.md)
- [FAQ](docs/faq.md)
- [Troubleshooting and crash reports](docs/troubleshooting-and-crashes.md)

## Credits and license

This fork builds on [larp](https://github.com/larpcity/larp), the [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp) fork, [VIctory](https://github.com/Marvisak/VIctory), [Darner](https://github.com/tyr0nsur/Darner), MrEikka/jaxe and the contributors whose work is included in larp-amd.

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
