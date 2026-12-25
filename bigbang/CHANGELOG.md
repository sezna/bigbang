# Changelog

## 0.1.0 - 2026-12-25

**Simulations give different results than before**, because gravity was calculated incorrectly. If you tuned constants such as masses, stiffness or time steps, expect to tune them again.

### Fixed

- Gravity falls off with the square of the distance. It fell off with the distance itself.
- Accelerations no longer depend on the depth of the tree. They were doubled at every level.
- The tree separates entities by their position. It did not, which made it slow or inaccurate.
- No collisions are missed when `theta` is above 0.
- Entities at exactly the same position are reported as colliding.
- `soft_body` returns zero for entities that do not overlap, instead of the velocity, and no longer returns values that are not numbers.
- Empty simulations and entities without mass no longer panic.

### Added

- `GravTree::builder`, with new settings for the gravitational constant, softening and quadrupoles. It returns an error for settings and entities that make no sense.
- `leapfrog_step` and the `Integrate` trait, for accurate motion by gravity alone.
- `leapfrog_step_adaptive`, `suggested_time_step` and `advance_by`, for time steps that adapt.
- `advance`, which steps the simulation in place.
- `diagnostics`, with the energy, momentum and angular momentum.
- `accelerations`, `entities`, `into_entities`, `get`, `len`, `is_empty` and `set_time_step`.
- `integrators::semi_implicit_euler`, for use in `respond`.
- `EntityId`, which identifies an entity for the whole simulation.
- `#[derive(Integrate)]`, and support for `position` and `velocity` fields in `#[derive(AsEntity)]`.

### Changed

- Positions, velocities and accelerations are `Vec3` instead of separate numbers or tuples. This affects `Entity`, `SimulationResult` and `soft_body`. A `Vec3` converts to and from a tuple with `into()`.
- `GravTree::new` is replaced by `GravTree::builder`:
  `GravTree::new(&entities, 0.1, 3, 0.2, CalculateCollisions::No)` becomes
  `GravTree::builder(0.1).max_entities(3).theta(0.2).collisions(false).build(entities)?`.
- `SimulationResult::collisions` holds `Collision` values, with the other entity in `entity` and its id in `id`.
- Entities keep their order. They no longer need to be `Clone`, except for `as_vec`.
- `get_number_of_entities` is now `len`, and `set_theta` returns a `Result`.
- The serialized form of a `GravTree` holds the settings and entities, not the tree.
- `Entity` compares all its fields, including the velocity.

### Removed

- The unused C headers and build files. The C functions they described were removed earlier. The crate is no longer built as a C library either.
- `Entity::as_string`.
