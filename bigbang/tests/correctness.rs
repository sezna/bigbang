//! Checks the simulation against results calculated in another way.

use bigbang::{
    collisions::soft_body, integrators::semi_implicit_euler, AsEntity, BuildError, Entity,
    GravTree, Integrate, Multipole, Responsive, SimulationResult, Vec3,
};
use rand::{rngs::StdRng, RngExt, SeedableRng};

/// Remembers what it was told, and moves at a constant velocity.
#[derive(Clone, Debug, AsEntity, Integrate)]
struct Probe {
    position: Vec3,
    velocity: Vec3,
    radius: f64,
    mass: f64,
    acceleration: Vec3,
    id: usize,
    hits: Vec<usize>,
    time_step: f64,
}

impl Responsive for Probe {
    fn respond(&self, result: SimulationResult<Self>, time_step: f64) -> Self {
        for other in &result.collisions {
            let distance = (other.entity.position - self.position).length();
            assert!(distance <= self.radius + other.entity.radius);
        }
        Probe {
            position: self.position + self.velocity * time_step,
            time_step,
            acceleration: result.gravitational_acceleration,
            id: result.id.index(),
            hits: result.collisions.iter().map(|c| c.id.index()).collect(),
            ..self.clone()
        }
    }
}

impl Probe {
    fn new(position: Vec3, mass: f64, radius: f64) -> Probe {
        Probe {
            position,
            velocity: Vec3::ZERO,
            radius,
            mass,
            acceleration: Vec3::ZERO,
            id: usize::MAX,
            hits: Vec::new(),
            time_step: 0.,
        }
    }
}

fn random_entities(n: usize) -> Vec<Entity> {
    let mut rng = StdRng::seed_from_u64(7);
    (0..n)
        .map(|_| Entity {
            position: Vec3::new(
                rng.random_range(-10. ..10.),
                rng.random_range(-10. ..10.),
                rng.random_range(-3. ..3.),
            ),
            velocity: Vec3::new(rng.random_range(-1. ..1.), rng.random_range(-1. ..1.), 0.),
            radius: rng.random_range(0.0..0.8),
            mass: rng.random_range(0.1..5.),
        })
        .collect()
}

/// Newtonian gravity by adding up all pairs.
fn brute_force(entities: &[Entity], g: f64, softening: f64) -> Vec<Vec3> {
    entities
        .iter()
        .enumerate()
        .map(|(i, a)| {
            entities
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, b)| {
                    let d = b.position - a.position;
                    let r = (d.length_squared() + softening * softening).sqrt();
                    d * (g * b.mass / (r * r * r))
                })
                .sum()
        })
        .collect()
}

/// The root mean square of the relative errors.
fn error(actual: &[Vec3], expected: &[Vec3]) -> f64 {
    assert_eq!(actual.len(), expected.len());
    let sum: f64 = actual
        .iter()
        .zip(expected)
        .map(|(a, e)| (*a - *e).length_squared() / e.length_squared())
        .sum();
    (sum / actual.len() as f64).sqrt()
}

#[test]
fn two_bodies_follow_the_inverse_square_law() {
    for distance in [2., 4.] {
        for max_entities in [1, 8] {
            let entities = vec![
                Probe::new(Vec3::ZERO, 1., 0.),
                Probe::new(Vec3::new(distance, 0., 0.), 3., 0.),
            ];
            let tree = GravTree::builder(1.)
                .max_entities(max_entities)
                .build(entities)
                .unwrap()
                .time_step();
            let expected = 1. / (distance * distance);
            let [a, b] = tree.entities() else { panic!() };
            assert!((a.acceleration - Vec3::new(3. * expected, 0., 0.)).length() < 1e-12);
            assert!((b.acceleration - Vec3::new(-expected, 0., 0.)).length() < 1e-12);
        }
    }
}

