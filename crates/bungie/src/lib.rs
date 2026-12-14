//! Client of the parts of the Bungie.net API that sign-in, the character
//! import and wearing an outfit in game use: the OAuth token endpoint, the
//! user's Destiny memberships, the Destiny 2 profile, item definitions and
//! the free socket plug insertion. Every call goes to
//! [`Config::base_url`], so tests point it at a local stand-in.

use std::{collections::HashMap, sync::LazyLock, time::Duration};

use dfl_types::guardian::{Body, Class};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

pub mod limiter;

/// `ErrorCode` of a successful answer.
const SUCCESS: i32 = 1;
const TIMEOUT: Duration = Duration::from_secs(15);

/// The one connection pool of all calls.
static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .unwrap_or_default()
});

/// Why a call to Bungie failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No answer: network failure or timeout.
    #[error("Bungie is unreachable")]
    Unreachable(#[source] reqwest::Error),
    /// An HTTP error status. A 4xx from the token endpoint means Bungie
    /// refuses the code or refresh token.
    #[error("Bungie answered {status}: {body}")]
    Status { status: u16, body: String },
    /// An answer whose envelope reports an error.
    #[error("Bungie error {code} {status}: {message}")]
    Api {
        code: i32,
        status: String,
        message: String,
        /// Seconds Bungie asks to wait before calling again; 0 when it does
        /// not say.
        throttle_seconds: u32,
    },
    /// `base_url` does not make a URL.
    #[error("`{url}` is not a URL")]
    BadUrl {
        url: String,
        #[source]
        source: url::ParseError,
    },
    /// An answer that is not the JSON documented.
    #[error("unexpected answer from Bungie")]
    Decode(#[source] serde_json::Error),
    /// An answer of the documented JSON with a part missing.
    #[error("unexpected answer from Bungie: {0}")]
    Malformed(String),
}

impl Error {
    /// Bungie understood the request and refused it, as opposed to being
    /// unreachable or failing. A 408 (timeout) or 429 (throttle) is Bungie
    /// asking to try again, not a refusal of the credentials: like a 5xx, it
    /// fails this request and nothing more.
    #[must_use]
    pub fn is_rejection(&self) -> bool {
        matches!(
            self,
            Self::Status { status, .. } if (400..500).contains(status) && !matches!(status, 408 | 429)
        )
    }

    /// The `ErrorCode` of the envelope, when Bungie sent one.
    #[must_use]
    pub const fn code(&self) -> Option<i32> {
        match self {
            Self::Api { code, .. } => Some(*code),
            _ => None,
        }
    }

    /// Bungie refuses an action because the application's OAuth scopes do
    /// not cover it ("Move or equip Destiny items"): `ApplicationDisallowedByScope`
    /// and `AccessNotPermittedByApplicationScope`, or the HTTP 401/403 that
    /// can carry them.
    #[must_use]
    pub fn is_missing_scope(&self) -> bool {
        match self {
            Self::Api { code, .. } => matches!(code, 2105 | 2108),
            Self::Status { status, .. } => matches!(status, 401 | 403),
            _ => false,
        }
    }

    /// How long Bungie wants us to wait when it throttles a call, `None`
    /// for any other failure: the `ThrottleLimitExceeded*` and
    /// `PerUser`/`PerApplication`/`PerEndpoint` throttle codes, the game
    /// server's own throttle, and HTTP 429.
    #[must_use]
    pub fn throttled(&self) -> Option<Duration> {
        match self {
            Self::Api {
                code: 31 | 35 | 36 | 37 | 51 | 54 | 55 | 56 | 57 | 1672,
                throttle_seconds,
                ..
            } => Some(Duration::from_secs(u64::from(*throttle_seconds))),
            Self::Status { status: 429, .. } => Some(Duration::ZERO),
            _ => None,
        }
    }
}

/// What the token endpoint hands out.
#[derive(Clone, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    /// Seconds.
    pub expires_in: i64,
    pub refresh_token: String,
    /// Seconds.
    pub refresh_expires_in: i64,
    /// The Bungie.net membership id of the user. Never empty: the token
    /// endpoint's answer without one is refused.
    #[serde(default)]
    pub membership_id: String,
}

