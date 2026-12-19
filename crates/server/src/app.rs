use async_trait::async_trait;
use loco_rs::{
    Result,
    app::{AppContext, Hooks, Initializer},
    bgworker::Queue,
    boot::{BootResult, StartMode, create_app},
    config::Config,
    controller::AppRoutes,
    environment::Environment,
    storage::{Storage, drivers::local},
    task::Tasks,
};
use migration::Migrator;
use std::{path::Path, sync::Arc};
use tower_http::compression::{
    CompressionLayer,
    predicate::{DefaultPredicate, NotForContentType, Predicate},
};

use crate::{controllers, cookies, frontend, settings::Settings, tasks};

mod access_log;
mod csrf;

pub struct App;
#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self, Migrator>(mode, environment, config).await
    }

    /// The storage holds the CDN cache. The key of the session tokens and
    /// the cookie mode are fixed here, before any request: a `settings:`
    /// block without a valid `token_key` fails to load, so the server does
    /// not start.
    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        let settings: Settings = ctx.config.settings()?;
        accounts::sessions::install_key(&settings.token_key);
        cookies::set_secure_cookies(settings.secure_cookies);
        let store = local::new_with_prefix(&settings.cdn_cache.dir)?;
        Ok(ctx
            .into_builder()
            .storage(Storage::single(store).into())
            .build())
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes()
            .add_route(controllers::catalog::routes())
            .add_route(controllers::outfits::routes(ctx))
            .add_route(controllers::docs::routes())
            .add_route(controllers::cdn::routes(ctx))
            .add_route(controllers::auth::routes())
            .add_route(controllers::me::routes())
            .add_route(controllers::saved::routes())
            .add_route(controllers::social::routes())
    }

    async fn after_routes(router: axum::Router, ctx: &AppContext) -> Result<axum::Router> {
        // Last, so it wraps every route: the API, `/cdn` (geometry and JSON
        // halve; PNG and JPEG are left alone) and the pages. The wasm comes
        // precompressed from `cargo leptos build --release --precompress`
        // (see `frontend`): compressing it per request costs about a second
        // of CPU on a debug build.
        let predicate =
            DefaultPredicate::new().and(NotForContentType::const_new("application/wasm"));
        // Requests that change data must come from the site itself; every
        // request is logged without its query string (Loco's own request
        // logger writes the full URL, so it is off in the configs).
        let settings: Settings = ctx.config.settings()?;
        let site: Arc<str> = csrf::origin_of(&settings.site.public_url).into();
        Ok(frontend::mount(router, ctx)?
            .layer(axum::middleware::from_fn_with_state(
                site,
                csrf::same_origin_only,
            ))
            .layer(axum::middleware::from_fn(access_log::log_request))
            .layer(CompressionLayer::new().compress_when(predicate)))
    }

    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(tasks: &mut Tasks) {
        tasks.register(tasks::import_manifest::ImportManifest);
        tasks.register(tasks::import_d1_manifest::ImportD1Manifest);
        tasks.register(tasks::shader_palettes::FillShaderPalettes);
        tasks.register(tasks::warm_cdn::WarmCdn);
        // tasks-inject (do not remove)
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _base: &Path) -> Result<()> {
        Ok(())
    }
}
