//! Body types.

/// Body morphology: armor has a male and a female geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Body {
    /// Male body.
    Male,
    /// Female body.
    Female,
}
