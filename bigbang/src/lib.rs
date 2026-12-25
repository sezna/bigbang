//! Gravitational n-body simulation with collisions, using a k-d tree.
//!
//! Create a [`GravTree`] from your own type and advance it. Your type needs to implement
//! [`AsEntity`], and either [`Integrate`] to be moved by gravity alone, or [`Responsive`] to decide
//! for itself how to respond to gravity and collisions.
//!
//! See [the README](https://github.com/sezna/bigbang/blob/master/bigbang/README.md) for a longer
//! introduction.

mod as_entity;
pub mod collisions;
mod config;
mod diagnostics;
mod entity;
mod grav_tree;
mod gravity;
pub mod integrators;
mod responsive;
mod tree;
mod vec3;

pub use as_entity::{AsEntity, Integrate};
pub use bigbang_derive::{AsEntity, Integrate};
pub use config::{BuildError, GravTreeBuilder, Multipole};
pub use diagnostics::Diagnostics;
pub use entity::{Entity, EntityId};
pub use grav_tree::GravTree;
pub use responsive::{Collision, Responsive, SimulationResult};
pub use vec3::Vec3;

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
