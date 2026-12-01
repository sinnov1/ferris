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
