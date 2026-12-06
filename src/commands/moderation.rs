//! Moderation commands: /kick, /ban, /deafen, /undeafen and /move.
//!
//! Each command is hidden from members who lack the matching Discord permission
//! (`default_member_permissions`), and poise checks again when it runs that both the member
//! (`required_permissions`) and the bot (`required_bot_permissions`) have it.

use poise::serenity_prelude::{
    self as serenity, ChannelId, EditMember, GuildChannel, Member, Mentionable, User, UserId,
};

use super::voice::guild_id;
use crate::logging::reply;
use crate::{Context, Error};

/// Discord's limit for the reason shown in the audit log.
const MAX_AUDIT_REASON: usize = 512;

/// A member's place in the server's role hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    pub user: UserId,
    /// Position of the member's highest role (0 when they only have @everyone).
    pub top_role: u16,
}

/// Why a moderator can't kick or ban a member, or `Ok` if they can.
///
/// Discord already stops the bot from acting on members at or above its own highest role,
/// but not a moderator from using the bot on someone who outranks them, so both are
/// checked here to give a clear answer.
pub fn check_target(
    verb: &str,
    author: Rank,
    target: Rank,
    bot: Rank,
    owner: UserId,
) -> Result<(), String> {
    let mention = target.user.mention();
    if target.user == author.user {
        return Err(format!("You can't {verb} yourself."));
    }
    if target.user == bot.user {
        return Err(format!("I can't {verb} myself."));
    }
    if target.user == owner {
        return Err(format!("You can't {verb} the server owner."));
    }
    if author.user != owner && author.top_role <= target.top_role {
        return Err(format!(
            "You can't {verb} {mention}: their highest role is not below yours."
        ));
    }
    if bot.top_role <= target.top_role {
        return Err(format!(
            "I can't {verb} {mention}: their highest role is not below mine. Move my role higher in Server Settings > Roles."
        ));
    }
    Ok(())
}

/// The audit log reason: who did it, and why if they said.
pub fn audit_reason(moderator: &str, reason: Option<&str>) -> String {
    let text = match reason {
        Some(reason) => format!("By {moderator}: {reason}"),
        None => format!("By {moderator}"),
    };
    text.chars().take(MAX_AUDIT_REASON).collect()
}

/// "Kicked @x." or "Kicked @x: reason."
pub fn action_reply(done: &str, target: UserId, reason: Option<&str>) -> String {
    match reason {
        Some(reason) => format!("{done} {}: {reason}", target.mention()),
        None => format!("{done} {}.", target.mention()),
    }
}

/// The voice channel `user` is in, or the error the moderator sees when they aren't in one.
pub fn require_in_voice(user: UserId, channel: Option<ChannelId>) -> Result<ChannelId, Error> {
    channel.ok_or_else(|| format!("{} is not in a voice channel.", user.mention()).into())
}

/// What /deafen or /undeafen should do, given whether the member is server deafened now.
pub fn deafen_reply(user: UserId, deafen: bool, deafened_now: bool) -> (bool, String) {
    let mention = user.mention();
    match (deafen, deafened_now) {
        (true, true) => (false, format!("{mention} is already deafened.")),
        (false, false) => (false, format!("{mention} is not deafened.")),
        (true, false) => (true, format!("Deafened {mention}.")),
        (false, true) => (true, format!("Undeafened {mention}.")),
    }
}

/// What /move should do, given the member's current and target voice channels.
pub fn move_reply(user: UserId, from: ChannelId, to: ChannelId) -> (bool, String) {
    let (user, to_mention) = (user.mention(), to.mention());
    if from == to {
        (false, format!("{user} is already in {to_mention}."))
    } else {
        (true, format!("Moved {user} to {to_mention}."))
    }
}

/// The member's highest role position, from the cached server roles.
fn rank(guild: &serenity::Guild, member: &Member) -> Rank {
    Rank {
        user: member.user.id,
        top_role: guild
            .member_highest_role(member)
            .map_or(0, |role| role.position),
    }
}

/// Checks that the command's author and the bot both outrank `target`.
async fn check_can_act_on(ctx: Context<'_>, verb: &str, target: &Member) -> Result<(), Error> {
    let guild_id = guild_id(ctx)?;
    let author = ctx
        .author_member()
        .await
        .ok_or("Couldn't look up your roles. Try again.")?
        .into_owned();
    let bot_id = ctx.framework().bot_id;
    let bot = guild_id.member(ctx, bot_id).await?;

    let guild = ctx
        .guild()
        .ok_or("Guild not cached yet. Try again later.")?;
    check_target(
        verb,
        rank(&guild, &author),
        rank(&guild, target),
        rank(&guild, &bot),
        guild.owner_id,
    )?;
    Ok(())
}

