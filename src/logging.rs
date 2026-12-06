//! Logs every command invocation and every reply the bot sends, to the console and to a
//! daily log file in `logs/` (`logs/ferris.log.YYYY-MM-DD`).

use poise::serenity_prelude::{ChannelId, Mentionable};
use tracing::{error, info};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{filter::LevelFilter, filter::Targets, fmt, prelude::*};

use crate::{Context, Data, Error};

/// Directory the daily log files are written to, relative to where the bot is started.
const LOG_DIR: &str = "logs";

/// Sets up logging. Ferris' own logs (commands, replies) are shown at INFO; other crates
/// (songbird, serenity) only at WARN so they don't drown them out.
///
/// Keep the returned guard alive for as long as the bot runs, or the last log lines may
/// not reach the file.
pub fn init() -> WorkerGuard {
    let file = tracing_appender::rolling::daily(LOG_DIR, "ferris.log");
    let (file_writer, guard) = tracing_appender::non_blocking(file);

    let filter = Targets::new()
        .with_default(LevelFilter::WARN)
        .with_target(env!("CARGO_CRATE_NAME"), LevelFilter::INFO);

    tracing_subscriber::registry()
        .with(fmt::layer())
        .with(fmt::layer().with_ansi(false).with_writer(file_writer))
        .with(filter)
        .init();
    guard
}

/// "name (id)" of the user who ran the command.
fn user(ctx: Context<'_>) -> String {
    format!("{} ({})", ctx.author().name, ctx.author().id)
}

/// "server / #channel", falling back to ids when the names aren't cached.
fn place(ctx: Context<'_>) -> String {
    let channel_id = ctx.channel_id();
    match ctx.guild() {
        Some(guild) => {
            let channel = guild
                .channels
                .get(&channel_id)
                .map(|c| format!("#{}", c.name))
                .unwrap_or_else(|| channel_id.to_string());
            format!("{} / {}", guild.name, channel)
        }
        None => match ctx.guild_id() {
            Some(guild_id) => format!("{guild_id} / {channel_id}"),
            None => format!("DM {channel_id}"),
        },
    }
}

/// Runs before every command: logs who ran what, where, with which arguments.
pub fn log_command(ctx: Context<'_>) {
    info!(
        user = %user(ctx),
        place = %place(ctx),
        "command {}",
        ctx.invocation_string()
    );
}

/// Sends `text` as the reply to the command and logs it.
pub async fn reply(ctx: Context<'_>, text: impl Into<String>) -> Result<(), Error> {
    let text = text.into();
    info!(
        user = %user(ctx),
        command = %ctx.command().qualified_name,
        "reply {:?}",
        text
    );
    ctx.say(text).await?;
    Ok(())
}

/// Logs a message the bot posts on its own (not as a command reply), e.g. playback errors.
pub fn log_channel_message(channel_id: ChannelId, text: &str) {
    info!(channel = %channel_id.mention(), "message {:?}", text);
}

/// Logs command errors (which poise shows to the user as the reply), then lets poise's
/// default handler report them.
pub async fn on_error(error: poise::FrameworkError<'_, Data, Error>) {
    match &error {
        poise::FrameworkError::Command { ctx, error, .. } => info!(
            user = %user(*ctx),
            command = %ctx.command().qualified_name,
            "error reply {:?}",
            error.to_string()
        ),
        // E.g. someone without Kick Members trying /kick, or the bot lacking a permission.
        poise::FrameworkError::MissingUserPermissions {
            ctx,
            missing_permissions,
            ..
        } => info!(
            user = %user(*ctx),
            command = %ctx.command().qualified_name,
            "denied: user lacks {}",
            missing_permissions.map_or("unknown permissions".to_string(), |p| p.to_string())
        ),
        poise::FrameworkError::MissingBotPermissions {
            ctx,
            missing_permissions,
            ..
        } => info!(
            user = %user(*ctx),
            command = %ctx.command().qualified_name,
            "denied: bot lacks {missing_permissions}"
        ),
        _ => {}
    }
    if let Err(e) = poise::builtins::on_error(error).await {
        error!("Error while handling error: {e}");
    }
}
