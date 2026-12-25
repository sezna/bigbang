//! The spatial tree. It holds only what is needed to calculate forces and find collisions; the
//! user's own entities stay in [`GravTree`](crate::GravTree).

use crate::{AsEntity, Vec3};
use rayon::prelude::*;

/// Below this many bodies, a subtree is built on the current thread.
const PARALLEL_BUILD_THRESHOLD: usize = 4096;

/// The parts of an entity that matter for forces and collisions.
#[derive(Clone, Copy)]
pub(crate) struct Body {
    pub(crate) position: Vec3,
    pub(crate) mass: f64,
    pub(crate) radius: f64,
    /// Index of the entity this body was made from.
    pub(crate) index: usize,
}

/// A node of the tree, which stands for a contiguous range of [`Tree::bodies`].
#[derive(Clone, Copy, Default)]
pub(crate) struct Node {
    /// Corners of the smallest box that holds all the positions.
    min: Vec3,
    max: Vec3,
    /// The longest side of that box.
    extent: f64,
    /// The largest radius of any body in the node.
    max_radius: f64,
    pub(crate) mass: f64,
    pub(crate) center_of_mass: Vec3,
    pub(crate) moment: SecondMoment,
    start: usize,
    end: usize,
    /// Number of nodes in this subtree, including this one. A leaf has 1.
    subtree_len: usize,
}

/// The sum of `mass * s * s^T` over all bodies, where `s` is the offset from the center of mass.
/// This is what the quadrupole term of the gravitational field is calculated from.
#[derive(Clone, Copy, Default)]
pub(crate) struct SecondMoment {
    xx: f64,
    yy: f64,
    zz: f64,
    xy: f64,
    xz: f64,
    yz: f64,
}

impl SecondMoment {
    fn add_point(&mut self, mass: f64, s: Vec3) {
        self.xx += mass * s.x * s.x;
        self.yy += mass * s.y * s.y;
        self.zz += mass * s.z * s.z;
        self.xy += mass * s.x * s.y;
        self.xz += mass * s.x * s.z;
        self.yz += mass * s.y * s.z;
    }

    fn add(&mut self, other: &SecondMoment) {
        self.xx += other.xx;
        self.yy += other.yy;
        self.zz += other.zz;
        self.xy += other.xy;
        self.xz += other.xz;
        self.yz += other.yz;
    }

    pub(crate) fn trace(&self) -> f64 {
        self.xx + self.yy + self.zz
    }

    pub(crate) fn times(&self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.xx * v.x + self.xy * v.y + self.xz * v.z,
            self.xy * v.x + self.yy * v.y + self.yz * v.z,
            self.xz * v.x + self.yz * v.y + self.zz * v.z,
        )
    }
}

/// Something that exerts gravity on a body.
pub(crate) enum Source<'a> {
    Body(&'a Body),
    /// A node far enough away to be treated as a whole.
    Node(&'a Node),
}

/// A k-d tree over a set of bodies.
///
/// The nodes are stored in depth-first order: a node's left child directly follows it, and the
/// node after its whole subtree is `subtree_len` further on. Walking the tree therefore needs no
/// recursion, only a choice between going to the next node and skipping a subtree.
#[derive(Clone, Default)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
    /// Bodies, ordered so that every node covers a contiguous range.
    bodies: Vec<Body>,
}

impl Tree {
    /// Replaces the contents of the tree, reusing its memory.
    pub(crate) fn rebuild<T: AsEntity + Sync>(&mut self, entities: &[T], max_entities: usize) {
        entities
            .par_iter()
            .enumerate()
            .map(|(index, entity)| {
                let entity = entity.as_entity();
                Body {
                    position: entity.position,
                    mass: entity.mass,
                    radius: entity.radius,
                    index,
                }
            })
            .collect_into_vec(&mut self.bodies);
        self.nodes.clear();
        if !self.bodies.is_empty() {
            let node_count = node_counts(self.bodies.len(), max_entities).0;
            self.nodes.resize(node_count, Node::default());
            build(&mut self.nodes, &mut self.bodies, 0, max_entities);
        }
    }

    pub(crate) fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Calls `visit` with everything that exerts gravity on `body`. Nodes that look small enough
    /// from the body, as set by `theta`, are visited as a whole.
    #[inline]
    pub(crate) fn for_each_source<'a>(
        &'a self,
        body: &Body,
        theta: f64,
        mut visit: impl FnMut(Source<'a>),
    ) {
        let theta_squared = theta * theta;
        let mut i = 0;
        while let Some(node) = self.nodes.get(i) {
            if node.subtree_len == 1 {
                for other in &self.bodies[node.start..node.end] {
                    if other.index != body.index {
                        visit(Source::Body(other));
                    }
                }
                i += 1;
            } else if node.is_distant(body.position, theta_squared) {
                visit(Source::Node(node));
                i += node.subtree_len;
            } else {
                i += 1;
            }
        }
    }

