use crate::{AsEntity, Vec3};

/// Properties of a whole simulation, from
/// [`GravTree::diagnostics`](crate::GravTree::diagnostics).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Diagnostics {
    pub total_mass: f64,
    /// Zero if there is no mass.
    pub center_of_mass: Vec3,
    pub kinetic_energy: f64,
    /// Entities at exactly the same position do not contribute, unless there is softening.
    pub potential_energy: f64,
    pub momentum: Vec3,
    /// Angular momentum around the origin.
    pub angular_momentum: Vec3,
}

impl Diagnostics {
    /// `potentials` holds the gravitational potential at every entity.
    pub(crate) fn new<T: AsEntity>(entities: &[T], potentials: &[f64]) -> Diagnostics {
        let mut result = Diagnostics::default();
        let mut weighted = Vec3::ZERO;
        for (entity, potential) in entities.iter().zip(potentials) {
            let e = entity.as_entity();
            let momentum = e.velocity * e.mass;
            result.total_mass += e.mass;
            weighted += e.position * e.mass;
            result.kinetic_energy += 0.5 * e.mass * e.velocity.length_squared();
            // Half, because every pair is counted from both sides.
            result.potential_energy += 0.5 * e.mass * potential;
            result.momentum += momentum;
            result.angular_momentum += e.position.cross(momentum);
        }
        if result.total_mass > 0. {
            result.center_of_mass = weighted / result.total_mass;
        }
        result
    }

    pub fn total_energy(&self) -> f64 {
        self.kinetic_energy + self.potential_energy
    }
}
