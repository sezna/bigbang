//! Functions for calculating the effect of collisions.
//!
//! You do not need to use these; they are provided for convenience. Each takes two entities and
//! some parameters and returns the acceleration that the collision exerts on the first one.

use crate::{AsEntity, Vec3};

/// Uses [Hooke's law](https://en.wikipedia.org/wiki/Hooke%27s_law) to push `p1` away from `p2` with
/// a force proportional to how much they overlap. `stiffness` is the force per unit of overlap.
///
/// Returns zero if the two do not overlap, if they have the same position (there is no direction
/// to push in), or if `p1` has no mass.
pub fn soft_body<T: AsEntity>(p1: &T, p2: &T, stiffness: f64) -> Vec3 {
    let p1 = p1.as_entity();
    let p2 = p2.as_entity();
    let away = p1.position - p2.position;
    let distance = away.length();
    let overlap = p1.radius + p2.radius - distance;
    if overlap <= 0. || distance == 0. || p1.mass == 0. {
        return Vec3::ZERO;
    }
    (away / distance) * (stiffness * overlap / p1.mass)
}