#[test]
fn without_approximation_the_tree_equals_brute_force() {
    let entities = random_entities(500);
    for (g, softening) in [(1., 0.), (6.674e-11, 0.), (2., 0.5)] {
        let expected = brute_force(&entities, g, softening);
        for max_entities in [1, 3, 8, 64, 1000] {
            let tree = GravTree::builder(1.)
                .theta(0.)
                .gravitational_constant(g)
                .softening(softening)
                .max_entities(max_entities)
                .build(entities.clone())
                .unwrap();
            let error = error(&tree.accelerations(), &expected);
            assert!(error < 1e-11, "max_entities={max_entities}: {error}");
        }
    }
}

#[test]
fn approximation_is_accurate_and_quadrupoles_improve_it() {
    let entities = random_entities(3000);
    for softening in [0., 0.5] {
        let expected = brute_force(&entities, 1., softening);
        let error_of = |theta, multipole| {
            let tree = GravTree::builder(1.)
                .theta(theta)
                .softening(softening)
                .multipole(multipole)
                .build(entities.clone())
                .unwrap();
            error(&tree.accelerations(), &expected)
        };
        for theta in [0.3, 0.5, 0.8] {
            let monopole = error_of(theta, Multipole::Monopole);
            let quadrupole = error_of(theta, Multipole::Quadrupole);
            println!("softening={softening} theta={theta}: {monopole:.2e} {quadrupole:.2e}");
            assert!(monopole < 0.03, "{monopole}");
            assert!(quadrupole < monopole / 2., "{quadrupole} vs {monopole}");
        }
        assert!(error_of(0.5, Multipole::Quadrupole) < 2e-3);
    }
}

/// Even an absurd theta must not make an entity attract itself.
#[test]
fn a_node_is_never_approximated_from_the_inside() {
    let entities: Vec<Entity> = [0., 1., 20., 23.]
        .map(|x| Entity {
            position: Vec3::new(x, 0., 0.),
            mass: 1.,
            ..Entity::default()
        })
        .into();
    let tree = GravTree::builder(1.)
        .theta(1e9)
        .max_entities(1)
        .build(entities)
        .unwrap();
    let expected = brute_force(tree.entities(), 1., 0.);
    assert!(error(&tree.accelerations(), &expected) < 1e-2);
}

#[test]
fn potential_energy_equals_brute_force() {
    let entities = random_entities(400);
    for softening in [0., 0.5] {
        let mut expected = 0.;
        for (i, a) in entities.iter().enumerate() {
            for b in &entities[i + 1..] {
                let d_squared = (b.position - a.position).length_squared();
                expected -= a.mass * b.mass / (d_squared + softening * softening).sqrt();
            }
        }
        let error_of = |theta, multipole| {
            let tree = GravTree::builder(1.)
                .theta(theta)
                .softening(softening)
                .multipole(multipole)
                .build(entities.clone())
                .unwrap();
            let actual = tree.diagnostics().potential_energy;
            ((actual - expected) / expected).abs()
        };
        assert!(error_of(0., Multipole::Quadrupole) < 1e-12);
        let monopole = error_of(0.8, Multipole::Monopole);
        let quadrupole = error_of(0.8, Multipole::Quadrupole);
        assert!(quadrupole < monopole / 3., "{quadrupole} vs {monopole}");
    }
}

#[test]
fn collisions_equal_brute_force_at_any_theta() {
    let mut entities: Vec<Probe> = random_entities(600)
        .iter()
        .map(|e| Probe::new(e.position, e.mass, e.radius))
        .collect();
    // One that overlaps with a large part of the others, from outside their nodes.
    entities.push(Probe::new(Vec3::new(20., 0., 0.), 1., 15.));
    let expected: Vec<Vec<usize>> = entities
        .iter()
        .enumerate()
        .map(|(i, a)| {
            (0..entities.len())
                .filter(|&j| {
                    let b = &entities[j];
                    i != j && (a.position - b.position).length() <= a.radius + b.radius
                })
                .collect()
        })
        .collect();
    assert!(expected[600].len() > 50);
    for theta in [0., 0.5, 2.] {
        let tree = GravTree::builder(1.)
            .theta(theta)
            .build(entities.clone())
            .unwrap()
            .time_step();
        for (entity, expected) in tree.entities().iter().zip(&expected) {
            assert_eq!(&entity.hits, expected);
        }
    }
}