/// Keeps the tokens out of logs.
impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens")
            .field("membership_id", &self.membership_id)
            .finish_non_exhaustive()
    }
}

/// A platform account of the user in Destiny 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinyMembership {
    /// 1 Xbox, 2 `PlayStation`, 3 Steam, 5 Stadia, 6 Epic.
    pub membership_type: i32,
    pub membership_id: String,
}

/// Who the access token belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memberships {
    /// The cross-save primary membership, else the first one; `None` for a
    /// user who never played Destiny 2.
    pub destiny: Option<DestinyMembership>,
    /// `Name#1234` where Bungie has one, else the best name available.
    pub display_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Envelope<T> {
    #[serde(default)]
    error_code: i32,
    #[serde(default)]
    error_status: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    throttle_seconds: u32,
    response: Option<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MembershipsAnswer {
    #[serde(default)]
    destiny_memberships: Vec<RawMembership>,
    primary_membership_id: Option<String>,
    bungie_net_user: Option<BungieNetUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMembership {
    membership_type: i32,
    membership_id: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    bungie_global_display_name: String,
    bungie_global_display_name_code: Option<i32>,
    #[serde(default)]
    cross_save_override: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BungieNetUser {
    #[serde(default)]
    unique_name: String,
    #[serde(default)]
    display_name: String,
}

impl MembershipsAnswer {
    /// With cross save every platform is listed, each pointing at the
    /// primary one: that is the account the characters live on.
    fn primary(&self) -> Option<&RawMembership> {
        let list = &self.destiny_memberships;
        self.primary_membership_id
            .as_deref()
            .and_then(|id| list.iter().find(|m| m.membership_id == id))
            .or_else(|| {
                list.iter()
                    .find(|m| m.cross_save_override == m.membership_type)
            })
            .or_else(|| list.first())
    }

    fn into_memberships(self) -> Memberships {
        let primary = self.primary();
        let global = primary
            .filter(|m| !m.bungie_global_display_name.is_empty())
            .map(|m| match m.bungie_global_display_name_code {
                Some(code) => format!("{}#{code:04}", m.bungie_global_display_name),
                None => m.bungie_global_display_name.clone(),
            });
        let name = global
            .or_else(|| {
                primary
                    .map(|m| m.display_name.clone())
                    .filter(|name| !name.is_empty())
            })
            .or_else(|| {
                let user = self.bungie_net_user.as_ref()?;
                [&user.unique_name, &user.display_name]
                    .into_iter()
                    .find(|name| !name.is_empty())
                    .cloned()
            })
            .unwrap_or_else(|| "Guardian".to_owned());
        Memberships {
            destiny: primary.map(|m| DestinyMembership {
                membership_type: m.membership_type,
                membership_id: m.membership_id.clone(),
            }),
            display_name: name,
        }
    }
}

/// The components of `GET /Destiny2/{type}/Profile/{id}/` that were asked
/// for; the others are absent.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// 200.
    characters: Option<Component<HashMap<String, Character>>>,
    /// 205.
    character_equipment: Option<Component<HashMap<String, ItemList>>>,
    /// 201: what the character carries, not worn.
    character_inventories: Option<Component<HashMap<String, ItemList>>>,
    /// 102: the vault and the other items of the account.
    profile_inventory: Option<Component<ItemList>>,
    /// 206.
    character_loadouts: Option<Component<HashMap<String, Loadouts>>>,
    /// Comes with 305: the profile-wide plug sets (shaders, ornaments the
    /// account unlocked).
    profile_plug_sets: Option<Component<PlugSets>>,
    /// Comes with 305: the plug sets of each character.
    character_plug_sets: Option<Component<HashMap<String, PlugSets>>>,
    /// 305 lives under `itemComponents.sockets`.
    item_components: Option<ItemComponents>,
    /// 800: the collectibles of the account.
    profile_collectibles: Option<Component<Collectibles>>,
    /// 800: the collectibles that depend on the character.
    character_collectibles: Option<Component<HashMap<String, Collectibles>>>,
}

/// Collectible hash (as a string) → state, of component 800.
#[derive(Debug, Default, Deserialize)]
struct Collectibles {
    #[serde(default)]
    collectibles: HashMap<String, CollectibleState>,
}

#[derive(Debug, Deserialize)]
struct CollectibleState {
    #[serde(default)]
    state: u32,
}

/// `DestinyCollectibleState.NotAcquired`: the account never got it.
const COLLECTIBLE_NOT_ACQUIRED: u32 = 1;

/// What an account has, as hashes of the profile's own vocabulary.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Holdings {
    /// Hashes of the items it carries, wears or stores, and of the plugs it
    /// unlocked (shaders, ornaments).
    pub items: Vec<u32>,
    /// Hashes of the collectibles it acquired.
    pub collectibles: Vec<u32>,
}

/// The reusable plugs of a plug set hash (`DestinyPlugSetDefinition`) and
/// whether the player can use each, as the profile reports them.
#[derive(Debug, Default, Deserialize)]
struct PlugSets {
    #[serde(default)]
    plugs: HashMap<String, Vec<PlugState>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlugState {
    plug_item_hash: u32,
    #[serde(default)]
    enabled: bool,
}

/// A component of the profile. Bungie keeps the private ones (inventories,
/// vault, loadouts) from an application whose OAuth scopes do not include
/// them: the component is there, without `data`.
#[derive(Debug, Deserialize)]
struct Component<T> {
    data: Option<T>,
    /// Bungie switched the component off.
    #[serde(default)]
    disabled: bool,
}

/// Why a private component of the profile cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withheld {
    /// Bungie sent the component without its data: the application lacks
    /// the scope "Read your Destiny 2 vault and inventory".
    MissingScope,
    /// Bungie reports the component as disabled (maintenance).
    Disabled,
}

impl<T> Component<T> {
    fn read(this: Option<&Self>) -> Result<&T, Withheld> {
        match this {
            Some(Self {
                data: Some(data), ..
            }) => Ok(data),
            Some(Self { disabled: true, .. }) => Err(Withheld::Disabled),
            _ => Err(Withheld::MissingScope),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct ItemComponents {
    sockets: Option<Component<HashMap<String, Sockets>>>,
}

/// One character of the profile (component 200).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub character_id: String,
    pub class_type: i32,
    #[serde(default)]
    pub gender_type: i32,
    #[serde(default)]
    pub light: i32,
    pub emblem_path: Option<String>,
    pub emblem_background_path: Option<String>,
    /// ISO 8601: sorts chronologically as text.
    #[serde(default)]
    pub date_last_played: String,
}

impl Character {
    /// `None` for a class type this site does not know.
    #[must_use]
    pub fn class(&self) -> Option<Class> {
        Class::from_class_type(self.class_type)
    }

    /// Bungie's `genderType` is 0 male, 1 female.
    #[must_use]
    pub fn body(&self) -> Body {
        if self.gender_type == 1 {
            Body::Female
        } else {
            Body::Male
        }
    }
}

#[derive(Debug, Deserialize)]
struct ItemList {
    #[serde(default)]
    items: Vec<Item>,
}

/// An item of the character's equipment (205), carried inventory (201) or
/// of the vault (102). Vault items sit in the vault bucket, whatever they
/// are.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub item_hash: u32,
    pub item_instance_id: Option<String>,
    pub bucket_hash: u32,
}

/// The loadouts of one character (component 206): one entry for each
/// in-game slot, saved or not.
#[derive(Debug, Default, Deserialize)]
struct Loadouts {
    #[serde(default)]
    loadouts: Vec<Loadout>,
}

/// One in-game loadout slot.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loadout {
    /// `DestinyLoadoutNameDefinition`; 0 on a slot never saved.
    #[serde(default)]
    pub name_hash: u32,
    #[serde(default)]
    pub items: Vec<LoadoutItem>,
}

impl Loadout {
    /// Slots never saved have no items; a slot saved without one of its
    /// items has an entry with instance id 0 there.
    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.items.iter().any(|item| item.instance().is_some())
    }
}

