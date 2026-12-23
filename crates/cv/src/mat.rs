//! Owned, row-major, contiguous image matrix (OpenCV `cv::Mat` subset).
//!
//! Channels are interleaved; colour images are BGR like in OpenCV.

/// Element types a [`Mat`] can hold (OpenCV depths CV_8U, CV_32S, CV_32F, CV_64F).
pub trait Elem: Copy + Default + PartialEq + std::fmt::Debug + Send + Sync + 'static {
    /// OpenCV depth code (CV_8U = 0, CV_32S = 4, CV_32F = 5, CV_64F = 6).
    const DEPTH: i32;
    /// Value as f64 (for scalars and statistics).
    fn to_f64(self) -> f64;
    /// `saturate_cast` from f64 (OpenCV rounding: to nearest, ties to even).
    fn from_f64(v: f64) -> Self;
}

impl Elem for u8 {
    const DEPTH: i32 = 0;
    fn to_f64(self) -> f64 {
        self as f64
    }
    fn from_f64(v: f64) -> Self {
        crate::sat::u8_from_i32(crate::sat::round_f64(v))
    }
}

impl Elem for i32 {
    const DEPTH: i32 = 4;
    fn to_f64(self) -> f64 {
        self as f64
    }
    fn from_f64(v: f64) -> Self {
        crate::sat::round_f64(v)
    }
}

impl Elem for f32 {
    const DEPTH: i32 = 5;
    fn to_f64(self) -> f64 {
        self as f64
    }
    fn from_f64(v: f64) -> Self {
        v as f32
    }
}

impl Elem for f64 {
    const DEPTH: i32 = 6;
    fn to_f64(self) -> f64 {
        self
    }
    fn from_f64(v: f64) -> Self {
        v
    }
}

/// Image matrix: `rows` x `cols` pixels with `channels` interleaved values each.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mat<T: Elem> {
    rows: usize,
    cols: usize,
    channels: usize,
    data: Vec<T>,
}

/// 8-bit image (CV_8UC1 / CV_8UC3).
pub type MatU8 = Mat<u8>;
/// 32-bit float matrix (CV_32FC1, ...).
pub type MatF32 = Mat<f32>;
/// 64-bit float matrix (CV_64FC1, ...).
pub type MatF64 = Mat<f64>;
/// 32-bit integer matrix (CV_32SC1, ...).
pub type MatI32 = Mat<i32>;

impl<T: Elem> Mat<T> {
    /// Zero-filled matrix.
    pub fn new(rows: usize, cols: usize, channels: usize) -> Self {
        assert!(channels >= 1, "channels must be >= 1");
        Mat {
            rows,
            cols,
            channels,
            data: vec![T::default(); rows * cols * channels],
        }
    }

    /// Matrix filled with one value per channel (OpenCV `Mat(rows, cols, type, Scalar)`).
    /// `scalar` holds up to 4 channel values (BGR order); missing ones are 0.
    pub fn filled(rows: usize, cols: usize, channels: usize, scalar: [f64; 4]) -> Self {
        let mut m = Self::new(rows, cols, channels);
        let px: Vec<T> = (0..channels)
            .map(|c| T::from_f64(if c < 4 { scalar[c] } else { 0.0 }))
            .collect();
        for p in m.data.chunks_exact_mut(channels) {
            p.copy_from_slice(&px);
        }
        m
    }

    /// Wraps a buffer (row-major, interleaved channels).
    pub fn from_vec(rows: usize, cols: usize, channels: usize, data: Vec<T>) -> Self {
        assert!(channels >= 1, "channels must be >= 1");
        assert_eq!(
            data.len(),
            rows * cols * channels,
            "buffer size does not match {rows}x{cols}x{channels}"
        );
        Mat {
            rows,
            cols,
            channels,
            data,
        }
    }

    /// Copies a buffer (OpenCV `NewMatFromBytes`).
    pub fn from_slice(rows: usize, cols: usize, channels: usize, data: &[T]) -> Self {
        Self::from_vec(rows, cols, channels, data.to_vec())
    }

    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn channels(&self) -> usize {
        self.channels
    }
    /// True for a 0x0 matrix (OpenCV `Mat.Empty()`).
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    /// Number of values per row (cols * channels).
    pub fn row_len(&self) -> usize {
        self.cols * self.channels
    }
    pub fn data(&self) -> &[T] {
        &self.data
    }
    pub fn data_mut(&mut self) -> &mut [T] {
        &mut self.data
    }
    pub fn into_vec(self) -> Vec<T> {
        self.data
    }

    /// Row `y` as slice of cols * channels values.
    pub fn row(&self, y: usize) -> &[T] {
        let n = self.row_len();
        &self.data[y * n..(y + 1) * n]
    }
    pub fn row_mut(&mut self, y: usize) -> &mut [T] {
        let n = self.row_len();
        &mut self.data[y * n..(y + 1) * n]
    }

    /// Value at (y, x, c).
    #[inline]
    pub fn at(&self, y: usize, x: usize, c: usize) -> T {
        self.data[(y * self.cols + x) * self.channels + c]
    }
    #[inline]
    pub fn set(&mut self, y: usize, x: usize, c: usize, v: T) {
        let i = (y * self.cols + x) * self.channels + c;
        self.data[i] = v;
    }

    /// Copy of the region (x, y, w, h) (OpenCV `Region` followed by `Clone`). Panics if the
    /// region is not inside the matrix.
    pub fn roi(&self, x: usize, y: usize, w: usize, h: usize) -> Self {
        assert!(
            x + w <= self.cols && y + h <= self.rows,
            "roi outside the matrix"
        );
        let cn = self.channels;
        let mut out = Self::new(h, w, cn);
        for r in 0..h {
            let src = &self.row(y + r)[x * cn..(x + w) * cn];
            out.row_mut(r).copy_from_slice(src);
        }
        out
    }

    /// Copies `src` into this matrix with its top-left corner at (x, y) (OpenCV
    /// `src.CopyTo(dst.Region(...))`). Panics if it does not fit.
    pub fn paste(&mut self, src: &Self, x: usize, y: usize) {
        assert_eq!(src.channels, self.channels, "channel count differs");
        assert!(
            x + src.cols <= self.cols && y + src.rows <= self.rows,
            "paste outside the matrix"
        );
        let cn = self.channels;
        for r in 0..src.rows {
            self.row_mut(y + r)[x * cn..(x + src.cols) * cn].copy_from_slice(src.row(r));
        }
    }

    /// Same shape and channel count.
    pub fn same_shape<U: Elem>(&self, o: &Mat<U>) -> bool {
        self.rows == o.rows && self.cols == o.cols && self.channels == o.channels
    }

    /// Element-wise conversion to another depth with `saturate_cast` (OpenCV `convertTo`
    /// without scaling).
    pub fn convert<U: Elem>(&self) -> Mat<U> {
        Mat {
            rows: self.rows,
            cols: self.cols,
            channels: self.channels,
            data: self.data.iter().map(|&v| U::from_f64(v.to_f64())).collect(),
        }
    }
}
