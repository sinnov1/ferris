use std::sync::Arc;

use poise::serenity_prelude::{ChannelId, GuildId, Mentionable};
use songbird::{Call, Songbird};
use tokio::sync::Mutex;

use crate::logging::reply;
use crate::{Context, Error};

/// The guild the command was used in.
pub fn guild_id(ctx: Context<'_>) -> Result<GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| "This command only works in a server.".into())
}

pub async fn songbird_manager(ctx: Context<'_>) -> Result<Arc<Songbird>, Error> {
    songbird::get(ctx.serenity_context())
        .await
        .ok_or_else(|| "Songbird voice client not initialized.".into())
}

/// The bot's voice connection in this guild, or an error if it isn't connected.
pub async fn current_call(ctx: Context<'_>) -> Result<Arc<Mutex<Call>>, Error> {
    let guild_id = guild_id(ctx)?;
    songbird_manager(ctx)
        .await?
        .get(guild_id)
        .ok_or_else(|| "Not in a voice channel.".into())
}

/// The voice channel the command's author is in.
pub fn author_voice_channel(ctx: Context<'_>) -> Result<ChannelId, Error> {
    let guild = ctx
        .guild()
        .ok_or("Guild not cached yet. Try again later.")?;
    guild
        .voice_states
        .get(&ctx.author().id)
        .and_then(|vs| vs.channel_id)
        .ok_or_else(|| "You are not in a voice channel.".into())
}

/// Joins (or moves to) the author's voice channel and returns the connection.
pub async fn join_author_channel(ctx: Context<'_>) -> Result<Arc<Mutex<Call>>, Error> {
    let guild_id = guild_id(ctx)?;
    let channel_id = author_voice_channel(ctx)?;
    songbird_manager(ctx)
        .await?
        .join(guild_id, channel_id)
        .await
        .map_err(|e| format!("Failed to join voice channel: {e}").into())
}

/// Join your voice channel.
#[poise::command(slash_command, guild_only)]
pub async fn join(ctx: Context<'_>) -> Result<(), Error> {
    let channel_id = author_voice_channel(ctx)?;

    if let Ok(call) = current_call(ctx).await
        && call.lock().await.current_channel() == Some(channel_id.into())
    {
        reply(ctx, format!("Already in {}.", channel_id.mention())).await?;
        return Ok(());
    }

    join_author_channel(ctx).await?;
    reply(ctx, format!("Joined {}!", channel_id.mention())).await?;
    Ok(())
}

/// Leave the voice channel and clear the music queue.
#[poise::command(slash_command, guild_only)]
pub async fn leave(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    // Clear any queued music so it doesn't resume if the bot rejoins later.
    call.lock().await.queue().stop();

    let guild_id = guild_id(ctx)?;
    songbird_manager(ctx)
        .await?
        .leave(guild_id)
        .await
        .map_err(|e| format!("Failed to leave voice channel: {e}"))?;

    reply(ctx, "Left the channel.").await?;
    Ok(())
}
