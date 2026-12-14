use cdn::Upstream;
use dfl_types::cdn::CdnPath;
use loco_rs::prelude::*;

use catalog::items::{self, ModelExt as _};

use crate::settings::Settings;

/// Downloads at once, unless `jobs:N` says otherwise.
const JOBS: usize = 16;

/// Fills the CDN cache ahead of visitors, so that no one waits for Bungie:
/// every file the catalog's items use, re-encoded as `/cdn` serves it.
/// Files already cached are skipped, so a run after a manifest import only
/// fetches the new items' files, and an interrupted run picks up again.
pub struct WarmCdn;

#[async_trait]
impl Task for WarmCdn {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "warm_cdn".to_string(),
            detail: "Download every file the catalog's items use (gear, meshes, textures and \
                     icons as WebP) into the CDN cache, skipping those already there \
                     (`jobs:N` downloads at once, default 16)"
                .to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, vars: &task::Vars) -> Result<()> {
        let settings: Settings = ctx.config.settings()?;
        let jobs = vars
            .cli_arg("jobs")
            .ok()
            .and_then(|jobs| jobs.parse().ok())
            .filter(|&jobs| jobs > 0)
            .unwrap_or(JOBS);
        let upstream = Upstream::new(&settings.bungie.base_url, &settings.cdn_cache);
        let files = items::Model::cdn_files(&ctx.db)
            .await
            .map_err(Error::wrap)?;
        let paths: Vec<CdnPath> = files.iter().filter_map(|f| CdnPath::parse(f)).collect();
        let total = paths.len();
        tracing::info!(
            total,
            outside_the_cdn_folders = files.len() - total,
            jobs,
            "warming the CDN cache"
        );

        cdn::warm_all(&ctx.storage, &upstream, paths, jobs).await;
        Ok(())
    }
}
