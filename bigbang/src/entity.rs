use crate::{AsEntity, Vec3};
use serde::{Deserialize, Serialize};

/// A sphere with a position, velocity, radius and mass: the form in which the simulation sees your
/// type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub velocity: Vec3,
    pub position: Vec3,
    pub radius: f64,
    pub mass: f64,
}

impl AsEntity for Entity {
    fn as_entity(&self) -> Entity {
        *self
    }
}

/// Identifies an entity within a [`GravTree`](crate::GravTree).
///
/// It is the entity's index in the collection the tree was built from. The tree keeps that order,
/// so an id refers to the same entity for the whole simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntityId(pub(crate) usize);

impl EntityId {
    /// The index of the entity in [`GravTree::entities`](crate::GravTree::entities).
    pub fn index(self) -> usize {
        self.0
    }
}
