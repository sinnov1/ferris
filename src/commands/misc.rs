use crate::logging::reply;
use crate::{Context, Error};

/// The reply to /ping.
pub const PONG: &str = "Pong!";

/// Check that the bot is alive.
#[poise::command(slash_command, category = "General")]
pub async fn ping(ctx: Context<'_>) -> Result<(), Error> {
    reply(ctx, PONG).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_replies_pong() {
        assert_eq!(PONG, "Pong!");
    }
}
