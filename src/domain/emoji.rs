//! Reactions and custom emoji: what DM takes as an emoji, and the pictures an account keeps
//! under names of its own.

use std::{collections::HashSet, hash::BuildHasher, sync::LazyLock};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use super::ActorRef;
use crate::AppError;

/// Most different reactions one message carries.
pub const MAX_REACTIONS_PER_MESSAGE: usize = 20;
/// Most custom emoji in one account's collection.
pub const MAX_CUSTOM_EMOJIS: i64 = 500;
/// Longest custom emoji picture URL, in characters.
pub const MAX_EMOJI_URL_CHARACTERS: usize = 2048;
/// Longest custom emoji name, in characters.
pub const MAX_EMOJI_NAME_CHARACTERS: usize = 32;

/// One emoji: a flag, a keycap, or a pictograph with its variation selector, skin tone, ZWJ
/// joins and tag sequence. A Unicode property rather than a list, so an emoji newer than this
/// build works too; the website checks the same pattern (`thread-model.ts`).
static EMOJI: LazyLock<Result<regex::Regex, regex::Error>> = LazyLock::new(|| {
    regex::Regex::new(
        r"^(?:\p{Regional_Indicator}{2}|[#*0-9]\x{FE0F}?\x{20E3}|\p{Extended_Pictographic}[\x{FE0E}\x{FE0F}]?\p{Emoji_Modifier}?(?:\x{200D}\p{Extended_Pictographic}[\x{FE0E}\x{FE0F}]?\p{Emoji_Modifier}?)*[\x{E0020}-\x{E007F}]*)$",
    )
});

/// Whether `value` is exactly one Unicode emoji.
#[must_use]
pub fn is_emoji(value: &str) -> bool {
    EMOJI.as_ref().is_ok_and(|pattern| pattern.is_match(value))
}

/// A custom emoji name in its stored form: 2 to 32 of a–z, 0–9 and `_`, written with or
/// without its colons and in any case (`:S2:` is `s2`), so what a Carbon types matches.
///
/// # Errors
/// 422 `validation_error` naming the rule.
pub fn emoji_name(value: &str) -> Result<String, AppError> {
    let bare = value
        .strip_prefix(':')
        .and_then(|inner| inner.strip_suffix(':'))
        .unwrap_or(value)
        .to_ascii_lowercase();
    if (2..=MAX_EMOJI_NAME_CHARACTERS).contains(&bare.len())
        && bare
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Ok(bare);
    }
    Err(AppError::invalid(format!(
        "\"{}\" is not a custom emoji name: a name is 2 to 32 letters a–z, digits and _.",
        value.chars().take(64).collect::<String>()
    ))
    .with_hint("Pick a name such as party_parrot; it is what you type between colons (:party_parrot:) to send it."))
}

/// The first free name for `name` in a collection: `name` itself, else `name1`, `name2`…
/// (the end of `name` gives way so the number fits in 32 characters).
#[must_use]
pub fn numbered<S: BuildHasher>(name: &str, taken: &HashSet<String, S>) -> String {
    if !taken.contains(name) {
        return name.to_owned();
    }
    // A collection holds at most 500, so a free number comes long before the end of the range.
    (1..=u32::MAX)
        .map(|n| {
            let suffix = n.to_string();
            let keep = name.len().min(MAX_EMOJI_NAME_CHARACTERS - suffix.len());
            // Names are ASCII, so any byte index is a character boundary.
            format!("{}{suffix}", &name[..keep])
        })
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_default()
}

/// A custom emoji picture: an `https` URL of at most 2,048 characters.
///
/// # Errors
/// 422 `validation_error`.
pub fn emoji_url(url: &Url) -> Result<(), AppError> {
    if url.scheme() == "https" && url.as_str().chars().count() <= MAX_EMOJI_URL_CHARACTERS {
        return Ok(());
    }
    Err(AppError::invalid(
        "A custom emoji's picture is an https URL of at most 2,048 characters.",
    )
    .with_hint("Upload the picture first (the website does it for you) and give its permanent https link."))
}

