use crate::logging::reply;
use crate::{Context, Error};

/// Check that the bot is alive.
#[poise::command(slash_command)]
pub async fn ping(ctx: Context<'_>) -> Result<(), Error> {
    reply(ctx, "Pong!").await?;
    Ok(())
}