/// An item of a loadout, by instance, with the plug of each of its sockets.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadoutItem {
    /// A decimal string in Bungie's JSON; "0" for no item.
    #[serde(default, deserialize_with = "instance_id")]
    item_instance_id: String,
    /// By socket index; [`NO_PLUG`] where the loadout leaves the socket as
    /// it is.
    #[serde(default)]
    pub plug_item_hashes: Vec<u32>,
}

impl LoadoutItem {
    /// The item instance, `None` for an empty entry.
    #[must_use]
    pub fn instance(&self) -> Option<&str> {
        Some(self.item_instance_id.as_str()).filter(|id| !matches!(*id, "" | "0"))
    }
}

/// What `plugItemHashes` holds for a socket the loadout does not set (the
/// FNV-1 offset basis, Bungie's "no hash").
pub const NO_PLUG: u32 = 2_166_136_261;

/// An `int64` that Bungie writes as a string, a number or not at all.
fn instance_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Text(String),
        Number(u64),
    }
    Ok(match Option::<Id>::deserialize(deserializer)? {
        Some(Id::Text(text)) => text,
        Some(Id::Number(number)) => number.to_string(),
        None => String::new(),
    })
}

#[derive(Debug, Default, Deserialize)]
struct Sockets {
    #[serde(default)]
    sockets: Vec<Socket>,
}