/// One emoji on a message and the accounts that reacted with it, in the order they did.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Reaction {
    /// A Unicode emoji, or `:name:` for a custom one.
    pub emoji: String,
    /// A custom emoji's picture; absent for a Unicode emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<Url>,
    /// How many accounts reacted with it.
    pub count: usize,
    /// Who reacted with it, first first.
    pub accounts: Vec<ActorRef>,
    /// When each of `accounts` reacted, in the same order. Beside them, not in them: an account
    /// is rendered from a reference that holds nothing else.
    #[serde(default)]
    pub reacted_at: Vec<ReactedAt>,
}

/// When an account reacted: RFC 3339, as every time DM answers.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ReactedAt(#[serde(with = "time::serde::rfc3339")] pub OffsetDateTime);

/// What a reaction is made of (`reaction.add`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionInput {
    /// A Unicode emoji (`👍`), or `:name:` for a custom emoji.
    pub emoji: String,
    /// A custom emoji's picture: the one of a reaction or a message you saw it in. Without
    /// it, `:name:` is the emoji of that name in your own collection.
    #[serde(default)]
    pub image_url: Option<Url>,
    /// Make this the account's only reaction on the message: its other reactions there come
    /// off in the same change. For interfaces that show one reaction per person.
    #[serde(default)]
    pub replace: bool,
}

/// A custom emoji: a picture an account keeps under a name.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CustomEmoji {
    /// Stable identifier.
    pub id: Uuid,
    /// The name typed between colons to send it (`party_parrot` → `:party_parrot:`).
    pub name: String,
    /// The picture.
    pub image_url: Url,
    /// When it joined the collection.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// What a custom emoji is made of (`emoji.add`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomEmojiInput {
    /// The name wanted; a number is added when the collection already has it.
    pub name: String,
    /// The picture.
    pub image_url: Url,
}

/// An account's custom emoji, oldest first.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CustomEmojiList {
    /// The collection.
    pub items: Vec<CustomEmoji>,
}

/// A custom emoji a message's text names (`:name:`), as its sender had it then.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MessageEmoji {
    /// The name, without colons.
    pub name: String,
    /// The picture.
    pub image_url: Url,
}

#[cfg(test)]
mod tests {
    use super::{emoji_name, is_emoji, numbered};

    #[test]
    fn every_kind_of_emoji_is_one_and_words_are_not() {
        for emoji in [
            "👍",
            "❤️",
            "👍🏽",
            "🇮🇳",
            "1️⃣",
            "#️⃣",
            "👨‍👩‍👧‍👦",
            "🏳️‍🌈",
            "🧑🏻‍💻",
            "🏴󠁧󠁢󠁳󠁣󠁴󠁿",
            "©️",
            "🫠",
            "🫶🏾",
        ] {
            assert!(is_emoji(emoji), "{emoji}");
        }
        for word in ["", "a", "👍👍", "👍 ", ":party:", "1", "ok", "\u{200D}"] {
            assert!(!is_emoji(word), "{word:?}");
        }
    }

    #[test]
    fn names_are_lowercase_with_or_without_colons() {
        assert_eq!(emoji_name(":S2:").ok().as_deref(), Some("s2"));
        assert_eq!(
            emoji_name("party_parrot").ok().as_deref(),
            Some("party_parrot")
        );
        assert!(emoji_name("a").is_err());
        assert!(emoji_name("has space").is_err());
        assert!(emoji_name("ünï").is_err());
        assert!(emoji_name(&"x".repeat(33)).is_err());
    }

    #[test]
    fn a_taken_name_takes_the_next_number() {
        let taken = ["s2", "s21", "party"].map(str::to_owned).into();
        assert_eq!(numbered("new", &taken), "new");
        assert_eq!(numbered("party", &taken), "party1");
        assert_eq!(numbered("s2", &taken), "s22");
        let long = "x".repeat(32);
        let taken = [long.clone()].into();
        assert_eq!(numbered(&long, &taken), format!("{}1", "x".repeat(31)));
    }
}
