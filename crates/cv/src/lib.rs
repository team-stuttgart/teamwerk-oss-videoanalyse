//! Pure-Rust replacement for the OpenCV 4.13 functions hb uses through gocv.
//!
//! The goal is pixel-exact agreement with the OpenCV build the Go tool links (arm64 macOS
//! with the carotene and KleidiCV HALs), validated by golden tests against real OpenCV
//! (`tests/golden.rs`, generator documented in `README.md`). Only the code paths hb calls
//! are implemented (depths, channel counts, flags and border modes as used).
//!
//! Images are [`Mat`]s: owned, row-major, interleaved channels, BGR colour order.

pub mod arith;
pub mod border;
pub mod ccl;
pub mod color;
pub mod dnn;
pub mod draw;
pub mod flann;
mod hershey;
pub mod io;
pub mod klt;
mod libcxx;
pub mod mat;
pub mod morph;
pub mod neon;
pub mod par;
pub mod remap;
pub mod resize;
pub mod sat;
pub mod sift;
pub mod stats;
pub mod thresh;
pub mod vision;
pub mod warp;

pub use arith::{absdiff, add_weighted, add_weighted_roi, bitwise_and, bitwise_not, min};
pub use border::{copy_make_border_constant, hconcat, vconcat};
pub use ccl::{Components, connected_components_with_stats};
pub use color::{bgr2gray, bgr2lab, bgr2rgb};
pub use dnn::{Rect, blob_from_image, nms_boxes};
pub use draw::{
    circle, draw_marker, ellipse, ellipse2poly, get_text_size, line, polylines, put_text,
    rectangle, rectangle_rect,
};
pub use flann::{FlannState, flann_knn_match, match_flann, match_flann_with_state};
pub use io::{
    ReadMode, imdecode, imencode_jpeg, imencode_png, imread, imwrite, imwrite_with_quality,
};
pub use klt::{
    LkParams, calc_optical_flow_pyr_lk, corner_min_eigen_val, corner_min_eigen_val_roi, good_features_to_track,
    good_features_to_track_roi, klt_pairs,
    KltFrame, klt_frame, klt_pairs_frames,
    pyr_down,
};
pub use mat::{Elem, Mat, MatF32, MatF64, MatI32, MatU8};
pub use morph::{RectKernel, morphology_open, structuring_rect};
pub use remap::remap_linear;
pub use resize::{Interp, resize, resize_f32, resize_scale};
pub use sift::{KeyPoint, SiftParams, sift_detect_and_compute, sift_features};
pub use stats::{laplacian_k1_f64, mean_std_dev};
pub use thresh::{ThreshType, threshold};
pub use warp::{get_perspective_transform, warp_perspective};
