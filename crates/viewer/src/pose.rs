//! Poses: joints turned away from the skeleton's rest pose. The vertex
//! shader blends each vertex's bone matrices, read from a small float
//! texture: posing re-uploads 72 matrices, never the meshes, and a texture
//! dodges the uniform space WebGL2 guarantees (72 `mat4` exceed it).

use std::{cell::RefCell, rc::Rc};

use tgx::{Bone, Local, Skeleton};
use three_d::{
    Context, InnerSpace, Interpolation, Mat3, Mat4, Matrix, Program, Quat, SquareMatrix, Texture2D,
    Vec3, Wrapping, degrees,
};

/// The bone a weapon is held by.
const RIGHT_GRIP: &str = "b_r_grip";

/// A joint turn, in degrees, about the axes of the rest pose (x toward the
/// guardian's left, y up, z forward), around the bone's rest position.
/// Applied about z, then x, then y; the bone's children follow.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub bone: String,
    pub degrees: [f32; 3],
}

/// Joints turned away from the rest pose; bones not named keep it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pose {
    pub joints: Vec<Joint>,
}

/// A pose applied to a skeleton: for each bone, the matrix taking rest
/// positions to posed ones.
#[derive(Debug, Clone, PartialEq)]
pub struct Rig {
    matrices: Vec<Mat4>,
    /// Each bone's position in the rest pose.
    rest: Vec<Vec3>,
    parents: Vec<Option<usize>>,
    /// The posed frame of the right hand's grip bone, where a weapon goes.
    right_grip: Option<Mat4>,
}

impl Rig {
    /// Joints naming no bone of `skeleton` are ignored.
    #[must_use]
    pub fn new(skeleton: &Skeleton, pose: &Pose) -> Self {
        let mut matrices: Vec<Mat4> = Vec::with_capacity(skeleton.bones.len());
        let mut rest = Vec::with_capacity(skeleton.bones.len());
        let mut parents = Vec::with_capacity(skeleton.bones.len());
        for bone in &skeleton.bones {
            let parent = bone.parent.map_or_else(Mat4::identity, |p| matrices[p]);
            let turn = pose
                .joints
                .iter()
                .filter(|joint| joint.bone == bone.name)
                .fold(Mat4::identity(), |turn, joint| {
                    turn * rotation(joint.degrees)
                });
            let pivot = Vec3::from(bone.translation);
            matrices.push(
                parent * Mat4::from_translation(pivot) * turn * Mat4::from_translation(-pivot),
            );
            rest.push(pivot);
            parents.push(bone.parent);
        }
        let right_grip = skeleton
            .index(RIGHT_GRIP)
            .map(|index| matrices[index] * rest_frame(&skeleton.bones[index]));
        Self {
            matrices,
            rest,
            parents,
            right_grip,
        }
    }

    /// The skeleton moved by an animation: `locals` holds each bone's
    /// transform in its parent's space, in skeleton order. Animations hold
    /// no weapon, so the rig has no grip: a weapon stays hidden.
    #[must_use]
    pub fn animated(skeleton: &Skeleton, locals: &[Local]) -> Self {
        let mut worlds: Vec<Mat4> = Vec::with_capacity(skeleton.bones.len());
        let mut matrices = Vec::with_capacity(skeleton.bones.len());
        for (bone, local) in skeleton.bones.iter().zip(locals) {
            let [x, y, z, w] = local.rotation;
            let frame = Mat4::from_translation(local.translation.into())
                * Mat4::from(Quat::new(w, x, y, z));
            let world = bone.parent.map_or(frame, |p| worlds[p] * frame);
            // Rest positions go to posed ones: back to the bone's frame,
            // then out to where the animation puts it.
            let to_bone = rest_frame(bone).invert().unwrap_or_else(Mat4::identity);
            matrices.push(world * to_bone);
            worlds.push(world);
        }
        Self {
            matrices,
            rest: skeleton
                .bones
                .iter()
                .map(|bone| Vec3::from(bone.translation))
                .collect(),
            parents: skeleton.bones.iter().map(|bone| bone.parent).collect(),
            right_grip: None,
        }
    }

