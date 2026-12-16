//! The catalog snapshot: the lists the picker shows, stamped with the
//! version `GET /api/manifest` serves. The app reads the snapshot before any
//! network call (so `--offline` opens the picker with no cache miss) and
//! refetches it only when the served version differs.
//!
//! One file, `<data-dir>/catalog.json`, written to a temp file and renamed:
//! a reader never sees half a snapshot.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::panel::{self, Entry};

/// What the picker needs, one page per list, at one manifest version.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    /// The manifest's version, as `/api/manifest` spells it.
    pub version: String,
    /// The class the lists are for: a snapshot of the titan's armor is not
    /// the hunter's.
    #[serde(default)]
    pub class: String,
    /// What the import counted, for the Settings screen.
    #[serde(default)]
    pub armor: i64,
    #[serde(default)]
    pub ornaments: i64,
    #[serde(default)]
    pub shaders: i64,
    /// The `manifest_imports` row has no timestamp in the query; `None`.
    #[serde(default)]
    pub imported_at: Option<String>,
    /// Every shader, the picker's shader tab.
    #[serde(default)]
    pub shader_list: Vec<Entry>,
    /// Per armor slot: the slot's name, its armor page and its ornaments page.
    #[serde(default)]
    pub slots: Vec<SlotLists>,
}

/// One slot's two lists.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SlotLists {
    pub slot: String,
    pub armor: Vec<Entry>,
    pub ornaments: Vec<Entry>,
}

/// What a refresh did, for the log and (later) the Settings screen.
#[derive(Clone, Debug, Default)]
pub struct Refresh {
    pub old: String,
    pub new: String,
    pub armor: i64,
    pub ornaments: i64,
    pub shaders: i64,
    /// Entries fetched into the snapshot.
    pub entries: usize,
    pub wrote: bool,
    pub offline: bool,
    pub elapsed_ms: u128,
}

