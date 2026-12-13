//! Characterization tests: synthetic containers end to end, and a real helmet
//! from the Bungie CDN (ignored by default).

use serde_json::{Value, json};
use tgx::{
    Body, Container, DecodeOptions, Error, Gear, GearAsset, Lod, RenderMetadata, decode_geometry,
};

/// Builds a TGXM container: header, entry table, then the file data.
fn tgxm(identifier: &str, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let table = 272;
    let mut data_offset = table + 272 * files.len();
    let mut out = Vec::new();
    out.extend_from_slice(b"TGXM");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(table).unwrap().to_le_bytes());
    out.extend_from_slice(&u32::try_from(files.len()).unwrap().to_le_bytes());
    out.extend_from_slice(&padded(identifier));
    for (name, data) in files {
        out.extend_from_slice(&padded(name));
        out.extend_from_slice(&u32::try_from(data_offset).unwrap().to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        data_offset += data.len();
    }
    for (_, data) in files {
        out.extend_from_slice(data);
    }
    out
}

fn padded(name: &str) -> [u8; 256] {
    let mut field = [0; 256];
    field[..name.len()].copy_from_slice(name.as_bytes());
    field
}

fn shorts(values: &[i16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn element(kind: &str, semantic: &str, index: u32, normalized: bool) -> Value {
    json!({
        "type": format!("_vertex_format_attribute_{kind}"),
        "semantic": format!("_tfx_vb_semantic_{semantic}"),
        "semantic_index": index,
        "normalized": normalized,
        "offset": 99,
    })
}

fn stage_part(start_index: usize, index_count: usize, lod: u32, flags: u32) -> Value {
    json!({
        "shader": { "type": 7, "static_textures": ["detail"] },
        "variant_shader_index": -1,
        "start_index": start_index,
        "index_count": index_count,
        "flags": flags,
        "gear_dye_change_color_index": 3,
        "primitive_type": 5,
        "lod_category": { "value": lod, "name": "lod" },
    })
}

/// Four vertices in a quad strip, positions as scaled shorts.
fn synthetic() -> Vec<u8> {
    let positions = shorts(&[
        // x, y, z, w
        0, 0, 0, 0, //
        100, 0, 0, 0, //
        0, 100, 0, 0, //
        100, 100, 200, 0,
    ]);
    let normals = shorts(&[
        // z up, w low bits = dye slot
        0,
        0,
        i16::MAX,
        2, //
        0,
        0,
        i16::MAX,
        3 | (5 << 3), //
        0,
        0,
        i16::MAX,
        7, //
        0,
        0,
        i16::MAX,
        0,
    ]);
    let stream0: Vec<u8> = positions
        .chunks(8)
        .zip(normals.chunks(8))
        .flat_map(|(p, n)| [p, n].concat())
        .collect();
    let stream1 = shorts(&[0, 0, i16::MAX, 0, 0, i16::MAX, i16::MAX, i16::MAX]);
    let indices = shorts(&[0, 1, 2, 3, -1, 0, 1, 2]);
    let colors = vec![255, 0, 0, 255, 0, 255, 0, 255];
    let metadata = json!({
        "render_model": { "render_meshes": [{
            "position_offset": [1.0, 2.0, 3.0],
            "position_scale": [0.01, 0.01, 0.01],
            "texcoord0_scale_offset": [0.5, 0.5, 0.25, 0.0],
            // Stage 0 draws parts 0 and 1, stage 8 (distortion) part 2.
            "stage_part_offsets": [0, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3],
            "index_buffer": { "file_name": "ib", "byte_size": indices.len(), "value_byte_size": 2 },
            "vertex_buffers": [
                { "file_name": "vb0", "byte_size": stream0.len(), "stride_byte_size": 16 },
                { "file_name": "vb1", "byte_size": stream1.len(), "stride_byte_size": 4 },
            ],
            "data_driven_vertex_buffer": { "file_name": "colors", "byte_size": 8, "stride_byte_size": 4 },
            "stage_part_list": [
                stage_part(0, 4, 0, 1),
                stage_part(0, 4, 4, 1), // LOD 1 only
                stage_part(5, 3, 0, 1), // drawn in stage 8 (distortion) only
            ],
            "stage_part_vertex_stream_layout_definitions": [{ "formats": [
                { "elements": [
                    element("short4", "position", 0, false),
                    element("short4", "normal", 0, true),
                ]},
                { "elements": [element("short2", "texcoord", 0, true)] },
            ]}],
            "bounding_volume": { "min_x": 1.0, "max_x": 2.0, "min_y": 2.0, "max_y": 3.0, "min_z": 3.0, "max_z": 5.0 },
        }]},
        "texture_plates": [],
    });
    tgxm(
        "1234567890-0",
        &[
            ("vb0", stream0),
            ("vb1", stream1),
            ("ib", indices),
            ("colors", colors),
            ("render_metadata.js", metadata.to_string().into_bytes()),
        ],
    )
}

fn assert_close(got: [f32; 3], want: [f32; 3]) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-5, "got {got:?}, want {want:?}");
    }
}

