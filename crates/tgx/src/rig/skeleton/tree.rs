//! The skeleton: bones in parent-first order.

use super::{Bone, file::File};
use crate::{Error, io::json};

/// The guardian skeleton in its rest pose.
#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    /// In file order: the index vertices use. Parents come first.
    pub bones: Vec<Bone>,
}

impl Skeleton {
    /// Parses the skeleton file (JSON, possibly behind a byte order mark).
    ///
    /// # Errors
    /// [`Error::Json`] for invalid JSON, [`Error::Skeleton`] when the
    /// transforms do not match the nodes or a parent comes after its child.
    pub fn from_json(bytes: &[u8]) -> Result<Self, Error> {
        let file: File = json::from_slice_with_bom(bytes)?;
        Ok(Self {
            bones: file.definition.into_bones()?,
        })
    }

    /// Index of the bone named `name`.
    #[must_use]
    pub fn index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bones_y_up() {
        let json = br#"{"definition":{"nodes":[
            {"name":{"hash":1,"string":"b_pedestal"},"parent_node_index":-1},
            {"name":{"hash":2,"string":"b_pelvis"},"parent_node_index":0}],
          "default_object_space_transforms":[
            {"r":[0,0,0,1],"ts":[0,0,0,1]},
            {"r":[-0.5,-0.5,-0.5,0.5],"ts":[0.0118,0,1.034437,1]}]}}"#;
        let json = [b"\xEF\xBB\xBF".as_slice(), json].concat();
        let skeleton = Skeleton::from_json(&json).expect("skeleton");
        let pelvis = &skeleton.bones[1];
        assert_eq!(skeleton.index("b_pelvis"), Some(1));
        assert_eq!(pelvis.parent, Some(0));
        // Bungie's z (height) is y here.
        assert_eq!(pelvis.translation, [0.0, 1.034_437, 0.0118]);
        assert_eq!(pelvis.rotation, [-0.5, -0.5, -0.5, 0.5]);
    }

    #[test]
    fn rejects_children_before_parents() {
        let json = br#"{"definition":{"nodes":[
            {"name":{"string":"a"},"parent_node_index":1},
            {"name":{"string":"b"},"parent_node_index":-1}],
          "default_object_space_transforms":[
            {"r":[0,0,0,1],"ts":[0,0,0,1]},
            {"r":[0,0,0,1],"ts":[0,0,0,1]}]}}"#;
        assert!(matches!(Skeleton::from_json(json), Err(Error::Skeleton(_))));
    }
}