#[test]
fn entities_at_the_same_position_collide() {
    let mut entities = vec![Probe::new(Vec3::ZERO, 5., 10.)];
    entities.extend(vec![Probe::new(Vec3::new(0., 0., 1.), 5., 10.); 4]);
    let tree = GravTree::builder(1.)
        .max_entities(1)
        .build(entities)
        .unwrap()
        .time_step();
    for (i, entity) in tree.entities().iter().enumerate() {
        let others: Vec<usize> = (0..5).filter(|&j| j != i).collect();
        assert_eq!(entity.hits, others);
        assert!(entity.acceleration.is_finite());
    }
}

#[test]
fn collisions_can_be_turned_off() {
    let entities = vec![Probe::new(Vec3::ZERO, 1., 1.); 2];
    let tree = GravTree::builder(1.)
        .collisions(false)
        .build(entities)
        .unwrap()
        .time_step();
    assert!(tree.entities().iter().all(|entity| entity.hits.is_empty()));
}

#[test]
fn order_and_ids_are_stable() {
    let entities: Vec<Probe> = random_entities(1000)
        .iter()
        .map(|e| Probe::new(e.position, e.mass, 0.))
        .collect();
    let mut tree = GravTree::builder(1.).build(entities.clone()).unwrap();
    tree.advance();
    for (i, (before, after)) in entities.iter().zip(tree.entities()).enumerate() {
        assert_eq!(after.id, i);
        assert_eq!(before.position, after.position);
    }
}

#[test]
fn empty_trees_work() {
    let mut tree = GravTree::builder(1.).build(Vec::<Probe>::new()).unwrap();
    tree.advance();
    assert!(tree.time_step().is_empty());
    assert!(tree.as_vec().is_empty());
    assert_eq!(tree.suggested_time_step(0.1), None);
    assert_eq!(tree.diagnostics(), Default::default());
    let mut tree = GravTree::builder(1.).build(Vec::<Entity>::new()).unwrap();
    tree.leapfrog_step();
}

#[test]
fn massless_entities_feel_gravity_but_exert_none() {
    for massive in [0, 4] {
        let entities: Vec<Entity> = (0..12)
            .map(|i| Entity {
                position: Vec3::new(i as f64, 0., 0.),
                mass: if i < massive { 1. } else { 0. },
                ..Entity::default()
            })
            .collect();
        let expected = brute_force(&entities, 1., 0.);
        let tree = GravTree::builder(1.)
            .max_entities(2)
            .theta(0.)
            .build(entities)
            .unwrap();
        for (actual, expected) in tree.accelerations().iter().zip(expected) {
            assert!((*actual - expected).length() < 1e-12);
        }
        assert_eq!(tree.diagnostics().total_mass, massive as f64);
    }
}

#[test]
fn invalid_input_is_refused() {
    let build = |builder: bigbang::GravTreeBuilder, entity: Entity| {
        builder.build(vec![Entity::default(), entity]).err()
    };
    let ok = Entity::default();
    let builder = || GravTree::builder(1.);
    assert_eq!(build(builder(), ok), None);
    assert_eq!(
        build(builder().max_entities(0), ok),
        Some(BuildError::InvalidMaxEntities)
    );
    assert_eq!(
        build(builder().theta(-1.), ok),
        Some(BuildError::InvalidTheta(-1.))
    );
    assert_eq!(
        build(builder().softening(f64::INFINITY), ok),
        Some(BuildError::InvalidSoftening(f64::INFINITY))
    );
    assert!(build(GravTree::builder(f64::NAN), ok).is_some());
    assert!(build(builder().gravitational_constant(f64::NAN), ok).is_some());
    for bad in [
        Entity { mass: -1., ..ok },
        Entity { radius: -1., ..ok },
        Entity {
            position: Vec3::new(f64::NAN, 0., 0.),
            ..ok
        },
    ] {
        let Some(BuildError::InvalidEntity(id)) = build(builder(), bad) else {
            panic!("accepted {bad:?}");
        };
        assert_eq!(id.index(), 1);
    }

    let mut tree = builder().build(vec![ok]).unwrap();
    assert!(tree.set_theta(f64::NAN).is_err());
    assert!(tree.set_time_step(f64::NAN).is_err());
}

