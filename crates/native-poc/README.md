# native-poc

Proof of concept for the native shell: `winit` window + `wgpu` renderer showing a full Titan armor set (helmet, arms, chest, legs, class item) dyed by a shader, decoded by `viewer` and `tgx`.

What it reuses: `viewer::Cdn::server` (bundle download), `viewer::load` / `tgx` decode (geometry, plates, dyes), `tgx::resolve_dyes` for the six dye layers, the catalog API. What it replaces: the three-d/WebGL2 renderer, with a WGSL port of the web gear main material: composed plates, dye slot map, detail textures, normal mapping, metallic-roughness lighting, emissive glow.

```sh
cargo run -p native-poc                  # window: starts minimized, never takes focus; drag orbits, wheel zooms, R resets, Space toggles auto-rotate, Esc quits
cargo run -p native-poc -- --windowed    # same, but visible and focused from the start
cargo run -p native-poc -- --class hunter --shader 3554810766
cargo run -p native-poc -- --snapshot out.png --width 900 --height 1100   # headless render, no window
cargo run -p native-poc -- --snapshot out.png --time 1.5                  # dye animation at 1.5 s
cargo run -p native-poc -- --item legs=1421732653 --item arms=1734844651  # a cross-armor part and its partner
cargo run -p native-poc -- --snapshot out.png --no-iridescence            # iridescent dyes as plain ones
cargo run -p native-poc -- --snapshot out.png --no-studio                 # no probe, floor or backdrop: the old frame
cargo run -p native-poc -- --clip emote_victory_wave --time 1.0           # play a clip at 1.0 s (bind pose without --clip)
cargo run -p native-poc -- --debug-batches out/                          # one frame per batch + the audit table
```

Defaults: Titan AION Adapter set from the live catalog, shader "3 Connections" (`3554810766`); `--shader 0` drops the shader. The POC renders the opaque plates, the decals, the transparent glows and hologram sheets, and the plate-less parts (gloves, collar), in bind pose without skinning. The cross-item rules, the animated dye programs and the iridescence lookup come from `game-assets`; `GAPS.md` lists what the web renderer still does that this does not.

With `--no-studio` the frame is exactly the previous look (same shader branch, same lights); the studio adds the probe (ambient and reflections), the key light's shadow on the floor, the floor disc and the backdrop vignette around it.

The window starts minimized and inactive so it never covers a running game, and a minimized or occluded window draws nothing (0 % CPU and GPU, title `0 fps`); restoring it resumes, with auto-rotation only if it was on. `--windowed` starts it visible and focused instead.

On NixOS, a bare shell may not expose the Vulkan loader and windowing libraries; run with them on `LD_LIBRARY_PATH`:

```sh
PATHS=$(nix build --no-link --print-out-paths nixpkgs#vulkan-loader nixpkgs#wayland nixpkgs#libxkbcommon)
LD_LIBRARY_PATH="$(for p in $PATHS; do printf '%s/lib:' "$p"; done)/run/opengl-driver/lib" cargo run -p native-poc
```

Software Vulkan (no GPU): `VK_DRIVER_FILES=/run/opengl-driver/share/vulkan/icd.d/lvp_icd.x86_64.json`.

## Design tokens and the editor's layout

`build.rs` reads the web app's own design system and generates
`OUT_DIR/tokens.rs`: the `:root { --pv-* }` custom properties of
`crates/glubus-ui/style/base.css` (colours as `gpui::Rgba`, lengths and type
sizes as `f32`, font stacks as `&'static str`, `color-mix()` resolved
against the tokens), the values the editor's component sheets spell out
(`crates/glubus-ui/src/{layout,cards,navigation,actions}/…`), the column
widths of `crates/pages/src/editor/mod.rs` and the picker's `inset_top`. A
token the shell uses but the sheets lack fails the build; `cargo test -p
native-poc` re-reads the sheets and fails on any drifted value. `src/ui.rs`
has no colour, radius, length or type-size literal.

The layout is `EditorLayout`'s: the site header (57 px) over three columns
that meet at 16 px gaps with 14/20/18 page padding, or the phone layout
under 760 px (the stage at 55 % of the screen, the tab row, one column).

| width | armor | stage | outfit |
|---|---|---|---|
| 1600 x 1000 | 300 | 928 | 300 |
| 1000 x 1000 | 300 | 328 | 300 |
| 1000, armor column folded | 98 | 530 | 300 |
| 390 x 844 | phone: stage 65..529, tabs 537..573, panel 581..836 (full width 8..382) |

The web sets widths in its CSS and props; the native build reads the same
sources, so the numbers above are the web's. Deltas are in `GAPS.md`.

## The local asset store

