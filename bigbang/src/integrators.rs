//! Helpers for updating positions and velocities in
//! [`Responsive::respond`](crate::Responsive::respond).

use crate::{AsEntity, Vec3};

/// Advances an entity by one time step with the semi-implicit Euler method, returning its new
/// position and velocity.
///
/// The velocity is updated first and the new velocity moves the position. Unlike the plain Euler
/// method, this does not make orbits gain energy steadily. For gravity alone,
/// [`GravTree::leapfrog_step`](crate::GravTree::leapfrog_step) is more accurate at the same cost.
pub fn semi_implicit_euler<T: AsEntity>(
    entity: &T,
    acceleration: Vec3,
    time_step: f64,
) -> (Vec3, Vec3) {
    let entity = entity.as_entity();
    let velocity = entity.velocity + acceleration * time_step;
    let position = entity.position + velocity * time_step;
    (position, velocity)
}