#[test]
fn soft_body_pushes_apart_only_when_overlapping() {
    let entity = |x, mass| Entity {
        position: Vec3::new(x, 0., 0.),
        velocity: Vec3::new(7., 0., 0.),
        radius: 1.,
        mass,
    };
    let a = entity(0., 2.);
    assert_eq!(soft_body(&a, &entity(100., 1.), 50.), Vec3::ZERO);
    assert_eq!(soft_body(&a, &a, 50.), Vec3::ZERO);
    assert_eq!(soft_body(&entity(0., 0.), &a, 50.), Vec3::ZERO);
    // An overlap of 0.5, times 50, divided by a mass of 2.
    let push = soft_body(&a, &entity(1.5, 1.), 50.);
    assert_eq!(push, Vec3::new(-12.5, 0., 0.));
}

/// Two bodies orbiting each other on an eccentric orbit.
fn binary() -> Vec<Entity> {
    let entity = |sign: f64| Entity {
        position: Vec3::new(sign * 0.5, 0., 0.),
        velocity: Vec3::new(0., sign * 0.35, 0.),
        radius: 0.,
        mass: 0.5,
    };
    vec![entity(1.), entity(-1.)]
}

#[test]
fn leapfrog_conserves_energy_and_momentum() {
    let mut tree = GravTree::builder(0.001).build(binary()).unwrap();
    let before = tree.diagnostics();
    for _ in 0..20_000 {
        tree.leapfrog_step();
    }
    let after = tree.diagnostics();
    let drift = (after.total_energy() / before.total_energy() - 1.).abs();
    assert!(drift < 1e-4, "{drift}");
    assert!(after.momentum.length() < 1e-10);
    assert!((after.angular_momentum - before.angular_momentum).length() < 1e-10);
}

#[test]
fn leapfrog_is_second_order() {
    let position_after = |steps: usize| {
        let mut tree = GravTree::builder(1. / steps as f64)
            .build(binary())
            .unwrap();
        for _ in 0..steps {
            tree.leapfrog_step();
        }
        tree.entities()[0].position
    };
    let reference = position_after(20_000);
    let coarse = (position_after(100) - reference).length();
    let fine = (position_after(200) - reference).length();
    let ratio = coarse / fine;
    assert!((3.8..4.2).contains(&ratio), "{ratio}");
}

#[test]
fn a_settings_change_is_not_hidden_by_remembered_accelerations() {
    let mut tree = GravTree::builder(0.)
        .theta(1.)
        .multipole(Multipole::Monopole)
        .build(random_entities(500))
        .unwrap();
    tree.leapfrog_step();
    let rough = tree.accelerations();
    tree.set_theta(0.).unwrap();
    let exact = tree.accelerations();
    assert!(error(&rough, &exact) > 1e-6);
    assert!(error(&exact, &brute_force(tree.entities(), 1., 0.)) < 1e-11);
}

#[test]
fn time_steps_adapt_to_the_shortest_time_scale() {
    let pair = |distance: f64| {
        let mut entities = binary();
        for entity in &mut entities {
            entity.position = entity.position * distance;
        }
        GravTree::builder(1.).build(entities).unwrap()
    };
    // The time scale is sqrt(r^3 / G(M + m)), and the total mass is 1.
    let far = pair(1.).suggested_time_step(0.1).unwrap();
    assert!((far - 0.1).abs() < 1e-12);
    let near = pair(0.25).suggested_time_step(0.1).unwrap();
    assert!((near - 0.0125).abs() < 1e-12);

    assert_eq!(pair(1.).leapfrog_step_adaptive(0.1, 1e-3..=0.05), 0.05);
    let used = pair(0.25).leapfrog_step_adaptive(0.1, 1e-3..=0.05);
    assert!((used - 0.0125).abs() < 1e-12);

    let heavy = GravTree::builder(1.)
        .gravitational_constant(4.)
        .build(binary())
        .unwrap();
    assert!((heavy.suggested_time_step(0.1).unwrap() - 0.05).abs() < 1e-12);

    let alone = GravTree::builder(1.).build(vec![binary()[0]]).unwrap();
    assert_eq!(alone.suggested_time_step(0.1), None);
}

