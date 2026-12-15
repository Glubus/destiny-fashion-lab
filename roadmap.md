# Roadmap

Destiny Fashion Lab today is a Rust workspace: a Loco/SQLite server, a Leptos SSR+hydrate web app, a pure-Rust TGX decoder, and a three-d/WebGL2 viewer. This roadmap adds native desktop and Android clients on the same core, makes the native clients fully local (catalog + assets pre-downloaded and cached), cuts model load and render cost, and replaces the randomizer with a lockable, seeded, color-coherent one. The web app stays the canonical client and keeps working unchanged.

## Baseline

- `crates/tgx`: TGX/TGXM parsing (geometry, skinning, dyes, skeleton, animations), no I/O, no rendering, not wasm-specific.
- `crates/viewer`: 4.9k lines. `load.rs` / `decoder.rs` / `quality.rs` are independent of the render backend; `render.rs`, `game.rs`, `pose.rs`, `ssao.rs`, `studio.rs`, `textures.rs` are written against three-d/WebGL2.
- Web cache: `crates/viewer/src/cache.rs` (Cache API for CDN files only), server CDN cache in `crates/cdn` (hash-addressed, WebP re-encode for textures/icons).
- Random: `crates/pages/src/editor/random.rs`. `pick_random` and `random_look` call `server_fns::catalog` per draw, take `js_sys::Math::random()`, overwrite every legendary ornament and put one random shader on every piece and the weapon. No locks, no seed, no history, no color logic.
- Catalog versions are tracked in `manifest_imports` (`crates/queries/src/manifest_imports.rs`), so the server already knows the manifest version a client is on.

## North star

1. **Native clients share ~80% of the code with the web app**: `tgx`, `dfl-types`, outfit/editor model, catalog query and randomizer logic, asset sync and the viewer's scene description are shared. What is rewritten: the render backend (three-d/WebGL2 → `wgpu`) and the UI shell per platform.
2. **Native data is local by default**: catalog snapshot embedded and delta-synced, assets pre-fetched to disk (raw TGX and GPU-ready cooked forms), zero network on outfit edits, rolls, and browsing. Network only for Bungie sign-in/sync, share links and catalog updates.
3. **Perf**: no runtime image decode on native after the first cook, no server round-trip per pick, frame budget 16.6 ms desktop / 33 ms low-end Android.
4. **Randomizer v2** (web and native): per-slot locks, instant local draw, deterministic shareable seed, history/undo, coordinated shaders.
5. **Web is untouched by the native cache work**; it keeps the server + Cache API path and gets only the randomizer v2 logic.

## Architecture

Split the workspace obligations three ways:

- **Core** (shared, platform-agnostic): `tgx`, `dfl-types`, catalog queries/eligibility, `Editor`/outfit payloads, randomizer, sync protocol, local catalog model.
- **Renderer**: a `wgpu` backend behind a small scene API (meshes, materials, plates, dyes, skeleton, clips, lights, camera, quality tiers). The existing GLSL shaders in `crates/viewer/src/shaders` are ported to WGSL; SSAO, studio lighting and quality logic are reused as algorithms. `load.rs` outputs the shared scene description both backends consume.
- **Shells**: Leptos web (exists), native desktop shell, Android shell. UI is not shared between web and native; state and actions are.

Desktop shell: start with **GPUI** (fast native shell, wgpu-based, Linux/macOS/Windows). GPUI has no Android support today, so Android uses `winit`/`android-activity` + the same `wgpu` renderer with a lightweight UI (Slint or egui; decide in the spike). Tauri is ruled out for the native builds: it would keep the WebGL/WASM renderer and defeat the point.

## Track 1 — Native desktop client

- **1.1 Spike (timeboxed)**: prove a GPUI window embedding the `wgpu` renderer showing one TGX item with its shader colors; measure startup and frame time. Confirm the GPUI↔wgpu surface path (or fall back to egui/Slint+winit if GPUI blocks a raw wgpu surface).
- **1.2 Renderer parity**: port `render.rs`, `studio.rs`, `ssao.rs`, `pose.rs` to wgpu/WGSL; single piece → full five slots + weapon + shader + pose + animation; thumbnails via offscreen render.
- **1.3 Desktop shell**: editor, picker, gallery, loadouts, Bungie sign-in (system browser loopback), share links, window state, keyboard shortcuts.
- **1.4 Offline**: full native flow works with no server once catalog and assets are local; save/share queue when offline.

Exit: desktop binary opens the editor, renders a saved outfit at target frame budget, edits/rolls with no network.

## Track 2 — Local data and asset store (native only)

- **2.1 Catalog snapshot**: server exports a versioned catalog snapshot (items, labels, ornaments, shaders, dye slots, color families, `manifest_imports.version`). Native embeds a baseline snapshot and syncs deltas by version. Queries and random eligibility run locally.
- **2.2 Content-addressed asset store**: on-disk store keyed by existing CDN content hashes (`dfl-types::cdn` paths): raw TGX containers + cooked GPU-ready artifacts (quantized geometry + compressed textures). Atomic writes, integrity check, pinning, LRU for evictable data, resume after interrupt.
- **2.3 Prefetch**: background download of the whole catalog's assets so everything is already local ("all data cached"): queue sorted owned first, then the rest; progress UI, pause, size estimate; optional smaller "owned only" mode.
- **2.4 Sync**: manifest version check on launch, delta fetch for new/changed items, garbage collection of removed item assets (keep pinned/loved outfits).

