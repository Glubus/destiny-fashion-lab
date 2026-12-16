//! The game's own materials of gear parts (`tgx::EffectTable`), in the
//! native POC: the table's DXBC is translated to GLSL by `tgx`, then to
//! WGSL here by naga, and drawn with what the web's host binds
//! (`viewer/src/game.rs`, `shaders/game_host.frag` and `game_opaque.frag`).
//!
//! The synth step is textual and small: the table's GLSL uses WebGL's
//! combined samplers and texture arrays, which naga's Vulkan GLSL frontend
//! has no syntax for, so its `uniform vec4 cbN[len]` become uniform blocks,
//! its `uniform sampler2D tN` become `texture2D` sampled through one
//! sampler, and the plate and detail arrays sample layer by layer.

/// Registers of the engine's sRGB textures: the diffuse plate (t0) and the
/// detail diffuse of each dye channel (t4, t6, t8).
const ENGINE_SRGB: u32 = 1 | 1 << 4 | 1 << 6 | 1 << 8;

/// Constant buffer slots of the viewer's own filling.
const SLOTS: [(u8, u32); 4] = [(0, 0), (7, 1), (12, 2), (13, 3)];

/// The registers whose texture the game reads linear or sRGB.
#[must_use]
pub fn srgb(registers: &[(u8, bool)]) -> u32 {
    registers
        .iter()
        .fold(ENGINE_SRGB, |mask, (register, srgb)| {
            let bit = 1 << register;
            if *srgb { mask | bit } else { mask & !bit }
        })
}

/// The WCSP source of a program (the table's index), or why it did not
/// translate.
pub fn translate(table: &tgx::EffectTable, index: usize) -> Result<String, String> {
    let host = include_str!("shaders/game_host.glsl");
    let program = rewrite(table.source(index));
    let epilogue = include_str!("shaders/game_epilogue.glsl");
    let source = format!("{host}{program}{epilogue}");
    let mut frontend = naga::front::glsl::Frontend::default();
    let options = naga::front::glsl::Options {
        stage: naga::ShaderStage::Fragment,
        defines: Default::default(),
    };
    let module = frontend
        .parse(&options, &source)
        .map_err(|error| format!("glsl program {index}: {error:?}"))?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator
        .validate(&module)
        .map_err(|error| format!("program {index}: {error:?}"))?;
    naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
        .map_err(|error| format!("program {index}: {error:?}"))
}

/// The table's GLSL, as naga's frontend takes it: Vulkan-style bindings.
fn rewrite(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut textures: Vec<String> = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("uniform vec4 cb")
            && let Some((slot, rest)) = rest.split_once('[')
            && let Some((len, _)) = rest.split_once(']')
            && let (Ok(slot), Ok(_)) = (slot.parse::<u8>(), len.parse::<u32>())
        {
            let binding = SLOTS
                .iter()
                .find(|(known, _)| *known == slot)
                .map_or(0, |(_, binding)| *binding);
            out.push_str(&format!(
                "layout(std140, set = 0, binding = {binding}) uniform Cb{slot} {{ vec4 cb{slot}[{len}]; }};\n"
            ));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("uniform sampler2D t")
            && let Ok(register) = rest.trim_end_matches(';').parse::<u32>()
        {
            textures.push(format!("t{register}"));
            out.push_str(&format!(
                "layout(set = 0, binding = {}) uniform texture2D t{register};\n",
                100 + register
            ));
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    for name in &textures {
        out = out.replace(
            &format!("texture({name}, "),
            &format!("texture(sampler2D({name}, gameSampler), "),
        );
    }
    out.replace("texture(gamePlates, ", "game_plates_layered(")
        .replace("texture(gameDetails, ", "game_details_layered(")
}
