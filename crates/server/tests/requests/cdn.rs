use std::{
    collections::HashMap,
    net::SocketAddr,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
};
use axum_test::{TestServer, TestServerConfig, Transport};
use cdn::{CdnCache, Upstream};
use dfl_types::cdn::CdnPath;
use image::ImageEncoder;
use loco_rs::{
    app::{AppContext, Hooks},
    boot::StartMode,
    environment::Environment,
    storage::Storage,
    testing::prelude::*,
};
use serde_json::{Value, json};
use serial_test::serial;
use server::app::App;

const GEAR: &str = "common/destiny2_content/geometry/gear/cached.js";
const GEOMETRY: &str = "common/destiny2_content/geometry/platform/mobile/geometry/cached.tgxm";

/// Forgets `path` and its re-encoded copy, so a test starts from nothing
/// whatever an earlier run stored.
async fn forget(storage: &Storage, path: &str) {
    for key in [path.to_owned(), format!("webp-v2/{path}")] {
        let _ = storage.delete(Path::new(&key)).await;
    }
}

async fn put(storage: &Storage, path: &str, bytes: &[u8]) {
    forget(storage, path).await;
    storage
        .upload(Path::new(path), &Bytes::copy_from_slice(bytes))
        .await
        .expect("stored");
}

/// A 64×64 RGBA gradient whose transparent pixels have colors.
fn rgba_pixels() -> Vec<u8> {
    (0..64u32 * 64)
        .flat_map(|i| {
            [
                (i % 64) as u8 * 4,
                (i / 64) as u8 * 4,
                200,
                (i % 3) as u8 * 127,
            ]
        })
        .collect()
}

fn png(pixels: &[u8]) -> Vec<u8> {
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut png,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::NoFilter,
    )
    .write_image(pixels, 64, 64, image::ExtendedColorType::Rgba8)
    .expect("png");
    png
}

/// A 64×64 RGB gradient as a JPEG, and the pixels it decodes to.
fn jpeg() -> (Vec<u8>, Vec<u8>) {
    let pixels: Vec<u8> = (0..64u32 * 64)
        .flat_map(|i| [(i % 64) as u8 * 4, (i / 64) as u8 * 4, 90])
        .collect();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .write_image(&pixels, 64, 64, image::ExtendedColorType::Rgb8)
        .expect("jpeg");
    let decoded = image::load_from_memory(&jpeg)
        .expect("decodable")
        .into_rgb8()
        .into_raw();
    (jpeg, decoded)
}

/// Mean absolute difference of two images' channels.
fn distance(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    total as f64 / a.len() as f64
}