    /// The indices of the entities that overlap with `body`, in ascending order.
    pub(crate) fn collisions(&self, body: &Body) -> Vec<usize> {
        let mut found = Vec::new();
        let mut i = 0;
        while let Some(node) = self.nodes.get(i) {
            let reach = body.radius + node.max_radius;
            if node.distance_squared_to_box(body.position) > reach * reach {
                i += node.subtree_len;
                continue;
            }
            if node.subtree_len == 1 {
                for other in &self.bodies[node.start..node.end] {
                    let reach = body.radius + other.radius;
                    let distance_squared = (other.position - body.position).length_squared();
                    if other.index != body.index && distance_squared <= reach * reach {
                        found.push(other.index);
                    }
                }
            }
            i += 1;
        }
        found.sort_unstable();
        found
    }
}

impl Node {
    /// Whether the node looks small enough from `position` to be treated as a whole. This is never
    /// the case from inside its box, so a body is never attracted by a node that contains it.
    #[inline]
    fn is_distant(&self, position: Vec3, theta_squared: f64) -> bool {
        let distance_squared = (self.center_of_mass - position).length_squared();
        distance_squared * theta_squared > self.extent * self.extent
            && self.distance_squared_to_box(position) > 0.
    }

    #[inline]
    fn distance_squared_to_box(&self, position: Vec3) -> f64 {
        (self.min - position)
            .max(position - self.max)
            .max(Vec3::ZERO)
            .length_squared()
    }

    fn leaf(bodies: &[Body], start: usize) -> Node {
        let mut node = Node {
            min: bodies[0].position,
            max: bodies[0].position,
            start,
            end: start + bodies.len(),
            subtree_len: 1,
            ..Node::default()
        };
        let mut weighted = Vec3::ZERO;
        for body in bodies {
            node.min = node.min.min(body.position);
            node.max = node.max.max(body.position);
            node.max_radius = node.max_radius.max(body.radius);
            node.mass += body.mass;
            weighted += body.position * body.mass;
        }
        node.set_center_and_extent(weighted);
        for body in bodies {
            node.moment
                .add_point(body.mass, body.position - node.center_of_mass);
        }
        node
    }

    fn parent(left: &Node, right: &Node) -> Node {
        let mut node = Node {
            min: left.min.min(right.min),
            max: left.max.max(right.max),
            max_radius: left.max_radius.max(right.max_radius),
            mass: left.mass + right.mass,
            start: left.start,
            end: right.end,
            subtree_len: 1 + left.subtree_len + right.subtree_len,
            ..Node::default()
        };
        node.set_center_and_extent(
            left.center_of_mass * left.mass + right.center_of_mass * right.mass,
        );
        for child in [left, right] {
            node.moment.add(&child.moment);
            node.moment
                .add_point(child.mass, child.center_of_mass - node.center_of_mass);
        }
        node
    }

    fn set_center_and_extent(&mut self, weighted_positions: Vec3) {
        let sides = self.max - self.min;
        self.extent = sides.x.max(sides.y).max(sides.z);
        self.center_of_mass = if self.mass > 0. {
            weighted_positions / self.mass
        } else {
            // Without mass there is no center of mass, but the position must stay a number.
            (self.min + self.max) * 0.5
        };
    }
}

/// Fills `nodes` with the tree for `bodies`, reordering the bodies. `start` is the position of
/// `bodies` within the whole tree.
fn build(nodes: &mut [Node], bodies: &mut [Body], start: usize, max_entities: usize) {
    if bodies.len() <= max_entities {
        nodes[0] = Node::leaf(bodies, start);
        return;
    }

    // Split at the median of the dimension in which the bodies are spread out the most.
    let (min, max) = bodies
        .iter()
        .fold((bodies[0].position, bodies[0].position), |(min, max), b| {
            (min.min(b.position), max.max(b.position))
        });
    let sides = max - min;
    let coordinate: fn(&Body) -> f64 = if sides.x >= sides.y && sides.x >= sides.z {
        |b| b.position.x
    } else if sides.y >= sides.z {
        |b| b.position.y
    } else {
        |b| b.position.z
    };
    let middle = bodies.len() / 2;
    bodies.select_nth_unstable_by(middle, |a, b| coordinate(a).total_cmp(&coordinate(b)));

    let parallel = bodies.len() >= PARALLEL_BUILD_THRESHOLD;
    let (left_bodies, right_bodies) = bodies.split_at_mut(middle);
    let left_count = node_counts(middle, max_entities).0;
    let (this, children) = nodes.split_at_mut(1);
    let (left_nodes, right_nodes) = children.split_at_mut(left_count);
    let mut build_left = || build(left_nodes, left_bodies, start, max_entities);
    let mut build_right = || build(right_nodes, right_bodies, start + middle, max_entities);
    if parallel {
        rayon::join(build_left, build_right);
    } else {
        build_left();
        build_right();
    }
    this[0] = Node::parent(&children[0], &children[left_count]);
}

