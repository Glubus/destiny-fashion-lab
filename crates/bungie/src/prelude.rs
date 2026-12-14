//! What the route modules share. Crate-internal: the public API is exported
//! once, at the crate root.

pub(crate) use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

pub(crate) use crate::{
    client::{Client, HTTP, read},
    error::Error,
};