#[test]
fn trees_survive_serialization() {
    let mut tree = GravTree::builder(0.01)
        .theta(0.7)
        .softening(0.1)
        .build(random_entities(100))
        .unwrap();
    let json = serde_json::to_string(&tree).unwrap();
    let mut restored: GravTree<Entity> = serde_json::from_str(&json).unwrap();
    tree.leapfrog_step();
    restored.leapfrog_step();
    assert_eq!(tree.entities(), restored.entities());

    let invalid = json.replace("\"theta\":0.7", "\"theta\":-0.7");
    assert_ne!(json, invalid);
    assert!(serde_json::from_str::<GravTree<Entity>>(&invalid).is_err());
    let invalid = json.replacen("\"mass\":", "\"mass\":-", 1);
    assert_ne!(json, invalid);
    assert!(serde_json::from_str::<GravTree<Entity>>(&invalid).is_err());
}

mod derive {
    /// Stands in for the crate under another name. Its traits are different ones, so that the test
    /// notices if the derive macro ignores the name.
    pub mod renamed {
        pub use bigbang::{Entity, Vec3};
        pub trait AsEntity {
            fn as_entity(&self) -> Entity;
        }
        pub trait Integrate {
            fn set_motion(&mut self, position: Vec3, velocity: Vec3);
        }
    }

    // The traits are not in scope here.
    #[derive(bigbang::AsEntity, bigbang::Integrate)]
    #[bigbang(crate = "renamed")]
    pub struct Flat<T: Clone> {
        pub x: f64,
        pub y: f64,
        pub z: f64,
        pub vx: f64,
        pub vy: f64,
        pub vz: f64,
        pub radius: f64,
        pub mass: f64,
        pub extra: T,
    }

    #[derive(bigbang::AsEntity, bigbang::Integrate)]
    pub struct Vectors {
        pub position: bigbang::Vec3,
        pub velocity: bigbang::Vec3,
        pub radius: f64,
        pub mass: f64,
    }
}

#[test]
fn derives_read_and_write_the_right_fields() {
    use derive::renamed;
    let expected = Entity {
        position: Vec3::new(1., 2., 3.),
        velocity: Vec3::new(4., 5., 6.),
        radius: 7.,
        mass: 8.,
    };
    let mut flat = derive::Flat {
        x: 1.,
        y: 2.,
        z: 3.,
        vx: 4.,
        vy: 5.,
        vz: 6.,
        radius: 7.,
        mass: 8.,
        extra: "kept",
    };
    let mut vectors = derive::Vectors {
        position: expected.position,
        velocity: expected.velocity,
        radius: 7.,
        mass: 8.,
    };
    assert_eq!(renamed::AsEntity::as_entity(&flat), expected);
    assert_eq!(vectors.as_entity(), expected);
    renamed::Integrate::set_motion(&mut flat, expected.velocity, expected.position);
    vectors.set_motion(expected.velocity, expected.position);
    for entity in [renamed::AsEntity::as_entity(&flat), vectors.as_entity()] {
        assert_eq!(entity.position, expected.velocity);
        assert_eq!(entity.velocity, expected.position);
        assert_eq!((entity.radius, entity.mass), (7., 8.));
    }
    assert_eq!(flat.extra, "kept");
}

#[test]
fn semi_implicit_euler_moves_with_the_new_velocity() {
    let entity = Entity {
        velocity: Vec3::new(1., 0., 0.),
        ..Entity::default()
    };
    let (position, velocity) = semi_implicit_euler(&entity, Vec3::new(2., 0., 0.), 0.5);
    assert_eq!(velocity, Vec3::new(2., 0., 0.));
    assert_eq!(position, Vec3::new(1., 0., 0.));
}

