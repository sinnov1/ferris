use std::sync::Arc;
use std::time::Duration;

use songbird::input::{Compose, YoutubeDl};
use songbird::tracks::{PlayMode, Track};

use super::voice::{author_voice_channel, current_call, join_author_channel};
use crate::{Context, Error};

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

/// Play audio from a YouTube link, or add it to the queue if something is playing.
#[poise::command(slash_command, guild_only)]
pub async fn play(
    ctx: Context<'_>,
    #[description = "YouTube link"] url: String,
) -> Result<(), Error> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Please give a YouTube link (starting with https://).".into());
    }

    // If the bot isn't connected yet, fail early when there's no channel to join.
    if current_call(ctx).await.is_err() {
        author_voice_channel(ctx)?;
    }

    // Looking up the video with yt-dlp can take a few seconds.
    ctx.defer().await?;

    // Look the video up before joining, so a bad link doesn't pull the bot into voice.
    let mut source = YoutubeDl::new(ctx.data().http_client.clone(), url.clone());
    let metadata = source
        .aux_metadata()
        .await
        .map_err(|e| format!("Couldn't load that video: {e}"))?;
    let info = Arc::new(TrackInfo {
        title: metadata
            .title
            .unwrap_or_else(|| "Unknown title".to_string()),
        url: metadata.source_url.unwrap_or(url),
        duration: metadata.duration,
    });

    let call = match current_call(ctx).await {
        Ok(call) => call,
        Err(_) => join_author_channel(ctx).await?,
    };

    let position = {
        let mut handler = call.lock().await;
        handler
            .enqueue(Track::new_with_data(source.into(), info.clone()))
            .await;
        handler.queue().len()
    };

    if position == 1 {
        ctx.reply(format!("Now playing {}", info.describe()))
            .await?;
    } else {
        ctx.reply(format!(
            "Queued {} at position {}",
            info.describe(),
            position
        ))
        .await?;
    }
    Ok(())
}

/// Pause the current track.
#[poise::command(slash_command, guild_only)]
pub async fn pause(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    {
        let handler = call.lock().await;
        let current = handler.queue().current().ok_or("Nothing is playing.")?;
        if current.get_info().await?.playing == PlayMode::Pause {
            return Err("Playback is already paused.".into());
        }
        handler.queue().pause()?;
    }
    ctx.reply("Paused.").await?;
    Ok(())
}

/// Resume the paused track.
#[poise::command(slash_command, guild_only)]
pub async fn resume(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    {
        let handler = call.lock().await;
        let current = handler.queue().current().ok_or("Nothing is queued.")?;
        if current.get_info().await?.playing == PlayMode::Play {
            return Err("Already playing.".into());
        }
        handler.queue().resume()?;
    }
    ctx.reply("Resumed.").await?;
    Ok(())
}

/// Stop playback and clear the queue.
#[poise::command(slash_command, guild_only)]
pub async fn stop(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    {
        let handler = call.lock().await;
        if handler.queue().is_empty() {
            return Err("Nothing is playing.".into());
        }
        handler.queue().stop();
    }
    ctx.reply("Stopped playback and cleared the queue.").await?;
    Ok(())
}

/// Skip the current track.
#[poise::command(slash_command, guild_only)]
pub async fn skip(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let skipped = {
        let handler = call.lock().await;
        let current = handler.queue().current().ok_or("Nothing is playing.")?;
        handler.queue().skip()?;
        current.data::<TrackInfo>()
    };
    ctx.reply(format!("Skipped {}", skipped.describe())).await?;
    Ok(())
}

/// Show the current queue.
#[poise::command(slash_command, guild_only)]
pub async fn queue(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let tracks: Vec<Arc<TrackInfo>> = call
        .lock()
        .await
        .queue()
        .current_queue()
        .iter()
        .map(|t| t.data::<TrackInfo>())
        .collect();

    let Some((now_playing, upcoming)) = tracks.split_first() else {
        ctx.reply("The queue is empty.").await?;
        return Ok(());
    };

    // Discord messages are capped at 2000 characters, so only list the first few.
    const MAX_SHOWN: usize = 10;
    let mut msg = format!("**Now playing:** {}", now_playing.describe());
    for (i, info) in upcoming.iter().enumerate().take(MAX_SHOWN) {
        msg.push_str(&format!("\n{}. {}", i + 1, info.describe()));
    }
    if upcoming.len() > MAX_SHOWN {
        msg.push_str(&format!("\n...and {} more", upcoming.len() - MAX_SHOWN));
    }
    ctx.reply(msg).await?;
    Ok(())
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

    #[test]
    fn describes_tracks() {
        let mut info = TrackInfo {
            title: "Song".to_string(),
            url: "https://youtu.be/x".to_string(),
            duration: Some(Duration::from_secs(225)),
        };
        assert_eq!(info.describe(), "[Song](<https://youtu.be/x>) (3:45)");
        info.duration = None;
        assert_eq!(info.describe(), "[Song](<https://youtu.be/x>)");
    }
}