    /// The joints that give this pose back through [`Rig::new`]: for each
    /// bone turned by 0.1° or more, its angles. Freezes an animation frame
    /// into a pose that can be edited (its translations are lost).
    #[must_use]
    pub fn joints(&self, skeleton: &Skeleton) -> Vec<Joint> {
        skeleton
            .bones
            .iter()
            .enumerate()
            .filter_map(|(index, bone)| {
                let turn = self.rotation_of_parent(index).transpose()
                    * rotation_part(self.matrices[index]);
                let degrees = euler(turn).map(|angle| (angle * 10.0).round() / 10.0);
                degrees.iter().any(|&angle| angle != 0.0).then(|| Joint {
                    bone: bone.name.clone(),
                    degrees,
                })
            })
            .collect()
    }

    /// The right hand's grip frame in this pose: from the bone's own axes
    /// to the world.
    pub(crate) fn right_grip(&self) -> Option<Mat4> {
        self.right_grip
    }

    /// The matrix of each bone, in skeleton order.
    #[must_use]
    pub fn matrices(&self) -> &[Mat4] {
        &self.matrices
    }

    /// Where bone `bone` (skeleton index) stands in this pose: its joint.
    #[must_use]
    pub fn position(&self, bone: usize) -> [f32; 3] {
        self.moved(bone, self.rest[bone].into())
    }

    /// Where `point`, given in the rest pose, goes when carried by bone
    /// `bone`.
    #[must_use]
    pub fn moved(&self, bone: usize, point: [f32; 3]) -> [f32; 3] {
        (self.matrices[bone] * Vec3::from(point).extend(1.0))
            .truncate()
            .into()
    }

    /// The angles of `bone`'s joint, now `degrees`, once the joint turns
    /// further so that the direction `from` (seen from the joint, in world
    /// space) points along `to`; by the shortest turn, so no added twist.
    #[must_use]
    pub fn turned(&self, bone: usize, degrees: [f32; 3], from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
        let world = arc(from.into(), to.into());
        turn_under(self.rotation_of_parent(bone), world, degrees)
    }

    /// The angles of a two-bone limb (`upper`, then `lower`, whose child
    /// `end` is the hand or foot), now `degrees`, that bring `end` to
    /// `target`: the limb keeps the plane it bends in, and stretches no
    /// further than straight.
    #[must_use]
    pub fn reach(
        &self,
        [upper, lower, end]: [usize; 3],
        degrees: [[f32; 3]; 2],
        target: [f32; 3],
    ) -> [[f32; 3]; 2] {
        let point = |bone| Vec3::from(self.position(bone));
        let (root, joint, tip) = (point(upper), point(lower), point(end));
        let (upper_length, lower_length) = ((joint - root).magnitude(), (tip - joint).magnitude());
        let to_target = Vec3::from(target) - root;
        if to_target.magnitude2() < f32::EPSILON || upper_length < f32::EPSILON {
            return degrees;
        }
        let along = to_target.normalize();
        let distance = to_target.magnitude().clamp(
            (upper_length - lower_length).abs() + REACH_SLACK,
            upper_length + lower_length - REACH_SLACK,
        );
        // The bend: the joint stays on its side of the root-target line.
        let mut side = (joint - root) - along * (joint - root).dot(along);
        if side.magnitude2() < f32::EPSILON {
            // Straight limb: bend it forward, like knees and elbows do.
            side = Vec3::unit_z() - along * along.z;
        }
        let side = side.normalize();
        let cos = ((upper_length.powi(2) + distance.powi(2) - lower_length.powi(2))
            / (2.0 * upper_length * distance))
            .clamp(-1.0, 1.0);
        let new_joint = root + (along * cos + side * (1.0 - cos * cos).sqrt()) * upper_length;

        let swing = arc(joint - root, new_joint - root);
        let upper_degrees = turn_under(self.rotation_of_parent(upper), swing, degrees[0]);
        // The lower bone's parent is the upper one, now swung.
        let moved_tip = root + swing * (tip - root);
        let bend = arc(moved_tip - new_joint, root + along * distance - new_joint);
        let lower_parent = swing * rotation_part(self.matrices[upper]);
        let lower_degrees = turn_under(lower_parent, bend, degrees[1]);
        [upper_degrees, lower_degrees]
    }

    fn rotation_of_parent(&self, bone: usize) -> Mat3 {
        self.parents[bone].map_or_else(Mat3::identity, |p| rotation_part(self.matrices[p]))
    }
}

/// How far short of straight a reaching limb stops, in meters: a fully
/// straight limb loses the plane it bends in.
const REACH_SLACK: f32 = 1e-3;

/// A bone's frame in the rest pose: from the bone's own axes to the world.
fn rest_frame(bone: &Bone) -> Mat4 {
    let [x, y, z, w] = bone.rotation;
    Mat4::from_translation(bone.translation.into()) * Mat4::from(Quat::new(w, x, y, z))
}

