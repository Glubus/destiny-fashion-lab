//! The studio's initial uniform values: the web viewer's light rig.

use super::{AMBIENT_SCALE, ENV_MIPS, FLOOR_RADIUS, StudioUniform, linear, linear8};
use crate::math;

/// The uniform block at creation: the rig when `enabled`, neutral otherwise.
pub(super) fn values(enabled: bool) -> StudioUniform {
    let mut values = StudioUniform {
        light_view_proj: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        key: [0.0; 4],
        key_color: [0.0; 4],
        fill: [0.0; 4],
        fill_color: [0.0; 4],
        rim0: [0.0; 4],
        rim1: [0.0; 4],
        rim_color: [0.0; 4],
        ambient: [0.0; 4],
        eye: [0.0; 4],
        params: [
            0.0,
            f32::from(u8::try_from(ENV_MIPS - 1).expect("few mips")),
            FLOOR_RADIUS,
            1.0,
        ],
        center: [0.0; 4],
        edge: [0.0; 4],
        screen: [1.0, 0.0, 0.0, 0.0],
        effects: [0.0; 4],
    };
    if enabled {
        // The web viewer's rig: warm key that casts, cool fill, two rims
        // from behind, and the probe's ambient.
        let light = |direction: [f32; 3], intensity: f32, color: [u8; 3]| {
            let direction = math::normalize(direction);
            let color = linear8(color);
            (
                [direction[0], direction[1], direction[2], intensity],
                [color[0], color[1], color[2], 1.0],
            )
        };
        let (key, key_color) = light([1.2, -1.4, -0.8], 4.2, [255, 244, 230]);
        let (fill, fill_color) = light([-1.5, -0.4, -1.0], 1.2, [185, 210, 255]);
        let (rim0, rim_color) = light([1.0, -0.6, 1.4], 5.0, [214, 228, 255]);
        let (rim1, _) = light([-1.0, -0.6, 1.4], 5.0, [214, 228, 255]);
        let ambient = linear8([200, 220, 255]);
        let center = linear([0.27, 0.28, 0.31]);
        let edge = linear([0.055, 0.06, 0.075]);
        values.key = key;
        values.key_color = key_color;
        values.fill = fill;
        values.fill_color = fill_color;
        values.rim0 = rim0;
        values.rim1 = rim1;
        values.rim_color = rim_color;
        values.ambient = [ambient[0], ambient[1], ambient[2], AMBIENT_SCALE];
        values.params[0] = 1.0;
        values.center = [center[0], center[1], center[2], 1.0];
        values.edge = [edge[0], edge[1], edge[2], 1.0];
    }
    values
}
