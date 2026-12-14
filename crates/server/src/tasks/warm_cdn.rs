use std::time::Instant;

use dfl_types::cdn::CdnPath;
use futures_util::{StreamExt, stream};
use loco_rs::prelude::*;

use crate::models::items::ModelExt as _;
use crate::{
    models::{
        cdn_files::{self, Upstream},
        items,
    },
    settings::Settings,
};

/// Downloads at once, unless `jobs:N` says otherwise.
const JOBS: usize = 16;
/// Files between two progress lines.
const REPORT_EVERY: usize = 1000;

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
        let upstream = Upstream::new(&settings);
        let files = items::Model::cdn_files(&ctx.db).await?;
        let paths: Vec<CdnPath> = files.iter().filter_map(|f| CdnPath::parse(f)).collect();
        let total = paths.len();
        tracing::info!(
            total,
            outside_the_cdn_folders = files.len() - total,
            jobs,
            "warming the CDN cache"
        );

        let started = Instant::now();
        let storage = &ctx.storage;
        let upstream = &upstream;
        let mut results = stream::iter(paths)
            .map(|path| async move {
                let result = cdn_files::warm(storage, upstream, &path).await;
                (path, result)
            })
            .buffer_unordered(jobs);
        let (mut done, mut downloaded, mut failed) = (0_usize, 0_usize, 0_usize);
        while let Some((path, result)) = results.next().await {
            done += 1;
            match result {
                Ok(true) => downloaded += 1,
                Ok(false) => {}
                Err(err) => {
                    failed += 1;
                    tracing::warn!(file = %path, %err, "could not cache");
                }
            }
            if done % REPORT_EVERY == 0 || done == total {
                tracing::info!(
                    done,
                    total,
                    downloaded,
                    failed,
                    seconds = started.elapsed().as_secs(),
                    "CDN cache"
                );
            }
        }
        Ok(())
    }
}
