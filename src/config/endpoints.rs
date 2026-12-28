//! Every address the DM service calls or names, in one place.
//!
//! Pages live on `<app>.teamofsilicons.com`, services on `backend.<app>.teamofsilicons.com`.
//! Each default can be changed without a new build by the environment variable beside it;
//! nothing else in the service spells an address out.

use std::borrow::Cow;

use url::Url;

use super::{RuntimeEnvironment, SettingsError, invalid, optional, validate_url};

/// The DM service itself (`SILICON_DM_BACKEND_URL`).
pub const DM_BACKEND_URL: &str = "https://backend.dm.teamofsilicons.com";
/// DM's website: invitations, group and sticker links (`SILICON_DM_URL`).
pub const DM_URL: &str = "https://dm.teamofsilicons.com";
/// Silicon Accounts' service (`SILICON_ACCOUNTS_BACKEND_URL`).
pub const ACCOUNTS_BACKEND_URL: &str = "https://backend.accounts.teamofsilicons.com";
/// The `iss` of every token of the Silicon Accounts at [`ACCOUNTS_BACKEND_URL`]. A name, never
/// an address to call; another Accounts names its own in `/.well-known/openid-configuration`.
pub const ACCOUNTS_ISSUER: &str = "https://accounts.teamofsilicons.com";
/// Silicon Contacts' service (`SILICON_CONTACTS_BACKEND_URL`).
pub const CONTACTS_BACKEND_URL: &str = "https://backend.contacts.teamofsilicons.com";
/// Ting's service (`SILICON_TING_BACKEND_URL`).
pub const TING_BACKEND_URL: &str = "https://backend.ting.teamofsilicons.com";
/// Silicon Briefcase's service: the address its public file links carry. DM never calls it.
pub const BRIEFCASE_BACKEND_URL: &str = "https://backend.briefcase.teamofsilicons.com";
/// What those links carried until 2026-12, and saved messages still do. A message is sealed
/// once sent, so its links are never rewritten: [`current_link`] hands them out as they are now.
const FORMER_BRIEFCASE_URL: &str = "https://api.briefcase.teamofsilicons.com";
/// Files DM names by link that moved with their service: the address before and now, and the
/// path they live under. Saved links are never rewritten, only handed out as they are now.
const MOVED_FILES: [(&str, &str, &str); 2] = [
    (
        FORMER_BRIEFCASE_URL,
        BRIEFCASE_BACKEND_URL,
        "/api/v1/public/",
    ),
    // The photos accounts chose: DM keeps the links Silicon Accounts gave it.
    (ACCOUNTS_ISSUER, ACCOUNTS_BACKEND_URL, "/v1/photos/"),
];
/// DM's docs.
pub const DM_DOCS_URL: &str = "https://docs.dm.teamofsilicons.com";

/// Environment variable of [`DM_BACKEND_URL`].
pub const DM_BACKEND_URL_VARIABLE: &str = "SILICON_DM_BACKEND_URL";
/// Environment variable of [`DM_URL`].
pub const DM_URL_VARIABLE: &str = "SILICON_DM_URL";
/// Environment variable of [`ACCOUNTS_BACKEND_URL`].
pub const ACCOUNTS_BACKEND_URL_VARIABLE: &str = "SILICON_ACCOUNTS_BACKEND_URL";
/// Environment variable of [`CONTACTS_BACKEND_URL`].
pub const CONTACTS_BACKEND_URL_VARIABLE: &str = "SILICON_CONTACTS_BACKEND_URL";
/// Environment variable of [`TING_BACKEND_URL`].
pub const TING_BACKEND_URL_VARIABLE: &str = "SILICON_TING_BACKEND_URL";

/// A stored link as DM hands it out: a public Briefcase file or an account's photo at the
/// address its service answers on now, anything else unchanged.
#[must_use]
pub fn current_link(link: &str) -> Cow<'_, str> {
    MOVED_FILES
        .into_iter()
        .find_map(|(before, now, files)| {
            link.strip_prefix(before)
                .filter(|path| path.starts_with(files))
                .map(|path| Cow::Owned(format!("{now}{path}")))
        })
        .unwrap_or(Cow::Borrowed(link))
}

