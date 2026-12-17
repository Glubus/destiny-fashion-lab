# Banned words

The `*.txt` word lists in this folder (one entry per line, one file per language code) are copied unchanged from
[LDNOOBW / List-of-Dirty-Naughty-Obscene-and-Otherwise-Bad-Words](https://github.com/LDNOOBW/List-of-Dirty-Naughty-Obscene-and-Otherwise-Bad-Words),
licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) (the licence text is in `LICENSE.txt`).

The lists are the starting point of the filter in `crates/wardrobe/src/moderation.rs`, which adds its own normalization and an allow list.
