# native-poc vs the web editor

Parity today, and what is left of the editor (the renderer gaps follow
below). Costs are working days for one person with this code base.

| Gap | What is missing | Cost |
|---|---|---|
| ~~Hover cards~~ **closed** | picker tiles and slot cards open a floating card: icon, name, kind/slot, season, source, the shader's palette, `Owned: not checked`; beside the cursor, clamped inside the window, closed on leave/Escape, never under the click | — |
| Save and Bungie sign-in | Save is disabled; the web signs in through Bungie, posts the outfit and its preview, and lists it in the gallery. Design (chosen, not built): loopback redirect + server→localhost delivery of the existing session token + `Authorization: Bearer` fallback in `Caller`, no schema change; token lives in the session row (Bungie refresh expiry), revocation is `POST /auth/logout`; CSRF stays as is because native requests carry no browser origin. | ~300–390 lines total: 90–120 server, 60–90 test, 120–180 native, plus WebP preview; needs one end-to-end run with real Bungie credentials |
| Owned filter and owned state | `Owned only` needs the account's collection; the details line says `Owned: not checked` | half a slice after sign-in |
| ~~Pose joint dragging~~ **closed** | 22 markers on the stage (14 px, 44 px touch target), nearest wins, a drag turns only that joint through `PoseAngles`; orbit away from a handle still works. The side panel's joint sliders are not ported — dragging is the native control | sliders: 1 day |
| ~~Pose tile figures~~ **closed** | the web's generated stick figures (`dfl_types::glyphs`, M/L paths) are rasterised once per key and drawn in every pose/emote tile; no letters, nothing downloaded | — |
| Saved outfit pages, gallery, changelog | the shell is the editor only | out of scope for the desktop shell |
| Web Share sheet | the native Share menu copies the link and opens the three sites; no OS share sheet | hours (platform API) |
| Owned shader colors before deploy | the deployed API does not send `colors` yet; the shell derives families from `DyePalette` and caches them in the snapshot | none once the server is deployed |

# native-poc gaps

What the web renderer (`crates/viewer`) does that this POC does not, and
roughly what each costs to port. Terse on purpose: this drives the next turn.

Done: **gear self-shadowing and SSAO** (`after8`) — the key light's shadow map now shades the armour itself (PCF 3×3, normal-offset bias, opaque queue only, `--no-self-shadow`), and screen-space ambient occlusion darkens the creases (`--no-ssao`). What still reads flat on the pauldron shell is the missing game shader (see the first row), not the lighting: with both features on it gains 11.8 % of the silhouette in self-shadow and 26.2 % darkening in the deepest AO decile.

Done: **hologram sheets** (`after6`) — patterned premultiplied glows; sheets without a pattern and game-shader cards are skipped, so nothing flat is drawn.

Done: **skeleton, clips and skinning** (`after5`) — `--clip` plays the guardian's own
animations, per-vertex skin on the GPU, and the key light's shadow follows the pose.

Done: the **studio** (`after3`): environment probe with a GGX prefilter
chain, the light rig, the key light's shadow on the floor, the floor disc and
the backdrop vignette. What remains of it: SSAO contact shadows under the
feet and on the gear, the key light's shadow on the gear itself, an irradiance
convolution plus a real BRDF LUT (this uses an analytic split-sum), and the
hologram glyph material — the items listed below.

