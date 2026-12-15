//! Column-major 4x4 matrices and an orbit camera, no external math crate.

pub type Mat4 = [[f32; 4]; 4];

#[must_use]
pub fn perspective_rh_zo(fovy_rad: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fovy_rad * 0.5).tan();
    let z_range = far / (near - far);
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, z_range, -1.0],
        [0.0, 0.0, z_range * near, 0.0],
    ]
}

#[must_use]
pub fn look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Mat4 {
    let f = normalize(sub(target, eye));
    let s = normalize(cross(f, up));
    let u = cross(s, f);
    [
        [s[0], u[0], -f[0], 0.0],
        [s[1], u[1], -f[1], 0.0],
        [s[2], u[2], -f[2], 0.0],
        [-dot(s, eye), -dot(u, eye), dot(f, eye), 1.0],
    ]
}

#[must_use]
pub fn multiply(a: Mat4, b: Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for (col, out_col) in out.iter_mut().enumerate() {
        for (row, value) in out_col.iter_mut().enumerate() {
            *value = (0..4).map(|k| a[k][row] * b[col][k]).sum();
        }
    }
    out
}

#[must_use]
pub fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[must_use]
pub fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[must_use]
pub fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[must_use]
pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[must_use]
pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[must_use]
pub fn normalize(a: [f32; 3]) -> [f32; 3] {
    let length = dot(a, a).sqrt();
    if length < f32::EPSILON {
        [0.0, 1.0, 0.0]
    } else {
        scale(a, 1.0 / length)
    }
}

pub const FOV: f32 = 0.55;

pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: [f32; 3],
    pub radius: f32,
    home_yaw: f32,
    home_pitch: f32,
    home_distance: f32,
}

impl Camera {
    /// Frames a bounding box; the distance fits `radius` in the vertical FOV.
    pub fn framing(min: [f32; 3], max: [f32; 3]) -> Self {
        let center = scale(add(min, max), 0.5);
        let radius = (0.5 * dot(sub(max, min), sub(max, min)).sqrt()).max(0.25);
        let distance = radius / (FOV * 0.5).tan() * 1.15;
        Self {
            yaw: 0.45,
            pitch: 0.12,
            distance,
            target: center,
            radius,
            home_yaw: 0.45,
            home_pitch: 0.12,
            home_distance: distance,
        }
    }

    pub fn reset(&mut self) {
        self.yaw = self.home_yaw;
        self.pitch = self.home_pitch;
        self.distance = self.home_distance;
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx;
        self.pitch = (self.pitch + dy).clamp(-1.35, 1.35);
    }

    pub fn zoom(&mut self, factor: f32) {
        let min = self.radius * 0.6;
        let max = self.radius * 12.0;
        self.distance = (self.distance * factor).clamp(min, max);
    }

    #[must_use]
    pub fn eye(&self) -> [f32; 3] {
        let cp = self.pitch.cos();
        let offset = [
            self.distance * cp * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * cp * self.yaw.cos(),
        ];
        add(self.target, offset)
    }

    #[must_use]
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let eye = self.eye();
        let near = (self.radius * 0.04).max(0.005);
        let far = self.distance + self.radius * 6.0;
        let projection = perspective_rh_zo(FOV, aspect, near, far);
        let view = look_at_rh(eye, self.target, [0.0, 1.0, 0.0]);
        multiply(projection, view)
    }
}
