//! Renders armor to a PNG through a native window, for checking the viewer
//! outside the browser. Needs the server running (`cargo loco start`).
//!
//! An item may carry its own shader, `<item hash>@<shader hash>`, which wins
//! over `--shader`. `--size <width>x<height>` sets the image size.
//!
//! `cargo run -p viewer --example render -- <out.png> <item hash>... [--shader <hash>] [--weapon <hash>] [--female] [--yaw <radians>] [--zoom <factor>] [--focus x,y,z] [--joint <bone>:x,y,z]...`
//!
//! `--clip <name> --times t,t,…` renders an animation (`emote_clap`, …) at those
//! seconds, one PNG per time (`<out>` with `_<index>` before its extension).
//! Without `--clip`, `--times` sets the clock of the animated dyes and
//! effects. `--dye-animations <file>` gives the animated dyes' programs,
//! `--iridescence <png>` the iridescence lookup, `--coop <file>` the
//! cross-item rules, `--effects <file>` the game's own materials.
//!
//! `--joint` turns a skeleton bone (`b_l_upperarm`, …) by degrees about
//! the rest axes; repeat it to build a pose.
//!
//! `--glb <file>` also writes the armor as a glTF binary, in the pose given.
//!
//! `--items <dir>` reads each item from `<dir>/<hash>.json` (a catalog entry:
//! `hash`, `asset`, `dye_slots`, and `"game": "destiny1"` for Destiny 1
//! items) instead of the server, and downloads from bungie.net directly;
//! `--cache <dir>` keeps those downloads on disk. No server is needed then,
//! and Destiny 1 items render only this way.

use std::path::{Path, PathBuf};

use three_d::{SurfaceSettings, Window};
use viewer::{
    Body, CatalogItem, Cdn, CoopTable, DownloadStore, DyeAnimations, EffectTable, Image, Joint,
    LoadedItem, Pose, Rig, Scene,
};

const API: &str = "http://127.0.0.1:5150/api/items/";
const CDN: &str = "http://127.0.0.1:5150/cdn";
/// Origin of `--items` downloads.
const BUNGIE: &str = "https://www.bungie.net";
const SIZE: u32 = 768;

struct Args {
    out: String,
    items: Vec<String>,
    shader: Option<String>,
    /// A PNG iridescence lookup to draw iridescent dyes with.
    iridescence: Option<String>,
    /// The table of the animated dyes' programs.
    dye_animations: Option<String>,
    /// The table of the cross-item rules.
    coop: Option<String>,
    /// The table of the game's materials of gear parts.
    effects: Option<String>,
    size: (u32, u32),
    weapon: Option<String>,
    body: Body,
    yaw: f32,
    zoom: f32,
    focus: Option<[f32; 3]>,
    pose: Option<Pose>,
    clip: Option<String>,
    times: Vec<f32>,
    /// Where to write the glTF binary of the armor.
    glb: Option<String>,
    /// Folder of the item files, instead of the server.
    items_dir: Option<PathBuf>,
    /// Folder keeping bungie.net downloads of `--items` renders.
    cache: Option<PathBuf>,
}

