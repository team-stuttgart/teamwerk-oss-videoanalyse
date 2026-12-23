//! Where the ball is in every second of play (ball holder or free ball), the
//! hand-labelled ground truth for it and its evaluation. No OpenCV. Port of
//! internal/possession.

mod eval;
mod gt;
mod run;
mod timeline;

pub use eval::*;
pub use gt::*;
pub use run::*;
pub use timeline::*;

/// Go's os error text of an io error.
pub(crate) fn go_io_msg(e: &std::io::Error) -> String {
    hb_detections::go_io_msg(e)
}
