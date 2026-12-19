use loco_rs::prelude::*;

use crate::{settings::Settings, tasks::shader_palettes};

/// `import_d1_manifest`: the Destiny 1 armor and armor shaders, beside the
/// Destiny 2 catalog. Bungie no longer changes the Destiny 1 manifest: run
/// it once per database, not on the daily schedule.
pub struct ImportD1Manifest;

#[async_trait]
impl Task for ImportD1Manifest {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "import_d1_manifest".to_string(),
            detail: "Replace the Destiny 1 part of the catalog with the Destiny 1 manifest \
                     (armor and armor shaders; needs the Bungie API key), if its version \
                     changed (`force:true` imports it anyway), then set the colors of the \
                     shaders that have none. The Destiny 2 catalog is left as it is"
                .to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let settings: Settings = ctx.config.settings()?;
        let force = vars.cli_arg("force").is_ok_and(|v| v == "true");
        catalog::manifest::import::import_destiny1(
            &ctx.db,
            &settings.bungie.base_url,
            &settings.bungie.credentials.api_key,
            force,
        )
        .await
        .map_err(Error::wrap)?;
        shader_palettes::fill(ctx).await
    }
}
