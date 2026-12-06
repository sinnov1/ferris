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
    require_voice_channel(
        guild
            .voice_states
            .get(&ctx.author().id)
            .and_then(|vs| vs.channel_id),
    )
}

/// The voice channel the author is in, or the error they see when they aren't in one.
pub fn require_voice_channel(channel: Option<ChannelId>) -> Result<ChannelId, Error> {
    channel.ok_or_else(|| "You are not in a voice channel.".into())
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

/// What /join should do, given the author's voice channel and the bot's current one.
#[derive(Debug, PartialEq, Eq)]
pub enum JoinPlan {
    /// The bot is already in the author's channel; nothing to do.
    AlreadyIn(ChannelId),
    /// The bot should join (or move to) the author's channel.
    Join(ChannelId),
}

impl JoinPlan {
    pub fn new(author_channel: ChannelId, bot_channel: Option<ChannelId>) -> Self {
        if bot_channel == Some(author_channel) {
            JoinPlan::AlreadyIn(author_channel)
        } else {
            JoinPlan::Join(author_channel)
        }
    }

    /// The reply once the plan has been carried out.
    pub fn reply(&self) -> String {
        match self {
            JoinPlan::AlreadyIn(channel) => format!("Already in {}.", channel.mention()),
            JoinPlan::Join(channel) => format!("Joined {}!", channel.mention()),
        }
    }
}

/// Clears the queue and disconnects the call. Returns the /leave reply.
pub async fn leave_call(call: &mut Call) -> Result<String, Error> {
    // Clear any queued music so it doesn't resume if the bot rejoins later.
    call.queue().stop();
    call.leave()
        .await
        .map_err(|e| format!("Failed to leave voice channel: {e}"))?;
    Ok("Left the channel.".to_string())
}

/// Join your voice channel.
#[poise::command(slash_command, guild_only, category = "Voice")]
pub async fn join(ctx: Context<'_>) -> Result<(), Error> {
    let author_channel = author_voice_channel(ctx)?;
    let bot_channel = match current_call(ctx).await {
        Ok(call) => call
            .lock()
            .await
            .current_channel()
            .map(|c| ChannelId::new(c.0.get())),
        Err(_) => None,
    };

    let plan = JoinPlan::new(author_channel, bot_channel);
    if let JoinPlan::Join(_) = plan {
        join_author_channel(ctx).await?;
    }
    reply(ctx, plan.reply()).await?;
    Ok(())
}

/// Leave the voice channel and clear the music queue.
#[poise::command(slash_command, guild_only, category = "Voice")]
pub async fn leave(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let text = leave_call(&mut *call.lock().await).await?;
    reply(ctx, text).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::music::enqueue;
    use crate::commands::test_util::*;

    #[test]
    fn join_needs_the_author_in_voice() {
        assert_eq!(
            require_voice_channel(None).unwrap_err().to_string(),
            "You are not in a voice channel."
        );
        let channel = ChannelId::new(42);
        assert_eq!(require_voice_channel(Some(channel)).unwrap(), channel);
    }

    #[test]
    fn join_joins_the_authors_channel() {
        let author = ChannelId::new(42);
        let plan = JoinPlan::new(author, None);
        assert_eq!(plan, JoinPlan::Join(author));
        assert_eq!(plan.reply(), "Joined <#42>!");
    }

    #[test]
    fn join_moves_from_another_channel() {
        let author = ChannelId::new(42);
        let plan = JoinPlan::new(author, Some(ChannelId::new(7)));
        assert_eq!(plan, JoinPlan::Join(author));
    }

    #[test]
    fn join_does_nothing_when_already_there() {
        let author = ChannelId::new(42);
        let plan = JoinPlan::new(author, Some(author));
        assert_eq!(plan, JoinPlan::AlreadyIn(author));
        assert_eq!(plan.reply(), "Already in <#42>.");
    }

    #[tokio::test]
    async fn leave_clears_the_queue_and_disconnects() {
        let mut call = offline_call();
        enqueue(&mut call, silence(), track_info("one")).await;
        enqueue(&mut call, silence(), track_info("two")).await;

        // An offline call has no Discord gateway to tell, so leaving reports that as an
        // error, but the queue is cleared and the connection dropped first.
        let result = leave_call(&mut call).await;
        assert!(call.queue().is_empty());
        assert_eq!(call.current_channel(), None);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .starts_with("Failed to leave voice channel:")
        );
    }
}
