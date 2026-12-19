use serde_json::Value;
use tgx::{Mesh, Skin, Vertices};
use three_d::{Mat4, Vec3};

use super::{
    glb::{Buffer, pack},
    skin::posed,
};

fn vertices(positions: &[[f32; 3]], skin: Vec<Skin>) -> Vertices {
    let count = positions.len();
    Vertices {
        positions: positions.to_vec(),
        normals: vec![[1.0, 0.0, 0.0]; count],
        tangents: vec![[0.0; 4]; count],
        uv0: vec![[0.25, 0.75]; count],
        uv2: vec![[0.0; 2]; count],
        colors: vec![[0.0; 4]; count],
        dye_slots: vec![0; count],
        skin,
    }
}

fn skin(bone: u16, weight: f32) -> Skin {
    Skin {
        bones: [bone, 0, 0, 0],
        weights: [weight, 0.0, 0.0, 0.0],
    }
}

#[test]
fn a_pose_moves_the_vertices_by_their_bones_and_leaves_the_rest() {
    let moved = Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0));
    let turned = Mat4::from_angle_z(three_d::degrees(90.0));
    let bones = [Mat4::from_scale(1.0), moved, turned];
    let vertices = vertices(
        &[[1.0, 0.0, 0.0]; 4],
        vec![
            skin(1, 1.0),
            // No weight: stays.
            skin(1, 0.0),
            // A bone the skeleton lacks: stays.
            skin(9, 1.0),
            skin(2, 1.0),
        ],
    );
    let (positions, normals) = posed(&vertices, Some(&bones));
    let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
    assert!(near(positions[0], [1.0, 2.0, 0.0]), "{:?}", positions[0]);
    assert!(near(positions[1], [1.0, 0.0, 0.0]));
    assert!(near(positions[2], [1.0, 0.0, 0.0]));
    assert!(near(positions[3], [0.0, 1.0, 0.0]), "{:?}", positions[3]);
    // A translation leaves the normal; a quarter turn turns it.
    assert!(near(normals[0], [1.0, 0.0, 0.0]));
    assert!(near(normals[3], [0.0, 1.0, 0.0]), "{:?}", normals[3]);
}

#[test]
fn the_rest_pose_keeps_the_vertices() {
    let vertices = vertices(&[[1.0, 2.0, 3.0]], vec![skin(0, 1.0)]);
    let (positions, normals) = posed(&vertices, None);
    assert_eq!(positions, [[1.0, 2.0, 3.0]]);
    assert_eq!(normals, [[1.0, 0.0, 0.0]]);
}

#[test]
fn a_container_holds_its_document_and_bytes_aligned() {
    let mut buffer = Buffer::default();
    let mesh = Mesh {
        vertices: vertices(
            &[[0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [-1.0, 0.5, 0.0]],
            Vec::new(),
        ),
        parts: Vec::new(),
        bounding_volume: None,
    };
    let attributes = buffer.vertices(&mesh, None).attributes();
    let indices = buffer.indices(&[0, 1, 2]);
    let (accessors, views, bytes) = buffer.finish();
    assert_eq!(attributes["POSITION"], 0);
    assert_eq!(indices, 3);
    assert_eq!(accessors[0]["min"], serde_json::json!([-1.0, 0.0, 0.0]));
    assert_eq!(accessors[0]["max"], serde_json::json!([1.0, 2.0, 3.0]));
    assert_eq!(views.len(), 4);
    assert_eq!(bytes.len(), 3 * 12 * 2 + 3 * 8 + 3 * 4);

    let document = serde_json::json!({ "asset": { "version": "2.0" } }).to_string();
    let out = pack(&document, &bytes);
    let word = |at: usize| u32::from_le_bytes(out[at..at + 4].try_into().expect("four bytes"));
    assert_eq!(&out[0..4], b"glTF");
    assert_eq!(word(4), 2);
    assert_eq!(word(8) as usize, out.len());
    let json_length = word(12) as usize;
    assert_eq!(json_length % 4, 0);
    assert_eq!(&out[16..20], b"JSON");
    let parsed: Value =
        serde_json::from_slice(&out[20..20 + json_length]).expect("the document reads back");
    assert_eq!(parsed["asset"]["version"], "2.0");
    let bin = 20 + json_length;
    assert_eq!(&out[bin + 4..bin + 8], b"BIN\0");
    assert_eq!(word(bin) as usize, bytes.len().next_multiple_of(4));
    assert_eq!(out.len(), bin + 8 + word(bin) as usize);
}
