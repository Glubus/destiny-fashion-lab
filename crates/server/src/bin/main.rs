// loco's `Result` carries a large error; `main` hands it back as loco writes it.
#![expect(clippy::result_large_err, reason = "loco's Result is large by design")]
use loco_rs::cli;
use migration::Migrator;
use server::app::App;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    // Secrets (Bungie credentials) and local overrides come from a `.env`
    // in the working directory or a parent; variables already set win.
    if let Err(error) = dotenvy::dotenv()
        && !error.not_found()
    {
        return Err(loco_rs::Error::string(&format!(".env: {error}")));
    }
    cli::main::<App, Migrator>().await
}