#[tokio::test]
#[serial]
async fn serves_stored_files_without_asking_bungie() {
    request::<App, _, _>(|request, ctx| async move {
        put(&ctx.storage, GEAR, b"{}").await;

        let response = request.get(&format!("/cdn/{GEAR}")).await;
        response.assert_status_ok();
        assert_eq!(response.as_bytes().as_ref(), b"{}");
        assert_eq!(response.header("content-type"), "application/json");
        assert_eq!(
            response.header("cache-control"),
            "public, max-age=31536000, immutable"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn bundles_files_in_the_order_asked() {
    request::<App, _, _>(|request, ctx| async move {
        put(&ctx.storage, GEAR, b"gear").await;
        put(&ctx.storage, GEOMETRY, b"geometry").await;

        let response = request
            .get(&format!("/cdn/bundle?files={GEOMETRY},{GEAR},{GEOMETRY}"))
            .await;
        response.assert_status_ok();
        let mut expected = Vec::new();
        for bytes in [&b"geometry"[..], b"gear", b"geometry"] {
            expected.extend_from_slice(&u32::try_from(bytes.len()).expect("small").to_le_bytes());
            expected.extend_from_slice(bytes);
        }
        assert_eq!(response.as_bytes().as_ref(), expected.as_slice());
        assert_eq!(
            response.header("cache-control"),
            "public, max-age=31536000, immutable"
        );

        for refused in [
            format!("/cdn/bundle?files={GEAR},Platform/Destiny2/Manifest/"),
            "/cdn/bundle?files=".to_owned(),
        ] {
            request.get(&refused).await.assert_status_not_found();
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn serves_every_texture_as_webp() {
    request::<App, _, _>(|request, ctx| async move {
        const CONTAINER: &str =
            "common/destiny2_content/geometry/platform/mobile/textures/webp.tgxm.bin";
        let pixels = rgba_pixels();
        let png = png(&pixels);
        let (jpeg, jpeg_pixels) = jpeg();
        let original = tgx::Container::new(
            2,
            "1234567890-0",
            vec![
                tgx::File {
                    name: "gradient",
                    data: &png,
                },
                tgx::File {
                    name: "photo",
                    data: &jpeg,
                },
            ],
        )
        .to_bytes()
        .expect("container");
        put(&ctx.storage, CONTAINER, &original).await;

        let response = request.get(&format!("/cdn/bundle?files={CONTAINER}")).await;
        response.assert_status_ok();
        let bundle = response.as_bytes();
        let container = tgx::Container::parse(&bundle[4..]).expect("container");

        // PNG: lossless, the same pixels, under transparent ones too.
        let gradient = container.require("gradient").expect("gradient");
        assert!(gradient.starts_with(b"RIFF"), "PNG re-encoded as WebP");
        assert!(gradient.len() < png.len());
        let decoded = image::load_from_memory(gradient).expect("decodable");
        assert_eq!(decoded.into_rgba8().as_raw(), &pixels);

        // JPEG: lossy, close to the JPEG's own pixels.
        let photo = container.require("photo").expect("photo");
        assert!(photo.starts_with(b"RIFF"), "JPEG re-encoded as WebP");
        let decoded = image::load_from_memory(photo)
            .expect("decodable")
            .into_rgb8();
        assert_eq!(decoded.dimensions(), (64, 64));
        assert!(distance(decoded.as_raw(), &jpeg_pixels) < 2.0);

        // The single-file route serves the same container.
        let single = request.get(&format!("/cdn/{CONTAINER}")).await;
        single.assert_status_ok();
        assert_eq!(single.as_bytes().as_ref(), &bundle[4..]);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn fails_on_a_texture_that_is_no_image() {
    request::<App, _, _>(|request, ctx| async move {
        const CONTAINER: &str =
            "common/destiny2_content/geometry/platform/mobile/textures/odd.tgxm.bin";
        let original = tgx::Container::new(
            2,
            "1234567890-0",
            vec![tgx::File {
                name: "odd",
                data: b"neither png nor jpeg",
            }],
        )
        .to_bytes()
        .expect("container");
        put(&ctx.storage, CONTAINER, &original).await;

        let response = request.get(&format!("/cdn/bundle?files={CONTAINER}")).await;
        assert_eq!(response.status_code(), 500);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn serves_icons_as_webp_and_compresses_only_the_rest() {
    request::<App, _, _>(|request, ctx| async move {
        const ICON: &str = "common/destiny2_content/icons/cached.jpg";
        let (jpeg, jpeg_pixels) = jpeg();
        put(&ctx.storage, ICON, &jpeg).await;
        let geometry = vec![7; 4096];
        put(&ctx.storage, GEOMETRY, &geometry).await;
        let get = |path: &str| {
            request
                .get(&format!("/cdn/{path}"))
                .add_header("accept-encoding", "gzip")
        };

        let icon = get(ICON).await;
        icon.assert_status_ok();
        assert_eq!(icon.header("content-type"), "image/webp");
        assert_eq!(icon.maybe_header("content-encoding"), None);
        let decoded = image::load_from_memory(icon.as_bytes())
            .expect("decodable")
            .into_rgb8();
        assert!(distance(decoded.as_raw(), &jpeg_pixels) < 2.0);

        let compressed = get(GEOMETRY).await;
        compressed.assert_status_ok();
        assert_eq!(compressed.header("content-encoding"), "gzip");
        assert!(compressed.as_bytes().len() < geometry.len());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn downloads_a_missing_file_once_then_serves_the_stored_copy() {
    request::<App, _, _>(|_request, ctx| async move {
        const GEOMETRY: &str =
            "common/destiny2_content/geometry/platform/mobile/geometry/fetched.tgxm";
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        let bungie = Router::new().route(
            &format!("/{GEOMETRY}"),
            get(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                async { "tgxm bytes" }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let cache: CdnCache =
            serde_json::from_value(json!({ "dir": "../../target/test-cdn-cache" }))
                .expect("cache settings");
        let upstream = Upstream::new(
            &format!("http://{}", listener.local_addr().expect("address")),
            &cache,
        );
        tokio::spawn(async move { axum::serve(listener, bungie).await });
        let _ = ctx.storage.delete(Path::new(GEOMETRY)).await;

        let path = CdnPath::parse(GEOMETRY).expect("geometry path");
        for _ in 0..2 {
            let bytes = cdn::fetch(&ctx.storage, &upstream, &path)
                .await
                .expect("fetched");
            assert_eq!(bytes.as_ref(), b"tgxm bytes");
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn refuses_paths_outside_the_viewer_folders() {
    request::<App, _, _>(|request, _ctx| async move {
        for path in [
            "/cdn/Platform/Destiny2/Manifest/",
            "/cdn/common/destiny2_content/geometry/gear/sub/file.js",
            // Destiny 1's manifest databases sit next to its viewer folders.
            "/cdn/common/destiny_content/sqlite/asset/asset_sql_content_6fe4d7d9b58c335d4d484ab081e3ef36.content",
            "/cdn/common/destiny_content/sqlite/en/world_sql_content_39adcbfdc2021172e8ccf4720ca76023.content",
            "/cdn/common/destiny_content/file.js",
            "/cdn/d1/Platform/Destiny/Manifest/",
        ] {
            request.get(path).await.assert_status_not_found();
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn serves_stored_destiny1_files() {
    request::<App, _, _>(|request, ctx| async move {
        const D1_GEAR: &str = "common/destiny_content/geometry/gear/cached.js";
        put(&ctx.storage, D1_GEAR, b"{}").await;

        let response = request.get(&format!("/cdn/{D1_GEAR}")).await;
        response.assert_status_ok();
        assert_eq!(response.as_bytes().as_ref(), b"{}");
    })
    .await;
}

// The abuse limits, against an app whose Bungie is a stand-in that counts
// its calls. File names tell it what to do: `missing…` is a 404, `slow…`
// answers after 300 ms, `hang…` after 3 s, `size<N>…` has N bytes.

const GEAR_DIR: &str = "common/destiny2_content/geometry/gear/";

pub(super) fn gear(name: &str) -> String {
    format!("{GEAR_DIR}{name}")
}

/// Bungie's stand-in: calls per path.
#[derive(Default)]
struct Fake {
    calls: Mutex<HashMap<String, usize>>,
}

impl Fake {
    fn calls(&self, path: &str) -> usize {
        let calls = self.calls.lock().expect("calls");
        calls.get(&format!("/{path}")).copied().unwrap_or(0)
    }
}

async fn bungie(State(fake): State<Arc<Fake>>, uri: Uri) -> Response {
    let name = uri.path().rsplit('/').next().unwrap_or_default().to_owned();
    *fake
        .calls
        .lock()
        .expect("calls")
        .entry(uri.path().to_owned())
        .or_default() += 1;
    if name.starts_with("missing") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if name.starts_with("slow") {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    if name.starts_with("hang") {
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let size = name
        .strip_prefix("size")
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .and_then(|digits| digits.parse::<usize>().ok());
    match size {
        Some(size) => vec![b'x'; size].into_response(),
        None => name.into_response(),
    }
}

pub(super) struct Site {
    pub(super) server: TestServer,
    ctx: AppContext,
    fake: Arc<Fake>,
    /// Keeps the cache folder until the test ends.
    _dir: tempfile::TempDir,
}

/// Boots the app with Bungie's stand-in behind `bungie_base_url`, and a
/// cache in `dir` whose settings `cache` overrides.
pub(super) async fn site(dir: tempfile::TempDir, mut cache: Value) -> Site {
    let fake = Arc::new(Fake::default());
    let router = Router::new().fallback(bungie).with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let base_url = format!("http://{}", listener.local_addr().expect("address"));
    tokio::spawn(async move { axum::serve(listener, router).await });

    let mut config = App::load_config(&Environment::Test)
        .await
        .expect("test config");
    let settings = config.settings.as_mut().expect("settings block");
    settings["bungie_base_url"] = json!(base_url);
    // Not a `cdn_cache` key, but the tests set it with the limits.
    if let Some(trusted) = cache
        .as_object_mut()
        .expect("overrides")
        .remove("trusted_proxies")
    {
        settings["trusted_proxies"] = trusted;
    }
    let section = settings["cdn_cache"].as_object_mut().expect("cdn_cache");
    section.insert("dir".into(), json!(dir.path()));
    for (key, value) in cache.as_object().expect("overrides") {
        section.insert(key.clone(), value.clone());
    }
    let boot = App::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .expect("app boots");
    let router = boot.router.expect("router");
    let server = TestServer::new_with_config(
        router.into_make_service_with_connect_info::<SocketAddr>(),
        // Over a socket, so that requests have a peer address.
        TestServerConfig {
            transport: Some(Transport::HttpRandomPort),
            ..TestServerConfig::default()
        },
    )
    .expect("test server");
    Site {
        server,
        ctx: boot.app_context,
        fake,
        _dir: dir,
    }
}

pub(super) fn cache_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

/// The lengths of the files of a bundle.
fn bundle_lengths(bundle: &[u8]) -> Vec<usize> {
    let mut lengths = Vec::new();
    let mut rest = bundle;
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_le_bytes(*length) as usize;
        lengths.push(length);
        rest = &after[length..];
    }
    assert!(rest.is_empty(), "well-formed bundle");
    lengths
}

#[tokio::test]
#[serial]
async fn a_bundle_loads_a_file_named_twice_once() {
    let site = site(cache_dir(), json!({})).await;
    let (a, b) = (gear("size10a.js"), gear("size20b.js"));

    let response = site
        .server
        .get(&format!("/cdn/bundle?files={a},{b},{a},{a}"))
        .await;
    response.assert_status_ok();
    assert_eq!(bundle_lengths(response.as_bytes()), [10, 20, 10, 10]);
    assert_eq!(site.fake.calls(&a), 1);
    assert_eq!(site.fake.calls(&b), 1);
}

#[tokio::test]
#[serial]
async fn a_bundle_past_the_file_or_byte_caps_is_refused() {
    // The test config allows 6 files and 262 144 bytes.
    let site = site(cache_dir(), json!({})).await;
    let small = gear("size5a.js");
    let big = gear("size100000a.js");
    let bundle = |files: &[&String]| {
        let files: Vec<&str> = files.iter().map(|file| file.as_str()).collect();
        format!("/cdn/bundle?files={}", files.join(","))
    };

    site.server
        .get(&bundle(&[&small; 6]))
        .await
        .assert_status_ok();
    let response = site.server.get(&bundle(&[&small; 7])).await;
    assert_eq!(response.status_code(), 400);

    // Two copies fit, three do not: repeats count against the cap.
    site.server
        .get(&bundle(&[&big, &big]))
        .await
        .assert_status_ok();
    let response = site.server.get(&bundle(&[&big, &big, &big])).await;
    assert_eq!(response.status_code(), 413);
    // So do distinct files adding up past it.
    let other = gear("size200000b.js");
    let response = site.server.get(&bundle(&[&big, &other])).await;
    assert_eq!(response.status_code(), 413);
}

#[tokio::test]
#[serial]
async fn a_file_bungie_does_not_have_is_asked_for_once() {
    let site = site(cache_dir(), json!({})).await;
    let missing = gear("missing1.js");

    for _ in 0..3 {
        site.server
            .get(&format!("/cdn/{missing}"))
            .await
            .assert_status_not_found();
    }
    site.server
        .get(&format!("/cdn/bundle?files={missing}"))
        .await
        .assert_status_not_found();
    assert_eq!(site.fake.calls(&missing), 1);

    // Another name is another question.
    let other = gear("missing2.js");
    site.server
        .get(&format!("/cdn/{other}"))
        .await
        .assert_status_not_found();
    assert_eq!(site.fake.calls(&other), 1);
}

#[tokio::test]
#[serial]
async fn concurrent_requests_for_one_file_share_one_download() {
    let site = site(cache_dir(), json!({})).await;
    let slow = gear("slow1.js");
    let url = format!("/cdn/{slow}");

    let responses =
        futures_util::future::join_all((0..6).map(|_| site.server.get(&url).into_future())).await;
    for response in &responses {
        response.assert_status_ok();
        assert_eq!(response.as_bytes().as_ref(), b"slow1.js");
    }
    assert_eq!(site.fake.calls(&slow), 1);

    // Then it is on disk.
    site.server.get(&url).await.assert_status_ok();
    assert_eq!(site.fake.calls(&slow), 1);
}

#[tokio::test]
#[serial]
async fn a_full_cache_refuses_new_downloads_and_keeps_serving_cached_files() {
    // 900 bytes cached already, counted from the disk at first use; the
    // outfit previews beside them are not.
    let dir = cache_dir();
    let old = gear("old.js");
    std::fs::create_dir_all(dir.path().join(GEAR_DIR)).expect("folders");
    std::fs::write(dir.path().join(&old), vec![b'o'; 900]).expect("cached file");
    std::fs::create_dir_all(dir.path().join("outfit-images")).expect("folders");
    std::fs::write(dir.path().join("outfit-images/preview.webp"), vec![0; 5000]).expect("preview");
    let site = site(dir, json!({ "max_total_bytes": 1000 })).await;
    let get = |path: &str| site.server.get(&format!("/cdn/{path}"));

    let response = get(&old).await;
    response.assert_status_ok();
    assert_eq!(response.as_bytes().len(), 900);
    assert_eq!(site.fake.calls(&old), 0);

    let first = gear("size50a.js");
    get(&first).await.assert_status_ok();
    // 950 + 100 would pass the quota: refused, and not kept.
    let refused = gear("size100b.js");
    let response = get(&refused).await;
    assert_eq!(response.status_code(), 503);
    assert!(
        !site
            .ctx
            .storage
            .exists(Path::new(&refused))
            .await
            .expect("exists")
    );
    // What still fits goes in, up to the byte.
    let second = gear("size50c.js");
    get(&second).await.assert_status_ok();

    // Full: Bungie is not even asked.
    let fresh = gear("size10d.js");
    assert_eq!(get(&fresh).await.status_code(), 503);
    assert_eq!(site.fake.calls(&fresh), 0);

    for cached in [&old, &first, &second] {
        let calls = site.fake.calls(cached);
        get(cached).await.assert_status_ok();
        assert_eq!(site.fake.calls(cached), calls);
    }
}

#[tokio::test]
#[serial]
async fn a_download_past_the_size_cap_is_aborted_and_not_kept() {
    let site = site(cache_dir(), json!({ "max_file_bytes": 1000 })).await;
    let (small, big) = (gear("size900a.js"), gear("size5000a.js"));

    site.server
        .get(&format!("/cdn/{small}"))
        .await
        .assert_status_ok();
    let response = site.server.get(&format!("/cdn/{big}")).await;
    assert_eq!(response.status_code(), 502);
    assert!(
        !site
            .ctx
            .storage
            .exists(Path::new(&big))
            .await
            .expect("exists")
    );
}

#[tokio::test]
#[serial]
async fn a_download_that_hangs_times_out() {
    let site = site(cache_dir(), json!({ "request_timeout_seconds": 1 })).await;
    let started = Instant::now();

    let response = site.server.get(&format!("/cdn/{}", gear("hang1.js"))).await;
    assert_eq!(response.status_code(), 502);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
#[serial]
async fn the_forwarded_for_of_a_peer_that_is_no_trusted_proxy_is_ignored() {
    // The test client connects from 127.0.0.1, outside the trusted network.
    let site = site(
        cache_dir(),
        json!({
            "rate_burst": 5,
            "rate_replenish_millis": 60_000,
            "trusted_proxies": ["10.0.0.0/8"],
        }),
    )
    .await;
    let cached = gear("cached-untrusted.js");
    site.ctx
        .storage
        .upload(Path::new(&cached), &Bytes::from_static(b"{}"))
        .await
        .expect("stored");
    let get = |forwarded_for: &str| {
        site.server
            .get(&format!("/cdn/{cached}"))
            .add_header("x-forwarded-for", forwarded_for)
    };

    for n in 0..5 {
        get(&format!("203.0.113.{n}")).await.assert_status_ok();
    }
    // Claiming yet another address does not give a new allowance.
    assert_eq!(get("203.0.113.99").await.status_code(), 429);
}

#[tokio::test]
#[serial]
async fn a_client_over_the_rate_limit_is_refused_by_its_address() {
    let site = site(
        cache_dir(),
        json!({ "rate_burst": 5, "rate_replenish_millis": 60_000 }),
    )
    .await;
    let cached = gear("cached-rate.js");
    site.ctx
        .storage
        .upload(Path::new(&cached), &Bytes::from_static(b"{}"))
        .await
        .expect("stored");
    let get = |forwarded_for: &str| {
        site.server
            .get(&format!("/cdn/{cached}"))
            .add_header("x-forwarded-for", forwarded_for)
    };

    for _ in 0..5 {
        get("203.0.113.9").await.assert_status_ok();
    }
    let refused = get("203.0.113.9").await;
    assert_eq!(refused.status_code(), 429);
    // Entries the client put in front of the proxy's do not count.
    assert_eq!(get("6.6.6.6, 203.0.113.9").await.status_code(), 429);
    // Another client has its own allowance.
    get("203.0.113.10").await.assert_status_ok();

    // IPv6 clients share one allowance per /64.
    for _ in 0..5 {
        get("2001:db8:1:2::1").await.assert_status_ok();
    }
    assert_eq!(get("2001:db8:1:2:ffff::7").await.status_code(), 429);
    get("2001:db8:1:3::1").await.assert_status_ok();
}