Every download the native build makes (catalog pages, `/api/items`, the
`/cdn` bundles, the skeleton and clips, the item icons) goes through a
content-addressed store on disk: `%LOCALAPPDATA%/dfl/native` by default,
`--data-dir DIR` to choose another. Files are written to a temp file and
renamed, keyed by a 128-bit hash of their URL, and read from disk before the
network. The web is untouched (`viewer::Cdn` only consults a store the
native binary hands it).

```sh
native-poc --snapshot out.png --weapon --clip emote_victory_wave   # fills the store
native-poc --offline --snapshot out.png --weapon --clip emote_victory_wave  # no network
native-poc --store-stats                                            # files, bytes
native-poc --ui --windowed --offline --ui-size 1600x1000            # the shell, offline
```

`--offline` turns every miss into an error, so a cached outfit loads with no
network. The proof used in the report:

| run | armor load | weapon load | wall |
|---|---|---|---|
| cold store, online | 2.34 s | 1.27 s | 4315 ms |
| same outfit, `--offline` | 0.06 s | 0.02 s | 754 ms |

31 files, 7 766 199 bytes (7.4 MiB) after the online shell; the offline
render is byte-identical to the online one.

## Settings (invented: the web has no settings page)

`Account` in the header opens `src/settings.rs`'s panel, in the site's
language and tokens:

