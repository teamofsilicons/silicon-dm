//! Stickers: pictures sent as messages of their own, kept in packs an account adds, makes
//! and shares.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use super::{ActorRef, emoji::is_emoji};
use crate::AppError;

/// Most stickers in one pack.
pub const MAX_STICKERS_PER_PACK: usize = 120;
/// Most packs one account makes.
pub const MAX_OWN_STICKER_PACKS: i64 = 100;
/// Most packs one account has added to its stickers.
pub const MAX_ADDED_STICKER_PACKS: i64 = 200;
/// Longest pack name, in characters.
pub const MAX_STICKER_PACK_NAME_CHARACTERS: usize = 64;
/// Longest pack description, in characters.
pub const MAX_STICKER_PACK_DESCRIPTION_CHARACTERS: usize = 280;
/// Longest sticker picture URL, in characters.
pub const MAX_STICKER_URL_CHARACTERS: usize = 2048;
/// Most packs one page of the store answers.
pub const MAX_STICKER_STORE_PAGE: i64 = 100;

/// One sticker of a pack.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Sticker {
    /// Stable identifier: what a message names to send it.
    pub id: Uuid,
    /// The picture.
    pub image_url: Url,
    /// The Unicode emoji it stands for, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
}

/// A sticker pack with its stickers, as the asking account sees it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StickerPack {
    /// Stable identifier.
    pub id: Uuid,
    /// The pack's name.
    pub name: String,
    /// What the pack is, in a sentence; empty when it has none.
    pub description: String,
    /// Whether the store lists it. Any pack can be read and added by its id.
    pub published: bool,
    /// The account that made it; absent for the packs DM itself offers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<ActorRef>,
    /// Who drew one of DM's own packs, and under which licence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<String>,
    /// Whether the asking account has added it to its stickers.
    pub installed: bool,
    /// Whether the asking account made it, and so may change it.
    pub editable: bool,
    /// How many accounts have added it.
    pub installs: i64,
    /// The pack's page on the website, to share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Url>,
    /// Its stickers, in the pack's order.
    pub stickers: Vec<Sticker>,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When its name, description, listing or stickers last changed.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// The packs an account has added, newest first.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StickerPackList {
    /// The packs.
    pub items: Vec<StickerPack>,
}

/// One page of the store.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StickerPackPage {
    /// This page's packs: DM's own first, then the most added.
    pub items: Vec<StickerPack>,
    /// How many packs match in all.
    pub total: i64,
    /// The page size asked for.
    pub limit: i64,
    /// Where this page starts.
    pub offset: i64,
}

/// What a sticker is made of (`sticker.add`, and each sticker of `sticker_pack.create`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickerInput {
    /// The picture.
    pub image_url: Url,
    /// The Unicode emoji it stands for.
    #[serde(default)]
    pub emoji: Option<String>,
}

/// What a pack is made of (`sticker_pack.create`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickerPackCreate {
    /// The pack's name.
    pub name: String,
    /// What the pack is, in a sentence.
    #[serde(default)]
    pub description: Option<String>,
    /// Whether the store lists it.
    #[serde(default)]
    pub published: bool,
    /// Its stickers, in order: one at least.
    pub stickers: Vec<StickerInput>,
}

/// What changes about a pack (`sticker_pack.update`); a field left out stays as it is.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickerPackUpdate {
    /// A new name.
    #[serde(default)]
    pub name: Option<String>,
    /// A new description; empty takes it away.
    #[serde(default)]
    pub description: Option<String>,
    /// Whether the store lists it.
    #[serde(default)]
    pub published: Option<bool>,
}

/// The sticker a new message is: named by its id. A sticker sent back as a message or a
/// pack gave it is taken too, and only its id is read.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StickerRef {
    /// The sticker's id.
    pub id: Uuid,
}