/// Every address the file behind `link` may be stored under, to find it again: the one it has
/// now, and for a public Briefcase file the one it had before.
#[must_use]
pub fn stored_links(link: &str) -> Vec<String> {
    let now = current_link(link).into_owned();
    let before = now
        .strip_prefix(BRIEFCASE_BACKEND_URL)
        .filter(|path| path.starts_with("/api/v1/public/"))
        .map(|path| format!("{FORMER_BRIEFCASE_URL}/api/v1/public/{}", path.trim_start_matches("/api/v1/public/")));
    std::iter::once(now).chain(before).collect()
}

/// The address in `variable`, or `default` when it is unset.
///
/// # Errors
///
/// Returns an invalid-variable error for anything but a bare origin over HTTPS (or over HTTP
/// on this machine, outside production).
pub fn address(
    variable: &'static str,
    default: &str,
    environment: RuntimeEnvironment,
) -> Result<Url, SettingsError> {
    origin(
        variable,
        optional(variable).as_deref().unwrap_or(default),
        environment,
    )
}

fn origin(
    variable: &'static str,
    raw: &str,
    environment: RuntimeEnvironment,
) -> Result<Url, SettingsError> {
    let url = Url::parse(raw.trim())
        .map_err(|error| invalid(variable, format!("is not a URL ({error})")))?;
    validate_url(variable, &url, environment)?;
    if url.path() != "/" {
        return Err(invalid(
            variable,
            "must be the address alone, without a path, query or fragment",
        ));
    }
    Ok(url)
}

/// The versioned API under the DM service's address.
#[must_use]
pub fn api_base(service: &Url) -> Url {
    let mut base = service.clone();
    base.set_path("/api/v1/");
    base
}

/// Where DM hands updates to Ting: `SILICON_TING_BACKEND_URL`, else the hosted Ting when DM
/// signs in with the hosted Silicon Accounts. Beside another Accounts, Ting is off until the
/// variable names one: the hosted Ting would refuse its proofs, and must never be sent them.
pub(super) fn ting(
    accounts: &Url,
    environment: RuntimeEnvironment,
) -> Result<Option<Url>, SettingsError> {
    if optional(TING_BACKEND_URL_VARIABLE).is_none() && known_issuer(accounts).is_none() {
        return Ok(None);
    }
    address(TING_BACKEND_URL_VARIABLE, TING_BACKEND_URL, environment).map(Some)
}

