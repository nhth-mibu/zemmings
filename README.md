# Bloomtrek

A colorful 3D puzzle game written in Rust with [Bevy](https://bevyengine.org).
Bloomlings drop from a floating ring and march forward without a care.
Hand out skills so they bridge, dig, climb and glide their way to the glowing gate.

- **3 worlds × 10 levels**: Meadow Isles, Frost Glacier and Ember Peaks
- **8 skills**: Climb, Glide, Burst, Block, Stairs, Bridge, Tunnel, Drill
- **Render resolution up to 4K** (720p, 1080p, 1440p, 2160p or native), independent of window size
- **Graphics processor choice**: automatic, high-performance GPU, power-saving GPU, or CPU software rendering
- **Quality presets** (Low, Medium, High, Ultra) plus custom shadows, anti-aliasing, bloom, scenery detail and particles
- Every level ships with a scripted solution that the test suite plays through, so all 30 are verified solvable

## Download

Grab the latest build for Windows, macOS (universal) or Linux from the **Releases** page.

- **macOS**: the app is not notarized. Right-click `Bloomtrek.app` and choose *Open* the first time,
  or run `xattr -dr com.apple.quarantine Bloomtrek.app`.
- **Linux**: needs Vulkan or OpenGL drivers. For CPU rendering, install Mesa's lavapipe (`mesa-vulkan-drivers`).

## Controls

| Action | Input |
| --- | --- |
| Pick a skill | `1`–`8` or click the skill bar |
| Give a skill | Left-click a bloomling |
| Pan camera | Right/middle drag, `WASD` or arrow keys |
| Zoom / turn | Mouse wheel / `Q` and `E` (`C` recentres) |
| Pause / fast-forward | `Space` or `P` / `F` |
| Release rate | `+` / `-` |
| Restart / menu | `R` / `Esc` |

## Graphics processor

The processor setting is applied when the game starts (there is a *Restart now* button).
*CPU (software rendering)* uses the system's software adapter (WARP on Windows, lavapipe/llvmpipe on Linux).
If it fails to start, the next launch falls back to automatic. Run with `--safe` to force automatic,
or `--processor 0|1|2|3` to choose from the command line.

Settings and progress are saved in your config folder under `bloomtrek/`.

## Build from source

```sh
# Linux needs: libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev pkg-config
cargo run --release
cargo test -p bloomtrek_core   # plays all 30 level solutions
```

## Releases

Push a tag such as `v0.1.0` and the **Release** workflow builds Windows, macOS and Linux packages
and attaches them to a GitHub release.

## License

Code: MIT. Font: Fredoka, SIL Open Font License (see `assets/fonts`).
