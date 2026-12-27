# Seedspace

[한국어](README.md) | **English**

Seed-driven reverb and delay by EON Audio, as a VST3 and CLAP plugin and a standalone app. A seed from
0 to 9999 draws the hidden structure of a space: how long its eight echo paths are, where they sit
in the stereo field, how fast each one darkens, and which pitch each one can shift to. The knobs then
set the size, decay, density and motion of that space. The same seed always draws the same space.

<p align="center"><img src="docs/seedspace-ui.png" width="860" alt="Seedspace editor: the seed and its space map on the left, large Size, Decay and Mix knobs, and the Space, Random, Sound and Output knobs"></p>

*The screenshot is rendered by the plugin's own UI code, with seed 2961 and Prism at 70 %.*

## Download

**[Get the latest release](https://github.com/EEF-SOWA/seedspace/releases/latest)**

- **macOS** (Apple silicon): `Seedspace-macOS.zip` (VST3, CLAP, standalone app). Copy `.vst3` to `~/Library/Audio/Plug-Ins/VST3/`, `.clap` to `~/Library/Audio/Plug-Ins/CLAP/` and `.app` to `/Applications/`.
- **Windows x64**: `Seedspace-Windows-x64.zip`. Copy `.vst3` to `C:\Program Files\Common Files\VST3\` and `.clap` to `C:\Program Files\Common Files\CLAP\`; the `.exe` runs without installing. Not yet tested in a Windows host.

The macOS builds are ad-hoc signed and not notarized, so macOS may block them at first. `INSTALL.txt` in the ZIP has the fix and all install paths.

- **Echo to reverb on one knob**: Diffuse at 0 % gives eight independent echoes, at 100 % a dense tail.
- **Space map**: each spoke is one echo path. Length is its delay time, angle its pan, color its
  damping (yellow lasts longer, blue dies sooner). A ring marks a path that Prism is shifting.
- **Dice with limits**: every knob has its own dice range and lock, so a roll stays inside the part
  you want to explore.
- **Eleven presets**, from Small Room to Shimmer Cathedral. A preset never changes Out.

## Signal flow

```text
in ──┬────────────────────────────────────────────────────────────── dry ──┐
     └─ 3-step diffuser ─► 8 delay lines ─► Tone / Low Cut ─► Prism ─┬─ wet ┴─ Mix ─ Out ─► out
                             ▲                                       │
                             └── limiter ◄ Shimmer ◄ mixing matrix ◄─┴─► Tune resonators ─► wet
```

The engine is the framework-free crate in [`dsp/`](dsp/src/lib.rs), a feedback delay network:

- **Lines**: eight fractional delay lines read with 4-point Hermite interpolation. Geometry moves their
  lengths from musical fractions of Size (1, 3/4, 2/3, 1/2 …) to lengths drawn from the seed.
- **Matrix**: a rotation that keeps energy at every angle. Diffuse turns it from no mixing to a full
  Hadamard mix, and fades the three-step input diffuser in with it.
- **Decay**: each line's feedback gain is computed from its length, so Decay is the T60. Material makes
  some lines last longer and stay brighter than others.
- **Pitch**: Prism shifts single lines by an octave up or down, a fifth, a fourth, an octave and a
  fifth, or plays them backward. Shimmer lifts two of the eight matrix outputs an octave on every pass.
- **Tune**: six comb resonators on notes of the minor pentatonic scale of Key, picked by the seed.
- **Level**: input makeup keeps a sustained sound at a similar level across Decay settings, and a soft
  limiter in the loop and on the wet output is transparent below half of full scale.

A seed or key change fades the wet signal out and back in (25 ms each way), so it does not click.
Buffers are allocated once, when the host starts the plugin. The plugin reports no latency.

## Controls

| Control | Range | Default | Function |
|---|---|---|---|
| Size | 10–2000 ms | 120 ms | Length of the longest echo path |
| Decay | 0.1–30 s | 3 s | Time for the tail to fall by 60 dB |
| Mix | 0–100 % | 30 % | Dry to wet at equal power |
| Sync | Off / On | Off | Size follows the host tempo (120 BPM if the host sends none), limited to 10–2000 ms |
| Division | 1/2, 1/4, 1/8, 1/16; 1/4 and 1/8 also dotted and triplet | 1/8 | Note length used by Sync |
| **Space** | | | |
| Diffuse | 0–100 % | 85 % | Separate echoes to dense reverb |
| Tone | 500 Hz–20 kHz | 8 kHz | High damping inside the loop |
| Low Cut | 20–1000 Hz | 80 Hz | Low damping inside the loop |
| Width | 0–100 % | 100 % | Wet signal from mono to full stereo |
| **Random** | | | |
| Seed | 0–9999 | 1234 | The space itself |
| Geometry | 0–100 % | 60 % | Path lengths from musical fractions to the seed's own |
| Material | 0–100 % | 30 % | How much decay and brightness differ between paths |
| Motion | 0–100 % | 15 % | Slow random drift of the path lengths |
| Scatter | 0–100 % | 0 % | Paths jump to random shorter lengths |
| **Sound** | | | |
| Prism | 0–100 % | 0 % | Brings in the pitch-shifted and reversed paths one by one |
| Shimmer | 0–100 % | 0 % | Octave-up feedback |
| Tune | 0–100 % | 0 % | Resonates the tail on notes of Key |
| Key | C–B | C | Root of the minor pentatonic scale used by Tune |
| Bloom | 0–100 % | 0 % | Ducks the wet while you play and lets it swell after |
| **Output** | | | |
| Out | −24 to +12 dB | 0 dB | Output gain |
| Freeze | Off / On | Off | Holds the tail without loss and shuts new input out |

- **Mouse**: drag a knob up or down, hold Shift for ten times finer steps, scroll over it, or
  double-click to reset it.
- **Keyboard**: Tab moves between controls. On a knob or a dice handle the arrow keys step by 1 %, or
  0.1 % with Shift; Key steps by one note. Space or Enter presses a button or a lock. Some hosts keep these keys for themselves.
- **Dice**: rolls the seed and every unlocked knob inside its amber range. Drag the two handles around a
  knob to set the range. Mix, Out and Key start locked. Freeze, Sync and Division never roll.

## Formats and requirements

| Format | Status |
|---|---|
| VST3, CLAP | macOS, Windows x64 (untested in a host) |
| Standalone | macOS and Windows x64, for testing |
| AU, AAX | Not provided |

Stereo and mono tracks are supported. Building from source needs
a stable Rust toolchain; `scripts/make-pkg.sh` also needs the Xcode Command Line Tools.

## Build and install

```sh
cargo xtask bundle seedspace --release
```

This writes `Seedspace.vst3`, `Seedspace.clap` and the standalone app to `target/bundled/`. To install
the plugins for the current macOS user:

```sh
cp -R target/bundled/Seedspace.vst3 ~/Library/Audio/Plug-Ins/VST3/
cp -R target/bundled/Seedspace.clap ~/Library/Audio/Plug-Ins/CLAP/
```

Or build an installer for all users, `dist/Seedspace-<version>.pkg`:

```sh
bash scripts/make-pkg.sh
```

It installs into `/Library/Audio/Plug-Ins/VST3` and `/Library/Audio/Plug-Ins/CLAP`, and puts the license
in `/Library/Audio/Plug-Ins/Seedspace`.

## Test and validate

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
UPDATE_SCREENSHOT=1 cargo test --lib snapshot   # rewrites docs/seedspace-ui.png

pluginval --strictness-level 10 --validate target/bundled/Seedspace.vst3
clap-validator validate --only-failed target/bundled/Seedspace.clap
```

On Linux the tests also need the X11, XCB, OpenGL, ALSA and JACK development packages.

| Check | Where | Result |
|---|---|---|
| DSP & editor tests (`cargo test --workspace`) | macOS arm64 & Linux x86_64 | Pass (60 passed, 0 failed) |
| Clippy (`cargo clippy --workspace --all-targets`) | macOS arm64 & Linux x86_64 | No warnings in this code; the pinned nih-plug VST3 macro gives a future-compatibility warning |
| Release bundle (`VST3`, `CLAP`, standalone) | macOS arm64 & Linux x86_64 | Builds |
| `pluginval --strictness-level 10` (VST3) | macOS arm64 | Pass |
| `clap-validator` (CLAP) | macOS arm64 | 30 passed, 4 failed, 10 skipped (all 4 failures are known CLAP state bugs in upstream `nih-plug` rev `de421011`) |
| Loading, automation, state recall and keyboard focus in a DAW | macOS | Pending |
| Listening test | macOS | Pending |

## Known limitations

- The installer is arm64 only, ad-hoc signed and not notarized. macOS Gatekeeper may block it,
  especially on another Mac.
- CI on push builds macOS only; Windows is built only by the release workflow. Linux builds are used
  for testing, and the Windows build has not been tried in a host.
- The editor has a fixed size of 860 × 520.
- Tune knows only the minor pentatonic scale.
- The dice handles and knob locks are smaller than the other controls. Both also work from the keyboard.
- With Diffuse near 0 % and a long Decay, a steady tone can resonate strongly. The soft limiter caps
  the wet signal at full scale.

## License

Seedspace is free software: you can redistribute it and/or modify it under the terms of the GNU General
Public License as published by the Free Software Foundation, either version 3 of the License, or (at your
option) any later version.

It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied
warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full text.

The plugin framework is [nih-plug](https://github.com/robbert-vdh/nih-plug); its VST3 bindings are
GPL-3.0. The embedded Noto Sans typeface is under the SIL Open Font License 1.1, see
[assets/fonts/LICENSE](assets/fonts/LICENSE).
