mod commands;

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
    // Print warnings and errors from songbird and serenity (e.g. voice or playback failures),
    // which are otherwise silently dropped.
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .init();
    let token = env::var("DISCORD_TOKEN").expect("Expected a token in the environment");

    // Slash commands don't need message intents. GUILDS and GUILD_VOICE_STATES keep the
    // cache of who is in which voice channel up to date.
    let intents = GatewayIntents::GUILDS | GatewayIntents::GUILD_VOICE_STATES;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(),
            ..Default::default()
        })
        .setup(|ctx, ready, framework| {
            Box::pin(async move {
                let guild_id = GuildId::new(env::var("GUILD_ID")?.parse::<u64>()?);
                poise::builtins::register_in_guild(ctx, &framework.options().commands, guild_id)
                    .await?;
                println!("{} is connected!", ready.user.name);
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
