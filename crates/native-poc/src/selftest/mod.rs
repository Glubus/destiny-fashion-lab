//! `--ui-selftest`: the panel driven end to end with no window. The catalog
//! fills it, the renderer proves a reload changed the frame, and the layout
//! function proves the rail never covers the stage.

mod hover;
mod layout;
mod lists;
mod picker;
mod pose;
mod reload;
mod settings;
mod stage;

use std::error::Error;
use std::sync::Arc;

use gpui::RenderImage;

use crate::cli::Args;
use crate::{item, panel, store, ui};

/// Where the run writes its frames and its report.
const DIR: &str = "target/native-poc/after12";

/// The pass/fail tally and the report lines behind it.
#[derive(Default)]
struct Checks {
    log: Vec<String>,
    bounds: Vec<String>,
    pass: usize,
    fail: usize,
}

impl Checks {
    fn check(&mut self, name: &str, ok: bool, detail: &str) {
        if ok {
            self.pass += 1;
        } else {
            self.fail += 1;
        }
        self.log.push(format!(
            "{:<44} {} {}",
            name,
            if ok { "PASS" } else { "FAIL" },
            detail
        ));
    }

    /// One row of the layout table, for `bounds.tsv`.
    fn bound(&mut self, width: f32, name: &str, rect: panel::Rect) {
        self.bounds.push(format!(
            "{width}\t{name}\t{:.0}\t{:.0}\t{:.0}",
            rect.left,
            rect.right,
            rect.width()
        ));
    }

    fn finish(self) -> Result<(), Box<dyn Error>> {
        let (pass, fail) = (self.pass, self.fail);
        let mut text = format!("panel selftest: {pass} passed, {fail} failed, no window opened\n");
        text.push_str(&self.log.join("\n"));
        text.push('\n');
        std::fs::write(format!("{DIR}/selftest.log"), &text)?;
        std::fs::write(
            format!("{DIR}/bounds.tsv"),
            format!(
                "width\telement\tleft\tright\twidth\n{}\n",
                self.bounds.join("\n")
            ),
        )?;
        eprintln!("panel selftest: {pass} passed, {fail} failed -> {DIR}/selftest.log");
        Ok(())
    }
}

/// What the checks share: the command line, the real catalog's lists and
/// the panel they feed.
struct Ctx<'a> {
    args: &'a Args,
    origin: String,
    shaders: Vec<panel::Entry>,
    current_shader: panel::Entry,
    board: panel::Panel,
    slots: [Vec<panel::Entry>; 5],
}

impl<'a> Ctx<'a> {
    fn new(args: &'a Args) -> Self {
        let origin = args.origin.trim_end_matches('/').to_owned();
        let shaders = panel::fetch(&origin, "kind=shader&page_size=100");
        let current_shader = panel::Entry {
            hash: args.shader,
            name: "3 Connections".to_owned(),
            icon: None,
            ..panel::Entry::default()
        };
        let mut board = panel::Panel::new(
            &args.class,
            shaders.clone(),
            Some(current_shader.clone()),
            std::array::from_fn(|_| None),
        );
        board.slots[0] = Some(panel::Entry {
            hash: 0,
            name: "(catalog default)".to_owned(),
            icon: None,
            ..panel::Entry::default()
        });
        let mut slots: [Vec<panel::Entry>; 5] = std::array::from_fn(|_| Vec::new());
        for (index, slot) in panel::SLOTS.iter().enumerate() {
            slots[index] = panel::fetch(
                &origin,
                &format!(
                    "kind=armor&class={}&slot={slot}&page_size=100&exotic=false",
                    args.class
                ),
            );
        }
        Self {
            args,
            origin,
            shaders,
            current_shader,
            board,
            slots,
        }
    }

    /// The scene of the command line's class and shader, wearing `items`.
    fn load(&self, items: &[(String, u32)], rig: bool) -> Result<item::Scene, Box<dyn Error>> {
        item::load(
            &self.args.class,
            self.args.shader,
            &self.args.origin,
            items,
            self.args.iridescence,
            None,
            rig,
            self.args.game_shaders,
            false,
        )
    }

    /// A shell whose panel starts empty, on the real store's network.
    fn bare_shell(&self) -> ui::Shell {
        self.bare_shell_on(store::net().clone())
    }

    fn bare_shell_on(&self, net: Arc<store::Net>) -> ui::Shell {
        ui::Shell::new(
            net,
            panel::Panel::new(&self.args.class, Vec::new(), None, std::array::from_fn(|_| None)),
        )
    }

    /// A shell whose panel starts with the catalog's shaders.
    fn catalog_shell(&self) -> ui::Shell {
        ui::Shell::new(
            store::net().clone(),
            panel::Panel::new(
                &self.args.class,
                self.shaders.clone(),
                Some(self.current_shader.clone()),
                std::array::from_fn(|_| None),
            ),
        )
    }

    /// Where `pick` sits in the helmet list (the first row when absent).
    fn helmet_index(&self, pick: &panel::Entry) -> usize {
        self.slots[0]
            .iter()
            .position(|entry| entry.hash == pick.hash)
            .unwrap_or(0)
    }
}

/// FNV-1a: a short fingerprint of a frame or a file.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

/// The fingerprint of a stage image's pixels; 0 when it has none.
fn image_hash(image: &RenderImage) -> u64 {
    image
        .as_bytes(0)
        .map_or(0, |bytes| fnv(bytes.iter().copied()))
}

/// The fingerprint of a file, for the frame before/after a reload.
fn file_hash(path: &str) -> u64 {
    fnv(std::fs::read(path).unwrap_or_default())
}

pub fn run(args: &Args) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(DIR)?;
    let mut checks = Checks::default();
    let mut cx = Ctx::new(args);
    lists::slots_filled(&cx, &mut checks);
    lists::search_and_class(&mut cx, &mut checks);
    let equip = reload::equip(&mut cx, &mut checks)?;
    reload::click_equip(&cx, &equip, &mut checks);
    reload::click_random(&cx, &mut checks);
    reload::wired(&cx, &equip, &mut checks)?;
    reload::in_flight(&cx, &equip, &mut checks)?;
    reload::cache(&cx, &mut checks);
    lists::random_look(&mut cx, &mut checks);
    layout::widths(&mut checks);
    layout::phone(&mut checks);
    stage::bgra(&cx, &equip, &mut checks)?;
    stage::deterministic(&cx, &equip, &mut checks)?;
    stage::redraw(&cx, &mut checks);
    lists::typing(&mut cx, &equip, &mut checks);
    layout::columns_meet(&mut checks);
    stage::drag_refine(&cx, &equip, &mut checks);
    picker::families(&cx, &mut checks);
    picker::run(&cx, &mut checks);
    let mut posing = pose::Posing::new(&cx)?;
    posing.presets(&mut checks);
    posing.clip(&mut checks);
    hover::card(&cx, &mut checks);
    pose::emotes(&mut checks);
    posing.joint_drag(&mut checks);
    posing.orbit(&mut checks);
    settings::run(&cx, &mut checks)?;
    checks.finish()
}
