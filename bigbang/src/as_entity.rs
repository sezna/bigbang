use crate::{Entity, Vec3};

/// A type that can represent itself as a gravitational body.
///
/// Implement it by hand, or derive it for a struct with `f64` fields `radius` and `mass` and either
/// [`Vec3`] fields `position` and `velocity`, or `f64` fields `x`, `y`, `z`, `vx`, `vy` and `vz`.
///
/// If you depend on this crate under another name, tell the derive macro with
/// `#[bigbang(crate = "other_name")]`.
pub trait AsEntity {
    /// Return an [`Entity`] representation of your struct.
    fn as_entity(&self) -> Entity;
}

/// A type whose motion the built-in integrators can update, such as
/// [`GravTree::leapfrog_step`](crate::GravTree::leapfrog_step).
///
/// It can be derived for the same structs as [`AsEntity`].
pub trait Integrate: AsEntity {
    /// Replace the position and velocity.
    fn set_motion(&mut self, position: Vec3, velocity: Vec3);
}

impl Integrate for Entity {
    fn set_motion(&mut self, position: Vec3, velocity: Vec3) {
        self.position = position;
        self.velocity = velocity;
    }
}
