//! Slash commands. Errors returned from a command are shown to the user as the reply by
//! poise's default error handler, so commands can use `?` for user-facing errors.

pub mod help;
pub mod math;
pub mod misc;
pub mod moderation;
pub mod music;
pub mod voice;

use crate::{Data, Error};

pub fn all() -> Vec<poise::Command<Data, Error>> {
    vec![
        misc::ping(),
        math::math(),
        help::help(),
        voice::join(),
        voice::leave(),
        music::play(),
        music::pause(),
        music::resume(),
        music::stop(),
        music::skip(),
        music::queue(),
        moderation::kick(),
        moderation::ban(),
        moderation::deafen(),
        moderation::undeafen(),
        moderation::move_member(),
    ]
}

#[cfg(test)]
pub mod test_util;

#[cfg(test)]
mod tests {
    use super::*;

    fn find(name: &str) -> poise::Command<Data, Error> {
        all()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("/{name} is not registered"))
    }

    #[test]
    fn every_command_is_registered_once() {
        let mut names: Vec<String> = all().into_iter().map(|c| c.name).collect();
        names.sort();
        let mut expected = vec![
            "ban", "deafen", "help", "join", "kick", "leave", "math", "move", "pause", "ping",
            "play", "queue", "resume", "skip", "stop", "undeafen",
        ];
        expected.sort();
        assert_eq!(names, expected);
    }

    #[test]
    fn every_command_is_a_described_slash_command() {
        for command in all() {
            assert!(
                command.slash_action.is_some(),
                "/{} is not a slash command",
                command.name
            );
            let description = command.description.unwrap_or_default();
            assert!(
                !description.is_empty(),
                "/{} has no description",
                command.name
            );
            // Discord rejects descriptions longer than 100 characters.
            assert!(
                description.chars().count() <= 100,
                "/{}'s description is too long",
                command.name
            );
            for param in &command.parameters {
                assert!(
                    param.description.is_some(),
                    "/{} option `{}` has no description",
                    command.name,
                    param.name
                );
            }
        }
    }

    #[test]
    fn voice_and_music_commands_only_work_in_servers() {
        for name in [
            "join", "leave", "play", "pause", "resume", "stop", "skip", "queue",
        ] {
            assert!(find(name).guild_only, "/{name} should be guild_only");
        }
    }

    #[test]
    fn commands_take_the_expected_options() {
        let options = |name: &str| -> Vec<String> {
            find(name).parameters.into_iter().map(|p| p.name).collect()
        };
        assert_eq!(options("math"), ["a", "op", "b"]);
        assert_eq!(options("play"), ["url"]);
        assert_eq!(options("kick"), ["member", "reason"]);
        assert_eq!(options("ban"), ["user", "reason", "delete_message_days"]);
        assert_eq!(options("deafen"), ["member"]);
        assert_eq!(options("undeafen"), ["member"]);
        assert_eq!(options("move"), ["member", "channel"]);
        for name in [
            "help", "ping", "join", "leave", "pause", "resume", "stop", "skip", "queue",
        ] {
            assert!(options(name).is_empty(), "/{name} should take no options");
        }
    }

    #[test]
    fn moderation_commands_need_permissions() {
        use poise::serenity_prelude::Permissions;
        for (name, permission) in [
            ("kick", Permissions::KICK_MEMBERS),
            ("ban", Permissions::BAN_MEMBERS),
            ("deafen", Permissions::DEAFEN_MEMBERS),
            ("undeafen", Permissions::DEAFEN_MEMBERS),
            ("move", Permissions::MOVE_MEMBERS),
        ] {
            let command = find(name);
            assert!(command.guild_only, "/{name} should be guild_only");
            // Hidden from members without the permission...
            assert_eq!(command.default_member_permissions, permission, "/{name}");
            // ...and checked again when run, for both the member and the bot.
            assert_eq!(command.required_permissions, permission, "/{name}");
            assert_eq!(command.required_bot_permissions, permission, "/{name}");
        }
    }

    #[test]
    fn other_commands_need_no_permissions() {
        for command in all() {
            if command.category.as_deref() != Some("Moderation") {
                assert!(
                    command.required_permissions.is_empty()
                        && command.default_member_permissions.is_empty(),
                    "/{} shouldn't need permissions",
                    command.name
                );
            }
        }
    }

    #[test]
    fn commands_build_valid_discord_definitions() {
        for command in all() {
            assert!(
                command.create_as_slash_command().is_some(),
                "/{} can't be registered with Discord",
                command.name
            );
        }
    }
}