/// One socket of an item (component 305): the plug it holds.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Socket {
    pub plug_hash: Option<u32>,
    #[serde(default = "enabled")]
    pub is_enabled: bool,
}

const fn enabled() -> bool {
    true
}

impl Profile {
    /// The characters, most recently played first. Empty when the profile
    /// is private.
    #[must_use]
    pub fn characters(&self) -> Vec<&Character> {
        let mut list: Vec<&Character> = self
            .characters
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .map(|data| data.values().collect())
            .unwrap_or_default();
        list.sort_by(|a, b| {
            b.date_last_played
                .cmp(&a.date_last_played)
                .then_with(|| a.character_id.cmp(&b.character_id))
        });
        list
    }

    #[must_use]
    pub fn character(&self, id: &str) -> Option<&Character> {
        self.characters
            .as_ref()?
            .data
            .as_ref()?
            .get(id)
            .filter(|c| c.character_id == id)
    }

    /// What the character wears and holds.
    #[must_use]
    pub fn equipment(&self, character_id: &str) -> &[Item] {
        self.character_equipment
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(character_id))
            .map_or(&[], |e| e.items.as_slice())
    }

    /// The saved in-game loadouts of the character, with their slot number
    /// (the position among the character's loadout slots).
    ///
    /// Resolving the instances of a loadout needs the character's
    /// inventory and the vault too, so all three components must be
    /// readable.
    ///
    /// # Errors
    /// [`Withheld`] when one of components 206, 201 and 102 is.
    pub fn saved_loadouts(&self, character_id: &str) -> Result<Vec<(usize, &Loadout)>, Withheld> {
        let loadouts = Component::read(self.character_loadouts.as_ref())?;
        Component::read(self.character_inventories.as_ref())?;
        Component::read(self.profile_inventory.as_ref())?;
        Ok(loadouts
            .get(character_id)
            .map(|c| c.loadouts.as_slice())
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter(|(_, loadout)| loadout.is_saved())
            .collect())
    }

    /// The item of an instance id among what the character wears, carries,
    /// and the vault.
    #[must_use]
    pub fn item_of_instance(&self, character_id: &str, instance_id: &str) -> Option<&Item> {
        let worn = self.equipment(character_id).iter();
        let carried = self
            .character_inventories
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(character_id))
            .map_or(&[][..], |list| list.items.as_slice())
            .iter();
        let vault = self
            .profile_inventory
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .map_or(&[][..], |list| list.items.as_slice())
            .iter();
        worn.chain(carried)
            .chain(vault)
            .find(|item| item.item_instance_id.as_deref() == Some(instance_id))
    }

    /// Whether the player has unlocked `plug_hash` among the plugs of the
    /// plug set `set_hash` (the profile's and the character's), `None`
    /// when the profile has no plug-set data to tell.
    #[must_use]
    pub fn plug_unlocked(&self, character_id: &str, set_hash: u32, plug_hash: u32) -> Option<bool> {
        let profile = self
            .profile_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref());
        let character = self
            .character_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(character_id));
        if profile.is_none() && character.is_none() {
            return None;
        }
        let key = set_hash.to_string();
        let unlocked = [profile, character]
            .into_iter()
            .flatten()
            .filter_map(|sets| sets.plugs.get(&key))
            .flatten()
            .any(|plug| plug.plug_item_hash == plug_hash && plug.enabled);
        Some(unlocked)
    }

    /// Everything the account owns that the profile lists: the items of the
    /// vault, of the inventory and worn by each character (102, 201, 205),
    /// the plugs its plug sets mark `enabled` (305: the profile's and each
    /// character's) and the collectibles whose state is not "not acquired"
    /// (800).
    ///
    /// # Errors
    /// [`Withheld`] when the vault or an inventory is: without them the
    /// answer would look like an empty account. Plug sets and collectibles
    /// that are absent just add nothing.
    pub fn holdings(&self) -> Result<Holdings, Withheld> {
        let vault = Component::read(self.profile_inventory.as_ref())?;
        let carried = Component::read(self.character_inventories.as_ref())?;
        let worn = Component::read(self.character_equipment.as_ref())?;
        let lists = std::iter::once(vault)
            .chain(carried.values())
            .chain(worn.values());
        let mut items: Vec<u32> = lists
            .flat_map(|list| list.items.iter().map(|item| item.item_hash))
            .collect();

        let profile_sets = self
            .profile_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref());
        let character_sets = self
            .character_plug_sets
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .into_iter()
            .flat_map(HashMap::values);
        items.extend(
            profile_sets
                .into_iter()
                .chain(character_sets)
                .flat_map(|sets| sets.plugs.values().flatten())
                .filter(|plug| plug.enabled)
                .map(|plug| plug.plug_item_hash),
        );

        let profile_collectibles = self
            .profile_collectibles
            .as_ref()
            .and_then(|c| c.data.as_ref());
        let character_collectibles = self
            .character_collectibles
            .as_ref()
            .and_then(|c| c.data.as_ref())
            .into_iter()
            .flat_map(HashMap::values);
        let collectibles = profile_collectibles
            .into_iter()
            .chain(character_collectibles)
            .flat_map(|set| set.collectibles.iter())
            .filter(|(_, c)| c.state & COLLECTIBLE_NOT_ACQUIRED == 0)
            .filter_map(|(hash, _)| hash.parse().ok())
            .collect();
        Ok(Holdings {
            items,
            collectibles,
        })
    }

    /// The sockets of an item instance.
    #[must_use]
    pub fn sockets(&self, instance_id: &str) -> &[Socket] {
        self.item_components
            .as_ref()
            .and_then(|c| c.sockets.as_ref())
            .and_then(|c| c.data.as_ref())
            .and_then(|data| data.get(instance_id))
            .map_or(&[], |s| s.sockets.as_slice())
    }
}

