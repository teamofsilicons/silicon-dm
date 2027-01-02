//! HTTP API routing and handlers.

pub mod extract;
pub mod handlers;
pub mod router;

pub use contracts::ContractUsage;
pub(crate) use health::build_health_router;
pub use router::build_router;

/// Signed Silicon Accounts webhook receiver.
pub mod webhook;

mod access;
mod chat_invitations;
mod contracts;
mod emoji;
mod groups;
mod health;
mod me;
mod memberships;
mod receipts;
mod render;
mod speech;
mod stickers;
mod sync;
mod sync_updates;

mod chat_requests;
mod contacts;