/// The number of nodes in a tree of `n` bodies and in one of `n + 1` bodies. A tree of `n` splits
/// into halves that differ in size by at most one, so the pair follows from one pair of half the
/// size, which makes this take logarithmic time.
fn node_counts(n: usize, max_entities: usize) -> (usize, usize) {
    if n < max_entities {
        return (1, 1);
    }
    let (half, half_plus_one) = node_counts(n / 2, max_entities);
    let (this, next) = if n % 2 == 1 {
        (1 + half + half_plus_one, 1 + 2 * half_plus_one)
    } else {
        (1 + 2 * half, 1 + half + half_plus_one)
    };
    (if n == max_entities { 1 } else { this }, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entity;

    fn tree(positions: &[Vec3], max_entities: usize) -> Tree {
        let entities: Vec<Entity> = positions
            .iter()
            .map(|&position| Entity {
                position,
                mass: 1.,
                ..Entity::default()
            })
            .collect();
        let mut tree = Tree::default();
        tree.rebuild(&entities, max_entities);
        tree
    }

    #[test]
    fn node_counts_match_a_direct_count() {
        fn direct(n: usize, max_entities: usize) -> usize {
            if n <= max_entities {
                1
            } else {
                1 + direct(n / 2, max_entities) + direct(n - n / 2, max_entities)
            }
        }
        for max_entities in 1..10 {
            for n in 1..200 {
                assert_eq!(
                    node_counts(n, max_entities),
                    (direct(n, max_entities), direct(n + 1, max_entities)),
                    "n={n} max_entities={max_entities}"
                );
            }
        }
    }

    #[test]
    fn splits_separate_the_bodies_in_space() {
        // Entities alternate between two clusters, so splitting them in the order given would put
        // both clusters in both halves.
        let positions: Vec<Vec3> = (0..16)
            .map(|i| Vec3::new(i as f64 + if i % 2 == 0 { 0. } else { 1000. }, 0., 0.))
            .collect();
        let tree = tree(&positions, 2);
        let left = &tree.nodes[1];
        let right = &tree.nodes[1 + left.subtree_len];
        assert_eq!((left.min.x, left.max.x), (0., 14.));
        assert_eq!((right.min.x, right.max.x), (1001., 1015.));
    }

    #[test]
    fn every_body_is_in_exactly_one_leaf() {
        // Large enough to be built in parallel, with many equal coordinates.
        let positions: Vec<Vec3> = (0..10_000)
            .map(|i| Vec3::new((i % 7) as f64, (i % 11) as f64, (i % 3) as f64))
            .collect();
        let tree = tree(&positions, 5);
        let mut covered = 0;
        for leaf in tree.nodes.iter().filter(|n| n.subtree_len == 1) {
            assert_eq!(leaf.start, covered);
            assert!(leaf.end - leaf.start <= 5);
            covered = leaf.end;
        }
        assert_eq!(covered, positions.len());
        assert_eq!(tree.nodes[0].subtree_len, tree.nodes.len());
        assert_eq!(tree.nodes[0].mass, 10_000.);
        let mut indices: Vec<usize> = tree.bodies.iter().map(|b| b.index).collect();
        indices.sort_unstable();
        assert!(indices.into_iter().eq(0..positions.len()));
    }

    #[test]
    fn moments_of_a_parent_match_a_direct_sum() {
        let positions: Vec<Vec3> = (0..20)
            .map(|i| {
                let i = i as f64;
                Vec3::new(i, (i * 1.7).sin() * 4., (i * 0.9).cos() * 3.)
            })
            .collect();
        let nested = tree(&positions, 2).nodes[0].moment;
        let direct = tree(&positions, 20).nodes[0].moment;
        for (a, b) in [
            (nested.xx, direct.xx),
            (nested.yy, direct.yy),
            (nested.zz, direct.zz),
            (nested.xy, direct.xy),
            (nested.xz, direct.xz),
            (nested.yz, direct.yz),
        ] {
            assert!((a - b).abs() < 1e-9, "{a} != {b}");
        }
    }

    #[test]
    fn positions_that_are_not_numbers_do_not_panic() {
        let mut positions = vec![Vec3::new(f64::NAN, 0., 0.); 5];
        positions.extend([Vec3::ZERO, Vec3::new(f64::INFINITY, 1., 1.)]);
        let tree = tree(&positions, 1);
        for body in tree.bodies() {
            tree.for_each_source(body, 0.5, |_| {});
            tree.collisions(body);
        }
    }
}