#[test]
fn reads_container_files() {
    let bytes = synthetic();
    let container = Container::parse(&bytes).expect("container");
    assert_eq!(container.version, 2);
    assert_eq!(container.identifier, "1234567890-0");
    let names: Vec<&str> = container.files().iter().map(|f| f.name).collect();
    assert_eq!(names, ["vb0", "vb1", "ib", "colors", "render_metadata.js"]);
    assert_eq!(
        container.file("colors"),
        Some(&[255, 0, 0, 255, 0, 255, 0, 255][..])
    );
}

#[test]
fn rejects_bad_containers() {
    let mut bytes = synthetic();
    assert!(matches!(
        Container::parse(&bytes[..100]),
        Err(Error::Truncated { .. })
    ));
    let last = bytes.len() - 1;
    bytes.truncate(last);
    assert!(matches!(
        Container::parse(&bytes),
        Err(Error::Truncated { .. })
    ));
    bytes[0] = b'X';
    assert!(matches!(Container::parse(&bytes), Err(Error::Magic(_))));
}

#[test]
fn decodes_vertices_and_parts() {
    let bytes = synthetic();
    let container = Container::parse(&bytes).expect("container");
    let metadata = RenderMetadata::from_container(&container).expect("metadata");
    let meshes = decode_geometry(&container, &metadata, &DecodeOptions::default()).expect("decode");
    let [mesh] = meshes.as_slice() else {
        panic!("one render mesh, got {}", meshes.len());
    };
    let v = &mesh.vertices;

    // Bungie (x, y, z) = raw × 0.01 + (1, 2, 3), stored Y up as (y, z, x).
    assert_close(v.positions[0], [2.0, 3.0, 1.0]);
    assert_close(v.positions[3], [3.0, 5.0, 2.0]);
    assert_close(v.normals[0], [0.0, 1.0, 0.0]);
    assert_eq!(v.dye_slots, [2, 3, 7, 0]);
    // uv0 = normalized × 0.5 + (0.25, 0); uv2 defaults to uv0 × 4.
    assert_eq!(v.uv0[3], [0.75, 0.5]);
    assert_eq!(v.uv2[3], [3.0, 2.0]);
    assert_eq!(v.colors[0], [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(v.colors[2], [0.0; 4]);

    // Part 1 is LOD 1 only, part 2 is drawn in a stage we skip.
    let [part] = mesh.parts.as_slice() else {
        panic!("one part kept, got {:?}", mesh.parts);
    };
    assert_eq!(part.index, 0);
    assert_eq!(part.triangles, [0, 1, 2, 2, 1, 3]);
    assert_eq!(part.render_stages, [0]);
    assert_eq!((part.dye.slot, part.dye.primary), (1, false));
    assert_eq!(part.static_textures, ["detail"]);
    assert!(!part.double_sided);

    let lod1 = DecodeOptions {
        lod: Lod::L1,
        ..DecodeOptions::default()
    };
    let meshes = decode_geometry(&container, &metadata, &lod1).expect("decode");
    let kept: Vec<usize> = meshes[0].parts.iter().map(|p| p.index).collect();
    assert_eq!(kept, [1], "lod_category_0 is not drawn at LOD 1");

    let distortion = DecodeOptions {
        render_stages: vec![8],
        ..DecodeOptions::default()
    };
    let meshes = decode_geometry(&container, &metadata, &distortion).expect("decode");
    let [part] = meshes[0].parts.as_slice() else {
        panic!("only the distortion part");
    };
    assert_eq!(part.triangles, [0, 1, 2]);
}

fn download(path: &str) -> Vec<u8> {
    let url = format!("https://www.bungie.net/common/destiny2_content/{path}");
    reqwest::blocking::get(&url)
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(|r| r.bytes())
        .unwrap_or_else(|e| panic!("GET {url}: {e}"))
        .to_vec()
}

/// Helm of Saint-14 (titan exotic helmet): `DestinyGearAssetsDefinition`
/// from the 245114.26.10.13.2000-1-bnet.66137 manifest.
fn saint14_asset() -> GearAsset {
    serde_json::from_value(json!({
        "gear": ["96d2b7d4a2a72ac1bf4b32715445a753.js"],
        "content": [{
            "platform": "mobile",
            "geometry": ["a029aaea4489a9ac4ac3892ed8116858.tgxm", "4fe6a8c62b75113e2cf5d410f032082a.tgxm"],
            "textures": [],
            "dye_index_set": { "geometry": [], "textures": [] },
            "male_index_set": { "geometry": [0], "textures": [] },
            "female_index_set": { "geometry": [1], "textures": [] },
        }],
    }))
    .expect("asset")
}

#[test]
#[ignore = "downloads from the Bungie CDN"]
fn decodes_a_real_helmet_within_its_bounds() {
    let asset = saint14_asset();
    let gear_bytes = download(&format!("geometry/gear/{}", asset.gear[0]));
    let gear: Gear = serde_json::from_slice(&gear_bytes).expect("gear file");

    for body in [Body::Male, Body::Female] {
        let files = asset.files(body).expect("mobile content");
        let [file] = files.geometry.as_slice() else {
            panic!("one geometry file for {body:?}: {files:?}");
        };
        let bytes = download(&format!("geometry/platform/mobile/geometry/{file}"));
        let container = Container::parse(&bytes).expect("container");
        assert_eq!(
            gear.geometry_hashes(body, 0),
            [container.identifier],
            "{body:?}"
        );

        let metadata = RenderMetadata::from_container(&container).expect("metadata");
        assert!(!metadata.texture_plates.is_empty());
        let meshes =
            decode_geometry(&container, &metadata, &DecodeOptions::default()).expect("decode");
        assert!(!meshes.is_empty());
        for mesh in &meshes {
            let bounds = mesh.bounding_volume.expect("bounding volume");
            let eps = 1e-4;
            for &[y, z, x] in &mesh.vertices.positions {
                assert!(
                    (bounds.min_x - eps..=bounds.max_x + eps).contains(&x),
                    "x {x}"
                );
                assert!(
                    (bounds.min_y - eps..=bounds.max_y + eps).contains(&y),
                    "y {y}"
                );
                assert!(
                    (bounds.min_z - eps..=bounds.max_z + eps).contains(&z),
                    "z {z}"
                );
            }
            assert!(!mesh.parts.is_empty());
            let count = u32::try_from(mesh.vertices.len()).expect("vertex count");
            for part in &mesh.parts {
                assert!(!part.triangles.is_empty(), "part {}", part.index);
                assert_eq!(part.triangles.len() % 3, 0);
                assert!(part.triangles.iter().all(|&i| i < count));
            }
        }
    }
}
