use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use poise::serenity_prelude::{ChannelId, Http};
use songbird::input::{
    AudioStream, AudioStreamError, AuxMetadata, ChildContainer, Compose, Input, YoutubeDl,
};
use songbird::tracks::{PlayMode, Track, TrackHandle, TrackQueue};
use songbird::{Call, Event, EventContext, EventHandler, TrackEvent};
use symphonia::core::io::{MediaSource, ReadOnlySource};

use super::voice::{author_voice_channel, current_call, join_author_channel};
use crate::logging::reply;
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

/// yt-dlp format selection: prefer Opus audio (WebM), which streams without seeking and
/// needs no re-encoding, then any audio-only format.
const YTDLP_FORMAT: &str = "ba[acodec=opus]/ba[abr>0][vcodec=none]/best";

/// Streams a video's audio by running `yt-dlp -o -` and reading its output.
///
/// songbird's own `YoutubeDl` input only asks yt-dlp for the media URL and then downloads
/// it itself, which YouTube often rejects (HTTP 403), so the track silently ends right
/// away. Letting yt-dlp do the download avoids that. The process only starts when the
/// track is about to play, so queued tracks don't download in the background.
struct YtDlpStream {
    url: String,
    metadata: AuxMetadata,
}

#[async_trait]
impl Compose for YtDlpStream {
    fn create(&mut self) -> Result<AudioStream<Box<dyn MediaSource>>, AudioStreamError> {
        let child = Command::new("yt-dlp")
            .args([
                "--quiet",
                "--no-playlist",
                "-f",
                YTDLP_FORMAT,
                "-o",
                "-",
                "--",
            ])
            .arg(&self.url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            // Let yt-dlp's errors show up in the bot's console.
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| AudioStreamError::Fail(format!("couldn't run yt-dlp: {e}").into()))?;
        Ok(AudioStream {
            input: Box::new(ReadOnlySource::new(ChildContainer::from(child))),
        })
    }

    async fn create_async(
        &mut self,
    ) -> Result<AudioStream<Box<dyn MediaSource>>, AudioStreamError> {
        Err(AudioStreamError::Unsupported)
    }

    fn should_create_async(&self) -> bool {
        false
    }

    async fn aux_metadata(&mut self) -> Result<AuxMetadata, AudioStreamError> {
        Ok(self.metadata.clone())
    }
}

/// Posts in the text channel when a track fails to play, instead of failing silently.
struct ReportTrackError {
    http: Arc<Http>,
    channel_id: ChannelId,
}

#[async_trait]
impl EventHandler for ReportTrackError {
    async fn act(&self, ctx: &EventContext<'_>) -> Option<Event> {
        if let EventContext::Track(tracks) = ctx {
            for (state, handle) in *tracks {
                if let PlayMode::Errored(e) = &state.playing {
                    let info = handle.data::<TrackInfo>();
                    tracing::warn!("Track {} failed: {e}", info.url);
                    let msg = format!("Couldn't play {}: {e}", info.describe());
                    crate::logging::log_channel_message(self.channel_id, &msg);
                    if let Err(e) = self.channel_id.say(&self.http, msg).await {
                        tracing::warn!("Couldn't report track error: {e}");
                    }
                }
            }
        }
        None
    }
}

/// Checks that `url` looks like a web link before asking yt-dlp about it.
pub fn check_url(url: &str) -> Result<(), Error> {
    if url.starts_with("http://") || url.starts_with("https://") {
        Ok(())
    } else {
        Err("Please give a YouTube link (starting with https://).".into())
    }
}

impl TrackInfo {
    /// Builds the queue entry from what yt-dlp reported, falling back to the link the user
    /// gave when it reported no title or URL.
    pub fn from_metadata(metadata: &AuxMetadata, requested_url: String) -> Self {
        TrackInfo {
            title: metadata
                .title
                .clone()
                .unwrap_or_else(|| "Unknown title".to_string()),
            url: metadata.source_url.clone().unwrap_or(requested_url),
            duration: metadata.duration,
        }
    }
}

/// Adds a track to the call's queue. Returns its handle and its position in the queue,
/// where 1 means it is playing now.
pub async fn enqueue(call: &mut Call, input: Input, info: Arc<TrackInfo>) -> (TrackHandle, usize) {
    let track = call.enqueue(Track::new_with_data(input, info)).await;
    (track, call.queue().len())
}

/// The /play reply for a track that ended up at `position` in the queue.
pub fn play_reply(position: usize, info: &TrackInfo) -> String {
    if position == 1 {
        format!("Now playing {}", info.describe())
    } else {
        format!("Queued {} at position {}", info.describe(), position)
    }
}

/// Whether the current track is playing or paused, or `None` if the queue is empty.
/// This asks songbird's mixer, so it only answers while the bot is in a voice channel.
pub async fn current_mode(queue: &TrackQueue) -> Result<Option<PlayMode>, Error> {
    match queue.current() {
        Some(track) => Ok(Some(track.get_info().await?.playing)),
        None => Ok(None),
    }
}

