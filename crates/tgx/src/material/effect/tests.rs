use super::super::tfx::V4;
use super::dye::dye_constants;
use super::part::{EffectStage, EffectTexture};
use super::table::{
    EffectTable, MAGIC, STAGE_OPAQUE, STAGE_TRANSPARENT, USUAL_DETAIL_NORMAL_REMAP, VERSION,
};
use crate::{Error, MaterialProperties, PartKey};

struct Part<'a> {
    key: [u32; 3],
    stage: u8,
    textures: &'a [[u8; 2]],
    constants: &'a [V4],
    code: &'a [u8],
    program_constants: &'a [V4],
}

fn table(sources: &[&str], parts: &[Part<'_>], remaps: &[(u32, V4)]) -> Vec<u8> {
    let floats = |v: &[V4]| {
        v.iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let len16 = |n: usize| u16::try_from(n).unwrap().to_le_bytes();
    let mut out = MAGIC.to_vec();
    out.extend(VERSION.to_le_bytes());
    out.extend(u32::try_from(sources.len()).unwrap().to_le_bytes());
    for source in sources {
        out.extend(0x80F8_041D_u32.to_le_bytes());
        out.extend(u32::try_from(source.len()).unwrap().to_le_bytes());
        out.extend(source.as_bytes());
    }
    out.extend(u32::try_from(parts.len()).unwrap().to_le_bytes());
    for part in parts {
        out.extend(part.key.iter().flat_map(|v| v.to_le_bytes()));
        out.extend([part.stage, u8::try_from(part.textures.len()).unwrap()]);
        out.extend(0_u16.to_le_bytes());
        out.extend(len16(part.constants.len()));
        out.extend(len16(part.code.len()));
        out.extend(len16(part.program_constants.len()));
        out.extend(part.textures.iter().flatten());
        out.extend(floats(part.constants));
        out.extend(part.code);
        out.extend(floats(part.program_constants));
    }
    out.extend(u32::try_from(remaps.len()).unwrap().to_le_bytes());
    for (hash, remap) in remaps {
        out.extend(hash.to_le_bytes());
        out.extend(floats(&[*remap]));
    }
    out
}

const KEY: PartKey = PartKey {
    pattern: 7,
    start_index: 12,
    index_count: 30,
};

#[test]
fn a_program_writes_the_constants_from_the_clock_and_the_channels() {
    // cb0[1] = frac(time) * channel 0xc9ad2b80; cb0[0] stays static.
    let code = [
        0x4a, 0x01, 0x00, 0x1d, 0x5c, 0xc9, 0xad, 0x2b, 0x80, 0x03, 0x52, 0x01,
    ];
    let part = Part {
        key: [7, 12, 30],
        stage: STAGE_TRANSPARENT,
        textures: &[[10, 1], [11, 0]],
        constants: &[[2.0; 4], [9.0; 4]],
        code: &code,
        program_constants: &[],
    };
    let table = EffectTable::parse(&table(&["void game_pixel() {}"], &[part], &[])).unwrap();
    let [effect] = table.effects(&KEY) else {
        panic!("one effect")
    };
    assert_eq!(effect.stage, EffectStage::Transparent);
    assert_eq!(table.source(effect.shader), "void game_pixel() {}");
    assert_eq!(
        effect.textures,
        [
            EffectTexture {
                register: 10,
                srgb: true
            },
            EffectTexture {
                register: 11,
                srgb: false
            }
        ]
    );
    let mut constants = Vec::new();
    effect.constants(2.25, |channel| channel == 0xc9ad_2b80, &mut constants);
    assert_eq!(constants, [[2.0; 4], [0.25; 4]]);
    effect.constants(2.25, |_| false, &mut constants);
    assert_eq!(constants, [[2.0; 4], [0.0; 4]]);
    assert!(effect.animated());
}

#[test]
fn global_channels_are_full() {
    // cb0[0] = global channel 7.
    let part = Part {
        key: [7, 12, 30],
        stage: STAGE_OPAQUE,
        textures: &[],
        constants: &[[0.0; 4]],
        code: &[0x5d, 0x07, 0x52, 0x00],
        program_constants: &[],
    };
    let table = EffectTable::parse(&table(&[""], &[part], &[])).unwrap();
    let [effect] = table.effects(&KEY) else {
        panic!("one effect")
    };
    let mut constants = Vec::new();
    effect.constants(0.0, |_| false, &mut constants);
    assert_eq!(constants, [[1.0; 4]]);
}

#[test]
fn constant_programs_do_not_animate() {
    // cb0[0] = constant 0, whatever the time.
    let part = Part {
        key: [7, 12, 30],
        stage: STAGE_OPAQUE,
        textures: &[],
        constants: &[[0.0; 4]],
        code: &[0x42, 0x00, 0x52, 0x00],
        program_constants: &[[3.0; 4]],
    };
    let table = EffectTable::parse(&table(&[""], &[part], &[])).unwrap();
    let [effect] = table.effects(&KEY) else {
        panic!("one effect")
    };
    assert!(!effect.animated());
}

#[test]
fn parts_the_vm_cannot_run_are_left_out() {
    // 0x60 reads a texture's size, which the VM does not know.
    let unknown = Part {
        key: [7, 12, 30],
        stage: STAGE_OPAQUE,
        textures: &[],
        constants: &[],
        code: &[0x60, 0x00, 0x00, 0x52, 0x00],
        program_constants: &[],
    };
    let table = EffectTable::parse(&table(&[""], &[unknown], &[])).unwrap();
    assert!(table.effects(&KEY).is_empty());
}

#[test]
fn dyes_fill_their_channels_and_layers() {
    let mut properties = MaterialProperties {
        detail_diffuse_transform: [1.0; 4],
        ..MaterialProperties::default()
    };
    properties.primary_albedo_tint = [3.0; 4];
    properties.secondary_worn_material_parameters = [4.0; 4];
    let remap = [5.0; 4];
    let constants = dye_constants([None, Some((&properties, remap)), None]);
    // Cloth: channel 1, layers 2 and 3.
    assert_eq!(constants[3], [1.0; 4]);
    assert_eq!(constants[5], remap);
    assert_eq!(constants[9 + 2 * 9], [3.0; 4]);
    assert_eq!(constants[9 + 3 * 9 + 8], [4.0; 4]);
    assert_eq!(constants[0], [0.0; 4]);
}

#[test]
fn dyes_without_a_listed_remap_get_the_usual_one() {
    let table = EffectTable::parse(&table(&[], &[], &[(42, [6.0; 4])])).unwrap();
    assert_eq!(table.detail_normal_remap(42), [6.0; 4]);
    assert_eq!(table.detail_normal_remap(43), USUAL_DETAIL_NORMAL_REMAP);
}

#[test]
fn rejects_truncated_and_foreign_tables() {
    let bytes = table(&["x"], &[], &[]);
    assert!(matches!(
        EffectTable::parse(&bytes[..bytes.len() - 1]),
        Err(Error::Truncated { .. })
    ));
    assert!(matches!(
        EffectTable::parse(b"D2CP\x01\0\0\0"),
        Err(Error::Effect(_))
    ));
}
