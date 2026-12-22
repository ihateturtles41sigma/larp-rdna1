# CLAUDE THEFT AUTO — LARP-RDNA1

> **AMD RDNA 1 (RX 5000 Series / GFX1010) Edition** — Built on top of **[larp-nomesh-patch](https://github.com/cgz12345/larp-nomesh-patch)** with hardware-validated D3D12 mesh-fallback & synchronization diagnostics for **RX 5500 / 5600 / 5700 XT** GPUs.

Runs **[LARP](https://gtahub.st)** on older D3D12 SM 6.6 GPUs that lack **hardware Mesh Shaders**, **`SV_Barycentrics`**, or **hardware Ray Tracing (DXR Tier 1.1)** — specifically tuned and smoke-tested on physical **AMD RDNA 1 (RX 5700 XT)** silicon.

---

## AI-Built Project Notice & Setup Workflow

> **100% AI-Built Declaration**: This repository, the compute Mesh Shader emulation integration, D3D12 synchronization diagnostics, and release packaging were **developed entirely by AI** (human-directed, AI-implemented via Claude & Gemini).

**Need help setting up or debugging a crash?** Feel free to use an AI assistant (Claude, ChatGPT, Gemini, Codex) with your `larp.exe zip-logs` output, or open an **[Issue](https://github.com/ihateturtles41sigma/larp-rdna1/issues)** and attach your logs!

---

## Latest Release — `v0.5.0-rdna1`

- **Download:** Grab **`larp-rdna1-v0.5.0.zip`** from [**Releases**](https://github.com/ihateturtles41sigma/larp-rdna1/releases).

### Pre-release — `v0.5.5-rdna1`

- **Try it early:** Grab **`larp-rdna1-v0.5.5.zip`** from [**Releases**](https://github.com/ihateturtles41sigma/larp-rdna1/releases). Pre-releases may be less stable, so use `v0.5.0` if you hit problems.

---
### Verified RX 5700 XT Preset (~23–25 Native FPS / 46–50 FPS with 2x FG)
Tested on **RX 5700 XT 8 GB** (`v0.4.0-rdna1`) with clean indoor/outdoor lighting and zero crashes (credit: `@3035444613a-cmyk`):

- **Resolution & Upscaler:** `1920x1080` output with **FSR Quality** (`720p` internal render) + **2x Frame Generation** (`FSR` provider in `F10` menu).
- **Stream Budget:** `5500` (for 8 GB cards; use `3500`–`4000` on 6 GB cards like RX 5600 XT).
- **Shadow Mode:** `-ShadowMode far` (skips distant mesh-emulated shadows for a big FPS boost while driving).
- **Shader Warmup:** Leave **Lazy Pipeline Compilation OFF** on first launch and let the full initial pipeline cache finish (~30–40 min once, ~1 min startup after) so driving doesn't stutter.

```powershell
.\Launch-LARP-NoMesh.ps1 -GameExe "C:\Where\Your\GameFolderIs\game_scarlett_master.exe" -Console series-s -StreamBudget 5500 -Resolution 1920x1080 -ShadowMode far -DisplayMode borderless
```


---

## Current Limitations & Realistic Expectations

> **Experimental / Work-in-Progress**: This build is **not yet tested across a full playthrough**. Please report crashes, rendering glitches, or FPS results on the [**Issues**](https://github.com/ihateturtles41sigma/larp-rdna1/issues) tab!

- **Reporting Bugs:** If you hit a crash or device hang (`0x887A0006`), run `larp.exe zip-logs` in PowerShell and drag-and-drop the generated `.zip` into a new GitHub Issue along with your GPU model and AMD Adrenalin driver version.
- **Hardware Performance Ceiling:** Because RDNA 1 lacks hardware Mesh Shaders and DXR Tier 1.1, all mesh shaders run via compute emulation (`cs_6_6` + unpack VS). Expect ~15–25 native FPS on RX 5700 / 5700 XT class cards; leave Frame Generation off initially until your baseline is stable.
---

## Quick Start (No Compiling Required)

1. Grab **`larp-rdna1-v0.5.0.zip`** from the [**Releases**](https://github.com/ihateturtles41sigma/larp-rdna1/releases) page.
2. Unpack the archive into a clean directory (such as `D:\larp-rdna1\`) while keeping `larp.exe` and the `D3D12\` subfolder side by side.
3. Install the **Microsoft Visual C++ 2015–2022 Redistributable (x64)** if your system does not already have it.
4. Launch the executable from PowerShell pointing to your title binary:
   ```powershell
   .\larp.exe run --execute --console series-s "D:\Games\Title\game_scarlett_master.exe"
   ```

### Useful In-Game Shortcuts
- **`F10` / `F1` / `Insert`**: Toggle settings menu
- **`F9`**: Toggle performance overlay
- **`F7`**: Switch camera view

---

## RDNA 1 & Compatibility Defaults

- **Target Hardware:** Built and smoke-tested on **AMD Radeon RX 5700 XT** (`gfx1010`), covering RX 5500 / 5600 / 5700 series cards alongside older non-DXR D3D12 GPUs.
- **Automatic AMD Guards:** Enables `LARP_HEAP_FIRST_LANE=1`, `LARP_COHERENT_VIEWS=1`, `LARP_LOOP_EXIT=1`, `LARP_JOIN_EDGES=1`, and compute mesh-shader emulation (`LARP_MESH_EMULATION`) automatically on Windows RDNA 1 hardware.
- **Diagnostic Flags:** Set `$env:LARP_D3D12_DEBUG='1'` and `$env:LARP_D3D12_DRED='1'` before running `larp.exe` to capture GPU removal breadcrumbs, or run `larp.exe zip-logs` to bundle logs for a bug report.

---

## Building From Source

1. Install the Rust toolchain (`rustup`), Visual Studio C++ x64 build tools, and the Windows SDK (`dxc.exe`).
2. Clone this repository and run Cargo inside `larp\`:
   ```powershell
   cd larp
   cargo build --release
   ```
3. Run the RX 5700 XT hardware mesh-fallback diagnostic test:
   ```powershell
   $env:LARP_D3D12_DEBUG='1'; $env:LARP_D3D12_DRED='1'; $env:LARP_ALLOW_NO_RT='1'
   cargo test -p larp-gpu --lib --features diagnostics host::sync_repro -- --ignored --nocapture --test-threads=1
   ```

---

## License & Credits

Licensed under **GPL-3.0-or-later** (see [`larp/LICENSE`](larp/LICENSE) and `THIRD-PARTY-NOTICES.md`).

- **Upstream Projects:** Built upon [LARP](https://gtahub.st), [larp-nomesh-patch](https://github.com/cgz12345/larp-nomesh-patch), and diagnostic patterns adapted from [VIctory-RDNA1-Hybrid](https://github.com/frojo2211-ctrl/VIctory-RDNA1-Hybrid).
- **Community Contributors:** Includes RDNA 1 shader/barrier fixes, non-DXR ray-query lowering, and compatibility improvements from upstream contributors (`@itszzshotz`, `cicicitroen`, `@1titcharito-ops`, and the LARP community).