/// Pauses the current track, whose state is `mode`. Returns the reply, or an error the
/// user sees.
pub fn pause_queue(queue: &TrackQueue, mode: Option<PlayMode>) -> Result<String, Error> {
    match mode {
        None => Err("Nothing is playing.".into()),
        Some(PlayMode::Pause) => Err("Playback is already paused.".into()),
        Some(_) => {
            queue.pause()?;
            Ok("Paused.".to_string())
        }
    }
}

/// Resumes the current track, whose state is `mode`. Returns the reply, or an error the
/// user sees.
pub fn resume_queue(queue: &TrackQueue, mode: Option<PlayMode>) -> Result<String, Error> {
    match mode {
        None => Err("Nothing is queued.".into()),
        Some(PlayMode::Play) => Err("Already playing.".into()),
        Some(_) => {
            queue.resume()?;
            Ok("Resumed.".to_string())
        }
    }
}

/// Stops playback and clears the queue. Returns the reply, or an error the user sees.
pub fn stop_queue(queue: &TrackQueue) -> Result<String, Error> {
    if queue.is_empty() {
        return Err("Nothing is playing.".into());
    }
    queue.stop();
    Ok("Stopped playback and cleared the queue.".to_string())
}

/// Skips the current track. Returns the reply, or an error the user sees.
pub fn skip_queue(queue: &TrackQueue) -> Result<String, Error> {
    let current = queue.current().ok_or("Nothing is playing.")?;
    queue.skip()?;
    Ok(format!(
        "Skipped {}",
        current.data::<TrackInfo>().describe()
    ))
}

