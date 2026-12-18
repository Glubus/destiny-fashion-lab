//! The armor set: catalog picks, downloads, and the batches the set adds up to.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use futures_util::future::join_all;
use tgx::{
    Clip, CoopTable, DyeAnimations, DyeLayer, DyeSource, EffectTable, Layer, MaterialProperties,
    PartKey, Skeleton, resolve_dyes,
};
use viewer::{Body, CatalogItem, Image, ItemGeometry, LoadedItem, Plates};

use crate::log::{detail, say};
use crate::store;


/// Rows of an iridescence lookup (128 rows, one per id) that hold data: a
/// row with pure magenta in it is filler for an id nobody knows.
pub(super) fn known_rows(image: &Image) -> [u32; 4] {
    let width = image.width as usize;
    let mut rows = [0u32; 4];
    for (row, pixels) in image.rgba.chunks_exact(width * 4).take(128).enumerate() {
        let filler = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 230 && pixel[1] < 25 && pixel[2] > 230);
        if !filler {
            rows[row / 32] |= 1 << (row % 32);
        }
    }
    rows
}
