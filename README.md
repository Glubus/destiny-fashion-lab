# Destiny Fashion Lab

A 3D fitting room for Destiny 2 in the browser. Every armor piece, ornament and shader of the game, on a guardian you can pose and animate. Compose an outfit, share it by link, and with a Bungie account see what you own, open your in-game loadouts and put an outfit on your character.

It works with [DIM](https://destinyitemmanager.com) both ways:

- **Actions > Import from DIM** in the editor: paste a DIM loadout link (a `dim.gg` share, or the link DIM's Share gives) to load that loadout's armor, ornaments and shaders. For now it is a pasted link only.
- **Actions > Export to DIM** opens an outfit's ornaments and shaders in DIM as a loadout that dresses the armor you wear without changing it.
- **Save into an in-game loadout**: with a Bungie account, an outfit can be saved into one of your in-game loadouts (equip the slot, wear the outfit, snapshot the slot back).
- The browser extension in [`extensions/dim`](extensions/dim) adds a **D2FL** button inside DIM: set a look from the gallery on a saved loadout, or open a loadout in the D2FL editor. It shows which pieces of each look you own.

Live at <https://d2fl.prism.am>.

## How it works

Pure Rust, from the server to the WebGL renderer.

| Crate | What it does |
| --- | --- |
| `crates/tgx` | Reads Destiny's TGX/TGXM containers: geometry, skinning, dyes, skeleton and animations. No I/O, no rendering. |
| `crates/viewer` | Renders the gear in WebGL2 with [three-d], with Destiny 2's gear materials and shaders. |
| `crates/app` | The Leptos app shell: routes, document, the site's stylesheet. Rendered on the server, hydrated in the browser. |
| `crates/pages` | The pages: editor, gallery, loadouts, the 3D stage and its thumbnails. |
| `crates/state` | What the pages share: the outfit and pose models, the server calls, the signed-in visitor. |
| `crates/frontend` | The wasm entry point that hydrates the app. |
| `crates/glubus-ui` | The UI components the app is built from: Leptos, and with the `gpui` feature the same components and design tokens for the native shell (`<kind>/<component>/gpui.rs` beside the Leptos code). |
| `crates/server` | [Loco] server: API, database, Bungie sign-in, the manifest import and a cache of Bungie's CDN. |
| `crates/native-poc` | Proof of concept for the native shell: winit window and wgpu renderer over `viewer`'s decode. Not part of the web site. |

Plans for the native desktop and Android clients, the local asset cache, model optimisation and the randomizer live in [roadmap.md](roadmap.md).

The server imports the item catalog and the 3D asset database from the Bungie manifest. The browser downloads each piece's geometry and textures through the server's CDN cache, decodes them in wasm and renders them with the shader's dyes.

## Running it

Requirements: Rust (stable, with the `wasm32-unknown-unknown` target), [cargo-leptos] and [loco-cli].

```sh
cp .env.example .env          # fill in your Bungie application keys
cd crates/server
cargo loco db migrate
cargo loco task import_manifest
cargo leptos build --release
../../target/release/server-cli start
```

`import_manifest` also sets each shader's dye palette and color families (the catalog's color filter, up to two at once: `colors=red,black`) from its gear file and icon, and does so on every run for the shaders that have none; `cargo loco task fill_shader_palettes` does only that.

The site is then on <http://localhost:5150>. Bungie sign-in needs HTTPS: `docker compose up` in the repository root serves the site on <https://localhost:5443> with a local certificate.

A production image builds with `docker build -t d2fl .`; the variables it needs are listed in the Dockerfile.

## Tests

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Credits and license

The TGX parsing and the gear materials are a port of [tgxm-loader] by SolUnshadowed, itself built on lowlines' work. tgxm-loader is GPL-3.0, so this project is too: see [LICENSE](LICENSE).

Not affiliated with Bungie. Destiny 2 and its content are trademarks and copyrights of Bungie, Inc.; the game's assets are downloaded from Bungie's servers and are not part of this repository.

[three-d]: https://github.com/asny/three-d
[Loco]: https://loco.rs
[cargo-leptos]: https://github.com/leptos-rs/cargo-leptos
[loco-cli]: https://loco.rs/docs/getting-started/tour/
[tgxm-loader]: https://github.com/SolUnshadowed/tgxm-loader
