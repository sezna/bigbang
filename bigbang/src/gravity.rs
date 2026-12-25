//! The gravitational field of a [`Tree`].
//!
//! With `d` the vector from the target to a source's center of mass and `r² = |d|² + softening²`,
//! a body of mass `M` has the potential `-GM / r`. For a node, the next term of the expansion in
//! the size of the node over its distance is added. With `S` the node's second moment, that is
//! `-G (3 d·Sd / r⁵ - tr(S) / r³) / 2`. The first-order term is zero, because offsets are measured
//! from the center of mass.

use crate::config::{Config, Multipole};
use crate::tree::{Body, Source, Tree};
use crate::Vec3;

/// The mass, direction and inverse distances of a source. `None` if the source is at the position of
/// the target and there is no softening, in which case it is taken to exert no force.
struct Interaction {
    mass: f64,
    /// `d / r`. Working with this instead of `d` avoids overflow at extreme distances.
    direction: Vec3,
    inverse: f64,
    inverse_squared: f64,
}

impl Interaction {
    #[inline]
    fn new(source: &Source, body: &Body, config: &Config) -> Option<Interaction> {
        let (mass, position) = match source {
            Source::Body(other) => (other.mass, other.position),
            Source::Node(node) => (node.mass, node.center_of_mass),
        };
        let offset = position - body.position;
        let inverse_squared = 1. / (offset.length_squared() + config.softening * config.softening);
        let inverse = inverse_squared.sqrt();
        inverse_squared.is_finite().then(|| Interaction {
            mass,
            direction: offset * inverse,
            inverse,
            inverse_squared,
        })
    }
}

pub(crate) fn acceleration(tree: &Tree, body: &Body, config: &Config) -> Vec3 {
    let mut total = Vec3::ZERO;
    tree.for_each_source(body, config.theta, |source| {
        let Some(i) = Interaction::new(&source, body, config) else {
            return;
        };
        total += i.direction * (i.mass * i.inverse_squared);
        if let (Source::Node(node), Multipole::Quadrupole) = (&source, config.multipole) {
            let moment = node.moment.times(i.direction);
            let radial = 7.5 * i.direction.dot(moment) - 1.5 * node.moment.trace();
            let quadrupole = i.direction * radial - moment * 3.;
            // In this order, because `1 / r⁴` could overflow by itself.
            total += quadrupole * i.inverse_squared * i.inverse_squared;
        }
    });
    total * config.gravitational_constant
}

pub(crate) fn potential(tree: &Tree, body: &Body, config: &Config) -> f64 {
    let mut total = 0.;
    tree.for_each_source(body, config.theta, |source| {
        let Some(i) = Interaction::new(&source, body, config) else {
            return;
        };
        total -= i.mass * i.inverse;
        if let (Source::Node(node), Multipole::Quadrupole) = (&source, config.multipole) {
            let radial = 3. * i.direction.dot(node.moment.times(i.direction)) - node.moment.trace();
            total -= 0.5 * radial * i.inverse * i.inverse_squared;
        }
    });
    total * config.gravitational_constant
}

/// The square of the rate at which the motion of `body` changes, that is `1 / t²` with `t` the time
/// scale of an orbit or free fall. For two bodies this is `G (M + m) / r³`.
pub(crate) fn dynamical_rate_squared(tree: &Tree, body: &Body, config: &Config) -> f64 {
    let mut sources = 0.;
    let mut nearest: f64 = 0.;
    tree.for_each_source(body, config.theta, |source| {
        if let Some(i) = Interaction::new(&source, body, config) {
            // This can overflow where the force does not. It must stay finite, because a mass of 0
            // times infinity is not a number.
            let inverse_cubed = (i.inverse * i.inverse_squared).min(f64::MAX);
            sources += i.mass * inverse_cubed;
            nearest = nearest.max(inverse_cubed);
        }
    });
    (sources + body.mass * nearest) * config.gravitational_constant.abs()
}