impl Snapshot {
    /// The snapshot at `<data-dir>/catalog.json`, when it parses.
    #[must_use]
    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path(dir)).ok()?;
        let mut snapshot: Self = serde_json::from_str(&text).ok()?;
        // A snapshot written before the catalog sent shader colors: derive
        // the families from the palettes it did send, once, and keep them on
        // disk (the list's filters work offline before the server deploys).
        let mut filled = false;
        for entry in &mut snapshot.shader_list {
            if entry.colors.is_empty() && entry.palette.is_some() {
                let before = entry.colors.len();
                entry.fill_colors();
                filled |= entry.colors.len() != before;
            }
        }
        if filled {
            let _ = snapshot.save(dir);
        }
        Some(snapshot)
    }

    /// The lists for a picker target, when the snapshot is `class`'s (the
    /// lists are per class: a hunter cannot wear the titan's armor page).
    #[must_use]
    pub fn entries_for(&self, target: panel::Target, class: &str) -> Option<Vec<Entry>> {
        if self.class != class {
            return None;
        }
        self.entries(target)
    }

    /// The lists for a picker target, from the snapshot.
    #[must_use]
    pub fn entries(&self, target: panel::Target) -> Option<Vec<Entry>> {
        use dfl_types::outfit::Kind;
        match (target.slot, target.kind) {
            (_, Kind::Shader) => Some(self.shader_list.clone()),
            (Some(slot), kind) => {
                let lists = self.slots.get(slot)?;
                match kind {
                    Kind::Armor => Some(lists.armor.clone()),
                    Kind::Ornament => Some(lists.ornaments.clone()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Writes the snapshot atomically.
    ///
    /// # Errors
    /// The directory or the temp file could not be written.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let path = path(dir);
        let temp = path.with_extension(format!("{}.part", std::process::id()));
        std::fs::write(&temp, serde_json::to_vec(self)?)?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    }

    /// The snapshot's size on disk.
    #[must_use]
    pub fn bytes(dir: &Path) -> u64 {
        std::fs::metadata(path(dir)).map_or(0, |meta| meta.len())
    }
}

fn path(dir: &Path) -> PathBuf {
    dir.join("catalog.json")
}

/// The manifest `/api/manifest` serves.
#[derive(Debug, Clone, serde::Deserialize)]
struct Manifest {
    version: String,
    #[serde(default)]
    armor: i64,
    #[serde(default)]
    ornaments: i64,
    #[serde(default)]
    shaders: i64,
}

/// Fetches the manifest; `None` offline, when nothing is stored, or when the
/// route answered 404 (nothing imported yet).
fn manifest(origin: &str) -> Option<Manifest> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let url = format!("{}/api/manifest", origin.trim_end_matches('/'));
    let text = crate::store::net().text_blocking(&runtime, &url).ok()?;
    serde_json::from_str(&text).ok()
}

/// The page queries the snapshot is built from: the shader list, then each
/// slot's armor and ornaments.
fn queries(class: &str, slot: &str) -> [String; 2] {
    [
        format!("kind=armor&class={class}&slot={slot}&page_size=100&exotic=false"),
        format!("kind=ornament&class={class}&slot={slot}&page_size=100"),
    ]
}

/// Fetches every list of `class` into a snapshot at `version`.
fn fill(origin: &str, class: &str, version: &str, manifest: &Manifest) -> Snapshot {
    let shader_list = panel::fetch(origin, "kind=shader&page_size=100");
    let mut slots = Vec::new();
    for slot in panel::SLOTS {
        let [armor, ornaments] = queries(class, slot);
        slots.push(SlotLists {
            slot: slot.to_owned(),
            armor: panel::fetch(origin, &armor),
            ornaments: panel::fetch(origin, &ornaments),
        });
    }
    Snapshot {
        version: version.to_owned(),
        class: class.to_owned(),
        armor: manifest.armor,
        ornaments: manifest.ornaments,
        shaders: manifest.shaders,
        imported_at: None,
        shader_list,
        slots,
    }
}

/// Loads or refreshes the snapshot at `dir`: the version gate of the shell
/// and the Settings screen's `Check for updates`.
///
/// Offline, or with nothing served yet, the stored snapshot is kept.
///
/// # Errors
/// The snapshot could not be written.
pub fn refresh(
    origin: &str,
    class: &str,
    dir: &Path,
    offline: bool,
) -> Result<Refresh, std::io::Error> {
    let started = Instant::now();
    let stored = Snapshot::load(dir);
    let old = stored
        .as_ref()
        .map_or_else(|| "none".to_owned(), |snapshot| snapshot.version.clone());
    if offline {
        let mut refresh = Refresh {
            old: old.clone(),
            new: old,
            offline: true,
            ..Refresh::default()
        };
        if let Some(stored) = &stored {
            refresh.armor = stored.armor;
            refresh.ornaments = stored.ornaments;
            refresh.shaders = stored.shaders;
            refresh.entries = stored.shader_list.len()
                + stored
                    .slots
                    .iter()
                    .map(|lists| lists.armor.len() + lists.ornaments.len())
                    .sum::<usize>();
        }
        refresh.elapsed_ms = started.elapsed().as_millis();
        return Ok(refresh);
    }
    // No `/api/manifest` (the route is not deployed yet, or nothing is
    // imported): the catalog is still worth a snapshot, stamped `unversioned`
    // so a served version compares unequal and refetches once.
    let served = manifest(origin).unwrap_or(Manifest {
        version: "unversioned".to_owned(),
        armor: 0,
        ornaments: 0,
        shaders: 0,
    });
    let manifest = &served;
    if stored
        .as_ref()
        .is_some_and(|snapshot| snapshot.version == manifest.version && snapshot.class == class)
    {
        return Ok(Refresh {
            old: old.clone(),
            new: old,
            armor: manifest.armor,
            ornaments: manifest.ornaments,
            shaders: manifest.shaders,
            entries: stored
                .as_ref()
                .map_or(0, |snapshot| snapshot.shader_list.len()),
            wrote: false,
            offline: false,
            elapsed_ms: started.elapsed().as_millis(),
        });
    }
    let snapshot = fill(origin, class, &manifest.version, manifest);
    snapshot.save(dir)?;
    Ok(Refresh {
        old,
        new: manifest.version.clone(),
        armor: manifest.armor,
        ornaments: manifest.ornaments,
        shaders: manifest.shaders,
        entries: snapshot.shader_list.len()
            + snapshot
                .slots
                .iter()
                .map(|lists| lists.armor.len() + lists.ornaments.len())
                .sum::<usize>(),
        wrote: true,
        offline: false,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

/// The one line the shell logs for a refresh, as the brief spells it.
#[must_use]
pub fn report(refresh: &Refresh) -> String {
    if refresh.offline {
        return format!("offline, catalog {} from the snapshot", refresh.old);
    }
    if refresh.wrote {
        format!(
            "catalog {} -> {}: armor {}, ornaments {}, shaders {} ({} entries, {} ms)",
            refresh.old,
            refresh.new,
            refresh.armor,
            refresh.ornaments,
            refresh.shaders,
            refresh.entries,
            refresh.elapsed_ms
        )
    } else if refresh.old == "none" {
        "catalog: nothing imported yet (no snapshot)".to_owned()
    } else {
        format!("catalog {} up to date", refresh.old)
    }
}

#[cfg(test)]
mod tests {
    use super::{SlotLists, Snapshot};
    use crate::panel::Entry;

    fn entry(hash: u32, name: &str) -> Entry {
        Entry {
            hash,
            name: name.to_owned(),
            ..Entry::default()
        }
    }

    #[test]
    fn a_snapshot_round_trips_through_its_file_and_answers_each_target() {
        let dir = std::env::temp_dir().join(format!("dfl-snapshot-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let snapshot = Snapshot {
            version: "v-test".to_owned(),
            class: "titan".to_owned(),
            armor: 1,
            ornaments: 1,
            shaders: 1,
            imported_at: None,
            shader_list: vec![entry(7, "Photo Finish")],
            slots: vec![SlotLists {
                slot: "helmet".to_owned(),
                armor: vec![entry(8, "Helm")],
                ornaments: vec![entry(9, "Cowl")],
            }],
        };
        snapshot.save(&dir).expect("the snapshot is written");
        let read = Snapshot::load(&dir).expect("the snapshot reads back");
        assert_eq!(read.version, "v-test");
        assert_eq!(read.shader_list.len(), 1);
        assert_eq!(
            read.entries(crate::panel::Target {
                slot: Some(0),
                kind: dfl_types::outfit::Kind::Ornament
            })
            .map(|entries| entries[0].hash),
            Some(9)
        );
        assert!(
            read.entries_for(
                crate::panel::Target {
                    slot: Some(0),
                    kind: dfl_types::outfit::Kind::Armor
                },
                "hunter"
            )
            .is_none(),
            "another class's lists are not the titan's"
        );
        assert!(Snapshot::bytes(&dir) > 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