fn args() -> Args {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .expect("usage: render <out.png> <item>... [--shader h] [--female] [--yaw r] [--zoom f] [--focus x,y,z]");
    let mut parsed = Args {
        out,
        items: Vec::new(),
        shader: None,
        iridescence: None,
        dye_animations: None,
        coop: None,
        effects: None,
        size: (SIZE, SIZE),
        weapon: None,
        body: Body::Male,
        yaw: 0.0,
        zoom: 1.0,
        focus: None,
        pose: None,
        clip: None,
        times: vec![0.0],
        glb: None,
        items_dir: None,
        cache: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--shader" => parsed.shader = args.next(),
            "--iridescence" => parsed.iridescence = args.next(),
            "--dye-animations" => parsed.dye_animations = args.next(),
            "--coop" => parsed.coop = args.next(),
            "--effects" => parsed.effects = args.next(),
            "--glb" => parsed.glb = args.next(),
            "--items" => parsed.items_dir = args.next().map(PathBuf::from),
            "--cache" => parsed.cache = args.next().map(PathBuf::from),
            "--size" => {
                let spec = args.next().expect("--size <width>x<height>");
                let (width, height) = spec.split_once('x').expect("--size <width>x<height>");
                parsed.size = (
                    width.parse().expect("width"),
                    height.parse().expect("height"),
                );
            }
            "--weapon" => parsed.weapon = args.next(),
            "--clip" => parsed.clip = args.next(),
            "--times" => {
                parsed.times = args
                    .next()
                    .expect("--times t,t,…")
                    .split(',')
                    .map(|t| t.parse().expect("time in seconds"))
                    .collect();
            }
            "--female" => parsed.body = Body::Female,
            "--yaw" => parsed.yaw = args.next().and_then(|y| y.parse().ok()).expect("yaw"),
            "--zoom" => parsed.zoom = args.next().and_then(|z| z.parse().ok()).expect("zoom"),
            "--joint" => {
                let spec = args.next().expect("--joint <bone>:x,y,z");
                let (bone, angles) = spec.split_once(':').expect("--joint <bone>:x,y,z");
                let degrees: Vec<f32> = angles
                    .split(',')
                    .map(|a| a.parse().expect("joint angle"))
                    .collect();
                parsed
                    .pose
                    .get_or_insert_with(Pose::default)
                    .joints
                    .push(Joint {
                        bone: bone.to_owned(),
                        degrees: degrees.try_into().expect("three joint angles"),
                    });
            }
            "--focus" => {
                let coords: Vec<f32> = args
                    .next()
                    .expect("focus")
                    .split(',')
                    .map(|c| c.parse().expect("focus coordinate"))
                    .collect();
                parsed.focus = Some(coords.try_into().expect("focus x,y,z"));
            }
            _ => parsed.items.push(arg),
        }
    }
    parsed
}

/// Downloads kept as one file per URL in a folder.
#[derive(Debug)]
struct DiskStore(PathBuf);

impl DiskStore {
    fn path(&self, url: &str) -> PathBuf {
        let name: String = url
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.0.join(name)
    }
}

impl DownloadStore for DiskStore {
    fn read(&self, url: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(url)).ok()
    }

    fn write(&self, url: &str, bytes: &[u8]) {
        let path = self.path(url);
        let partial = path.with_extension("partial");
        std::fs::create_dir_all(&self.0).expect("cache folder");
        std::fs::write(&partial, bytes).expect("cached download");
        std::fs::rename(&partial, &path).expect("cached download");
    }
}

/// The catalog entry of `hash`: from `items_dir` when given, else from the
/// server's API.
async fn catalog_item(items_dir: Option<&Path>, hash: &str) -> CatalogItem {
    let bytes = match items_dir {
        Some(dir) => std::fs::read(dir.join(format!("{hash}.json"))).expect("item file"),
        None => reqwest::get(format!("{API}{hash}"))
            .await
            .and_then(reqwest::Response::error_for_status)
            .expect("item from the API")
            .bytes()
            .await
            .expect("item body")
            .into(),
    };
    serde_json::from_slice(&bytes).expect("item JSON")
}

async fn load(cdn: &Cdn, items_dir: Option<&Path>, hash: &str, body: Body) -> LoadedItem {
    let item = catalog_item(items_dir, hash).await;
    cdn.load(&item, body).await.expect("item files")
}

