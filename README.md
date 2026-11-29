# Custom Capes (Horizon WASM)

Clean-room **WebAssembly (`mod.wasm`)** port of **Custom Capes 4.1.0** for **Horizon** (`api = "0.2"`, Minecraft Java 26.3), built against [`rdbtCVS/horizon`](https://github.com/rdbtCVS/horizon). Runs completely sandboxed in `mod.wasm` with no native binaries, native mixins, or unsafe native trust prompts.

---

## Features

### 1. Vanilla-Style Custom Capes (with Optional Cloth Physics)
- **Vanilla Physics (Default)**:
  - **Vanilla `10×16×1` Rigid Cape**: Faithful implementation of Minecraft / Horizon's `AvatarBob` (`moveCloak` cloak trail easing, teleport snap protection `> 10` blocks, walk bobbing flap, crouch tilt, swim rotation, fall-flying reduction) with smooth frame `partial` interpolation, exact `0.9375` avatar scaling, un-mirrored UVs, chestplate armor offset, and automatic Elytra suppression.
  - **Optional Modes**: Switch anytime via the Wardrobe GUI or `/capes physics <vanilla|stick|cloth>` to **Classic Stick** (`16`-point spine) or **Cloth `11×17`** (187-vertex Verlet fabric mesh).
- **6 Cape Shapes (`CapeShape`)**: `Classic`, `Tattered`, `Pointed`, `Short`, `Royal` (`1.45×` drape length), and `Tassels` (hem fringe).
- **4 Fabric Materials (`CapeMaterial`)**: `Cloth`, `Silk`, `Leather`, and `Chainmail` — tuning dynamic physics modes (`Stick` / `Cloth`).
- **Environmental & Visual FX**:
  - **Emissive Glow (`_glow`)**: Automatic high-luminance glow extraction or dedicated `<cape>_glow.png` fullbright pass.
  - **Enchanted Glint**: Animated diagonal violet-lavender shimmer pass over active cape quads.
  - **Motion Trail**: World-space translucent ribbon frames emitted during high-speed movement/flight.
  - **Wear & Tear**: Deterministic procedural edge notches (`0..100%`).
  - **Weather & Biome Reactivity**: Rain/water saturation (`CapeWet` darkening + animated falling water beads), Nether/fire updrafts, End low-gravity float, vanilla-sound cape rustling (`CapeSounds`), and 9 ambient particle trails (`souls, embers, soul_fire, snow, sparkles, hearts, notes, magic, glow`).
  - **Vanilla Elytra Handling & Optional Overlay**: Wearing an Elytra cleanly hides the custom cape so Horizon's vanilla Elytra renders with zero clutter (`custom_elytra_wings` defaults to `false`). Enabling `Elytra Overlay` draws vanilla-proportioned curved cape-textured wings (`texOffs(22, 0)`) driven by vanilla `ElytraAnimation`.
- **Custom Textures & Animations**:
  - Supports static **`.png`** and multi-frame animated **`.gif`** capes, plus state-specific overrides (`_sneak`, `_sprint`, `_glide`, `_swim`, `_hurt`).
  - **Hybrid WASM Texture Pipeline** (compatible with Horizon `f1bb66f` and newer `0.2` builds): built-in clean-room capes & glow masks register into `TextureAtlas::Gui` via `Hooks::register_runtime_sprites`, while custom local `.png`/`.gif` and dynamic state textures patch live into `horizon/modimage` (`ClientHost::mod_image`).

### 2. Seven Bundled WASM Utilities
1. **Smooth Zoom**: Hold `C` (rebindable) to zoom (`1.5×..50×`, default `4.0×`), adjust factor on mouse wheel scroll, smooth in log-exponential space, and scale camera turn sensitivity proportionally (`1 / zoom`).
2. **Custom Crosshair**: 8 HUD styles (`Cross`, `Dot`, `Circle`, `T`, `X`, `Square`, `Arrow`, `Diamond`) with configurable size, gap, thickness, center dot, outline, and ARGB color.
3. **Waypoints**: Up to 500 saved waypoints, automatic Death waypoints, Overworld ↔ Nether `8×` coordinate conversion, 3D beacon columns + spinning diamond rings, projected HUD waypoint labels, top compass bar, and off-screen edge indicators.
4. **Custom Block Outline & Ore Highlights**: Configurable wireframe thickness/color, translucent block face fill, and automatic 11-tier ore detection (`coal, iron, copper, gold, redstone, lapis, diamond, emerald, quartz, ancient_debris, other`).
5. **Low Fire Overlay**: Lowers and optionally recolors/swaps (`Vanilla`, `Soul Fire`, `Custom Tint`) the first-person burning overlay using `(100 - height) * 0.005`.
6. **Photo Mode & Camera Tilt**: Press `P` (rebindable) for a detached orbit/free camera (`≤ 8.0` blocks radius), `[` / `]` camera roll tilt (`-30°..+30°`), scroll zoom (`1×..4×`), HUD hiding, rule-of-thirds grid, and color filter overlays.
7. **Nametag Badge**: Decorates player nametags with a customizable badge prefix when wearing a cape.

---

## Vanilla Cape Note (Horizon `f1bb66f`)
Horizon Nightly `f1bb66f353cf67f2aa4665293fc75c8d91186fc7` does not expose a WASM API to replace vanilla `Mob::cape` directly or hide the standalone vanilla `CapeLayer` (per-part `"cape"` hiding via `render_player_pre` was introduced later in Horizon PR `#19989`).

- If your Minecraft account currently has an official vanilla cape equipped and you do not want both capes drawn at once, set **Options → Skin Customization → Cape: OFF**.
- Chest armor offset and Elytra wing suppression are automatically matched on the mod's cape layer.

---

## Installing Custom `.png` / `.gif` Capes
Place your cape textures in the game data directory:
```text
<game_dir>/horizon-mod-data/custom_capes_hzn/capes/
```
Optional companion filenames alongside `<name>.png` / `<name>.gif`:
- `<name>_sneak.png` / `.gif`
- `<name>_sprint.png` / `.gif`
- `<name>_glide.png` / `.gif`
- `<name>_swim.png` / `.gif`
- `<name>_hurt.png` / `.gif`
- `<name>_glow.png` (emissive fullbright mask)

---

## Controls, Wardrobe UI & Commands
- **Open Wardrobe & Settings**: Press **`K`**, click the **Capes** quick button in the Pause/Title menu, or run `/capes`.
- **Keybindings** (*Options → Controls → Custom Capes*): `K` (Wardrobe), `C` (Zoom), `P` (Photo Mode), `B` (Quick Waypoint).
- **Mod Options** (*Options → Mods → Custom Capes*): Exposes core toggles, shapes, materials, zoom, crosshair, outlines, fire height, and badge settings.

### Client Commands
- `/capes` — Open the Wardrobe GUI
- `/capes list` — List available capes
- `/capes equip <id>` — Equip a cape
- `/capes physics <vanilla|stick|cloth>` — Switch cape physics mode (`vanilla` is default)
- `/capes shape <classic|tattered|pointed|short|royal|tassels>` — Switch cape silhouette
- `/capes material <cloth|silk|leather|chainmail>` — Switch fabric physics material
- `/capes player <player> <cape_id|clear>` — Assign a local cape override to another player
- `/capes reload` — Rescan `horizon-mod-data/custom_capes_hzn/capes/`
- `/capes photo` — Toggle Photo Mode
- `/capes zoom <1.5..50>` — Set default zoom factor
- `/wp <list|add <name>|remove <name>|toggle|clear>` — Manage waypoints

---

## Installation
1. Download `custom_capes_hzn.hmod` from **GitHub Actions** artifacts (or build via CI).
2. Copy `custom_capes_hzn.hmod` into `<game_dir>/horizon-mods/`.
3. Enable `mod.custom_capes_hzn:true` in `horizon-mods.txt`.

---

## GitHub Actions Build (CI)
[`build-wasm.yml`](.github/workflows/build-wasm.yml) builds the WASM mod cleanly on Ubuntu CI without requiring local Rust compilation:
1. Checks out `https://github.com/rdbtCVS/horizon` at pinned revision `f1bb66f353cf67f2aa4665293fc75c8d91186fc7` (compatible with Horizon `f1bb66f` and forward-compatible with newer `0.2` builds).
2. Installs the pinned Rust toolchain (`1.99.1`) with `rust-src` and `wasm32-unknown-unknown`.
3. Runs `cargo test --lib` (`21` unit tests).
4. Builds `cargo-horizon-mod`, stages the mod crate inside the Horizon tree, packages `custom_capes_hzn.hmod` via `cargo horizon-mod build --wasm`, validates it with `cargo horizon-mod check --json`, and uploads the `.hmod` artifact.

---

## License & Clean-Room Notice
All Rust source code and bundled assets (`icon.png`, 6 built-in procedural capes, `en_us`/`vi_vn` localizations) are 100% original clean-room implementations licensed under the **MIT License** ([LICENSE](LICENSE)). No copyrighted textures, binary assets, or decompiled code are redistributed.
