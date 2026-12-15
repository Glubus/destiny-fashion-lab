# native-poc

Proof of concept for the native shell: `winit` window + `wgpu` renderer showing a full Titan armor set (helmet, arms, chest, legs, class item) dyed by a shader, decoded by `viewer` and `tgx`.

What it reuses: `viewer::Cdn::server` (bundle download), `viewer::load` / `tgx` decode (geometry, plates, dyes), `tgx::resolve_dyes` for the six dye layers, the catalog API. What it replaces: the three-d/WebGL2 renderer, with a WGSL port of the web gear main material: composed plates, dye slot map, detail textures, normal mapping, metallic-roughness lighting, emissive glow.

```sh
cargo run -p native-poc                  # window: drag orbits, wheel zooms, R resets, Space toggles auto-rotate, Esc quits
cargo run -p native-poc -- --class hunter --shader 3554810766
cargo run -p native-poc -- --snapshot out.png --width 900 --height 1100   # headless render, no window
```

Defaults: Titan AION Adapter set from the live catalog, shader "3 Connections" (`3554810766`); `--shader 0` drops the shader. The POC renders the main opaque parts (no transparent glows, decals, holograms or plate-less static parts) in bind pose, without skinning.

On NixOS, a bare shell may not expose the Vulkan loader and windowing libraries; run with them on `LD_LIBRARY_PATH`:

```sh
PATHS=$(nix build --no-link --print-out-paths nixpkgs#vulkan-loader nixpkgs#wayland nixpkgs#libxkbcommon)
LD_LIBRARY_PATH="$(for p in $PATHS; do printf '%s/lib:' "$p"; done)/run/opengl-driver/lib" cargo run -p native-poc
```

Software Vulkan (no GPU): `VK_DRIVER_FILES=/run/opengl-driver/share/vulkan/icd.d/lvp_icd.x86_64.json`.
