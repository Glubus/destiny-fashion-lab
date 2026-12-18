//! Carrying out the calls of a wear against Bungie.

use std::time::Duration;

use crate::{WearPacing, outcome::Outcome, plan::Insert};

/// Why the run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abort {
    MissingScope,
    CharacterBusy,
}

impl Abort {
    const fn reason(self) -> &'static str {
        match self {
            Self::MissingScope => "not tried: Bungie does not let this site change your gear",
            Self::CharacterBusy => {
                "not tried: your character is in an activity, go to orbit or a social space"
            }
        }
    }
}

/// What Bungie's refusal of one change means.
enum Refusal {
    /// DestinySocketAlreadyHasPlug: the goal is reached.
    AlreadyInPlace,
    /// The refusal is wholesale: no more calls.
    Stop(Abort),
    /// This change is left alone, for this reason.
    Skip(String),
}

impl Refusal {
    fn of(err: &bungie::Error) -> Self {
        match err {
            bungie::Error::Api { code, message, .. } => Self::of_api(*code, message),
            bungie::Error::Status { status, .. } => {
                Self::Skip(format!("Bungie refused (HTTP {status})"))
            }
            bungie::Error::Unreachable(_)
            | bungie::Error::BadUrl { .. }
            | bungie::Error::Decode(_)
            | bungie::Error::Malformed(_) => {
                Self::Skip("Bungie did not answer, try again".to_owned())
            }
        }
    }

    fn of_api(code: i32, message: &str) -> Self {
        let why = match code {
            // DestinySocketAlreadyHasPlug
            1679 => return Self::AlreadyInPlace,
            // DestinyPlugItemNotAvailable
            1680 => "not unlocked on your account, or not available for this piece".to_owned(),
            // DestinyFailedPlugInsertionRules
            1676 => "this piece's rules do not accept it".to_owned(),
            // DestinySocketNotFound, DestinySocketActionNotAllowed
            1677 | 1678 => "Bungie does not let this socket be changed".to_owned(),
            // DestinyItemActionForbidden
            1663 => "Bungie forbids changing this item".to_owned(),
            // DestinyItemNotFound
            1623 => "the item is no longer on this character".to_owned(),
            // DestinyCharacterNotInTower, DestinyCannotPerformActionAtThisLocation,
            // DestinyAccountMustBeOffline, DestinyCharacterLoggedInNotAllowed
            1634 | 1671 | 1654 | 1681 => return Self::Stop(Abort::CharacterBusy),
            _ => format!("Bungie refused: {message}"),
        };
        Self::Skip(why)
    }
}

/// Makes the calls: one at a time, spaced, retried when throttled.
pub struct Runner<'a> {
    pub client: &'a bungie::Client,
    pub access_token: &'a str,
    pub membership: (i32, &'a str),
    pub character_id: &'a str,
    pub pacing: WearPacing,
    pub calls: u32,
    pub abort: Option<Abort>,
}

impl Runner<'_> {
    pub async fn carry_out(&mut self, insert: Insert) -> Outcome {
        match self.abort {
            Some(abort) => Outcome::Skipped(abort.reason().to_owned()),
            None => self.insert(&insert).await,
        }
    }

    async fn insert(&mut self, insert: &Insert) -> Outcome {
        let pause = Duration::from_millis(self.pacing.pause_ms);
        let cap = Duration::from_millis(self.pacing.throttle_wait_cap_ms);
        if self.calls > 0 {
            tokio::time::sleep(pause).await;
        }
        self.calls += 1;
        let mut retries = 0;
        loop {
            let result = self
                .client
                .insert_socket_plug_free(
                    self.access_token,
                    self.membership,
                    self.character_id,
                    &insert.instance,
                    insert.socket,
                    insert.plug,
                )
                .await;
            let err = match result {
                Ok(()) => return Outcome::Applied,
                Err(err) => err,
            };
            if let Some(asked) = err.throttled() {
                if retries >= self.pacing.throttle_retries {
                    return Outcome::Skipped(
                        "Bungie is throttling changes, try again in a moment".to_owned(),
                    );
                }
                retries += 1;
                tokio::time::sleep(asked.max(pause).min(cap)).await;
                continue;
            }
            if err.is_missing_scope() {
                return self.stop(Abort::MissingScope);
            }
            return self.refused(&err);
        }
    }

    /// Reads Bungie's refusal of one change.
    fn refused(&mut self, err: &bungie::Error) -> Outcome {
        tracing::warn!(%err, "Bungie refused a socket change");
        match Refusal::of(err) {
            Refusal::AlreadyInPlace => Outcome::AlreadyInPlace,
            Refusal::Stop(abort) => self.stop(abort),
            Refusal::Skip(why) => Outcome::Skipped(why),
        }
    }

    /// Ends the run: what is left is skipped.
    fn stop(&mut self, abort: Abort) -> Outcome {
        self.abort = Some(abort);
        Outcome::Skipped(abort.reason().to_owned())
    }
}