/// Credentials of the application registered at bungie.net/en/Application
/// (confidential OAuth client).
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Credentials {
    pub api_key: String,
    pub client_id: String,
    pub client_secret: String,
}

impl Credentials {
    /// Whether every credential is set.
    #[must_use]
    pub fn configured(&self) -> bool {
        [&self.api_key, &self.client_id, &self.client_secret]
            .iter()
            .all(|value| !value.trim().is_empty())
    }
}

/// Keeps the secrets out of logs.
impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("client_id", &self.client_id)
            .field("configured", &self.configured())
            .finish_non_exhaustive()
    }
}

/// What the client needs from the app's `settings:` block. It reads two of
/// the block's keys, so the app's settings flatten it into themselves.
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    /// Origin of the Bungie API and CDN, without a trailing slash.
    #[serde(rename = "bungie_base_url")]
    pub base_url: String,
    /// Bungie.net OAuth application; sign-in is off while it is empty.
    #[serde(default, rename = "bungie")]
    pub credentials: Credentials,
}

/// The application's credentials plus the origin to talk to.
#[derive(Clone)]
pub struct Client {
    base_url: String,
    api_key: String,
    client_id: String,
    client_secret: String,
}

/// Keeps the API key and the client secret out of logs.
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base_url", &self.base_url)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

