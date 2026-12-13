//! The JSON layout of the skeleton file.

use serde::Deserialize;

use super::Bone;
use crate::{
    Error,
    axes::{y_up, y_up_w},
};

#[derive(Deserialize)]
pub(super) struct File {
    pub(super) definition: Definition,
}

#[derive(Deserialize)]
pub(super) struct Definition {
    nodes: Vec<Node>,
    default_object_space_transforms: Vec<Transform>,
}

#[derive(Deserialize)]
struct Node {
    name: Name,
    parent_node_index: i64,
}

#[derive(Deserialize)]
struct Name {
    string: String,
}

#[derive(Deserialize)]
struct Transform {
    /// Quaternion `[x, y, z, w]`.
    r: [f32; 4],
    /// Translation `[x, y, z]`, then uniform scale.
    ts: [f32; 4],
}

impl Definition {
    /// The bones in file order, Y up.
    ///
    /// # Errors
    /// [`Error::Skeleton`] when the transforms do not match the nodes or a
    /// parent comes after its child.
    pub(super) fn into_bones(self) -> Result<Vec<Bone>, Error> {
        let Self {
            nodes,
            default_object_space_transforms: transforms,
        } = self;
        if nodes.len() != transforms.len() {
            return Err(Error::Skeleton("one rest transform per bone"));
        }
        nodes
            .into_iter()
            .zip(transforms)
            .enumerate()
            .map(|(index, (node, transform))| bone(index, node, &transform))
            .collect()
    }
}

fn bone(index: usize, node: Node, transform: &Transform) -> Result<Bone, Error> {
    // A negative parent index marks a root.
    let parent = usize::try_from(node.parent_node_index).ok();
    if parent.is_some_and(|p| p >= index) {
        return Err(Error::Skeleton("parents come before their children"));
    }
    let [tx, ty, tz, scale] = transform.ts;
    Ok(Bone {
        name: node.name.string,
        parent,
        rotation: y_up_w(transform.r),
        translation: y_up([tx, ty, tz]),
        scale,
    })
}