/// The voice channel `user` is in and whether they are server deafened, from the cache.
fn voice_state(ctx: Context<'_>, user: UserId) -> Result<(Option<ChannelId>, bool), Error> {
    let guild = ctx
        .guild()
        .ok_or("Guild not cached yet. Try again later.")?;
    Ok(guild
        .voice_states
        .get(&user)
        .map_or((None, false), |vs| (vs.channel_id, vs.deaf)))
}

/// Kick a member from the server.
#[poise::command(
    slash_command,
    guild_only,
    category = "Moderation",
    default_member_permissions = "KICK_MEMBERS",
    required_permissions = "KICK_MEMBERS",
    required_bot_permissions = "KICK_MEMBERS"
)]
pub async fn kick(
    ctx: Context<'_>,
    #[description = "Member to kick"] member: Member,
    #[description = "Why (shown in the audit log)"]
    #[max_length = 400]
    reason: Option<String>,
) -> Result<(), Error> {
    check_can_act_on(ctx, "kick", &member).await?;
    let audit = audit_reason(&ctx.author().name, reason.as_deref());
    member
        .kick_with_reason(ctx, &audit)
        .await
        .map_err(|e| format!("Failed to kick {}: {e}", member.mention()))?;
    reply(
        ctx,
        action_reply("Kicked", member.user.id, reason.as_deref()),
    )
    .await?;
    Ok(())
}

/// Ban a user from the server, optionally deleting their recent messages.
#[poise::command(
    slash_command,
    guild_only,
    category = "Moderation",
    default_member_permissions = "BAN_MEMBERS",
    required_permissions = "BAN_MEMBERS",
    required_bot_permissions = "BAN_MEMBERS"
)]
pub async fn ban(
    ctx: Context<'_>,
    #[description = "User to ban (they don't have to be in the server)"] user: User,
    #[description = "Why (shown in the audit log)"]
    #[max_length = 400]
    reason: Option<String>,
    #[description = "Delete their messages from the last 0 to 7 days (default 0)"]
    #[min = 0]
    #[max = 7]
    delete_message_days: Option<u8>,
) -> Result<(), Error> {
    let guild_id = guild_id(ctx)?;
    // Someone who has left the server can still be banned; only members have roles to check.
    if let Ok(member) = guild_id.member(ctx, user.id).await {
        check_can_act_on(ctx, "ban", &member).await?;
    } else if user.id == ctx.framework().bot_id {
        return Err("I can't ban myself.".into());
    }
    let audit = audit_reason(&ctx.author().name, reason.as_deref());
    guild_id
        .ban_with_reason(ctx, user.id, delete_message_days.unwrap_or(0), &audit)
        .await
        .map_err(|e| format!("Failed to ban {}: {e}", user.mention()))?;
    reply(ctx, action_reply("Banned", user.id, reason.as_deref())).await?;
    Ok(())
}

/// Server deafen or undeafen a member, if they're in a voice channel.
async fn set_deafened(ctx: Context<'_>, member: &Member, deafen: bool) -> Result<(), Error> {
    let user = member.user.id;
    let (channel, deafened_now) = voice_state(ctx, user)?;
    require_in_voice(user, channel)?;
    let (act, text) = deafen_reply(user, deafen, deafened_now);
    if act {
        let audit = audit_reason(&ctx.author().name, None);
        guild_id(ctx)?
            .edit_member(
                ctx,
                user,
                EditMember::new().deafen(deafen).audit_log_reason(&audit),
            )
            .await
            .map_err(|e| format!("Failed to update {}: {e}", user.mention()))?;
    }
    reply(ctx, text).await?;
    Ok(())
}

/// Server deafen a member in a voice channel.
#[poise::command(
    slash_command,
    guild_only,
    category = "Moderation",
    default_member_permissions = "DEAFEN_MEMBERS",
    required_permissions = "DEAFEN_MEMBERS",
    required_bot_permissions = "DEAFEN_MEMBERS"
)]
pub async fn deafen(
    ctx: Context<'_>,
    #[description = "Member to deafen"] member: Member,
) -> Result<(), Error> {
    set_deafened(ctx, &member, true).await
}

/// Undo a server deafen.
#[poise::command(
    slash_command,
    guild_only,
    category = "Moderation",
    default_member_permissions = "DEAFEN_MEMBERS",
    required_permissions = "DEAFEN_MEMBERS",
    required_bot_permissions = "DEAFEN_MEMBERS"
)]
pub async fn undeafen(
    ctx: Context<'_>,
    #[description = "Member to undeafen"] member: Member,
) -> Result<(), Error> {
    set_deafened(ctx, &member, false).await
}

