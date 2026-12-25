use crate::{EntityId, Vec3};

/// Defines how your type responds to the results of the simulation at every time step.
///
/// This is the flexible way to run a simulation: you decide what collisions and gravity do. If you
/// only need gravity, [`GravTree::leapfrog_step`](crate::GravTree::leapfrog_step) is more accurate
/// and needs no `Responsive` implementation.
pub trait Responsive {
    /// Return the entity as it is one time step later.
    ///
    /// See [`collisions`](crate::collisions) for collision forces and
    /// [`integrators`](crate::integrators) for updating the position and velocity.
    fn respond(&self, simulation_result: SimulationResult<'_, Self>, time_step: f64) -> Self
    where
        Self: Sized;
}

/// What the simulation calculated for one entity.
#[derive(Debug)]
pub struct SimulationResult<'a, T> {
    /// The entity this result is for.
    pub id: EntityId,
    /// The entities that overlap with this one. Always empty if the tree was built with
    /// collisions turned off.
    pub collisions: Vec<Collision<'a, T>>,
    /// The acceleration caused by the gravity of all other entities.
    pub gravitational_acceleration: Vec3,
}

/// Another entity that overlaps with the one responding.
#[derive(Debug)]
pub struct Collision<'a, T> {
    pub id: EntityId,
    pub entity: &'a T,
}