impl Client {
    /// `None` while the Bungie credentials are not all set.
    #[must_use]
    pub fn new(config: &Config) -> Option<Self> {
        let credentials = &config.credentials;
        credentials.configured().then(|| Self {
            base_url: config.base_url.trim_end_matches('/').to_owned(),
            api_key: credentials.api_key.clone(),
            client_id: credentials.client_id.clone(),
            client_secret: credentials.client_secret.clone(),
        })
    }

    /// Where to send the user's browser to approve the application.
    ///
    /// # Errors
    /// When `bungie_base_url` is not a URL.
    pub fn authorize_url(&self, state: &str) -> Result<String, Error> {
        let base = format!("{}/en/OAuth/Authorize", self.base_url);
        reqwest::Url::parse_with_params(
            &base,
            [
                ("client_id", self.client_id.as_str()),
                ("response_type", "code"),
                ("state", state),
            ],
        )
        .map(String::from)
        .map_err(|source| Error::BadUrl { url: base, source })
    }

    /// Trades the code Bungie sent to the callback for tokens.
    ///
    /// # Errors
    /// [`Error`]; a rejection when the code is wrong, used or expired.
    pub async fn exchange_code(&self, code: &str) -> Result<Tokens, Error> {
        self.token(&[("grant_type", "authorization_code"), ("code", code)])
            .await
    }