/// Move a member to another voice channel.
#[poise::command(
    slash_command,
    guild_only,
    rename = "move",
    category = "Moderation",
    default_member_permissions = "MOVE_MEMBERS",
    required_permissions = "MOVE_MEMBERS",
    required_bot_permissions = "MOVE_MEMBERS"
)]
pub async fn move_member(
    ctx: Context<'_>,
    #[description = "Member to move"] member: Member,
    #[description = "Voice channel to move them to"]
    #[channel_types("Voice", "Stage")]
    channel: GuildChannel,
) -> Result<(), Error> {
    let user = member.user.id;
    let (current, _) = voice_state(ctx, user)?;
    let from = require_in_voice(user, current)?;
    let (act, text) = move_reply(user, from, channel.id);
    if act {
        let audit = audit_reason(&ctx.author().name, None);
        guild_id(ctx)?
            .edit_member(
                ctx,
                user,
                EditMember::new()
                    .voice_channel(channel.id)
                    .audit_log_reason(&audit),
            )
            .await
            .map_err(|e| format!("Failed to move {}: {e}", user.mention()))?;
    }
    reply(ctx, text).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: UserId = UserId::new(1);
    const MOD: UserId = UserId::new(2);
    const TARGET: UserId = UserId::new(3);
    const BOT: UserId = UserId::new(4);

    fn rank(user: UserId, top_role: u16) -> Rank {
        Rank { user, top_role }
    }

    fn check(author: Rank, target: Rank, bot: Rank) -> Result<(), String> {
        check_target("kick", author, target, bot, OWNER)
    }

    #[test]
    fn a_moderator_can_act_on_lower_members() {
        assert_eq!(check(rank(MOD, 5), rank(TARGET, 2), rank(BOT, 10)), Ok(()));
        assert_eq!(check(rank(MOD, 5), rank(TARGET, 0), rank(BOT, 1)), Ok(()));
    }

    #[test]
    fn nobody_can_target_themselves_the_bot_or_the_owner() {
        assert_eq!(
            check(rank(MOD, 5), rank(MOD, 5), rank(BOT, 10)),
            Err("You can't kick yourself.".into())
        );
        assert_eq!(
            check(rank(MOD, 5), rank(BOT, 10), rank(BOT, 10)),
            Err("I can't kick myself.".into())
        );
        assert_eq!(
            check(rank(MOD, 5), rank(OWNER, 0), rank(BOT, 10)),
            Err("You can't kick the server owner.".into())
        );
    }

    #[test]
    fn a_moderator_cant_act_on_equal_or_higher_members() {
        for target_role in [5, 6] {
            assert_eq!(
                check(rank(MOD, 5), rank(TARGET, target_role), rank(BOT, 10)),
                Err("You can't kick <@3>: their highest role is not below yours.".into())
            );
        }
    }

    #[test]
    fn the_owner_outranks_everyone_but_the_bot_still_needs_a_higher_role() {
        assert_eq!(
            check(rank(OWNER, 0), rank(TARGET, 7), rank(BOT, 10)),
            Ok(())
        );
        assert!(
            check(rank(OWNER, 0), rank(TARGET, 10), rank(BOT, 10))
                .unwrap_err()
                .starts_with("I can't kick <@3>: their highest role is not below mine.")
        );
    }

    #[test]
    fn audit_reason_names_the_moderator_and_fits_discords_limit() {
        assert_eq!(audit_reason("sindre", None), "By sindre");
        assert_eq!(audit_reason("sindre", Some("spam")), "By sindre: spam");
        let long = "x".repeat(1000);
        assert_eq!(
            audit_reason("sindre", Some(&long)).chars().count(),
            MAX_AUDIT_REASON
        );
    }

    #[test]
    fn action_replies() {
        assert_eq!(action_reply("Kicked", TARGET, None), "Kicked <@3>.");
        assert_eq!(
            action_reply("Banned", TARGET, Some("spam")),
            "Banned <@3>: spam"
        );
    }

    #[test]
    fn voice_commands_need_the_member_in_voice() {
        assert_eq!(
            require_in_voice(TARGET, None).unwrap_err().to_string(),
            "<@3> is not in a voice channel."
        );
        let channel = ChannelId::new(42);
        assert_eq!(require_in_voice(TARGET, Some(channel)).unwrap(), channel);
    }

    #[test]
    fn deafen_and_undeafen() {
        assert_eq!(
            deafen_reply(TARGET, true, false),
            (true, "Deafened <@3>.".into())
        );
        assert_eq!(
            deafen_reply(TARGET, true, true),
            (false, "<@3> is already deafened.".into())
        );
        assert_eq!(
            deafen_reply(TARGET, false, true),
            (true, "Undeafened <@3>.".into())
        );
        assert_eq!(
            deafen_reply(TARGET, false, false),
            (false, "<@3> is not deafened.".into())
        );
    }

    #[test]
    fn move_between_channels() {
        let (a, b) = (ChannelId::new(7), ChannelId::new(42));
        assert_eq!(
            move_reply(TARGET, a, b),
            (true, "Moved <@3> to <#42>.".into())
        );
        assert_eq!(
            move_reply(TARGET, b, b),
            (false, "<@3> is already in <#42>.".into())
        );
    }
}
