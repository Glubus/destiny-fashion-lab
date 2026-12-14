//! `GET /User/GetMembershipsForCurrentUser/`: who the access token belongs to.

use crate::prelude::*;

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

impl Client {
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
}
