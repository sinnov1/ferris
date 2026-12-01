//! Helpers for testing commands without connecting to Discord or YouTube.

use std::sync::Arc;
use std::time::Duration;

use poise::serenity_prelude::{GuildId, UserId};
use songbird::Call;
use songbird::input::{Input, RawAdapter};
use symphonia::core::io::ReadOnlySource;

use super::music::TrackInfo;

/// A voice call that isn't connected to Discord. Its queue and playback work as usual.
pub fn offline_call() -> Call {
    Call::standalone(GuildId::new(1), UserId::new(2))
}

/// Endless silence, standing in for a YouTube stream.
pub fn silence() -> Input {
    RawAdapter::new(ReadOnlySource::new(std::io::repeat(0)), 48_000, 2).into()
}

pub fn track_info(title: &str) -> Arc<TrackInfo> {
    Arc::new(TrackInfo {
        title: title.to_string(),
        url: format!("https://youtu.be/{title}"),
        duration: Some(Duration::from_secs(60)),
    })
}
