# Reprise : refactor clean-code

Branche `refactor/clean-code`, partie de `main` au commit `165affd`. Ce commit (tuiles et recherche du picker et du panneau random) n'est pas encore sur `origin/main`.

## Objectif
Code propre sans changer le comportement :
- découper les `.rs` trop gros ;
- regrouper en composants ou helpers partagés ce qui est répété ;
- ranger **en profondeur** : sous-dossiers par domaine, au plus 6 ou 7 modules côte à côte par dossier.

## Arrêt
Les agents ont été arrêtés en plein travail ; le dernier commit de la branche est l'état du working tree à ce moment. Le passage « en profondeur » (sous-dossiers) était en cours dans toutes les crates. Le workspace n'a pas été recompilé depuis : commencer par `cargo check --workspace`, puis corriger crate par crate.

## État au premier snapshot WIP
| Crates | État |
|---|---|
| `wear`, `wardrobe` | Découpés (`wear/{error,outcome,plan,preview,sockets,runner,wearer/}`, `wardrobe/{outfits/,moderation/,character_outfit/,character_loadouts/,loadouts_overview/}`). Clippy propre, 44 tests OK. Passage « en profondeur » demandé ensuite. |
| `viewer`, `tgx` | `render.rs` découpé en `render/` (12 modules) ; `load/`, `pose/` et `tgx/tfx/` faits. Clippy propre en natif et en wasm, tests OK. Passage « en profondeur » demandé ensuite. |
| `pages`, `glubus-ui`, `state` | En cours : `editor/picker/`, `editor/wear/`, `editor/stage_bar/`, `social/`, `changelog/`, `sign_in.rs` (bouton « Sign in with Bungie » et écran de connexion communs à loadouts, saved et my_outfits). Peut ne pas compiler. |
| `cdn`, `catalog`, `server`, `server-fns` | Découpages écrits (`cdn/{disk,flight,serve,...}`, `catalog/manifest/import/`, `server/api_error/`, `server-fns/fns/`, `server/shared.rs`). Vérifications pas terminées. |
| `native-poc` | `gpu/`, `item/`, `panel/`, `selftest/`, `cli.rs` et `perf.rs` en cours. Peut ne pas compiler. |

Cartes de découpage d'origine (scout) : voir l'historique de la session. Elles contiennent des numéros de ligne approximatifs.

## Règles suivies
- Seulement des déplacements, et des fusions de code vraiment équivalent. L'API publique de chaque crate ne change pas.
- Pas de `match` imbriqué : la branche intérieure part dans une fonction nommée.
- Doc comments courts.
- `rustfmt --edition 2024 <fichiers touchés>` seulement, jamais `cargo fmt` : l'arbre n'est pas propre au formatage.
- Leptos : l'état propre à chaque élément d'une liste (selected, flash, missing) passe en prop `Signal`, sinon toute la liste est reconstruite.

## Vérifications avant de merger
```
cargo clippy -p pages --features hydrate --target wasm32-unknown-unknown
cargo clippy -p pages --features ssr
cargo clippy -p glubus-ui --features ssr && cargo check -p glubus-ui --features gpui
cargo clippy -p viewer --all-targets && cargo clippy -p viewer --target wasm32-unknown-unknown
cargo clippy -p tgx -p wear -p wardrobe -p cdn -p catalog -p state --all-targets
cargo clippy -p server-fns --features ssr && cargo clippy -p server && cargo clippy -p native-poc
cargo test -p glubus-ui --features ssr && cargo test -p pages --features ssr
cargo test -p state -p viewer -p tgx -p wear -p wardrobe -p cdn -p catalog -p server-fns -p server -p native-poc
```
Ensuite :
1. `cargo leptos build`, puis `../../target/debug/server-cli start` depuis `crates/server` (port 5150).
2. Dans le navigateur, vérifier le picker (sélection, pages, recherche), le panneau random, puis loadouts, saved et my_outfits déconnecté (écran « Sign in with Bungie »).

## En attente d'un test en jeu
- **Capuche hunter** : aucune donnée Bungie (définition d'objet, fichier gear, métadonnées TGXM) ne dit quel casque cache la capuche. Vérifié sur l'Autonomous Flayer Mask. La cape Autonomous Flayer n'a d'ailleurs pas de capuche : sa géométrie `-0` est un col, et `-1` une traînée d'effet. À noter en jeu :
  - la cape du testeur ;
  - 2 ou 3 autres casques qui cachent la capuche (par exemple le Couturier mask) ;
  - si le col reste visible.

  Piste : une liste écrite à la main, avec des tests.
- **Verity's Brow, os teinté** : toutes les pièces sont en slot 0 primaire. La teinte par pixel se choisit dans `dyeLayer` (`viewer` shader `gear_common.frag`) et `dyemask` (`gear_main.frag`). Il faut une capture en jeu avec un shader très coloré pour savoir quelles zones gardent leur couleur.

## Divers
- `AGENTS.md` a été retiré de l'historique de `main` (force push). Il reste en local, ignoré par `.git/info/exclude`.