    /// New tokens for a refresh token.
    ///
    /// # Errors
    /// [`Error`]; a rejection when the refresh token is revoked or expired.
    pub async fn refresh(&self, refresh_token: &str) -> Result<Tokens, Error> {
        self.token(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .await
    }

    async fn token(&self, form: &[(&str, &str)]) -> Result<Tokens, Error> {
        let response = HTTP
            .post(format!("{}/Platform/App/OAuth/Token/", self.base_url))
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .form(form)
            .send()
            .await
            .map_err(Error::Unreachable)?;
        let tokens: Tokens = read(response).await?;
        if tokens.membership_id.trim().is_empty() {
            return Err(Error::Malformed(
                "the token answer has no membership_id".to_owned(),
            ));
        }
        Ok(tokens)
    }

    /// The Destiny memberships and name of the user the token belongs to.
    ///
    /// # Errors
    /// [`Error`].
    pub async fn memberships(&self, access_token: &str) -> Result<Memberships, Error> {
        let answer: MembershipsAnswer = self
            .api(
                "/Platform/User/GetMembershipsForCurrentUser/".to_owned(),
                access_token,
            )
            .await?;
        Ok(answer.into_memberships())
    }

    /// The profile components listed in `components` (`200,205,305`).
    ///
    /// # Errors
    /// [`Error`].
    pub async fn profile(
        &self,
        access_token: &str,
        membership: (i32, &str),
        components: &str,
    ) -> Result<Profile, Error> {
        let (kind, id) = membership;
        self.api(
            format!("/Platform/Destiny2/{kind}/Profile/{id}/?components={components}"),
            access_token,
        )
        .await
    }

    /// The static definition of an item (`DestinyInventoryItemDefinition`),
    /// from Bungie's live manifest.
    ///
    /// # Errors
    /// [`Error`].
    pub async fn item_definition(&self, hash: u32) -> Result<ItemDefinition, Error> {
        self.api(
            format!("/Platform/Destiny2/Manifest/DestinyInventoryItemDefinition/{hash}/"),
            "",
        )
        .await
    }

    /// Puts a free plug (a shader, an ornament) into a socket of an item
    /// instance of a character: `POST /Destiny2/Actions/Items/InsertSocketPlugFree/`.
    /// Needs the scope "Move or equip Destiny items"; the character must be
    /// in orbit, a social space or offline.
    ///
    /// # Errors
    /// [`Error`]: see [`Error::is_missing_scope`] and [`Error::throttled`].
    pub async fn insert_socket_plug_free(
        &self,
        access_token: &str,
        membership: (i32, &str),
        character_id: &str,
        item_instance_id: &str,
        socket_index: usize,
        plug_item_hash: u32,
    ) -> Result<(), Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Request<'a> {
            plug: PlugEntry,
            item_id: &'a str,
            character_id: &'a str,
            membership_type: i32,
        }
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct PlugEntry {
            socket_index: usize,
            /// `DestinySocketArrayType.Default`.
            socket_array_type: u8,
            plug_item_hash: u32,
        }
        let request = HTTP
            .post(format!(
                "{}/Platform/Destiny2/Actions/Items/InsertSocketPlugFree/",
                self.base_url
            ))
            .json(&Request {
                plug: PlugEntry {
                    socket_index,
                    socket_array_type: 0,
                    plug_item_hash,
                },
                item_id: item_instance_id,
                character_id,
                membership_type: membership.0,
            });
        let _: serde::de::IgnoredAny = self.send(request, access_token).await?;
        Ok(())
    }

    async fn api<T: DeserializeOwned>(&self, path: String, access_token: &str) -> Result<T, Error> {
        let request = HTTP.get(format!("{}{path}", self.base_url));
        self.send(request, access_token).await
    }

    /// Sends a platform call and unwraps its envelope. A token is sent
    /// when `access_token` is not empty.
    async fn send<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        access_token: &str,
    ) -> Result<T, Error> {
        let request = request.header("X-API-Key", &self.api_key);
        let request = if access_token.is_empty() {
            request
        } else {
            request.bearer_auth(access_token)
        };
        let response = request.send().await.map_err(Error::Unreachable)?;
        let envelope: Envelope<T> = read_envelope(response).await?;
        if envelope.error_code != SUCCESS {
            return Err(envelope.into_error());
        }
        envelope
            .response
            .ok_or_else(|| Error::Malformed("no Response".to_owned()))
    }
}

impl<T> Envelope<T> {
    fn into_error(self) -> Error {
        Error::Api {
            code: self.error_code,
            status: self.error_status,
            message: self.message,
            throttle_seconds: self.throttle_seconds,
        }
    }
}

/// [`read`] for a platform call: an HTTP error status whose body is still
/// an envelope with an error code (Bungie answers some refusals, like a
/// token its scopes do not cover, that way) is that error, not a bare
/// status.
async fn read_envelope<T: DeserializeOwned>(
    response: reqwest::Response,
) -> Result<Envelope<T>, Error> {
    let status = response.status();
    if status.is_success() {
        return read(response).await;
    }
    let body = response.text().await.unwrap_or_default();
    match serde_json::from_str::<Envelope<serde::de::IgnoredAny>>(&body) {
        Ok(envelope) if envelope.error_code != 0 && envelope.error_code != SUCCESS => {
            Err(envelope.into_error())
        }
        _ => Err(Error::Status {
            status: status.as_u16(),
            body: body.chars().take(300).collect(),
        }),
    }
}

/// The parts of an item's `DestinyInventoryItemDefinition` that wearing an
/// outfit needs.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDefinition {
    /// 0 Titan, 1 Hunter, 2 Warlock, 3 any.
    #[serde(default)]
    pub class_type: i32,
    #[serde(default)]
    pub inventory: DefinitionInventory,
    #[serde(default)]
    pub sockets: DefinitionSockets,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionInventory {
    #[serde(default)]
    pub tier_type: i32,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionSockets {
    /// By socket index, as the sockets of the item instances (305).
    #[serde(default)]
    pub socket_entries: Vec<SocketEntry>,
}

/// What an item's definition says of one socket.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocketEntry {
    /// The plug the socket holds when nothing was chosen: the default
    /// shader, the default ornament, a perk; 0 for none.
    #[serde(default)]
    pub single_initial_item_hash: u32,
    /// The plug set (`DestinyPlugSetDefinition`) that lists what can go in.
    pub reusable_plug_set_hash: Option<u32>,
}