fn rotation_part(m: Mat4) -> Mat3 {
    Mat3::from_cols(m.x.truncate(), m.y.truncate(), m.z.truncate())
}

/// The shortest turn taking direction `from` to direction `to`.
fn arc(from: Vec3, to: Vec3) -> Mat3 {
    if from.magnitude2() < f32::EPSILON || to.magnitude2() < f32::EPSILON {
        return Mat3::identity();
    }
    Mat3::from(Quat::from_arc(from.normalize(), to.normalize(), None))
}

/// The angles of a joint, now `degrees`, turned by `world` in world space;
/// `parent` is the rotation of its parent's matrix. The joint turns in its
/// parent's frame: S = P·T(p)·D·T(-p), so a world turn W of the posed bone
/// gives D' = P⁻¹·W·P·D (P is rigid: its inverse is its transpose).
fn turn_under(parent: Mat3, world: Mat3, degrees: [f32; 3]) -> [f32; 3] {
    euler_near(
        parent.transpose() * world * parent * rotation3(degrees),
        degrees,
    )
}

/// The bone matrices the vertex shader reads: one row per bone, one texel
/// per matrix column. Shared by every part of a scene.
pub(crate) struct BoneTexture {
    texture: Texture2D,
    /// 0 for the rest pose: the shader then skips skinning.
    count: i32,
}

pub(crate) type SharedBones = Rc<RefCell<BoneTexture>>;

impl BoneTexture {
    /// The rest pose.
    pub(crate) fn new(context: &Context) -> Self {
        Self {
            texture: bone_texture(context, &[Mat4::identity()]),
            count: 0,
        }
    }

    pub(crate) fn set(&mut self, context: &Context, rig: Option<&Rig>) {
        // A weapon's own bones are not the guardian's: weapons are mounted
        // whole (`render::Placement::Mounted`), never skinned.
        match rig.map(Rig::matrices).filter(|m| !m.is_empty()) {
            Some(matrices) => {
                self.texture = bone_texture(context, matrices);
                self.count = i32::try_from(matrices.len()).expect("a few dozen bones");
            }
            None => self.count = 0,
        }
    }

    pub(crate) fn use_uniforms(&self, program: &Program) {
        if program.requires_uniform("boneMatrices") {
            program.use_texture("boneMatrices", &self.texture);
            program.use_uniform("boneCount", self.count);
        }
    }
}

fn bone_texture(context: &Context, matrices: &[Mat4]) -> Texture2D {
    // three-d uploads rows bottom-up: reversed, bone `i` is row `i` for
    // `texelFetch`.
    let data = matrices
        .iter()
        .rev()
        .flat_map(|m| [m.x, m.y, m.z, m.w].map(Into::into))
        .collect();
    Texture2D::new(
        context,
        &three_d::CpuTexture {
            data: three_d::TextureData::RgbaF32(data),
            width: 4,
            height: u32::try_from(matrices.len()).expect("a few dozen bones"),
            min_filter: Interpolation::Nearest,
            mag_filter: Interpolation::Nearest,
            mipmap: None,
            wrap_s: Wrapping::ClampToEdge,
            wrap_t: Wrapping::ClampToEdge,
            ..Default::default()
        },
    )
}

fn rotation([x, y, z]: [f32; 3]) -> Mat4 {
    Mat4::from_angle_y(degrees(y)) * Mat4::from_angle_x(degrees(x)) * Mat4::from_angle_z(degrees(z))
}

fn rotation3([x, y, z]: [f32; 3]) -> Mat3 {
    Mat3::from_angle_y(degrees(y)) * Mat3::from_angle_x(degrees(x)) * Mat3::from_angle_z(degrees(z))
}

/// The angles of [`rotation`] giving `m`: m = Ry·Rx·Rz, so its row 1 is
/// (cx·sz, cx·cz, −sx) and its column 2 is (sy·cx, −sx, cy·cx).
fn euler(m: Mat3) -> [f32; 3] {
    // cgmath matrices are column-major: m.c.r is row r of column c.
    let x = (-m.z.y).clamp(-1.0, 1.0).asin();
    let y = m.z.x.atan2(m.z.z);
    let z = m.x.y.atan2(m.y.y);
    [x, y, z].map(f32::to_degrees)
}

