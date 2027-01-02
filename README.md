<p align="center">
  <img src=".github/assets/banner.png" alt="eqlim: make Windows sound better">
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-6d4aff?style=flat-square"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-111111?style=flat-square">
  <img alt="Version 0.1.0" src="https://img.shields.io/badge/version-0.1.0-111111?style=flat-square">
  <img alt="Price: free" src="https://img.shields.io/badge/price-free-6d4aff?style=flat-square">
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="#install"><b>Install</b></a> ·
  <a href="#usage"><b>Usage</b></a> ·
  <a href="#troubleshooting"><b>Troubleshooting</b></a>
</p>

A free, portable, open-source system-wide equalizer and limiter-compressor for Windows. Everything you hear goes through it: music, games, videos.

## Showcase

| Light | Pink |
|:---:|:---:|
| <img src=".github/assets/light.png" alt="eqlim, light theme"> | <img src=".github/assets/pink.png" alt="eqlim, pink theme"> |
| **Ocean** | **Dark** |
| <img src=".github/assets/ocean.png" alt="eqlim, ocean theme"> | <img src=".github/assets/dark.png" alt="eqlim, dark theme"> |
| **Black** | **White** |
| <img src=".github/assets/black.png" alt="eqlim, black theme"> | <img src=".github/assets/white.png" alt="eqlim, white theme"> |
| **Neon** | **Amber** |
| <img src=".github/assets/neon.png" alt="eqlim, neon theme"> | <img src=".github/assets/amber.png" alt="eqlim, amber theme"> |

## Contents

- [Showcase](#showcase)
- [Features](#features)
- [Install](#install)
- [Usage](#usage)
- [Troubleshooting](#troubleshooting)
- [License](#license)

## Features

- Parametric EQ with up to 20 bands: peak, low shelf, high shelf
- Limiter-compressor with threshold, ceiling, release (manual or auto) and a gain reduction meter
- Live spectrum analyzer
- Volume slider and mute, synced with the Windows volume
- Output device selection
- Eight color themes
- Runs in the system tray, optional start with Windows

## Install

Windows 10 or 11, 64-bit.

1. Download `eqlim.exe` from the **Releases** page of this repository and run it. It is portable: there is nothing to install for eqlim itself.
2. If VB-CABLE is missing, click **Install VB-Cable**, confirm the administrator prompt and click **Install Driver**.
3. **Restart your PC** and open eqlim again.

eqlim asks once whether to start with Windows. You can change that any time with **Start with Windows** in the tray menu.

After installing VB-CABLE, check that Windows did not change your default microphone to `CABLE Output`.

### About VB-CABLE

eqlim uses [VB-CABLE](https://www.vb-cable.com), a virtual audio driver by VB-Audio. The official package is included unmodified. VB-CABLE is donationware and all participations are welcome. It is a separate product and is not covered by the eqlim license. Organizations may need to buy [VB-Audio licenses](https://vb-audio.com/Services/licensing.htm).

To remove it, download the package from the VB-Audio website, run `VBCABLE_Setup_x64.exe` as administrator, click **Remove Driver** and restart your PC.

## Usage

| Action | How |
|---|---|
| Move a band | Drag the point |
| Change width (Q) | Mouse wheel over the point |
| Reset a band's gain | Double-click, or right-click → Reset band |
| Change type or delete | Right-click the point |
| Add a band | Right-click an empty spot |
| Restore the default 10 bands | Reset EQ |

Closing the window keeps eqlim running in the tray. To exit, right-click the tray icon → **Quit**. Your previous output device is restored.

## Troubleshooting

**No sound after a crash or a forced shutdown.** Start eqlim and then quit it from the tray. You can also pick your speakers manually in Windows Sound settings.

**Windows SmartScreen warning.** The app is not code-signed. Click **More info** → **Run anyway**.

**Surround devices.** Processing and output are stereo only.

## License

Copyright © 2026 1raketa

Licensed under the [GNU General Public License v3.0](LICENSE). The software comes with no warranty.
