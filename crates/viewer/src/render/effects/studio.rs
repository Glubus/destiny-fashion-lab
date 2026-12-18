//! The studio around the guardian: backdrop, floor and reflected
//! environment. Not in the original, which leaves the scene to the page.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::ssao::{SharedOcclusion, use_occlusion};

use three_d::{
    AmbientLight, Blend, ColorMapping, Context, Cull, DepthTest, DirectionalLight,
    EffectMaterialId, Environment, EnvironmentOptions, Gm, InnerSpace, Light, Mat4, Material,
    MaterialType, Program, RenderStates, Srgba, TextureCubeMap, ToneMapping, Vec3, Viewer,
    WriteMask, degrees, lights_shader_source, vec3,
};

/// Custom material ids, next to the gear materials'.
const BACKDROP_ID: u16 = 0x0110;
const FLOOR_ID: u16 = 0x0111;
/// Radius of the floor, in meters; it fades out well before its edge.
const FLOOR_RADIUS: f32 = 2.2;

/// Full-screen vignette behind everything: light behind the guardian,
/// dark at the edges, like the game's character screen.
pub struct Backdrop {
    /// Display (sRGB) colors: the backdrop skips tone and color mapping.
    pub center: Vec3,
    pub edge: Vec3,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self {
            center: vec3(0.27, 0.28, 0.31),
            edge: vec3(0.055, 0.06, 0.075),
        }
    }
}

impl Material for Backdrop {
    fn fragment_shader_source(&self, _lights: &[&dyn Light]) -> String {
        include_str!("../../shaders/backdrop.frag").to_owned()
    }

    fn id(&self) -> EffectMaterialId {
        EffectMaterialId(BACKDROP_ID)
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, _lights: &[&dyn Light]) {
        let viewport = viewer.viewport();
        #[expect(clippy::cast_precision_loss, reason = "viewport sizes are small")]
        let aspect = viewport.width as f32 / viewport.height.max(1) as f32;
        program.use_uniform("centerColor", self.center);
        program.use_uniform("edgeColor", self.edge);
        program.use_uniform("aspect", aspect);
    }

    fn render_states(&self) -> RenderStates {
        RenderStates {
            depth_test: DepthTest::Always,
            write_mask: WriteMask::COLOR,
            cull: Cull::None,
            blend: Blend::Disabled,
        }
    }

    fn material_type(&self) -> MaterialType {
        MaterialType::Opaque
    }
}

/// Matte floor that catches the lights and the key light's shadow, and
/// fades into the backdrop instead of ending on a hard edge.
pub struct FloorMaterial {
    /// Linear albedo.
    pub albedo: Vec3,
    /// Contact shadows around the feet.
    pub occlusion: SharedOcclusion,
}

impl Material for FloorMaterial {
    fn fragment_shader_source(&self, lights: &[&dyn Light]) -> String {
        let mut source = lights_shader_source(lights);
        source.push_str(ToneMapping::fragment_shader_source());
        source.push_str(ColorMapping::fragment_shader_source());
        source.push_str(include_str!("../../shaders/floor.frag"));
        source
    }

    fn id(&self) -> EffectMaterialId {
        EffectMaterialId(FLOOR_ID)
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, lights: &[&dyn Light]) {
        viewer.tone_mapping().use_uniforms(program);
        viewer.color_mapping().use_uniforms(program);
        program.use_uniform_if_required("cameraPosition", viewer.position());
        for (i, light) in lights.iter().enumerate() {
            light.use_uniforms(program, u32::try_from(i).expect("few lights"));
        }
        use_occlusion(program, &self.occlusion);
        program.use_uniform("albedo", self.albedo);
        program.use_uniform("radius", FLOOR_RADIUS);
    }

    fn render_states(&self) -> RenderStates {
        RenderStates {
            write_mask: WriteMask::COLOR,
            blend: Blend::TRANSPARENCY,
            cull: Cull::Back,
            ..Default::default()
        }
    }

    fn material_type(&self) -> MaterialType {
        MaterialType::Transparent
    }
}

pub type Floor = Gm<three_d::Mesh, FloorMaterial>;

/// A disc under the feet, a hair below the soles.
pub fn floor(context: &Context, occlusion: &SharedOcclusion) -> Floor {
    let mut mesh = three_d::Mesh::new(context, &three_d::CpuMesh::circle(64));
    // The circle lies in the xy plane, facing +z; lay it flat, facing up.
    mesh.set_transformation(
        Mat4::from_translation(vec3(0.0, -0.002, 0.0))
            * Mat4::from_angle_x(degrees(-90.0))
            * Mat4::from_scale(FLOOR_RADIUS),
    );
    Gm::new(
        mesh,
        FloorMaterial {
            albedo: vec3(0.014, 0.015, 0.018),
            occlusion: occlusion.clone(),
        },
    )
}

/// The studio lights. Directions are where the light travels; the camera
/// starts on +z, looking at the guardian's front.
pub struct Lights {
    /// Image-based light from [`environment`]: soft light and reflections.
    pub ambient: AmbientLight,
    /// Warm, from the front left and above; casts the shadows.
    pub key: DirectionalLight,
    /// Cool and weak, from the front right: lifts the key's shadows.
    pub fill: DirectionalLight,
    /// From behind on each side: outline the silhouette.
    pub rims: [DirectionalLight; 2],
}