/// The angles of `m` closest to `near`: every turn has two sets of angles,
/// (x, y, z) and (180 − x, y + 180, z + 180); picking the nearer keeps
/// sliders from jumping between them.
fn euler_near(m: Mat3, near: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = euler(m);
    let other = [180.0 - x, y + 180.0, z + 180.0].map(wrap_degrees);
    let distance = |angles: [f32; 3]| -> f32 {
        angles
            .iter()
            .zip(near)
            .map(|(a, b)| wrap_degrees(a - b).abs())
            .sum()
    };
    if distance(other) < distance([x, y, z]) {
        other
    } else {
        [x, y, z]
    }
}

/// `degrees` within (−180, 180].
fn wrap_degrees(degrees: f32) -> f32 {
    let wrapped = (degrees + 180.0).rem_euclid(360.0) - 180.0;
    if wrapped <= -180.0 { 180.0 } else { wrapped }
}

#[cfg(test)]
mod tests {
    use three_d::{InnerSpace, Vec4};

    use super::*;

    fn bone(name: &str, parent: Option<usize>, translation: [f32; 3]) -> Bone {
        Bone {
            name: name.to_owned(),
            parent,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation,
            scale: 1.0,
        }
    }

    fn moved(rig: &Rig, bone: usize, point: [f32; 3]) -> Vec3 {
        (rig.matrices()[bone] * Vec3::from(point).extend(1.0)).truncate()
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).magnitude() < 1e-5
    }

    #[test]
    fn joints_turn_about_their_bone_and_carry_the_children() {
        let skeleton = Skeleton {
            bones: vec![
                bone("shoulder", None, [0.0, 1.0, 0.0]),
                bone("elbow", Some(0), [1.0, 1.0, 0.0]),
            ],
        };
        // The arm, pointing along +x, drops to point down; the forearm
        // then bends forward, in the axes of the rest pose.
        let pose = Pose {
            joints: vec![
                Joint {
                    bone: "shoulder".to_owned(),
                    degrees: [0.0, 0.0, -90.0],
                },
                Joint {
                    bone: "elbow".to_owned(),
                    degrees: [0.0, -90.0, 0.0],
                },
            ],
        };
        let rig = Rig::new(&skeleton, &pose);

        let elbow = moved(&rig, 0, [1.0, 1.0, 0.0]);
        assert!(close(elbow, Vec3::new(0.0, 0.0, 0.0)), "{elbow:?}");
        // At rest the forearm points along +x; turned -90° about y it points
        // along +z, which the shoulder's turn about z leaves alone.
        let hand = moved(&rig, 1, [2.0, 1.0, 0.0]);
        assert!(close(hand, Vec3::new(0.0, 0.0, 1.0)), "{hand:?}");
        // The root stays where it is.
        assert!(close(
            moved(&rig, 0, [0.0, 1.0, 0.0]),
            Vec3::new(0.0, 1.0, 0.0)
        ));
    }

    #[test]
    fn an_animation_frame_poses_like_the_joints_it_freezes_into() {
        let skeleton = Skeleton {
            bones: vec![
                bone("shoulder", None, [0.0, 1.0, 0.0]),
                bone("elbow", Some(0), [1.0, 1.0, 0.0]),
                bone("hand", Some(1), [2.0, 1.0, 0.0]),
            ],
        };
        let half = 0.5_f32.sqrt();
        let local = |rotation, translation| Local {
            rotation,
            translation,
        };
        let rest = [
            local([0.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            local([0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            local([0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ];
        let at_rest = Rig::animated(&skeleton, &rest);
        assert!(at_rest.matrices().iter().all(|m| close_to_identity(*m)));
        assert!(at_rest.joints(&skeleton).is_empty());

        // The shoulder drops a quarter turn about z, the elbow turns -90°
        // about y: the joints of `joints_turn_about_their_bone…`.
        let mut moved = rest;
        moved[0].rotation = [0.0, 0.0, -half, half];
        moved[1].rotation = [0.0, -half, 0.0, half];
        let animated = Rig::animated(&skeleton, &moved);
        let joints = animated.joints(&skeleton);
        let names: Vec<_> = joints.iter().map(|j| j.bone.as_str()).collect();
        assert_eq!(names, ["shoulder", "elbow"]);
        assert_eq!(joints[0].degrees, [0.0, 0.0, -90.0]);
        assert_eq!(joints[1].degrees, [0.0, -90.0, 0.0]);
        assert_eq!(animated.right_grip(), None);

        let posed = Rig::new(&skeleton, &Pose { joints });
        for (a, b) in animated.matrices().iter().zip(posed.matrices()) {
            for (a, b) in [(a.x, b.x), (a.y, b.y), (a.z, b.z), (a.w, b.w)] {
                assert!((a - b).magnitude() < 1e-5, "{a:?} against {b:?}");
            }
        }
    }

    fn close_to_identity(m: Mat4) -> bool {
        [
            (m.x, Vec4::unit_x()),
            (m.y, Vec4::unit_y()),
            (m.z, Vec4::unit_z()),
            (m.w, Vec4::unit_w()),
        ]
        .iter()
        .all(|(a, b)| (a - b).magnitude() < 1e-5)
    }

    #[test]
    fn angles_survive_a_round_trip_through_a_matrix() {
        for angles in [[10.0, -35.0, 60.0], [-80.0, 170.0, -120.0], [0.0, 0.0, 0.0]] {
            let back = euler(rotation3(angles));
            for (a, b) in angles.iter().zip(back) {
                assert!((a - b).abs() < 1e-3, "{angles:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn turns_keep_the_angles_nearest_the_previous_ones() {
        // A forearm folded past 90° keeps its bend instead of flipping to
        // the other set of angles for the same turn.
        let folded = [-135.0, 20.0, 0.0];
        let back = euler_near(rotation3(folded), folded);
        for (a, b) in folded.iter().zip(back) {
            assert!((a - b).abs() < 1e-3, "{folded:?} came back as {back:?}");
        }
    }

    #[test]
    fn a_reaching_limb_brings_its_end_to_the_target() {
        // An arm along +x from the shoulder, elbow at 1, hand at 2, bent a
        // little forward so it has a plane.
        let skeleton = Skeleton {
            bones: vec![
                bone("upper", None, [0.0, 0.0, 0.0]),
                bone("lower", Some(0), [1.0, 0.0, 0.1]),
                bone("end", Some(1), [2.0, 0.0, 0.0]),
            ],
        };
        let rig = Rig::new(&skeleton, &Pose::default());
        let target = [0.5, 1.2, 0.3];
        let [upper, lower] = rig.reach([0, 1, 2], [[0.0; 3]; 2], target);
        let posed = Rig::new(
            &skeleton,
            &Pose {
                joints: vec![
                    Joint {
                        bone: "upper".to_owned(),
                        degrees: upper,
                    },
                    Joint {
                        bone: "lower".to_owned(),
                        degrees: lower,
                    },
                ],
            },
        );
        let end = Vec3::from(posed.position(2));
        assert!(
            close_to(end, target.into(), 1e-3),
            "{end:?} from {upper:?}, {lower:?}"
        );
        // Bone lengths hold.
        let elbow = Vec3::from(posed.position(1));
        assert!((elbow.magnitude() - Vec3::new(1.0, 0.0, 0.1).magnitude()).abs() < 1e-4);
    }

    fn close_to(a: Vec3, b: Vec3, tolerance: f32) -> bool {
        (a - b).magnitude() < tolerance
    }

    #[test]
    fn dragging_a_child_turns_its_joint_under_a_turned_parent() {
        // The waist turns the upper body a quarter turn about y: the arm,
        // along +x at rest, now points along -z.
        let skeleton = Skeleton {
            bones: vec![
                bone("waist", None, [0.0, 0.0, 0.0]),
                bone("shoulder", Some(0), [0.0, 1.0, 0.0]),
                bone("elbow", Some(1), [1.0, 1.0, 0.0]),
            ],
        };
        let waist = Joint {
            bone: "waist".to_owned(),
            degrees: [0.0, 90.0, 0.0],
        };
        let rig = Rig::new(
            &skeleton,
            &Pose {
                joints: vec![waist.clone()],
            },
        );
        let shoulder = Vec3::from(rig.position(1));
        let elbow = Vec3::from(rig.position(2));
        assert!(
            close(elbow - shoulder, Vec3::new(0.0, 0.0, -1.0)),
            "{elbow:?}"
        );

        // Dragged straight up, the elbow ends above the shoulder.
        let degrees = rig.turned(1, [0.0; 3], (elbow - shoulder).into(), [0.0, 1.0, 0.0]);
        let posed = Rig::new(
            &skeleton,
            &Pose {
                joints: vec![
                    waist,
                    Joint {
                        bone: "shoulder".to_owned(),
                        degrees,
                    },
                ],
            },
        );
        let elbow = Vec3::from(posed.position(2));
        assert!(
            close(elbow, Vec3::new(0.0, 2.0, 0.0)),
            "{elbow:?} from {degrees:?}"
        );
    }
}
