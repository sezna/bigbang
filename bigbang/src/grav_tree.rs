use crate::config::{validate_entities, BuildError, Config, GravTreeBuilder};
use crate::diagnostics::Diagnostics;
use crate::tree::{Body, Tree};
use crate::{
    gravity, AsEntity, Collision, EntityId, Integrate, Responsive, SimulationResult, Vec3,
};
use rayon::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::ops::RangeInclusive;

/// A simulation: your entities, the settings, and the spatial tree that makes calculating their
/// gravity and collisions fast.
///
/// There are two ways to advance it:
/// * [`time_step`](GravTree::time_step) and [`advance`](GravTree::advance) let your type decide how
///   to respond to gravity and collisions, through [`Responsive`].
/// * [`leapfrog_step`](GravTree::leapfrog_step) moves the entities by gravity alone with an
///   accurate integrator, for types that implement [`Integrate`].
///
/// Serializing a tree stores the settings and the entities.
#[derive(Clone)]
pub struct GravTree<T> {
    config: Config,
    entities: Vec<T>,
    /// Always built from the current `entities`.
    tree: Tree,
    /// The accelerations of the current `entities`, if already known.
    accelerations: Option<Vec<Vec3>>,
}

impl GravTree<()> {
    /// Starts configuring a simulation that advances by `time_step` at a time.
    ///
    /// ```
    /// use bigbang::{Entity, GravTree};
    ///
    /// let entities = vec![Entity { mass: 1., ..Entity::default() }];
    /// let tree = GravTree::builder(0.01).theta(0.3).softening(0.05).build(entities)?;
    /// assert_eq!(tree.len(), 1);
    /// # Ok::<(), bigbang::BuildError>(())
    /// ```
    pub fn builder(time_step: f64) -> GravTreeBuilder {
        GravTreeBuilder::new(time_step)
    }
}

impl<T> GravTree<T> {
    /// The entities, in the order in which they were given.
    pub fn entities(&self) -> &[T] {
        &self.entities
    }

    /// Takes the entities out of the tree.
    pub fn into_entities(self) -> Vec<T> {
        self.entities
    }

    /// A copy of all entities, in the order in which they were given.
    pub fn as_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.entities.clone()
    }

    /// The entity with the given id, if there is one.
    pub fn get(&self, id: EntityId) -> Option<&T> {
        self.entities.get(id.0)
    }

    /// The number of entities.
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Changes `theta`. See [`GravTreeBuilder::theta`].
    pub fn set_theta(&mut self, theta: f64) -> Result<(), BuildError> {
        let config = Config {
            theta,
            ..self.config
        };
        config.validate()?;
        self.config = config;
        self.accelerations = None;
        Ok(())
    }

    /// Changes the time step.
    pub fn set_time_step(&mut self, time_step: f64) -> Result<(), BuildError> {
        let config = Config {
            time_step,
            ..self.config
        };
        config.validate()?;
        self.config = config;
        Ok(())
    }
}

impl<T: AsEntity + Send + Sync> GravTree<T> {
    pub(crate) fn from_parts(config: Config, entities: Vec<T>) -> Result<GravTree<T>, BuildError> {
        config.validate()?;
        validate_entities(&entities)?;
        Ok(GravTree::with_entities(config, entities))
    }

    fn with_entities(config: Config, entities: Vec<T>) -> GravTree<T> {
        let mut tree = Tree::default();
        tree.rebuild(&entities, config.max_entities);
        GravTree {
            config,
            entities,
            tree,
            accelerations: None,
        }
    }

    /// Calculates something for every entity in parallel. The result is in the order of the
    /// entities, but the work is done in the order of the tree, in which neighbors in memory are
    /// neighbors in space.
    fn for_each_body<R: Clone + Send>(
        &self,
        default: R,
        f: impl Fn(&Body) -> R + Send + Sync,
    ) -> Vec<R> {
        let in_tree_order: Vec<R> = self.tree.bodies().par_iter().map(f).collect();
        let mut result = vec![default; in_tree_order.len()];
        for (body, value) in self.tree.bodies().iter().zip(in_tree_order) {
            result[body.index] = value;
        }
        result
    }

