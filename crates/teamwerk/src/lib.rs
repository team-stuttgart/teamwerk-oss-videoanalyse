//! Port of internal/teamwerk: the TeamWERK client and `hb teamwerk serve` for the viewer.

mod analysis;
mod api;
mod client;
mod error;
mod import;
mod serve;
mod stream;
mod vault;

pub use analysis::AnalysisMeta;
pub use api::{Game, Report, ReportEvent, ReportPlayer, RosterPlayer, Season, Team, Video, date_only};
pub use client::{Cancel, Client, REFRESH_COOKIE, USER_AGENT};
pub use error::{Error, Result, Sentinel};
pub use import::{Lineup, from_report, from_roster, home_guest, side, youth};
pub use serve::{AnalysisStatus, GameEntry, ImportResult, Probe, ProbeParts, Request, Response, TeamEntry, serve, serve_parts, serve_vault};
pub use vault::{MemVault, NoVault, OLD_SERVICE, SERVICE, Vault, VaultError, VaultResult, account};
pub use stream::set_ffmpeg;
pub use vault::os as os_vault;

#[cfg(test)]
mod tests;