/// The sticker a message is, as it was when sent.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct MessageSticker {
    /// The sticker's id.
    pub id: Uuid,
    /// Its pack (GET /api/v1/sticker-packs/{pack_id} shows it, while the pack exists).
    pub pack_id: Uuid,
    /// The picture.
    pub image_url: Url,
    /// The Unicode emoji it stands for, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
}

/// A pack name as it is stored: trimmed, 1 to 64 characters, none of them a control.
///
/// # Errors
/// 422 `validation_error` naming the rule.
pub fn pack_name(value: &str) -> Result<String, AppError> {
    let name = value.trim();
    if (1..=MAX_STICKER_PACK_NAME_CHARACTERS).contains(&name.chars().count())
        && !name.chars().any(char::is_control)
    {
        return Ok(name.to_owned());
    }
    Err(AppError::invalid(format!(
        "A sticker pack's name is 1 to {MAX_STICKER_PACK_NAME_CHARACTERS} characters on one line."
    ))
    .with_hint("Pick a short name people will recognise the pack by, such as Office cats."))
}

/// A pack description as it is stored: trimmed, at most 280 characters.
///
/// # Errors
/// 422 `validation_error` naming the rule.
pub fn pack_description(value: &str) -> Result<String, AppError> {
    let description = value.trim();
    if description.chars().count() <= MAX_STICKER_PACK_DESCRIPTION_CHARACTERS
        && !description.chars().any(|c| c.is_control() && c != '\n')
    {
        return Ok(description.to_owned());
    }
    Err(AppError::invalid(format!(
        "A sticker pack's description is at most {MAX_STICKER_PACK_DESCRIPTION_CHARACTERS} characters."
    ))
    .with_hint("Say what the pack is in a sentence, or leave description out."))
}

/// Checks one sticker: an `https` picture of at most 2,048 characters and, when it names an
/// emoji, exactly one Unicode emoji.
///
/// # Errors
/// 422 `validation_error` naming the rule.
pub fn sticker_input(input: &StickerInput) -> Result<(), AppError> {
    if input.image_url.scheme() != "https"
        || input.image_url.as_str().chars().count() > MAX_STICKER_URL_CHARACTERS
    {
        return Err(AppError::invalid(
            "A sticker's picture is an https URL of at most 2,048 characters.",
        )
        .with_hint("Upload the picture first (the website does it for you) and give its permanent https link. A square picture with a transparent background, 512 pixels a side, looks best."));
    }
    if input.emoji.as_deref().is_some_and(|emoji| !is_emoji(emoji)) {
        return Err(AppError::invalid(
            "A sticker's emoji is exactly one Unicode emoji (😀, 👍🏽, 🇮🇳).",
        )
        .with_hint("Give the one emoji the sticker stands for, or leave emoji out."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{StickerInput, pack_description, pack_name, sticker_input};

    /// Whether DM takes a sticker with this picture and emoji.
    fn taken(url: &str, emoji: Option<&str>) -> bool {
        url.parse().is_ok_and(|image_url| {
            sticker_input(&StickerInput {
                image_url,
                emoji: emoji.map(str::to_owned),
            })
            .is_ok()
        })
    }

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(
            pack_name("  Office cats ").ok().as_deref(),
            Some("Office cats")
        );
        assert!(pack_name("   ").is_err());
        assert!(pack_name("two\nlines").is_err());
        assert!(pack_name(&"x".repeat(65)).is_err());
        assert!(pack_description(&"x".repeat(280)).is_ok());
        assert!(pack_description(&"x".repeat(281)).is_err());
    }

    #[test]
    fn a_sticker_is_an_https_picture_with_at_most_one_emoji() {
        assert!(taken("https://files.example/cat.webp", Some("🐱")));
        assert!(taken("https://files.example/cat.webp", None));
        assert!(!taken("http://files.example/cat.webp", None));
        assert!(!taken("https://files.example/cat.webp", Some("cat")));
        assert!(!taken("https://files.example/cat.webp", Some("🐱🐱")));
    }
}
