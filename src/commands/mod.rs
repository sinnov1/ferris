//! Slash commands. Errors returned from a command are shown to the user as the reply by
//! poise's default error handler, so commands can use `?` for user-facing errors.

pub mod math;
pub mod misc;
pub mod music;
pub mod voice;

use crate::{Data, Error};

pub fn all() -> Vec<poise::Command<Data, Error>> {
    vec![
        voice::join(),
        voice::leave(),
        music::play(),
        music::pause(),
        music::resume(),
        music::stop(),
        music::skip(),
        music::queue(),
        misc::ping(),
        math::math(),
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
            "join", "leave", "math", "pause", "ping", "play", "queue", "resume", "skip", "stop",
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
        for name in [
            "ping", "join", "leave", "pause", "resume", "stop", "skip", "queue",
        ] {
            assert!(options(name).is_empty(), "/{name} should take no options");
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
