//! The subset of Go's `image.Rectangle` the jersey code uses (same canonicalisation,
//! intersection and union semantics).

use std::fmt;

/// `image.Rectangle`: Min inclusive, Max exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rectangle {
    pub min_x: i64,
    pub min_y: i64,
    pub max_x: i64,
    pub max_y: i64,
}

impl Rectangle {
    /// `image.Rect`: swaps the coordinates if needed so that the rectangle is well-formed.
    pub fn new(x0: i64, y0: i64, x1: i64, y1: i64) -> Rectangle {
        let (x0, x1) = if x0 > x1 { (x1, x0) } else { (x0, x1) };
        let (y0, y1) = if y0 > y1 { (y1, y0) } else { (y0, y1) };
        Rectangle { min_x: x0, min_y: y0, max_x: x1, max_y: y1 }
    }

    pub fn dx(&self) -> i64 {
        self.max_x - self.min_x
    }

    pub fn dy(&self) -> i64 {
        self.max_y - self.min_y
    }

    pub fn empty(&self) -> bool {
        self.min_x >= self.max_x || self.min_y >= self.max_y
    }

    /// `Intersect`: the largest rectangle inside both; the zero rectangle if empty.
    pub fn intersect(&self, s: &Rectangle) -> Rectangle {
        let mut r = *self;
        r.min_x = r.min_x.max(s.min_x);
        r.min_y = r.min_y.max(s.min_y);
        r.max_x = r.max_x.min(s.max_x);
        r.max_y = r.max_y.min(s.max_y);
        if r.empty() { Rectangle::default() } else { r }
    }

    /// `Union`: the smallest rectangle containing both (an empty one is ignored).
    pub fn union(&self, s: &Rectangle) -> Rectangle {
        if self.empty() {
            return *s;
        }
        if s.empty() {
            return *self;
        }
        Rectangle {
            min_x: self.min_x.min(s.min_x),
            min_y: self.min_y.min(s.min_y),
            max_x: self.max_x.max(s.max_x),
            max_y: self.max_y.max(s.max_y),
        }
    }
}

/// Go's `%v` of an `image.Rectangle`: `(x0,y0)-(x1,y1)`.
impl fmt::Display for Rectangle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({},{})-({},{})", self.min_x, self.min_y, self.max_x, self.max_y)
    }
}