/// The /queue reply: the current track and the first few upcoming ones.
pub fn queue_message(queue: &TrackQueue) -> String {
    let tracks: Vec<Arc<TrackInfo>> = queue
        .current_queue()
        .iter()
        .map(|t| t.data::<TrackInfo>())
        .collect();

    let Some((now_playing, upcoming)) = tracks.split_first() else {
        return "The queue is empty.".to_string();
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
    msg
}

/// Play audio from a YouTube link, or add it to the queue if something is playing.
#[poise::command(slash_command, guild_only, category = "Music")]
pub async fn play(
    ctx: Context<'_>,
    #[description = "YouTube link"] url: String,
) -> Result<(), Error> {
    check_url(&url)?;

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
    let info = Arc::new(TrackInfo::from_metadata(&metadata, url));

    let call = match current_call(ctx).await {
        Ok(call) => call,
        Err(_) => join_author_channel(ctx).await?,
    };

    let stream = YtDlpStream {
        url: info.url.clone(),
        metadata,
    };
    let position = {
        let mut handler = call.lock().await;
        let (track, position) =
            enqueue(&mut handler, Input::Lazy(Box::new(stream)), info.clone()).await;
        track.add_event(
            Event::Track(TrackEvent::Error),
            ReportTrackError {
                http: ctx.serenity_context().http.clone(),
                channel_id: ctx.channel_id(),
            },
        )?;
        position
    };

    reply(ctx, play_reply(position, &info)).await?;
    Ok(())
}

/// Pause the current track.
#[poise::command(slash_command, guild_only, category = "Music")]
pub async fn pause(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let text = {
        let handler = call.lock().await;
        pause_queue(handler.queue(), current_mode(handler.queue()).await?)?
    };
    reply(ctx, text).await?;
    Ok(())
}

/// Resume the paused track.
#[poise::command(slash_command, guild_only, category = "Music")]
pub async fn resume(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let text = {
        let handler = call.lock().await;
        resume_queue(handler.queue(), current_mode(handler.queue()).await?)?
    };
    reply(ctx, text).await?;
    Ok(())
}

/// Stop playback and clear the queue.
#[poise::command(slash_command, guild_only, category = "Music")]
pub async fn stop(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let text = stop_queue(call.lock().await.queue())?;
    reply(ctx, text).await?;
    Ok(())
}

/// Skip the current track.
#[poise::command(slash_command, guild_only, category = "Music")]
pub async fn skip(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let text = skip_queue(call.lock().await.queue())?;
    reply(ctx, text).await?;
    Ok(())
}

/// Show the current queue.
#[poise::command(slash_command, guild_only, category = "Music")]
pub async fn queue(ctx: Context<'_>) -> Result<(), Error> {
    let call = current_call(ctx).await?;
    let text = queue_message(call.lock().await.queue());
    reply(ctx, text).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::test_util::*;

    /// A call with the given tracks queued, the first one playing.
    async fn call_with(titles: &[&str]) -> Call {
        let mut call = offline_call();
        for title in titles {
            enqueue(&mut call, silence(), track_info(title)).await;
        }
        call
    }

    fn titles(call: &Call) -> Vec<String> {
        call.queue()
            .current_queue()
            .iter()
            .map(|t| t.data::<TrackInfo>().title.clone())
            .collect()
    }

    fn err<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
        result.expect_err("expected an error").to_string()
    }

    // /play

    #[test]
    fn play_accepts_web_links_only() {
        assert!(check_url("https://www.youtube.com/watch?v=x").is_ok());
        assert!(check_url("http://youtu.be/x").is_ok());
        assert_eq!(
            err(check_url("never gonna give you up")),
            "Please give a YouTube link (starting with https://)."
        );
        assert!(check_url("ftp://youtu.be/x").is_err());
    }

    #[test]
    fn play_uses_video_metadata() {
        let metadata = AuxMetadata {
            title: Some("Song".to_string()),
            source_url: Some("https://www.youtube.com/watch?v=x".to_string()),
            duration: Some(Duration::from_secs(225)),
            ..Default::default()
        };
        let info = TrackInfo::from_metadata(&metadata, "https://youtu.be/x".to_string());
        assert_eq!(info.title, "Song");
        assert_eq!(info.url, "https://www.youtube.com/watch?v=x");
        assert_eq!(info.duration, Some(Duration::from_secs(225)));
    }

    #[test]
    fn play_falls_back_when_metadata_is_missing() {
        let info = TrackInfo::from_metadata(&AuxMetadata::default(), "https://youtu.be/x".into());
        assert_eq!(info.title, "Unknown title");
        assert_eq!(info.url, "https://youtu.be/x");
        assert_eq!(info.duration, None);
    }

    #[tokio::test]
    async fn play_starts_first_track_and_queues_the_rest() {
        let mut call = offline_call();

        let (_, position) = enqueue(&mut call, silence(), track_info("first")).await;
        assert_eq!(position, 1);
        assert_eq!(
            play_reply(position, &track_info("first")),
            "Now playing [first](<https://youtu.be/first>) (1:00)"
        );

        let (_, position) = enqueue(&mut call, silence(), track_info("second")).await;
        assert_eq!(position, 2);
        assert_eq!(
            play_reply(position, &track_info("second")),
            "Queued [second](<https://youtu.be/second>) (1:00) at position 2"
        );
        assert_eq!(titles(&call), ["first", "second"]);
    }

    // /pause and /resume

    #[tokio::test]
    async fn pause_pauses_a_playing_track() {
        let call = call_with(&["song"]).await;
        assert_eq!(
            pause_queue(call.queue(), Some(PlayMode::Play)).unwrap(),
            "Paused."
        );
    }

    #[tokio::test]
    async fn pause_refuses_when_paused_or_empty() {
        let call = call_with(&["song"]).await;
        assert_eq!(
            err(pause_queue(call.queue(), Some(PlayMode::Pause))),
            "Playback is already paused."
        );
        assert_eq!(
            err(pause_queue(offline_call().queue(), None)),
            "Nothing is playing."
        );
    }

    #[tokio::test]
    async fn resume_resumes_a_paused_track() {
        let call = call_with(&["song"]).await;
        assert_eq!(
            resume_queue(call.queue(), Some(PlayMode::Pause)).unwrap(),
            "Resumed."
        );
    }

    #[tokio::test]
    async fn resume_refuses_when_playing_or_empty() {
        let call = call_with(&["song"]).await;
        assert_eq!(
            err(resume_queue(call.queue(), Some(PlayMode::Play))),
            "Already playing."
        );
        assert_eq!(
            err(resume_queue(offline_call().queue(), None)),
            "Nothing is queued."
        );
    }

    #[tokio::test]
    async fn empty_queue_has_no_current_mode() {
        assert_eq!(current_mode(offline_call().queue()).await.unwrap(), None);
    }

    // /stop

    #[tokio::test]
    async fn stop_clears_the_queue() {
        let call = call_with(&["one", "two", "three"]).await;
        assert_eq!(
            stop_queue(call.queue()).unwrap(),
            "Stopped playback and cleared the queue."
        );
        assert!(call.queue().is_empty());
        assert_eq!(err(stop_queue(call.queue())), "Nothing is playing.");
    }

    // /skip

    #[tokio::test]
    async fn skip_skips_the_current_track() {
        let call = call_with(&["one", "two"]).await;
        // songbird drops the skipped track from the queue once its mixer stops it, which
        // needs a live voice connection, so only the reply is checked here.
        assert_eq!(
            skip_queue(call.queue()).unwrap(),
            "Skipped [one](<https://youtu.be/one>) (1:00)"
        );
    }

    #[tokio::test]
    async fn skip_needs_a_track() {
        assert_eq!(
            err(skip_queue(offline_call().queue())),
            "Nothing is playing."
        );
    }

    // /queue

    #[tokio::test]
    async fn queue_lists_tracks() {
        assert_eq!(queue_message(offline_call().queue()), "The queue is empty.");

        let call = call_with(&["one", "two", "three"]).await;
        assert_eq!(
            queue_message(call.queue()),
            "**Now playing:** [one](<https://youtu.be/one>) (1:00)\n\
             1. [two](<https://youtu.be/two>) (1:00)\n\
             2. [three](<https://youtu.be/three>) (1:00)"
        );
    }

    #[tokio::test]
    async fn queue_truncates_long_queues() {
        let titles: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let call = call_with(&titles).await;

        let msg = queue_message(call.queue());
        assert_eq!(msg.lines().count(), 1 + 10 + 1);
        assert!(msg.contains("\n10. [t10]"));
        assert!(!msg.contains("[t11]"));
        assert!(msg.ends_with("\n...and 2 more"));
    }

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
