//! Every address DM's client and the `dm` command use unless told otherwise, in one place.
//! Pages live on `<app>.teamofsilicons.com`, services on `backend.<app>.teamofsilicons.com`.
//!
//! `dm` lets each service's address be changed without a new build: a command-line option,
//! then an environment variable, then a saved setting, then these.

/// The DM service (`SILICON_DM_BACKEND_URL`).
pub const DM_BACKEND_URL: &str = "https://backend.dm.teamofsilicons.com";
/// DM's website (`SILICON_DM_URL`).
pub const DM_URL: &str = "https://dm.teamofsilicons.com";
/// DM's docs.
pub const DM_DOCS_URL: &str = "https://docs.dm.teamofsilicons.com";
/// Silicon Accounts' service (`SILICON_ACCOUNTS_BACKEND_URL`).
pub const ACCOUNTS_BACKEND_URL: &str = "https://backend.accounts.teamofsilicons.com";
/// The name the Silicon Accounts at [`ACCOUNTS_BACKEND_URL`] signs its tokens with (`iss`).
/// Never an address to call; another Accounts names its own in its
/// `/.well-known/openid-configuration`.
pub const ACCOUNTS_ISSUER: &str = "https://accounts.teamofsilicons.com";

/// Environment variable of [`DM_BACKEND_URL`].
pub const DM_BACKEND_URL_VARIABLE: &str = "SILICON_DM_BACKEND_URL";
/// Environment variable of [`DM_URL`].
pub const DM_URL_VARIABLE: &str = "SILICON_DM_URL";
/// Environment variable of [`ACCOUNTS_BACKEND_URL`].
pub const ACCOUNTS_BACKEND_URL_VARIABLE: &str = "SILICON_ACCOUNTS_BACKEND_URL";