#[test]
fn the_time_step_reaches_respond() {
    let mut tree = GravTree::builder(0.5)
        .theta(0.3)
        .softening(0.2)
        .build(vec![Probe::new(Vec3::ZERO, 1., 0.)])
        .unwrap();
    let seen = |tree: &GravTree<Probe>| tree.entities()[0].time_step;
    let next = tree.time_step();
    assert_eq!(seen(&next), 0.5);
    // The settings come before the entities, which differ.
    let settings = |tree| {
        format!("{tree:?}")
            .split("entities: [")
            .next()
            .map(String::from)
    };
    assert_eq!(settings(&next), settings(&tree));
    tree.advance();
    assert_eq!(seen(&tree), 0.5);
    tree.advance_by(0.25);
    assert_eq!(seen(&tree), 0.25);
    tree.set_time_step(2.).unwrap();
    tree.advance();
    assert_eq!(seen(&tree), 2.);
}

#[test]
fn the_ways_to_step_can_be_mixed() {
    let entities: Vec<Probe> = random_entities(200)
        .iter()
        .map(|e| Probe::new(e.position, e.mass, 0.))
        .collect();
    let mut tree = GravTree::builder(0.1)
        .softening(0.1)
        .build(entities)
        .unwrap();
    tree.leapfrog_step();
    tree.advance();
    let fresh = GravTree::builder(0.1)
        .softening(0.1)
        .build(tree.as_vec())
        .unwrap();
    assert_eq!(tree.accelerations(), fresh.accelerations());
}

#[test]
fn diagnostics_describe_the_whole_simulation() {
    let entity = |x, vy, mass| Entity {
        position: Vec3::new(x, 0., 0.),
        velocity: Vec3::new(0., vy, 0.),
        radius: 0.,
        mass,
    };
    let tree = GravTree::builder(1.)
        .build(vec![entity(1., 2., 1.), entity(5., -1., 3.)])
        .unwrap();
    let d = tree.diagnostics();
    assert_eq!(d.total_mass, 4.);
    assert_eq!(d.center_of_mass, Vec3::new(4., 0., 0.));
    assert_eq!(d.kinetic_energy, 3.5);
    assert_eq!(d.potential_energy, -0.75);
    assert_eq!(d.total_energy(), 2.75);
    assert_eq!(d.momentum, Vec3::new(0., -1., 0.));
    assert_eq!(d.angular_momentum, Vec3::new(0., 0., -13.));
}

/// Without softening the time scale goes to zero as bodies meet, which must not stop the clock.
#[test]
fn adaptive_steps_get_past_head_on_encounters() {
    let at_rest = |x| Entity {
        position: Vec3::new(x, 0., 0.),
        mass: 1.,
        ..Entity::default()
    };
    for positions in [vec![-1., 0., 1.], vec![-0.5, 0.5], vec![0., 1.]] {
        let entities: Vec<Entity> = positions.into_iter().map(at_rest).collect();
        let mut tree = GravTree::builder(1.).build(entities).unwrap();
        let mut time = 0.;
        while time < 1.5 {
            let used = tree.leapfrog_step_adaptive(0.03, 1e-4..=0.01);
            assert!((1e-4..=0.01).contains(&used));
            time += used;
        }
        assert!(tree.entities().iter().all(|e| e.position.is_finite()));
    }
}

#[test]
fn extreme_distances_do_not_overflow() {
    for scale in [1e-110, 1e80, 1e120] {
        let entities: Vec<Entity> = [0., 1., 20., 23.]
            .map(|x| Entity {
                position: Vec3::new(x * scale, 0., 0.),
                mass: if x == 1. { 0. } else { 1. },
                ..Entity::default()
            })
            .into();
        let tree = GravTree::builder(1.)
            .max_entities(1)
            .build(entities)
            .unwrap();
        assert!(tree.accelerations().iter().all(|a| a.is_finite()));
        assert!(tree.diagnostics().potential_energy.is_finite());
        assert!(!tree.suggested_time_step(0.1).unwrap_or(0.).is_nan());
    }
}
