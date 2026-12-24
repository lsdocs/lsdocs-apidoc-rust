//! Shapes.

use crate::{Area, Point};

/// A circle, see [`Area`] and [`crate::total`].
#[derive(Debug)]
pub struct Circle {
    /// Where.
    pub center: Point,
    /// How big.
    pub radius: f64,
}

impl Area for Circle {
    type Unit = f64;

    fn area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }
}

/// A square of a side.
#[derive(Debug)]
pub struct Square(pub f64);

impl Area for Square {
    type Unit = f64;
    const SIDES: usize = 4;

    fn area(&self) -> f64 {
        self.0 * self.0
    }
}

#[deprecated(note = "use [`Square`]")]
#[derive(Clone)]
pub struct Shed {
    pub width: f64,
    #[deprecated(since = "0.3.0", note = "sheds are flat")]
    pub height: f64,
}

/// Shows how.
///
/// ```{code-block}
/// # use geo::shapes::demo;
/// demo();
/// ```
pub fn demo() {}

/// A stack of shapes.
pub struct Stack<S, const N: usize> {
    shapes: Vec<S>,
    /// The highest, like [`Square`].
    pub top: Option<S>,
}

impl Stack<Circle, 1> {
    /// Adds a [`Circle`].
    pub fn push(&mut self, shape: Circle) {
        self.shapes.push(shape);
    }
}

impl Stack<Square, 2> {
    /// Adds a [`Square`].
    pub fn push(&mut self, shape: Square) {
        self.shapes.push(shape);
    }

    /// Only squares have it, unlike [`Stack::top()`] and the field
    /// [`top`](field@Stack::top).
    pub fn flat(&self) {}
}

impl<S, const N: usize> Stack<S, N> {
    /// The highest, or a [`Shed`].
    pub fn top(&self) -> Option<&S> {
        self.top.as_ref()
    }
}

/// A box, for circles unless said otherwise.
pub struct Crate<S = Circle>(S);

impl Crate<Square> {
    /// Holds a [`Square`].
    pub fn hold(&self) {}
}

impl Crate {
    /// Holds a [`Circle`].
    pub fn hold(&self) {}
}

/// Shapes of a kind each.
pub mod one {
    /// A kind.
    pub struct Kind;
}

/// Shapes of another kind.
pub mod two {
    /// A kind.
    pub struct Kind;
}

impl Crate<one::Kind> {
    /// Holds a [`one::Kind`].
    pub fn hold(&self) {}
}

impl Crate<two::Kind> {
    /// Holds a [`two::Kind`].
    pub fn hold(&self) {}
}
