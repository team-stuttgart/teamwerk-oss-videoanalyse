//! Errors whose message is meant for the user; the CLI prints them without a stack trace.
//! Port of internal/usererr.

use std::fmt;

/// An error with a message for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserError {
    pub msg: String,
}

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

impl std::error::Error for UserError {}

/// Returns a user error with the given message.
pub fn new(msg: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(UserError { msg: msg.into() })
}

/// Reports whether err is (or wraps) a user error.
pub fn is(err: &anyhow::Error) -> bool {
    err.chain().any(|e| e.downcast_ref::<UserError>().is_some())
}

/// `user_err!("fmt", args...)` builds an `anyhow::Error` holding a [`UserError`].
#[macro_export]
macro_rules! user_err {
    ($($arg:tt)*) => { $crate::new(format!($($arg)*)) };
}

/// `bail_user!("fmt", args...)` returns early with a user error.
#[macro_export]
macro_rules! bail_user {
    ($($arg:tt)*) => { return Err($crate::new(format!($($arg)*))) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_wrapped() {
        let e = user_err!("x {}", 1);
        assert!(is(&e));
        let w = e.context("outer");
        assert!(is(&w));
        assert!(!is(&anyhow::anyhow!("plain")));
    }
}
