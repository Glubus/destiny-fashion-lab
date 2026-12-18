//! The catalog API's replies, as the loaders read them.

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



/// The API sends the catalog entry plus `name` and presentation fields; the
/// catalog item is parsed from the same value (flattening breaks string map
/// keys like `dye_slots`).
pub(crate) fn parse_item(
    body: &str,
) -> Result<(String, Option<String>, CatalogItem), serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(body)?;
    let name = value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let icon = value
        .get("icon")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Ok((name, icon, serde_json::from_value(value)?))
}

#[derive(serde::Deserialize)]
pub(super) struct CatalogPage {
    pub(super) items: Vec<CatalogEntry>,
}

#[derive(serde::Deserialize)]
pub(super) struct CatalogEntry {
    pub(super) hash: u32,
}