impl ItemDefinition {
    /// `inventory.tierType` of exotic items.
    const EXOTIC: i32 = 6;

    #[must_use]
    pub const fn is_exotic(&self) -> bool {
        self.inventory.tier_type == Self::EXOTIC
    }
}

async fn read<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, Error> {
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(Error::Status {
            status: status.as_u16(),
            body: body.chars().take(300).collect(),
        });
    }
    let body = response.bytes().await.map_err(Error::Unreachable)?;
    serde_json::from_slice(&body).map_err(Error::Decode)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn memberships(value: serde_json::Value) -> Memberships {
        serde_json::from_value::<MembershipsAnswer>(value)
            .expect("valid answer")
            .into_memberships()
    }

    #[test]
    fn picks_the_cross_save_primary_membership() {
        let found = memberships(json!({
            "destinyMemberships": [
                {
                    "membershipType": 1, "membershipId": "10", "displayName": "xbox",
                    "crossSaveOverride": 3,
                },
                {
                    "membershipType": 3, "membershipId": "30", "displayName": "steam",
                    "crossSaveOverride": 3,
                    "bungieGlobalDisplayName": "Saint", "bungieGlobalDisplayNameCode": 42,
                },
            ],
            "bungieNetUser": { "displayName": "ignored" },
        }));
        assert_eq!(
            found.destiny,
            Some(DestinyMembership {
                membership_type: 3,
                membership_id: "30".to_owned()
            })
        );
        assert_eq!(found.display_name, "Saint#0042");
    }

    #[test]
    fn falls_back_to_the_site_name_without_destiny() {
        let found = memberships(json!({
            "destinyMemberships": [],
            "bungieNetUser": { "uniqueName": "", "displayName": "Zavala" },
        }));
        assert_eq!(found.destiny, None);
        assert_eq!(found.display_name, "Zavala");
    }

    #[test]
    fn only_a_real_refusal_is_a_rejection() {
        let status = |status| Error::Status {
            status,
            body: String::new(),
        };
        for refused in [400, 401, 403] {
            assert!(status(refused).is_rejection(), "{refused}");
        }
        for transient in [408, 429, 500, 502, 503] {
            assert!(!status(transient).is_rejection(), "{transient}");
        }
    }

    #[test]
    fn the_client_debug_keeps_the_secrets_out() {
        let client = Client {
            base_url: "https://bungie.test".to_owned(),
            api_key: "the-api-key".to_owned(),
            client_id: "the-client-id".to_owned(),
            client_secret: "the-client-secret".to_owned(),
        };
        let shown = format!("{client:?}");
        assert!(shown.contains("the-client-id"));
        assert!(!shown.contains("the-api-key"));
        assert!(!shown.contains("the-client-secret"));
    }

    #[test]
    fn a_base_url_that_is_no_url_keeps_its_parse_error() {
        use std::error::Error as _;

        let client = Client {
            base_url: "not a url".to_owned(),
            api_key: String::new(),
            client_id: "id".to_owned(),
            client_secret: String::new(),
        };
        let err = client.authorize_url("state").expect_err("not a URL");
        assert!(matches!(&err, Error::BadUrl { url, .. } if url == "not a url/en/OAuth/Authorize"));
        assert_eq!(
            err.to_string(),
            "`not a url/en/OAuth/Authorize` is not a URL"
        );
        assert!(err.source().is_some());
    }

    #[test]
    fn an_undecodable_answer_keeps_the_json_error_as_its_source() {
        use std::error::Error as _;

        let cause = serde_json::from_str::<Tokens>("{").expect_err("not JSON");
        let err = Error::Decode(cause);
        assert_eq!(err.to_string(), "unexpected answer from Bungie");
        assert!(err.source().is_some());
        assert!(!err.is_rejection());
    }
}