/// The issuer of the hosted Silicon Accounts, which needs no request to learn.
#[must_use]
pub fn known_issuer(accounts: &Url) -> Option<String> {
    (accounts.as_str().trim_end_matches('/') == ACCOUNTS_BACKEND_URL)
        .then(|| ACCOUNTS_ISSUER.to_owned())
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::{
        ACCOUNTS_BACKEND_URL, ACCOUNTS_ISSUER, BRIEFCASE_BACKEND_URL, CONTACTS_BACKEND_URL,
        DM_BACKEND_URL, DM_URL, FORMER_BRIEFCASE_URL, TING_BACKEND_URL, api_base, current_link,
        known_issuer, origin, stored_links,
    };
    use crate::config::RuntimeEnvironment;

    #[test]
    fn only_public_briefcase_files_are_handed_out_with_the_new_address() {
        let old = "/api/v1/public/9e9693be/apps/dm/note.webm?view=inline";
        let new = "/api/v1/public/9e9693be/apps/dm/note.webm?view=inline";
        assert_eq!(current_link(&format!("{FORMER_BRIEFCASE_URL}{old}")), format!("{BRIEFCASE_BACKEND_URL}{new}"));
        for other in [
            format!("{BRIEFCASE_BACKEND_URL}{new}"),
            format!("{FORMER_BRIEFCASE_URL}/docs"),
            format!("{FORMER_BRIEFCASE_URL}.example{old}"),
            format!("https://files.example/?of={FORMER_BRIEFCASE_URL}{old}"),
        ] {
            assert_eq!(current_link(&other), other);
        }
    }

    #[test]
    fn an_account_photo_is_handed_out_with_the_new_address() {
        let path = "/v1/photos/0190c3a2-7c1d-7e55-8a44-1f0f6f6f0a11";
        assert_eq!(
            current_link(&format!("{ACCOUNTS_ISSUER}{path}")),
            format!("{ACCOUNTS_BACKEND_URL}{path}")
        );
        for other in [
            format!("{ACCOUNTS_BACKEND_URL}{path}"),
            format!("{ACCOUNTS_ISSUER}/authorize"),
            format!("{ACCOUNTS_ISSUER}.example{path}"),
            "https://iris.teamofsilicons.com/c/ada.png".to_owned(),
        ] {
            assert_eq!(current_link(&other), other);
        }
    }

    #[test]
    fn a_public_briefcase_file_is_found_under_either_address() {
        let path = "/api/v1/public/9e9693be/apps/dm/party.webp";
        let both = [
            format!("{BRIEFCASE_BACKEND_URL}{path}"),
            format!("{FORMER_BRIEFCASE_URL}/api/v1/public/9e9693be/apps/dm/party.webp"),
        ];
        for link in &both {
            assert_eq!(stored_links(link), both);
        }
        let other = "https://media.example/party.webp";
        assert_eq!(stored_links(other), [other]);
    }

    #[test]
    fn services_and_pages_have_their_own_addresses() -> anyhow::Result<()> {
        for service in [
            DM_BACKEND_URL,
            ACCOUNTS_BACKEND_URL,
            CONTACTS_BACKEND_URL,
            TING_BACKEND_URL,
        ] {
            assert!(service.starts_with("https://backend."), "{service}");
            assert_eq!(
                origin("TEST", service, RuntimeEnvironment::Production)?.as_str(),
                format!("{service}/")
            );
        }
        assert_eq!(DM_URL, "https://dm.teamofsilicons.com");
        assert_eq!(
            api_base(&Url::parse(DM_BACKEND_URL)?).as_str(),
            "https://backend.dm.teamofsilicons.com/api/v1/"
        );
        Ok(())
    }

    #[test]
    fn only_the_hosted_accounts_has_an_issuer_known_without_asking() -> anyhow::Result<()> {
        // The issuer is a name that tokens carry: it does not move with the service.
        assert_eq!(ACCOUNTS_ISSUER, "https://accounts.teamofsilicons.com");
        assert_eq!(
            known_issuer(&Url::parse(ACCOUNTS_BACKEND_URL)?).as_deref(),
            Some(ACCOUNTS_ISSUER)
        );
        for other in [
            "https://backend.accounts.example",
            ACCOUNTS_ISSUER,
            "http://127.0.0.1:9589",
        ] {
            assert_eq!(known_issuer(&Url::parse(other)?), None, "{other}");
        }
        Ok(())
    }

    #[test]
    fn an_address_is_a_bare_origin() {
        for good in ["https://dm.example", " http://localhost:9590 "] {
            assert!(
                origin("TEST", good, RuntimeEnvironment::Development).is_ok(),
                "{good}"
            );
        }
        for bad in [
            "",
            "dm.example",
            "http://dm.example",
            "https://user:pw@dm.example",
            "https://dm.example/api/v1",
            "https://dm.example/?x=1",
            "https://dm.example/#x",
        ] {
            assert!(
                origin("TEST", bad, RuntimeEnvironment::Development).is_err(),
                "{bad}"
            );
        }
        assert!(
            origin(
                "TEST",
                "http://localhost:9590",
                RuntimeEnvironment::Production
            )
            .is_err(),
            "production always needs HTTPS"
        );
    }
}
