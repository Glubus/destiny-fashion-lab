//! What the catalog check and the store report.

use super::Category;
use crate::store::Store;

/// What the catalog version check found, as the panel shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogInfo {
    /// The snapshot's version, or `none`.
    pub local: String,
    /// The version `/api/manifest` served, once checked.
    pub remote: Option<String>,
    /// What the server said it imported, once checked: armor, ornaments,
    /// shaders. Kept apart from the local snapshot's own counts.
    pub remote_counts: Option<(i64, i64, i64)>,
    pub armor: i64,
    pub ornaments: i64,
    pub shaders: i64,
    /// Entries the snapshot holds.
    pub entries: usize,
    pub offline: bool,
    /// The local time of the last check, `HH:MM:SS`.
    pub last_check: Option<String>,
    /// The one line the check reported.
    pub result: String,
    pub checking: bool,
}

/// What the store holds: the total and each category.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreInfo {
    pub path: String,
    pub files: usize,
    pub bytes: u64,
    /// Files and bytes per category, in [`Category::ALL`] order, empty
    /// categories left out.
    pub categories: Vec<(Category, usize, u64)>,
}

impl StoreInfo {
    /// Reads the store's directory.
    ///
    /// # Errors
    /// A directory of the store could not be read.
    pub fn read(store: &Store) -> std::io::Result<Self> {
        let files = store.catalogue()?;
        let mut categories: Vec<(Category, usize, u64)> = Category::ALL
            .iter()
            .map(|&category| (category, 0, 0))
            .collect();
        let mut bytes = 0u64;
        for (url, path, size) in &files {
            bytes += *size;
            let category = match url.as_deref() {
                Some(url) => Category::of(Some(url)),
                None => Category::infer(path),
            };
            let at = categories
                .iter()
                .position(|(known, _, _)| *known == category)
                .unwrap_or(0);
            categories[at].1 += 1;
            categories[at].2 += *size;
        }
        categories.retain(|(_, count, _)| *count > 0);
        Ok(Self {
            path: store.root().display().to_string(),
            files: files.len(),
            bytes,
            categories,
        })
    }
}