impl Lights {
    #[must_use]
    pub fn new(context: &Context) -> Self {
        let rim = |x: f32| {
            DirectionalLight::new(
                context,
                5.0,
                Srgba::new(214, 228, 255, 255),
                vec3(x, -0.6, 1.4),
            )
        };
        Self {
            ambient: AmbientLight {
                intensity: 1.0,
                color: Srgba::new(200, 220, 255, 255),
                // A finer prefilter than three-d's default (128): polished
                // gold and chrome keep crisp highlights.
                environment: Some(Environment::new_with_options(
                    context,
                    &environment(context),
                    EnvironmentOptions {
                        prefilter_map_size: 256,
                        prefilter_sample_count: 512,
                        ..EnvironmentOptions::default()
                    },
                )),
            },
            key: DirectionalLight::new(
                context,
                4.2,
                Srgba::new(255, 244, 230, 255),
                vec3(1.2, -1.4, -0.8),
            ),
            fill: DirectionalLight::new(
                context,
                1.2,
                Srgba::new(185, 210, 255, 255),
                vec3(-1.5, -0.4, -1.0),
            ),
            rims: [rim(1.0), rim(-1.0)],
        }
    }

    #[must_use]
    pub fn all(&self) -> [&dyn Light; 5] {
        [
            &self.ambient,
            &self.key,
            &self.fill,
            &self.rims[0],
            &self.rims[1],
        ]
    }
}

/// A light source of the environment, seen from the guardian.
struct Softbox {
    /// Toward the softbox.
    direction: Vec3,
    /// Angular half-sizes, in radians: across, then along `elongation`.
    half_width: f32,
    half_height: f32,
    radiance: f32,
}

impl Softbox {
    /// Radiance seen in `direction`, with soft edges.
    fn radiance(&self, direction: Vec3) -> f32 {
        let azimuth = |d: Vec3| d.z.atan2(d.x);
        let elevation = |d: Vec3| d.y.asin();
        let mut across = (azimuth(direction) - azimuth(self.direction)).abs();
        if across > PI {
            across = TAU - across;
        }
        let across = across * elevation(direction).cos() / self.half_width;
        let along = (elevation(direction) - elevation(self.direction)).abs() / self.half_height;
        let edge = |t: f32| 1.0 - ((t - 0.88) / 0.12).clamp(0.0, 1.0);
        self.radiance * edge(across) * edge(along)
    }
}

/// Studio light probe: dim gradient (bright overhead, dark floor) with a
/// big softbox above, one at the key light, and two strip lights behind.
/// Metals reflect it; without one they render black.
pub fn environment(context: &Context) -> TextureCubeMap {
    const WIDTH: u32 = 1024;
    const HEIGHT: u32 = 512;
    const SKY: [f32; 3] = [0.38, 0.55, 1.0];
    const HORIZON: [f32; 3] = [0.17, 0.24, 0.45];
    const GROUND: [f32; 3] = [0.09, 0.085, 0.09];
    let softboxes = [
        Softbox {
            direction: vec3(0.0, 1.0, 0.25).normalize(),
            half_width: 0.6,
            half_height: 0.5,
            radiance: 3.5,
        },
        Softbox {
            direction: vec3(-1.2, 1.4, 0.8).normalize(),
            half_width: 0.35,
            half_height: 0.3,
            radiance: 7.0,
        },
        Softbox {
            direction: vec3(-0.9, 0.5, -1.0).normalize(),
            half_width: 0.08,
            half_height: 0.6,
            radiance: 7.0,
        },
        Softbox {
            direction: vec3(0.9, 0.5, -1.0).normalize(),
            half_width: 0.08,
            half_height: 0.6,
            radiance: 7.0,
        },
    ];
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    // Rows run from the top (+90°) down; columns follow three-d's
    // `u = atan2(z, x) / 2π + 0.5`.
    let data = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| {
            let up = 1.0 - (y as f32 + 0.5) / HEIGHT as f32 * 2.0;
            let elevation = up * FRAC_PI_2;
            let azimuth = ((x as f32 + 0.5) / WIDTH as f32 - 0.5) * TAU;
            let direction = vec3(
                elevation.cos() * azimuth.cos(),
                elevation.sin(),
                elevation.cos() * azimuth.sin(),
            );
            let base = if up >= 0.0 {
                lerp(HORIZON, SKY, up.sqrt())
            } else {
                lerp(HORIZON, GROUND, (-up).sqrt())
            };
            let boost: f32 = softboxes.iter().map(|s| s.radiance(direction)).sum();
            // Warm softboxes against the cool sky: gold keeps its highlights.
            [
                base[0] + boost * 1.0,
                base[1] + boost * 0.93,
                base[2] + boost * 0.82,
                1.0,
            ]
        })
        .collect();
    TextureCubeMap::new_from_equirectangular::<f32>(
        context,
        &three_d::CpuTexture {
            data: three_d::TextureData::RgbaF32(data),
            width: WIDTH,
            height: HEIGHT,
            ..Default::default()
        },
    )
}
