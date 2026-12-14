use loco_rs::prelude::*;

use crate::{settings::Settings, tasks::shader_palettes};

pub struct ImportManifest;

#[async_trait]
impl Task for ImportManifest {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "import_manifest".to_string(),
            detail: "Replace the catalog (and the loadout and weapon definitions beside it) \
                     with the current Bungie manifest, if its version changed or those \
                     definitions are missing (`force:true` imports it anyway), then set \
                     the colors of the shaders that have none"
                .to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let settings: Settings = ctx.config.settings()?;
        let force = vars.cli_arg("force").is_ok_and(|v| v == "true");
        catalog::manifest::import::import(
            &ctx.db,
            &settings.bungie.base_url,
            &settings.season_watermarks_url,
            force,
        )
        .await
        .map_err(Error::wrap)?;
        // After a no-op run too: it colors what an older database lacks.
        shader_palettes::fill(ctx).await
    }
}