    /// The gravitational acceleration of every entity, in the order of
    /// [`entities`](GravTree::entities).
    pub fn accelerations(&self) -> Vec<Vec3> {
        match &self.accelerations {
            Some(accelerations) => accelerations.clone(),
            None => self.calculate_accelerations(),
        }
    }

    fn calculate_accelerations(&self) -> Vec<Vec3> {
        self.for_each_body(Vec3::ZERO, |body| {
            gravity::acceleration(&self.tree, body, &self.config)
        })
    }

    /// Calculates the energy, momentum and so on of the whole simulation. These should stay nearly
    /// constant when entities move by gravity alone, so they show how accurate a run is.
    ///
    /// The potential energy is approximated in the same way as the forces, as set by `theta`.
    pub fn diagnostics(&self) -> Diagnostics {
        let potentials = self.for_each_body(0., |body| {
            gravity::potential(&self.tree, body, &self.config)
        });
        Diagnostics::new(&self.entities, &potentials)
    }

    /// The time step that suits the current state of the simulation: `accuracy` times the
    /// shortest time scale of any orbit or free fall in it. Smaller values of `accuracy` give
    /// smaller steps; 0.01 to 0.05 is a reasonable range.
    ///
    /// Returns `None` if no entity feels any gravity, so that every step is as good as another.
    ///
    /// This looks at distances and masses only. Entities that meet much faster than they would by
    /// falling towards each other need a smaller step than this.
    ///
    /// Without softening, the result approaches 0 as entities meet, so give it a lower limit.
    ///
    /// # Panics
    ///
    /// If `accuracy` is not positive and finite.
    pub fn suggested_time_step(&self, accuracy: f64) -> Option<f64> {
        assert!(
            accuracy > 0. && accuracy.is_finite(),
            "accuracy must be positive and finite, got {accuracy}"
        );
        let rate_squared = self
            .tree
            .bodies()
            .par_iter()
            .map(|body| gravity::dynamical_rate_squared(&self.tree, body, &self.config))
            .reduce(|| 0., f64::max);
        (rate_squared > 0.).then(|| accuracy / rate_squared.sqrt())
    }

    fn respond_all(&self, time_step: f64) -> Vec<T>
    where
        T: Responsive,
    {
        let calculated;
        let accelerations = match &self.accelerations {
            Some(accelerations) => accelerations,
            None => {
                calculated = self.calculate_accelerations();
                &calculated
            }
        };
        let collisions = if self.config.collisions {
            self.for_each_body(Vec::new(), |body| self.tree.collisions(body))
        } else {
            vec![Vec::new(); self.len()]
        };
        self.entities
            .par_iter()
            .zip(accelerations)
            .zip(collisions)
            .enumerate()
            .map(|(index, ((entity, &acceleration), collisions))| {
                let result = SimulationResult {
                    id: EntityId(index),
                    gravitational_acceleration: acceleration,
                    collisions: collisions
                        .into_iter()
                        .map(|other| Collision {
                            id: EntityId(other),
                            entity: &self.entities[other],
                        })
                        .collect(),
                };
                entity.respond(result, time_step)
            })
            .collect()
    }

    /// Returns the simulation as it is one time step later, leaving this one as it is. Every entity
    /// is replaced by the result of its [`Responsive::respond`].
    pub fn time_step(&self) -> GravTree<T>
    where
        T: Responsive,
    {
        GravTree::with_entities(self.config, self.respond_all(self.config.time_step))
    }

    /// Like [`time_step`](GravTree::time_step), but changes this simulation, which saves memory.
    pub fn advance(&mut self)
    where
        T: Responsive,
    {
        self.advance_by(self.config.time_step);
    }

    /// Like [`advance`](GravTree::advance), with a time step other than the configured one. Together
    /// with [`suggested_time_step`](GravTree::suggested_time_step), this makes the time step
    /// adaptive.
    ///
    /// # Panics
    ///
    /// If `time_step` is not finite.
    pub fn advance_by(&mut self, time_step: f64)
    where
        T: Responsive,
    {
        assert_finite(time_step);
        self.entities = self.respond_all(time_step);
        self.entities_changed();
    }

