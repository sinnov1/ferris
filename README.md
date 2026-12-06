# ferris
A discord bot written in rust

## Setup

### Prerequisites
- [Rust](https://rustup.rs/) (edition 2024, so Rust 1.85 or newer)
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) on your `PATH`, used by `/play` to look up and stream YouTube audio. Keep it up to date (`brew upgrade yt-dlp` or `pipx upgrade yt-dlp`), since YouTube changes often break older versions. Recent yt-dlp versions also need [Deno](https://deno.com/) installed for YouTube.
- The Opus audio library and `pkg-config`, needed to build the voice support

On macOS with Homebrew:

```sh
brew install opus pkg-config yt-dlp deno
brew install cmake   # optional: only needed if the build can't find a system Opus and compiles its own
```

On Debian or Ubuntu:

```sh
sudo apt install libopus-dev pkg-config cmake
# then install yt-dlp, e.g. `pipx install yt-dlp`
```

### Configuration
Create a `.env` file in the project root (it is ignored by git):

```env
DISCORD_TOKEN=your-bot-token
GUILD_ID=123456789012345678
```

- `DISCORD_TOKEN`: the bot token from the [Discord Developer Portal](https://discord.com/developers/applications).
- `GUILD_ID`: the ID of the server to register the slash commands in (enable Developer Mode in Discord, then right-click the server and choose "Copy Server ID"). Commands are registered to this one server only, so they show up right away.

When inviting the bot, give it the `bot` and `applications.commands` scopes, plus the Connect and Speak permissions for voice. For the moderation commands, also give it Kick Members, Ban Members, Deafen Members and Move Members, and put the bot's role above the roles of anyone it should be able to kick or ban.

### Running

```sh
cargo run
```

Warnings and errors (for example a voice connection or yt-dlp failure) are printed to the console. If a track can't be played, the bot also says why in the channel where `/play` was used.

### Logs

Every command and every reply is logged to the console and to a daily file in `logs/` (for example `logs/ferris.log.2026-12-01`), with who ran it, the server and channel, and the arguments:

```
INFO ferris::logging: command /play url:https://youtu.be/... user="sindre (1234)" place="My server / #music"
INFO ferris::logging: reply "Now playing ..." user="sindre (1234)" command=play
```

Error replies (for example "Division by zero.") are logged as `error reply`, commands refused for missing permissions as `denied`, and messages the bot posts on its own, such as playback errors, as `message`. Follow along with `tail -f logs/ferris.log.*`.

The Makefile also has `make format`, `make lint`, `make test` and `make run`.

## Contributing

Changes are committed and pushed straight to `main`. A pre-push hook runs the same checks as CI (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`) and rejects the push if any of them fail. Turn it on once after cloning:

```sh
make hooks
```

This points git at the versioned hooks in `.githooks/`. Fix formatting with `make format`. In an emergency you can skip the checks with `git push --no-verify`, but CI still runs them on GitHub.

## Commands

### General
| Command | Arguments | Description |
| --- | --- | --- |
| `/ping` | none | Check that the bot is alive. Replies "Pong!". |
| `/help` | none | List every command, grouped like this page, with the permission each moderation command needs. |
| `/math <a> <op> <b>` | `a`: integer, `op`: one of `+`, `-`, `×`, `÷`, `b`: integer | Do simple integer math. Division rounds toward zero. Errors on division by zero or if the result doesn't fit in a 32-bit integer. |

### Voice
These only work in a server.

| Command | Arguments | Description |
| --- | --- | --- |
| `/join` | none | Join the voice channel you're in (or move to it). |
| `/leave` | none | Leave the voice channel and clear the music queue. |

### Music
These only work in a server. You need to be in a voice channel for `/play` if the bot isn't connected yet.

| Command | Arguments | Description |
| --- | --- | --- |
| `/play <url>` | `url`: a YouTube link starting with `http://` or `https://` | Play the video's audio, or add it to the queue if something is already playing. Joins your voice channel if needed. |
| `/pause` | none | Pause the current track. |
| `/resume` | none | Resume the paused track. |
| `/skip` | none | Skip the current track. |
| `/stop` | none | Stop playback and clear the queue. The bot stays in the channel. |
| `/queue` | none | Show what's playing and the next 10 tracks. |

### Moderation
These only work in a server. Each one is hidden from members who don't have the Discord permission in the table, and both you and the bot need that permission when it runs. The audit log records which moderator used the command, and the reason if one was given.

| Command | Arguments | Permission | Description |
| --- | --- | --- | --- |
| `/kick <member> [reason]` | `member`: a server member, `reason`: optional, up to 400 characters | Kick Members | Kick the member from the server. |
| `/ban <user> [reason] [delete_message_days]` | `user`: any user, even one who already left, `reason`: optional, up to 400 characters, `delete_message_days`: 0 to 7, default 0 | Ban Members | Ban the user, optionally deleting their messages from the last few days. |
| `/deafen <member>` | `member`: a member in a voice channel | Deafen Members | Server deafen the member. |
| `/undeafen <member>` | `member`: a member in a voice channel | Deafen Members | Remove a server deafen. |
| `/move <member> <channel>` | `member`: a member in a voice channel, `channel`: a voice or stage channel | Move Members | Move the member to that channel. |

`/kick` and `/ban` refuse to act on yourself, the bot, the server owner, or anyone whose highest role is not below yours (the owner can act on anyone below the bot). The bot's own role also has to be above the member's.

## TODO
~~Join channels when commanded to do so~~  
~~Leave channels when commanded to do so~~  
~~Play audio from YouTube links~~  
~~Pause audio playback~~  
~~Resume audio playback~~  
~~Stop audio playback~~  
~~Skip current audio track~~  
~~Queue audio tracks~~  
~~Display current queue of audio tracks~~  
~~Moderation commands (kick, ban, deafen, move)~~  
~~List all commands (`/help`)~~  
TTS support

### Maybe TODO
AI API integration for chat responses
