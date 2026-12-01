mod commands;

use std::env;

use dotenvy::dotenv;

use serenity::{model::prelude::*, prelude::GatewayIntents};

use songbird::SerenityInit;

use crate::commands::math::*;
use crate::commands::voice::*;

use poise::Context;

type Error = Box<dyn std::error::Error + Send + Sync>;
pub struct Data {
    /// Shared HTTP client used by songbird to stream YouTube audio.
    http_client: reqwest::Client,
}

type PoiseContext<'a> = Context<'a, Data, Error>;

#[poise::command(slash_command)]
async fn ping(ctx: PoiseContext<'_>) -> Result<(), Error> {
    ctx.say("Pong!").await?;
    Ok(())
}

#[poise::command(slash_command)]
async fn math(ctx: PoiseContext<'_>, a: i32, op: String, b: i32) -> Result<(), Error> {
    let parts = vec![a.to_string(), op, b.to_string()];
    let parts: Vec<&str> = parts.iter().map(|s| s.as_str()).collect();

    match parse_math_command(parts).await {
        Ok(result) => ctx.say(result).await?,
        Err(e) => ctx.say(format!("Error: {}", e)).await?,
    };

    Ok(())
}

#[poise::command(slash_command, guild_only)]
async fn join(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let serenity_ctx = ctx.serenity_context();
    let guild_id = ctx.guild_id().unwrap();
    let user_id = ctx.author().id;

    match join_voice_channel(serenity_ctx, guild_id, user_id).await {
        Ok(channel_id) => {
            ctx.reply(format!("Joined {}!", channel_id.mention()))
                .await?;
        }
        Err(msg) => {
            ctx.reply(msg).await?;
        }
    }
    Ok(())
}

#[poise::command(slash_command, guild_only)]
async fn leave(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let serenity_ctx = ctx.serenity_context();
    let guild_id = ctx.guild_id().unwrap();

    match leave_voice_channel(serenity_ctx, guild_id).await {
        Ok(()) => {
            ctx.reply("Left the channel.").await?;
        }
        Err(msg) => {
            ctx.reply(msg).await?;
        }
    }

    Ok(())
}

/// Play audio from a YouTube link, or add it to the queue if something is playing.
#[poise::command(slash_command, guild_only)]
async fn play(
    ctx: PoiseContext<'_>,
    #[description = "YouTube link"] url: String,
) -> Result<(), Error> {
    // Looking up the video with yt-dlp can take a few seconds.
    ctx.defer().await?;

    let serenity_ctx = ctx.serenity_context();
    let guild_id = ctx.guild_id().unwrap();
    let user_id = ctx.author().id;
    let http_client = ctx.data().http_client.clone();

    match enqueue_track(serenity_ctx, http_client, guild_id, user_id, url).await {
        Ok((info, 1)) => {
            ctx.reply(format!("Now playing {}", info.describe()))
                .await?;
        }
        Ok((info, position)) => {
            ctx.reply(format!(
                "Queued {} at position {}",
                info.describe(),
                position
            ))
            .await?;
        }
        Err(msg) => {
            ctx.reply(msg).await?;
        }
    }
    Ok(())
}

/// Pause the current track.
#[poise::command(slash_command, guild_only)]
async fn pause(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().unwrap();
    match pause_playback(ctx.serenity_context(), guild_id).await {
        Ok(()) => ctx.reply("Paused.").await?,
        Err(msg) => ctx.reply(msg).await?,
    };
    Ok(())
}

/// Resume the paused track.
#[poise::command(slash_command, guild_only)]
async fn resume(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().unwrap();
    match resume_playback(ctx.serenity_context(), guild_id).await {
        Ok(()) => ctx.reply("Resumed.").await?,
        Err(msg) => ctx.reply(msg).await?,
    };
    Ok(())
}

/// Stop playback and clear the queue.
#[poise::command(slash_command, guild_only)]
async fn stop(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().unwrap();
    match stop_playback(ctx.serenity_context(), guild_id).await {
        Ok(()) => ctx.reply("Stopped playback and cleared the queue.").await?,
        Err(msg) => ctx.reply(msg).await?,
    };
    Ok(())
}

/// Skip the current track.
#[poise::command(slash_command, guild_only)]
async fn skip(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().unwrap();
    match skip_track(ctx.serenity_context(), guild_id).await {
        Ok(info) => ctx.reply(format!("Skipped {}", info.describe())).await?,
        Err(msg) => ctx.reply(msg).await?,
    };
    Ok(())
}

/// Show the current queue.
#[poise::command(slash_command, guild_only)]
async fn queue(ctx: PoiseContext<'_>) -> Result<(), Error> {
    let guild_id = ctx.guild_id().unwrap();
    let tracks = match list_queue(ctx.serenity_context(), guild_id).await {
        Ok(tracks) => tracks,
        Err(msg) => {
            ctx.reply(msg).await?;
            return Ok(());
        }
    };

    if tracks.is_empty() {
        ctx.reply("The queue is empty.").await?;
        return Ok(());
    }

    // Discord messages are capped at 2000 characters, so only list the first few.
    const MAX_SHOWN: usize = 10;
    let mut msg = format!("**Now playing:** {}", tracks[0].describe());
    for (i, info) in tracks.iter().enumerate().skip(1).take(MAX_SHOWN) {
        msg.push_str(&format!("\n{}. {}", i, info.describe()));
    }
    if tracks.len() > MAX_SHOWN + 1 {
        msg.push_str(&format!("\n...and {} more", tracks.len() - MAX_SHOWN - 1));
    }
    ctx.reply(msg).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    dotenv().ok();
    let token = env::var("DISCORD_TOKEN").expect("Expected a token in the environment");

    let intents = GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT
        | GatewayIntents::GUILD_VOICE_STATES
        | GatewayIntents::GUILDS;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                join(),
                leave(),
                play(),
                pause(),
                resume(),
                stop(),
                skip(),
                queue(),
                ping(),
                math(),
            ],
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

    let mut client = poise::serenity_prelude::Client::builder(&token, intents)
        .framework(framework)
        .register_songbird()
        .await
        .expect("Error creating client");

    client.start().await?;
    Ok(())
}
