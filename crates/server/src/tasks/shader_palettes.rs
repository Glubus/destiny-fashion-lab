use catalog::items::{self, ModelExt as _, ShaderColors, UncoloredShader, shader_colors};
use cdn::Upstream;
use dfl_types::{
    catalog::ShaderColor,
    cdn::{CdnPath, Folders},
    game::Game,
};
use futures_util::{StreamExt as _, stream};
use loco_rs::prelude::*;

use crate::settings::Settings;

/// Shaders read at once.
const JOBS: usize = 16;

/// Sets the color families and the dye palette of every shader that has
/// none: the manifest import replaces the catalog, whose colors then come
/// from here, and so do the rows a database had before the colors existed.
/// They are read from the shader's gear file (the tints of its dyes) and
/// its icon, from the CDN cache (downloaded when they are not in it). A
/// shader without a gear file or an icon is colored with the other; one
/// whose file cannot be had stays without colors and is looked at again by
/// the next run.
///
/// # Errors
/// Database errors.
pub async fn fill(ctx: &AppContext) -> Result<()> {
    let settings: Settings = ctx.config.settings()?;
    let upstream = Upstream::new(&settings.bungie.base_url, &settings.cdn_cache);
    let shaders = items::Model::shaders_without_colors(&ctx.db)
        .await
        .map_err(Error::wrap)?;
    let total = shaders.len();
    let upstream = &upstream;
    let colored: Vec<(Game, u32, ShaderColors)> = stream::iter(shaders)
        .map(|shader| async move {
            let colors = colors_of(ctx, upstream, &shader).await?;
            Some((shader.game, shader.hash, colors))
        })
        .buffer_unordered(JOBS)
        .filter_map(|colored| async move { colored })
        .collect()
        .await;
    let palettes = colored
        .iter()
        .filter(|(_, _, shader)| shader.palette.is_some())
        .count();
    items::Model::set_colors(&ctx.db, &colored)
        .await
        .map_err(Error::wrap)?;
    tracing::info!(
        total,
        colored = colored.len(),
        palettes,
        "shader colors set"
    );
    Ok(())
}

/// `None` when a file the shader has could not be had.
async fn colors_of(
    ctx: &AppContext,
    upstream: &Upstream,
    shader: &UncoloredShader,
) -> Option<ShaderColors> {
    let (gear, icon) = tokio::join!(
        gear_of(ctx, upstream, shader),
        icon_color(ctx, upstream, shader)
    );
    Some(shader_colors(gear?.as_ref(), &shader.dye_slots, icon?))
}

/// The shader's gear file, read as its game's: `Some(None)` when it has
/// none.
async fn gear_of(
    ctx: &AppContext,
    upstream: &Upstream,
    shader: &UncoloredShader,
) -> Option<Option<tgx::Gear>> {
    let Some(file) = shader.gear.as_deref() else {
        return Some(None);
    };
    let path = CdnPath::parse(&format!("{}{file}", Folders::of(shader.game).gear))?;
    let served = cdn::serve(&ctx.storage, upstream, &path)
        .await
        .map_err(|err| tracing::warn!(hash = shader.hash, file = %path, %err, "no gear file for the shader's colors"))
        .ok()?;
    tgx::Gear::from_json(&served, shader.game)
        .map(Some)
        .map_err(
            |err| tracing::warn!(hash = shader.hash, file = %path, %err, "gear file unreadable"),
        )
        .ok()
}

/// The color family of the shader's icon: `Some(None)` when it has none.
async fn icon_color(
    ctx: &AppContext,
    upstream: &Upstream,
    shader: &UncoloredShader,
) -> Option<Option<ShaderColor>> {
    let Some(icon) = shader.icon.as_deref() else {
        return Some(None);
    };
    let path = CdnPath::parse(icon)?;
    // The icon as the picker shows it: the cached WebP, else downloaded.
    let served = cdn::serve(&ctx.storage, upstream, &path)
        .await
        .map_err(|err| tracing::warn!(hash = shader.hash, file = %path, %err, "no icon for the shader's colors"))
        .ok()?;
    let hash = shader.hash;
    let pixels = tokio::task::spawn_blocking(move || cdn::decode_webp(&served))
        .await
        .ok()?
        .map_err(|err| tracing::warn!(hash, file = %path, %err, "icon unreadable"))
        .ok()?;
    Some(Some(items::dominant_color(&pixels)))
}

/// `fill_shader_palettes`: [`fill`] on its own, for a database that has
/// shaders but no colors yet when the manifest cannot be reached.
pub struct FillShaderPalettes;

#[async_trait]
impl Task for FillShaderPalettes {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "fill_shader_palettes".to_string(),
            detail: "Set the dye palette and the color families of every shader that has \
                     none, from its gear file and icon (`import_manifest` does it after \
                     every run)"
                .to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        fill(ctx).await
    }
}
