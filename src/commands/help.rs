//! /help: lists every command, grouped by category.

use poise::serenity_prelude::Permissions;

use crate::logging::reply;
use crate::{Context, Data, Error};

/// "`/name <required> [optional]`".
fn usage(command: &poise::Command<Data, Error>) -> String {
    let mut text = format!("`/{}", command.name);
    for param in &command.parameters {
        if param.required {
            text += &format!(" <{}>", param.name);
        } else {
            text += &format!(" [{}]", param.name);
        }
    }
    text + "`"
}

/// The /help reply: commands grouped by category in the order they're registered, with
/// the permission moderation commands need.
pub fn help_text(commands: &[poise::Command<Data, Error>]) -> String {
    let mut categories: Vec<(&str, Vec<String>)> = Vec::new();
    for command in commands {
        let category = command.category.as_deref().unwrap_or("Other");
        let mut line = format!(
            "{}: {}",
            usage(command),
            command.description.as_deref().unwrap_or_default()
        );
        if command.required_permissions != Permissions::empty() {
            line += &format!(" (needs {})", command.required_permissions);
        }
        match categories.iter_mut().find(|(name, _)| *name == category) {
            Some((_, lines)) => lines.push(line),
            None => categories.push((category, vec![line])),
        }
    }
    let sections: Vec<String> = categories
        .into_iter()
        .map(|(name, lines)| format!("**{name}**\n{}", lines.join("\n")))
        .collect();
    sections.join("\n\n") + "\n\n`<option>` is required, `[option]` is optional."
}

/// List every command.
#[poise::command(slash_command, category = "General")]
pub async fn help(ctx: Context<'_>) -> Result<(), Error> {
    reply(ctx, help_text(&ctx.framework().options().commands)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::all;

    #[test]
    fn help_lists_every_command() {
        let text = help_text(&all());
        for command in all() {
            assert!(
                text.contains(&format!("`/{}", command.name)),
                "/help doesn't list /{}",
                command.name
            );
        }
    }

    #[test]
    fn help_shows_options_and_categories() {
        let text = help_text(&all());
        assert!(text.contains("`/math <a> <op> <b>`: Do some simple integer math."));
        assert!(text.contains("`/kick <member> [reason]`: Kick a member from the server."));
        for category in ["**General**", "**Voice**", "**Music**", "**Moderation**"] {
            assert!(text.contains(category), "/help has no {category} section");
        }
        assert!(!text.contains("**Other**"), "a command has no category");
    }

    #[test]
    fn help_names_the_permission_moderation_needs() {
        let text = help_text(&all());
        assert!(text.contains("(needs Kick Members)"));
        assert!(text.contains("(needs Ban Members)"));
        assert!(text.contains("(needs Deafen Members)"));
        assert!(text.contains("(needs Move Members)"));
        assert!(!text.contains("`/ping`: Check that the bot is alive. (needs"));
    }

    #[test]
    fn help_fits_in_one_discord_message() {
        assert!(help_text(&all()).chars().count() <= 2000);
    }
}