| Gap | What it is | Web files | Port cost |
|---|---|---|---|
| Game effect shaders | The game's own pixel/vertex programs for parts whose `shader_type` names one: `effects.bin` (`tgx::EffectTable`, `Effect`, `EffectStage`), the effect host uniforms, per-part texture registers. The POC draws every such part with the gear material. | `game-assets/effects.bin`, `crates/viewer/src/shaders/game_{host,opaque,transparent}.frag`, `render.rs` (`PartMaterial::Game`, `GpuEffect`) | Large: 1–2 weeks. The table emits GLSL text; WGSL needs its own synthesis path, plus the host uniform block and the texture binding per stage. Stage-7 cards with a game shader (`shader_type`, the god-ray sheets) are skipped until this exists: drawn with the gear material they were opaque white sheets. Audited with the table loaded (`--debug-batches`): of the AION sets only the **head item** has a game program (`EffectTable::effects` → `["Opaque"]`, 3960 / 4670 / 4596 triangles); every other part, the pauldrons included, is drawn by the web with the ported gear material too. |
| ~~Skeleton clips and skinning~~ **done** | `--clip NAME` plays a clip: `Cdn::skeleton()`/`Cdn::animation()`, `Clip::at` (looping, frames interpolated at 30 fps), `viewer::Rig::animated` for the bone matrices, the TGX skin indices/weights in the vertex, and the same skinning in the shadow pass; 72 matrices in a uniform buffer. Bind pose without `--clip`. | `crates/tgx/src/rig/`, `crates/viewer/src/pose.rs`, `render.rs` (bone upload) | — |
| ~~SSAO~~ **done** | Full-resolution depth pre-pass of the opaque queue, the web's hemisphere pass (radius 0.2 m, bias 0.005, 16 samples, `pow(1 - occ/samples, 2.5)`), a 5×5 box blur, read by the gear at its pixel. One deviation: the mix weight is **0.45**, not the web's 0.85 — at 0.85 the silhouette loses 13.9 % of its mean luminance, past the 10 % budget; at 0.45 it is −9.6 %. | `crates/viewer/src/ssao.rs`, `shaders/ssao.frag`, `ssao_blur.frag`, `gear_common.frag::screen_occlusion` | — |
| ~~Studio backdrop, floor, environment probe~~ **done** | Ported in `studio.rs` + `studio_{env,backdrop,floor}.wgsl`: 1024x512 equirect probe prefiltered on the GPU into a 256 cube (512 samples), the five-light rig, a 2048 shadow map for the key light on the floor, the floor disc and the vignette. Remaining pieces are the rows below (SSAO, shadows on the gear, glyphs). | `crates/viewer/src/studio.rs`, `shaders/backdrop.frag`, `floor.frag` | — |
| LODs | `Lod` / `LodCategory` choose a mesh per distance and quality tier; the POC always decodes one LOD. | `crates/tgx/src/geometry` (`Lod`, `DecodeOptions`), `crates/viewer/src/decoder.rs` | Small: ~half a day. Thread the LOD choice into decode and swap meshes per distance. |
| Quality tiers | `Quality` picks shadows, SSAO, texture sizes and LODs at once. | `crates/viewer/src/quality.rs` (55 lines) | Tiny: a few hours, once the features above exist. |
| ~~Hologram glyph material~~ **done, re-scoped** | Sheets are drawn unlit from the pattern they name, tinted by the dye's glow and premultiplied into the additive blend — no flat quads. A sheet naming no pattern, and every stage-7 card whose shading is a game effect shader, is skipped instead of drawn flat (all of them in the AION sets: 329 titan / 570 hunter / 595 warlock triangles, plus 140 / 107 / 767 game-shader card triangles). Not ported: the web's exact glyph maths (`useGlyphs` damping to 0.2 of the glow, the pattern's red channel at `uvs2 × 0.4/0.3`, added to a *lit* sheet). | `crates/viewer/src/render.rs` (`Shading`, `GLOW_TEXTURES`), `gear_main.frag` (`useGlyphs`, `patternMap`) | Remaining: ~half a day, once the effect shaders are in. |
| Weapon and posing | The equipped weapon posed in the right hand (`weapon`, `weapon_mount`): the clip's grip bone frame, the weapon model mounted whole (never skinned). The skeleton and clip are in place now. | `crates/viewer/src/render.rs` (`weapon_mount`), `pose.rs` | Small–medium now: ~2 days (load the weapon, hang it on `b_r_grip`). |
| Animated dye *triggers* | The POC runs every animated dye's program on its own clock; the web viewer gates some on game state (`Dye::animated`, `EffectTable`) and animates patterns shared across items. | `crates/viewer/src/render.rs` (`DyeSet::animated`, `SharedAnimations`) | Tiny: ~half a day, once the shared-animation table is loaded. |

## Game effect shaders (spike, `after10`)

The table is `game-assets/effects.bin`; `tgx` turns its DXBC into GLSL, and the spike turns that GLSL into WGSL with **naga** (a committed, textual synth step: `cbN` declarations become uniform blocks, `sampler2D tN` becomes `texture2D` sampled through one sampler, and the plate/detail arrays sample layer by layer, which naga's Vulkan-style frontend can take). `--game-shaders` (default on) draws a part with its program where the table has one; `--no-game-shaders` reproduces the previous frames byte for byte.

**Port status**: programs **556** (the AION helm and mask) and **654** (the AION hood) run end to end — geometry, plates, detail arrays, the four constant buffers, the G-buffer decode, the studio's lighting, tone mapping and the game's exposure of emission — for the three head items: **3 of the 26 parts** of the three default sets, 3 960 + 4 670 + 4 596 = **13 226 triangles**. Everything else, and the whole weapon (17 parts, Ammit AR2), has **no entry in the table** and stays on the gear material by the table's own data.

**What remains, per program and shared:**
- **Transparent-stage programs** (merged after the opaque queue, premultiplied, `cb8`'s scale): not attempted; ~1–2 days for the first, then a day each.
- **Iridescence** (`o0.w`'s row, `iridescenceRows` masks): the epilogue drops it — the rows do not fit a `vec4`; a small uniform + 2 h.
- **Object channels**: `effect.constants(time, |_| false, …)` — the coop `broadcast` set is not wired; 2 h.
- **The key light's shadow** in the game epilogue: dropped (the helmet is unshadowed by the body); 2 h.
- **Per-part materials**: a batch is per (geometry, queue), so a geometry mixing an effected and a plain part would use the program for both; 1 h.
- **Exposure**: the game's emission exposure (4.0) is applied, the studio's lit path stays at its own exposure, so a game part's lit and emitted terms come from two scales; matching the web exactly wants the whole studio on a linear HDR target; ~1 day.
- **A program naga cannot front (mask-heavy DXBC translations)**: hand translation, 1–2 days each.
