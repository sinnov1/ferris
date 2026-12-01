mod commands;
mod logging;

use std::env;

use dotenvy::dotenv;
use poise::serenity_prelude::{self as serenity, GatewayIntents, GuildId};
use songbird::SerenityInit;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Context<'a> = poise::Context<'a, Data, Error>;

pub struct Data {
    /// Shared HTTP client used by songbird to stream YouTube audio.
    http_client: reqwest::Client,
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    dotenv().ok();
    // Log commands and replies to the console and logs/, plus warnings from songbird and
    // serenity (e.g. voice or playback failures), which are otherwise silently dropped.
    let _log_guard = logging::init();
    let token = env::var("DISCORD_TOKEN").expect("Expected a token in the environment");

    // Slash commands don't need message intents. GUILDS and GUILD_VOICE_STATES keep the
    // cache of who is in which voice channel up to date.
    let intents = GatewayIntents::GUILDS | GatewayIntents::GUILD_VOICE_STATES;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(),
            pre_command: |ctx| Box::pin(async move { logging::log_command(ctx) }),
            on_error: |error| Box::pin(logging::on_error(error)),
            ..Default::default()
        })
        .setup(|ctx, ready, framework| {
            Box::pin(async move {
                let guild_id = GuildId::new(env::var("GUILD_ID")?.parse::<u64>()?);
                poise::builtins::register_in_guild(ctx, &framework.options().commands, guild_id)
                    .await?;
                tracing::info!("{} is connected!", ready.user.name);
                Ok(Data {
                    http_client: reqwest::Client::new(),
                })
            })
        })
        .build();

    let mut client = serenity::Client::builder(&token, intents)
        .framework(framework)
        .register_songbird()
        .await
        .expect("Error creating client");

    client.start().await?;
    Ok(())
}
