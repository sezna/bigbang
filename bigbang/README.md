# bigbang

[![docs.rs](https://docs.rs/bigbang/badge.svg)](https://docs.rs/bigbang)
[![crates.io](https://img.shields.io/crates/v/bigbang.svg)](https://crates.io/crates/bigbang)

Gravitational n-body simulation with collisions, for your own types.

_Have you used this project in your work? I'd love to hear about it and work with you. Email me at [alex@alex-hansen.com](mailto:alex@alex-hansen.com)._

![example in 3d](https://raw.githubusercontent.com/sezna/bigbang/master/bigbang/3d_example.gif)

bigbang puts your entities in a k-d tree. Distant groups are treated as a whole, so a step takes far less than the n² calculations that adding up all pairs would. The work is spread over all processor cores.

I originally created this tree in C++ at Trinity University with Dr. Mark Lewis around 2015, and re-wrote it in Rust in 2019 to compare their speed.

## Gravity only

Derive `AsEntity` and `Integrate`, build a tree, and call `leapfrog_step`:

```rust
use bigbang::{AsEntity, GravTree, Integrate, Vec3};

#[derive(AsEntity, Integrate)]
struct Planet {
    name: &'static str,
    position: Vec3,
    velocity: Vec3,
    radius: f64,
    mass: f64,
}

let planets = vec![
    Planet {
        name: "sun",
        position: Vec3::ZERO,
        velocity: Vec3::ZERO,
        radius: 0.1,
        mass: 1000.,
    },
    Planet {
        name: "earth",
        position: Vec3::new(10., 0., 0.),
        velocity: Vec3::new(0., 10., 0.),
        radius: 0.01,
        mass: 0.003,
    },
];

let time_step = 0.001;
let mut tree = GravTree::builder(time_step).build(planets)?;
let energy = tree.diagnostics().total_energy();
for _ in 0..1000 {
    tree.leapfrog_step();
}

let earth = &tree.entities()[1];
assert_eq!(earth.name, "earth");
// It is still on its circular orbit, and no energy was lost.
assert!((earth.position.length() - 10.).abs() < 0.01);
assert!((tree.diagnostics().total_energy() / energy - 1.).abs() < 1e-6);
# Ok::<(), bigbang::BuildError>(())
```

`Integrate` and `AsEntity` can be derived for structs with `f64` fields `radius` and `mass`, and either `Vec3` fields `position` and `velocity`, or `f64` fields `x`, `y`, `z`, `vx`, `vy` and `vz`. You can also implement them by hand.

To let the size of the steps follow what is happening, use `leapfrog_step_adaptive`. If entities can come very close to each other, also set `softening` on the builder.

## Collisions, or anything else

Implement `Responsive` to decide what happens to an entity at each step. You get its gravitational acceleration and the entities it overlaps with, and return what it becomes:

```rust
use bigbang::{
    collisions::soft_body, integrators::semi_implicit_euler, AsEntity, GravTree, Integrate,
    Responsive, SimulationResult, Vec3,
};

#[derive(Clone, AsEntity, Integrate)]
struct Ball {
    position: Vec3,
    velocity: Vec3,
    radius: f64,
    mass: f64,
}

impl Responsive for Ball {
    fn respond(&self, result: SimulationResult<Self>, time_step: f64) -> Self {
        let mut acceleration = result.gravitational_acceleration;
        for other in &result.collisions {
            // Push overlapping balls apart.
            acceleration += soft_body(self, other.entity, 50.);
        }
        let (position, velocity) = semi_implicit_euler(self, acceleration, time_step);
        let mut next = self.clone();
        next.set_motion(position, velocity);
        next
    }
}

let ball = |x| Ball {
    position: Vec3::new(x, 0., 0.),
    velocity: Vec3::ZERO,
    radius: 1.,
    mass: 1.,
};
let mut tree = GravTree::builder(0.01).build(vec![ball(0.), ball(1.)])?;
tree.advance();
// They overlapped, so they are moving apart.
assert!(tree.entities()[0].velocity.x < 0.);
assert!(tree.entities()[1].velocity.x > 0.);
# Ok::<(), bigbang::BuildError>(())
```

`advance` changes the simulation in place. `time_step` returns a new one and keeps the old.

## Settings

| Builder method | Default | Meaning |
| --- | --- | --- |
| `theta` | 0.5 | A group is approximated when its size divided by its distance is less than this. 0 is exact and slow. |
| `multipole` | `Quadrupole` | How groups are approximated. `Monopole` is slightly faster and much less accurate. |
| `gravitational_constant` | 1 | In your units of mass, length and time. |
| `softening` | 0 | Limits the force between entities that are very close. |
| `collisions` | `true` | Whether to look for collisions in `advance` and `time_step`. |
| `max_entities` | 8 | Size of the leaves of the tree. This affects speed. |

## Examples

The [examples](https://github.com/sezna/bigbang/tree/master/examples) include simulations you can watch in your browser.

## Upgrading from 0.0.11

Results differ, because the forces in 0.0.11 were wrong. See the [changelog](https://github.com/sezna/bigbang/blob/master/bigbang/CHANGELOG.md).
