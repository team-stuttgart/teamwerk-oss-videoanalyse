//! Errors of the TeamWERK client. Go wraps sentinel errors with fmt.Errorf("%w"); here an error
//! carries its message, the sentinel it wraps (if any) and whether the stream may still work.

use std::fmt;

/// The sentinel errors of the Go package (errors.Is targets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentinel {
    InvalidCredentials,
    TooManyAttempts,
    SessionExpired,
    NotFound,
    DownloadBusy,
}

impl Sentinel {
    pub fn text(self) -> &'static str {
        match self {
            Sentinel::InvalidCredentials => "E-Mail oder Passwort falsch",
            Sentinel::TooManyAttempts => "zu viele Anmeldeversuche, bitte später erneut versuchen",
            Sentinel::SessionExpired => "Sitzung abgelaufen, bitte erneut anmelden",
            Sentinel::NotFound => "nicht gefunden",
            Sentinel::DownloadBusy => {
                "es läuft schon ein Download für dieses Konto, bitte später erneut versuchen"
            }
        }
    }
}

/// An error with the message the user sees.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub msg: String,
    pub sentinel: Option<Sentinel>,
    /// errTryStream: the download failed in a way the stream may avoid
    pub try_stream: bool,
}

impl Error {
    pub fn new(msg: impl Into<String>) -> Error {
        Error { msg: msg.into(), sentinel: None, try_stream: false }
    }

    pub fn sentinel(s: Sentinel) -> Error {
        Error { msg: s.text().into(), sentinel: Some(s), try_stream: false }
    }

    /// fmt.Errorf("op: %w", e)
    pub fn wrap(self, op: &str) -> Error {
        Error { msg: format!("{op}: {}", self.msg), ..self }
    }

    /// fmt.Errorf("%w%w", e, errTryStream)
    pub fn try_stream(self) -> Error {
        Error { try_stream: true, ..self }
    }

    /// errors.Is(err, s)
    pub fn is(&self, s: Sentinel) -> bool {
        self.sentinel == Some(s)
    }

    /// Any other error (I/O, library) with Go's `err.Error()` text.
    pub fn from_anyhow(e: &anyhow::Error) -> Error {
        Error::new(format!("{e:#}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::new(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
