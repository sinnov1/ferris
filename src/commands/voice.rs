use std::sync::Arc;
use std::time::Duration;

use poise::serenity_prelude::{ChannelId, Context, GuildId, UserId};
use songbird::input::{Compose, YoutubeDl};
use songbird::tracks::{PlayMode, Track};
use songbird::{Call, Songbird, get};
use tokio::sync::Mutex;

// TODO: Make the bot say that it is already in the voice channel if it is already connected.
pub async fn join_voice_channel(
    serenity_ctx: &Context,
    guild_id: GuildId,
    user_id: UserId,
) -> Result<ChannelId, String> {
    let channel_id: ChannelId = {
        let guild = guild_id
            .to_guild_cached(&serenity_ctx.cache)
            .ok_or_else(|| "Guild not cached yet. Try again later.".to_string())?;

        guild
            .voice_states
            .get(&user_id)
            .and_then(|vs| vs.channel_id)
            .ok_or_else(|| "User is not in a voice channel.".to_string())?
    };

    let manager: std::sync::Arc<Songbird> = get(serenity_ctx)
        .await
        .ok_or_else(|| "Songbird voice client not initialized.".to_string())?;

    manager
        .join(guild_id, channel_id)
        .await
        .map_err(|e| format!("Failed to join voice channel: {}", e))?;

    Ok(channel_id)
}

pub async fn leave_voice_channel(serenity_ctx: &Context, guild_id: GuildId) -> Result<(), String> {
    let manager = get(serenity_ctx)
        .await
        .ok_or_else(|| "Songbird voice client not initialized.".to_string())?;

    if manager.get(guild_id).is_none() {
        return Err("Not in a voice channel.".to_string());
    }

    // Clear any queued music so it doesn't resume if the bot rejoins later.
    if let Some(call) = manager.get(guild_id) {
        call.lock().await.queue().stop();
    }

    manager
        .leave(guild_id)
        .await
        .map_err(|e| format!("Failed to leave voice channel: {}", e))?;

    Ok(())
}

/// Info about a queued track, attached to each track so /queue can show titles.
pub struct TrackInfo {
    pub title: String,
    pub url: String,
    pub duration: Option<Duration>,
}

impl TrackInfo {
    /// Discord markdown link with an optional duration, e.g. `[Title](url) (3:45)`.
    pub fn describe(&self) -> String {
        match self.duration {
            Some(d) => format!("[{}](<{}>) ({})", self.title, self.url, format_duration(d)),
            None => format!("[{}](<{}>)", self.title, self.url),
        }
    }
}

pub fn format_duration(d: Duration) -> String {
    let secs = d.as_secs();
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

async fn songbird_manager(serenity_ctx: &Context) -> Result<Arc<Songbird>, String> {
    get(serenity_ctx)
        .await
        .ok_or_else(|| "Songbird voice client not initialized.".to_string())
}

async fn current_call(
    serenity_ctx: &Context,
    guild_id: GuildId,
) -> Result<Arc<Mutex<Call>>, String> {
    songbird_manager(serenity_ctx)
        .await?
        .get(guild_id)
        .ok_or_else(|| "Not in a voice channel.".to_string())
}

/// Looks up a YouTube URL with yt-dlp and adds it to the guild's queue, joining the
/// user's voice channel first if the bot isn't connected yet.
/// Returns the track info and its position in the queue (1 = playing now).
pub async fn enqueue_track(
    serenity_ctx: &Context,
    http_client: reqwest::Client,
    guild_id: GuildId,
    user_id: UserId,
    url: String,
) -> Result<(Arc<TrackInfo>, usize), String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Please give a YouTube link (starting with https://).".to_string());
    }

    let call = match songbird_manager(serenity_ctx).await?.get(guild_id) {
        Some(call) => call,
        None => {
            join_voice_channel(serenity_ctx, guild_id, user_id).await?;
            current_call(serenity_ctx, guild_id).await?
        }
    };

    let mut source = YoutubeDl::new(http_client, url.clone());
    let metadata = source
        .aux_metadata()
        .await
        .map_err(|e| format!("Couldn't load that video: {}", e))?;

    let info = Arc::new(TrackInfo {
        title: metadata
            .title
            .unwrap_or_else(|| "Unknown title".to_string()),
        url: metadata.source_url.unwrap_or(url),
        duration: metadata.duration,
    });

    let track = Track::new_with_data(source.into(), info.clone());
    let mut handler = call.lock().await;
    handler.enqueue(track).await;
    let position = handler.queue().len();

    Ok((info, position))
}

pub async fn pause_playback(serenity_ctx: &Context, guild_id: GuildId) -> Result<(), String> {
    let call = current_call(serenity_ctx, guild_id).await?;
    let handler = call.lock().await;
    let current = handler.queue().current().ok_or("Nothing is playing.")?;
    let state = current
        .get_info()
        .await
        .map_err(|e| format!("Failed to read track state: {}", e))?;
    if state.playing == PlayMode::Pause {
        return Err("Playback is already paused.".to_string());
    }
    handler
        .queue()
        .pause()
        .map_err(|e| format!("Failed to pause: {}", e))
}

pub async fn resume_playback(serenity_ctx: &Context, guild_id: GuildId) -> Result<(), String> {
    let call = current_call(serenity_ctx, guild_id).await?;
    let handler = call.lock().await;
    let current = handler.queue().current().ok_or("Nothing is queued.")?;
    let state = current
        .get_info()
        .await
        .map_err(|e| format!("Failed to read track state: {}", e))?;
    if state.playing == PlayMode::Play {
        return Err("Already playing.".to_string());
    }
    handler
        .queue()
        .resume()
        .map_err(|e| format!("Failed to resume: {}", e))
}

/// Stops the current track and clears the whole queue. The bot stays in the channel.
pub async fn stop_playback(serenity_ctx: &Context, guild_id: GuildId) -> Result<(), String> {
    let call = current_call(serenity_ctx, guild_id).await?;
    let handler = call.lock().await;
    if handler.queue().is_empty() {
        return Err("Nothing is playing.".to_string());
    }
    handler.queue().stop();
    Ok(())
}

/// Skips the current track. Returns the info of the skipped track.
pub async fn skip_track(
    serenity_ctx: &Context,
    guild_id: GuildId,
) -> Result<Arc<TrackInfo>, String> {
    let call = current_call(serenity_ctx, guild_id).await?;
    let handler = call.lock().await;
    let current = handler.queue().current().ok_or("Nothing is playing.")?;
    handler
        .queue()
        .skip()
        .map_err(|e| format!("Failed to skip: {}", e))?;
    Ok(current.data::<TrackInfo>())
}

/// Returns the info of every track in the queue; the first one is playing now.
pub async fn list_queue(
    serenity_ctx: &Context,
    guild_id: GuildId,
) -> Result<Vec<Arc<TrackInfo>>, String> {
    let call = current_call(serenity_ctx, guild_id).await?;
    let handler = call.lock().await;
    Ok(handler
        .queue()
        .current_queue()
        .iter()
        .map(|t| t.data::<TrackInfo>())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(Duration::from_secs(5)), "0:05");
        assert_eq!(format_duration(Duration::from_secs(225)), "3:45");
        assert_eq!(format_duration(Duration::from_secs(3725)), "1:02:05");
    }
}
