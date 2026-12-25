use crate::{AsEntity, EntityId, GravTree};
use serde::{Deserialize, Serialize};
use std::fmt;

/// How a distant group of entities is approximated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Multipole {
    /// As a single point at the center of mass.
    Monopole,
    /// Also taking into account how the group is spread around its center of mass. This is much
    /// more accurate at the same `theta`, for slightly more work per group.
    Quadrupole,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Config {
    pub(crate) time_step: f64,
    pub(crate) theta: f64,
    pub(crate) max_entities: usize,
    pub(crate) gravitational_constant: f64,
    pub(crate) softening: f64,
    pub(crate) collisions: bool,
    pub(crate) multipole: Multipole,
}

impl Config {
    pub(crate) fn validate(&self) -> Result<(), BuildError> {
        let non_negative = |value: f64| value.is_finite() && value >= 0.;
        if !self.time_step.is_finite() {
            Err(BuildError::InvalidTimeStep(self.time_step))
        } else if !non_negative(self.theta) {
            Err(BuildError::InvalidTheta(self.theta))
        } else if self.max_entities == 0 {
            Err(BuildError::InvalidMaxEntities)
        } else if !self.gravitational_constant.is_finite() {
            Err(BuildError::InvalidGravitationalConstant(
                self.gravitational_constant,
            ))
        } else if !non_negative(self.softening) {
            Err(BuildError::InvalidSoftening(self.softening))
        } else {
            Ok(())
        }
    }
}

pub(crate) fn validate_entities<T: AsEntity>(entities: &[T]) -> Result<(), BuildError> {
    let valid = |entity: &T| {
        let entity = entity.as_entity();
        entity.position.is_finite()
            && entity.velocity.is_finite()
            && entity.mass.is_finite()
            && entity.mass >= 0.
            && entity.radius.is_finite()
            && entity.radius >= 0.
    };
    match entities.iter().position(|entity| !valid(entity)) {
        Some(index) => Err(BuildError::InvalidEntity(EntityId(index))),
        None => Ok(()),
    }
}

/// Configures and creates a [`GravTree`]. Start with [`GravTree::builder`].
#[derive(Clone, Debug)]
pub struct GravTreeBuilder {
    config: Config,
}

impl GravTreeBuilder {
    pub(crate) fn new(time_step: f64) -> GravTreeBuilder {
        GravTreeBuilder {
            config: Config {
                time_step,
                theta: 0.5,
                max_entities: 8,
                gravitational_constant: 1.,
                softening: 0.,
                collisions: true,
                multipole: Multipole::Quadrupole,
            },
        }
    }

    /// How readily groups of entities are approximated. A group is treated as a whole when its
    /// size divided by its distance is less than `theta`. At 0 nothing is approximated, which is
    /// exact and slow. The default is 0.5.
    pub fn theta(mut self, theta: f64) -> Self {
        self.config.theta = theta;
        self
    }

    /// The most entities a leaf of the tree may hold. This affects speed; at a `theta` of 0 it
    /// has no effect on the result beyond rounding. The default is 8.
    pub fn max_entities(mut self, max_entities: usize) -> Self {
        self.config.max_entities = max_entities;
        self
    }

    /// The gravitational constant, in the units you use for mass, length and time. The default
    /// is 1.
    pub fn gravitational_constant(mut self, gravitational_constant: f64) -> Self {
        self.config.gravitational_constant = gravitational_constant;
        self
    }

    /// The softening length, which limits the force between entities that are very close: the
    /// squared distance is increased by its square. This avoids extreme accelerations in close
    /// encounters. The default is 0, which is exact Newtonian gravity.
    pub fn softening(mut self, softening: f64) -> Self {
        self.config.softening = softening;
        self
    }

    /// Whether to look for collisions in [`GravTree::time_step`]. The default is `true`.
    pub fn collisions(mut self, collisions: bool) -> Self {
        self.config.collisions = collisions;
        self
    }

    /// How groups of entities are approximated. The default is [`Multipole::Quadrupole`].
    pub fn multipole(mut self, multipole: Multipole) -> Self {
        self.config.multipole = multipole;
        self
    }

    /// Creates the tree. Fails if a setting or an entity has a value that makes no sense, such as
    /// a negative mass or a position that is not a number.
    pub fn build<T: AsEntity + Send + Sync>(
        self,
        entities: impl Into<Vec<T>>,
    ) -> Result<GravTree<T>, BuildError> {
        GravTree::from_parts(self.config, entities.into())
    }
}

/// A setting or entity that cannot be simulated.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum BuildError {
    /// The time step is not finite.
    InvalidTimeStep(f64),
    /// `theta` is negative or not finite.
    InvalidTheta(f64),
    /// The maximum number of entities in a leaf is 0.
    InvalidMaxEntities,
    /// The gravitational constant is not finite.
    InvalidGravitationalConstant(f64),
    /// The softening length is negative or not finite.
    InvalidSoftening(f64),
    /// The entity has a value that is not finite, or a negative mass or radius.
    InvalidEntity(EntityId),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::InvalidTimeStep(v) => write!(f, "time step must be finite, got {v}"),
            BuildError::InvalidTheta(v) => {
                write!(f, "theta must be finite and not negative, got {v}")
            }
            BuildError::InvalidMaxEntities => write!(f, "max_entities must be at least 1"),
            BuildError::InvalidGravitationalConstant(v) => {
                write!(f, "gravitational constant must be finite, got {v}")
            }
            BuildError::InvalidSoftening(v) => {
                write!(f, "softening must be finite and not negative, got {v}")
            }
            BuildError::InvalidEntity(id) => write!(
                f,
                "entity {} has a value that is not finite, or a negative mass or radius",
                id.index()
            ),
        }
    }
}

impl std::error::Error for BuildError {}