fn main() {
    let args = args();
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let (items, shader, weapon, rig, clip) = runtime.block_on(async {
        let items_dir = args.items_dir.as_deref();
        let cdn = match (items_dir, &args.cache) {
            (None, _) => Cdn::server(CDN),
            (Some(_), None) => Cdn::new(BUNGIE),
            (Some(_), Some(cache)) => {
                Cdn::new(BUNGIE).with_store(std::sync::Arc::new(DiskStore(cache.clone())))
            }
        };
        let mut items = Vec::new();
        for spec in &args.items {
            let (hash, own_shader) = match spec.split_once('@') {
                Some((hash, shader)) => (hash, Some(shader)),
                None => (spec.as_str(), None),
            };
            let item = load(&cdn, items_dir, hash, args.body).await;
            let own_shader = match own_shader {
                Some(shader) => Some(load(&cdn, items_dir, shader, args.body).await),
                None => None,
            };
            items.push((item, own_shader));
        }
        let shader = match &args.shader {
            Some(hash) => Some(load(&cdn, items_dir, hash, args.body).await),
            None => None,
        };
        let weapon = match &args.weapon {
            Some(hash) => Some(load(&cdn, items_dir, hash, args.body).await),
            None => None,
        };
        // A weapon needs the skeleton's hand, even in the rest pose.
        let skeleton = match (&args.pose, &weapon, &args.clip) {
            (None, None, None) => None,
            _ => Some(cdn.skeleton().await.expect("skeleton")),
        };
        let rig = skeleton
            .as_ref()
            .map(|s| Rig::new(s, &args.pose.clone().unwrap_or_default()));
        let clip = match (&args.clip, skeleton) {
            (Some(name), Some(skeleton)) => {
                let clip = cdn.animation(name, &skeleton).await.expect("animation");
                Some((skeleton, clip))
            }
            _ => None,
        };
        (items, shader, weapon, rig, clip)
    });

    // Renders go to a texture (`Scene::snapshot`): the window only carries
    // the GL context, and stays hidden.
    let event_loop = winit::event_loop::EventLoop::new();
    let hidden = winit::window::WindowBuilder::new()
        .with_title("viewer")
        .with_visible(false)
        .with_inner_size(winit::dpi::PhysicalSize::new(args.size.0, args.size.1))
        .build(&event_loop)
        .expect("window");
    let window = Window::from_winit_window(hidden, event_loop, SurfaceSettings::default(), false)
        .expect("GL context");
    let mut scene = Scene::new(window.gl(), viewer::Quality::Full);
    if let Some(path) = &args.iridescence {
        let bytes = std::fs::read(path).expect("iridescence lookup file");
        scene.set_iridescence_lookup(&Image::decode(&bytes).expect("iridescence lookup image"));
    }
    if let Some(path) = &args.dye_animations {
        let bytes = std::fs::read(path).expect("dye animation file");
        scene.set_dye_animations(DyeAnimations::parse(&bytes).expect("dye animation table"));
    }
    if let Some(path) = &args.coop {
        let bytes = std::fs::read(path).expect("coop file");
        scene.set_coop(CoopTable::parse(&bytes).expect("coop table"));
    }
    if let Some(path) = &args.effects {
        let bytes = std::fs::read(path).expect("effects file");
        scene.set_effects(std::rc::Rc::new(
            EffectTable::parse(&bytes).expect("effect table"),
        ));
    }
    scene.set_pose(rig.as_ref());
    for (slot, (item, own_shader)) in items.iter().enumerate() {
        scene.set_slot(slot, Some(item), own_shader.as_ref().or(shader.as_ref()));
    }
    scene.set_weapon(weapon.as_ref(), None);
    if let Some(path) = &args.glb {
        let mut slots: [Option<(&LoadedItem, Option<&LoadedItem>)>; viewer::SLOTS] =
            Default::default();
        for (slot, (item, own_shader)) in items.iter().enumerate().take(viewer::SLOTS) {
            slots[slot] = Some((item, own_shader.as_ref().or(shader.as_ref())));
        }
        let bytes = scene.export_glb(slots, rig.as_ref());
        std::fs::write(path, &bytes).expect("glb written");
        println!("wrote {path} ({} bytes)", bytes.len());
    }
    scene.frame();
    scene.orbit(-args.yaw * 100.0, 0.0);
    if let Some(point) = args.focus {
        scene.focus(point);
    }
    scene.zoom(args.zoom);

    match &clip {
        Some((skeleton, clip)) => {
            for (index, &time) in args.times.iter().enumerate() {
                let rig = Rig::animated(skeleton, &clip.at(time));
                scene.set_pose(Some(&rig));
                scene.set_time(time);
                save(&mut scene, &indexed(&args.out, index), args.size);
            }
        }
        None if args.times.len() > 1 => {
            for (index, &time) in args.times.iter().enumerate() {
                scene.set_time(time);
                save(&mut scene, &indexed(&args.out, index), args.size);
            }
        }
        None => {
            scene.set_time(args.times[0]);
            save(&mut scene, &args.out, args.size);
        }
    }
}

/// `out` with `_<index>` before its extension.
fn indexed(out: &str, index: usize) -> String {
    match out.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}_{index}.{extension}"),
        None => format!("{out}_{index}"),
    }
}

fn save(scene: &mut Scene, out: &str, (width, height): (u32, u32)) {
    let pixels = scene.snapshot(width, height);
    let image = image::RgbaImage::from_raw(width, height, pixels).expect("image size");
    image.save(out).expect("png written");
    println!("wrote {out}");
}