Open measurement: total corpus size (raw + cooked, desktop and Android) before choosing default scope; prefetch-all is the default if it fits a reasonable disk budget.

## Track 3 — Model and asset optimization

- **3.1 Cook step**: turn TGX into a compact GPU-ready form once (on first load locally, cached; optionally pre-baked server-side later behind a versioned endpoint — the server already re-encodes textures in `crates/cdn`). Geometry: packed/quantized positions, normals, tangents, UVs, skin weights/indices; u16 indices where possible; strip unused data.
- **3.2 Textures**: transcode to GPU formats (BC7 desktop, ASTC Android; BC1/ETC2 fallback), generate mip chains, dedupe shared plates and dye masks, cap texture size by quality tier. Browser keeps WebP; native never decodes PNG/JPEG/WebP at render time.
- **3.3 LODs**: silhouette-preserving LOD for thumbnails/gallery/closet lists; full mesh only on the stage.
- **3.4 Budgets and benches**: baseline numbers from the Cargo profile comments (texture decode 98 → 50 ms, geometry 7.1 → 2.5 ms on 7 pieces in V8); track cook time, disk size, VRAM, first-frame time, steady frame time on desktop and a low-end Android device.

## Track 4 — Randomizer v2 (shared logic)

- **4.1 Locks**: per-slot lock for armor piece, ornament, shader (and weapon). Lock UI on the stage/slots and in the picker; "Random look" and the per-slot dice respect locks; lock state lives in editor state and is optional in shared payload.
- **4.2 Instant local draw**: draw from the in-memory/local eligible set, no server call per roll; uniform default, never return the current item unless it is the only option, respect picker filters (class, slot, exotic/universal ornament fit, owned-only, color filters).
- **4.3 Seed and history**: deterministic PRNG, seed shown/copyable and carried in share links; reroll advances the seed; undo/redo and recent-roll history; keep the `REROLL_MS` dice animation.
- **4.4 Color-coherent shaders**: use the shader palette/color families already imported to pick a palette or color family and choose shaders that match across pieces instead of one uniform shader, with an option for independent shaders.
- **4.5 Tests**: determinism for a seed, lock invariants, no-repeat while alternatives exist, eligibility edge cases (exotic piece + universal ornament, exotic ornament, missing labels, empty result set).

## Track 5 — Android client

- **5.1 Spike**: `android-activity` + `wgpu` (Vulkan) rendering one item; measure on a low-end device.
- **5.2 Shell**: touch UI (existing narrow-screen patterns in `crates/pages` as reference), safe areas, back button, storage permissions/scoped storage for the asset store.
- **5.3 Packaging**: APK/AAB, sideload channel first, catalog+asset prefetch over Wi-Fi, storage quota handling, quality tiers per GPU.
- **5.4 Parity**: editor, picker, randomizer v2, gallery, loadouts, Bungie sign-in via browser; sharing is a link; Android has no local-sign-in credential copy.

Exit: installable APK browses, edits, rolls offline, and renders at the phone budget.

## Sequencing

| Milestone | Content | Exit check |
| --- | --- | --- |
| M0 | Renderer spike, GPUI/wgpu decision, corpus size + cook prototype, extract scene description from `load.rs` | Decision note + measured numbers |
| M1 | Randomizer v2 core in shared crates, wired on web | `random.rs` tests pass; locks/seed work on web |
| M2 | wgpu renderer parity on desktop | Outfit renders in native window at budget |
| M3 | Desktop shell + catalog snapshot + asset store + prefetch | Offline edit/roll, first frame measured |
| M4 | Cook pipeline + texture transcode + LODs | Cook time/disk/VRAM budgets met |
| M5 | Android shell + packaging | APK runs offline on low-end device |
| M6 | Polish: sync deltas, GC, telemetry-free diagnostics, docs | Release builds for desktop + Android |

M1 can run in parallel with M0/M2: it only touches shared state/random logic and the web picker.

## Risks and open decisions

- **GPUI maturity**: API churn and no Android. Spike verifies raw wgpu surface integration first; fallback shell is egui/Slint + winit (desktop UI rewritten, renderer unaffected).
- **Renderer scope**: `render.rs` + shaders are the largest rewrite; keep the scene API narrow so WebGL and wgpu backends stay side by side while both exist.
- **Asset size**: prefetch-all may be large on mobile; measure in M0, then pick default (all vs owned-first) and eviction policy.
- **Cook location**: local-first avoids server changes and works offline, but costs one slow load per item until cached; a server bake endpoint can be added later without changing the store format.
- **Legal**: game assets stay out of the repo and are fetched from Bungie at runtime, as today.
- **Android login**: Bungie OAuth loopback/custom scheme handling must be verified early in Track 5.