    fn entities_changed(&mut self) {
        self.tree.rebuild(&self.entities, self.config.max_entities);
        self.accelerations = None;
    }

    /// Moves the entities by gravity for one time step, with the leapfrog method.
    ///
    /// Leapfrog is a second-order method that keeps the energy of a simulation from drifting over
    /// time. It needs the acceleration once per step, like simpler methods. Collisions are ignored.
    pub fn leapfrog_step(&mut self)
    where
        T: Integrate,
    {
        self.leapfrog_step_by(self.config.time_step);
    }

    /// Like [`leapfrog_step`](GravTree::leapfrog_step), with a time step other than the configured
    /// one.
    ///
    /// # Panics
    ///
    /// If `time_step` is not finite.
    pub fn leapfrog_step_by(&mut self, time_step: f64)
    where
        T: Integrate,
    {
        assert_finite(time_step);
        let half_step = time_step / 2.;
        // The last step ended by calculating the accelerations that this one starts with.
        let accelerations = match self.accelerations.take() {
            Some(accelerations) => accelerations,
            None => self.calculate_accelerations(),
        };
        self.entities
            .par_iter_mut()
            .zip(accelerations)
            .for_each(|(entity, acceleration)| {
                let e = entity.as_entity();
                let velocity = e.velocity + acceleration * half_step;
                entity.set_motion(e.position + velocity * time_step, velocity);
            });
        self.entities_changed();

        let accelerations = self.calculate_accelerations();
        self.entities
            .par_iter_mut()
            .zip(&accelerations)
            .for_each(|(entity, &acceleration)| {
                let e = entity.as_entity();
                entity.set_motion(e.position, e.velocity + acceleration * half_step);
            });
        self.accelerations = Some(accelerations);
    }

    /// Like [`leapfrog_step`](GravTree::leapfrog_step), with a time step that adapts to how fast
    /// things are happening. It is the
    /// [suggested time step](GravTree::suggested_time_step) for `accuracy`, kept within `limits`.
    /// Returns the time step that was used.
    ///
    /// All entities share the same step. Because its size varies, the energy is not kept as well
    /// over very long runs as with a fixed step that is small enough.
    ///
    /// Use [softening](GravTreeBuilder::softening) if entities can come arbitrarily close to each
    /// other. Without it, the forces and the rate of change grow without limit as they meet. The
    /// lower limit then keeps the simulation going, but the result of the encounter is meaningless.
    ///
    /// # Panics
    ///
    /// If `accuracy` or the lower limit is not positive, or if the limits are not finite or not in
    /// order.
    pub fn leapfrog_step_adaptive(&mut self, accuracy: f64, limits: RangeInclusive<f64>) -> f64
    where
        T: Integrate,
    {
        let (min, max) = limits.into_inner();
        assert!(
            0. < min && min <= max && max.is_finite(),
            "time step limits must be positive, finite and in order, got {min}..={max}"
        );
        let time_step = self
            .suggested_time_step(accuracy)
            .map_or(max, |suggested| suggested.clamp(min, max));
        self.leapfrog_step_by(time_step);
        time_step
    }
}

fn assert_finite(time_step: f64) {
    assert!(
        time_step.is_finite(),
        "time step must be finite, got {time_step}"
    );
}

impl<T: fmt::Debug> fmt::Debug for GravTree<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GravTree")
            .field("config", &self.config)
            .field("entities", &self.entities)
            .finish_non_exhaustive()
    }
}

impl<T: Serialize> Serialize for GravTree<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename = "GravTree")]
        struct Stored<'a, T> {
            config: &'a Config,
            entities: &'a [T],
        }
        Stored {
            config: &self.config,
            entities: &self.entities,
        }
        .serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de> + AsEntity + Send + Sync> Deserialize<'de> for GravTree<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename = "GravTree")]
        struct Stored<T> {
            config: Config,
            entities: Vec<T>,
        }
        let stored = Stored::deserialize(deserializer)?;
        GravTree::from_parts(stored.config, stored.entities).map_err(serde::de::Error::custom)
    }
}