- **Catalog** — the local snapshot's version and its own counts (armor,
  ornaments, shaders, entries), the remote `/api/manifest` version once
  `Check for updates` returns (with its counts, labelled `Remote`), online
  or offline, the last check's clock and line, and `Check for updates on
  launch` (written to `<data-dir>/settings.json`).
- **Local data** — the files path, files and bytes total, a per-category
  breakdown (Catalog, Icons, Gear, Meshes, Textures, Bundles, Skeleton &
  clips, Other), `Download all` (walks the snapshot's shader/armor/ornament
  hashes, fetches `/api/items/{hash}` then the item's `/cdn` bundles through
  `Net`, content-addressed: an item the store has is skipped), live
  queued/done/skipped/bytes/current progress with `Cancel`, `Clear cache`
  (confirmation; deletes `<data-dir>/files/**` and the URL index only) and
  `Reset to defaults`. The download runs on its own thread; the panel reads
  it at 10 Hz, so the stage keeps answering drags.
- **About** — package version, target, the GPU adapter/backend, and
  `d2fl.prism.am`.

Words invented for this surface (the web has none): Settings, Catalog,
Local data, About, Counts, Local, Remote, State, Last check, Check for
updates, Check for updates on launch, Download all, Skipped, Clear cache,
Delete files / Keep files, Reset to defaults, Store, Files, Offline/Online,
Owned: not checked, working/done/cancelled/failed.

## Feature parity today (editor)

| Feature | Web | Native | Gap |
|---|---|---|---|
| Armor slots, ornaments, shaders | yes | yes | — |
| Random look | yes | yes (seeded and fresh) | — |
| Class switch, class snapshot | yes | yes; snapshots are per class | — |
| Picker tabs | Armor / Ornament / Shader / Weapon | same words (`Kind::label`) | — |
| Shader color filter | swatches, up to two, AND | yes; families from the API `colors`, or derived from `DyePalette` when absent, cached in `snapshot.json` | server deploy of `colors` |
| In-game effect filter | yes | yes | — |
| Sort | SortControl: order name + reverse | Name / Rarity / Source + A→Z/Z→A | camera/owned orders not offered |
| Pose tab | presets, joint sliders/drag, all 72 emotes/dances with glyphs | presets pose the stage; all animations play/pause via clips; tiles draw the web's generated stick figures; joint handles on the stage turn a joint by dragging | — |
| Pose joint dragging | `.joint` markers, 44 px touch target, drag turns a joint | 14 px handles on the stage, 44 px hit area, a drag turns only that joint and keeps the orbit away from handles; presets reset the angles | joint list/sliders in the side panel (stage drag is the native control) |
| Share | Web Share sheet, copy link, X/Reddit/Bluesky | copy link + X/Reddit/Bluesky + `Wear in game` opening the look page | no native share sheet |
| Item details | kind line, palette, source, owned | kind/slot, season, source, `Owned: not checked` | owned needs sign-in |
| Pager | page p of N, Load more at the end | `page p of N` only when known; Load more shows only when the last page was full and the catalog did not say it was the last (a snapshot is complete and never offers it) | — |
| Save / account | Bungie sign-in, save, gallery | Save is disabled; its reason is in the details/hover line. Design: loopback OAuth + session bearer (no schema change, ~90–120 server lines, ~120–180 native lines, needs one run with real Bungie credentials) | not funded |
| Hover cards | preview card on a tile | floating card beside the cursor (icon, name, kind/slot, season, source, palette, owned), clamped inside the window, closed on leave/Escape, never under the click | — |
| Gallery, changelog pages | yes | not built | out of the editor scope |

## Performance (release, 1600×1000 / 900×1000)

A drag renders the stage at half resolution and the release refines it at
full; `StageView` is cached per size (three warm sizes). Per frame the shell
no longer allocates the BGRA copy (the RGBA readback is swizzled in place)
and a static pose's matrices are computed once, not every frame; the camera
image is an `Arc` clone while nothing is owed.

| window | stage | drag p50 | drag p95 | release refine | click-to-image (cold) |
|---|---|---|---|---|---|
| 1600×1000 | 928×1000 (drag 464×500) | 0.56 ms | 0.67 ms | 1.58 ms | 450 ms |
| 900×1000 | 228×1000 (drag 114×500) | 0.38 ms | 0.44 ms | 0.63 ms | 416 ms |

Idle with nothing owed: 0 stage updates (redraw counter unchanged), GPU
engine `0.00 %`; the GPUI process itself measured 0.9 % of one core hidden
and 2.2 % visible (its event loop, not the renderer). `--ui-perf` reproduces
the table.

## Running it

Headless (the default output is a few lines; `--verbose` restores the detail):

```sh
cargo run -p native-poc --release -- --snapshot out.png [--width 900 --height 1100]
```

Window (`--windowed` shows it; without it the window is created hidden,
minimized and inactive):

```sh
cargo run -p native-poc --release -- --windowed --weapon --clip emote_victory_wave
```

| flag | what it does |
|---|---|
| `--class titan\|hunter\|warlock` | the armour set (default titan) |
| `--shader HASH` | the shader (default 3 Connections, `3554810766`; `0` for none) |
| `--item SLOT=HASH` | one slot's item, repeatable |
| `--weapon [HASH]` | a weapon in the right hand (default Ammit AR2, `2119346509`) |
| `--clip NAME`, `--time S` | a clip from the CDN and where in it to stand |
| `--snapshot PATH`, `--width`, `--height` | one frame to a PNG, no window |
| `--no-studio`, `--no-iridescence` | the studio rig, the iridescent dyes |
| `--no-self-shadow`, `--no-ssao` | the two effects (both on by default) |
| `--no-game-shaders` | the parts a game program exists for keep the gear material |
| `--verbose` | the diagnostic lines (`--debug-batches`, `--debug-ids` and `--effects` are verbose too) |
| `--effects` | the game effect inventory of the loaded items, then stop |
| `--debug-batches DIR`, `--debug-ids DIR` | one frame per batch, and the flat batch id maps |
| `--export-glb PATH` | one glTF mesh per batch: meters, Y up, bind pose (posed at `--time` with `--clip`), plate PNG embedded, dye colour as `baseColorFactor` |
| `--bridge-bench WxH:N` | the GPUI bridge's readback cost over N interaction frames |
| `--ui` | the GPUI shell; the only path that opens a shell window |
| `--ui-size WxH` | the shell window's logical size (default 1600×1000) |
| `--ui-fold` | start the phone layouts folded |
| `--ui-settings`, `--ui-download` | open Settings / start Download all (capture harness) |
| `--ui-picker`, `--ui-filters`, `--ui-pose` | open the helmet shader picker / its filter menu / the Pose tab (captures) |
| `--ui-perf` | the drag/refine/click-to-image table above, no window |
| `--ui-selftest` | the headless panel selftest (38 checks), no window |
| `--refresh-catalog` | refresh `<data-dir>/catalog.json` and print the version gate |
| `--offline`, `--data-dir DIR`, `--store-stats` | the local store: no network, its directory, and what it holds per category |
| `--gpui-probe` | open a hidden GPUI window and quit (platform probe) |
| `--gpui-probe` | a hidden GPUI window, opened and closed: the crate's own probe |
| `--ui` | the GPUI shell over the panel (hidden and inactive; add `--windowed` to see it) |
| `--ui-selftest` | the panel's actions through the real catalog and renderer, no window: `target/native-poc/after12/selftest.log` |

Try the shell: `cargo run -p native-poc --release -- --ui --windowed`.

What you get today: the rail on the left (the three classes with the worn one
marked, the current shader, the filter line, the five slots with their item
names, the open slot's entry list, the stage-redraw count, `Random look`) sized
by the window through `panel::layout`, and the stage area beside it. The rail is
**display only for now**: the class rows, shader rows, slot rows, ornament rows
and `Random look` do not respond to clicks yet, and the stage is not yet fed by
the bridge (`--bridge-bench` measures that hand-off: 4.27 ms at 1200x750,
0 readbacks when idle). `cargo test -p native-poc` and `--ui-selftest` exercise
every rule those controls will call. Without `--windowed` the window is created
hidden and inactive.
The bridge is measured with `--bridge-bench`; the panel's rules are tested by
`cargo test -p native-poc` and `--ui-selftest`.
