use bigbang::{Entity, GravTree, Multipole, Vec3};
use criterion::{criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion};
use rand::{rngs::StdRng, RngExt, SeedableRng};

/// Entities spread evenly through a cube whose size keeps their density the same for every `n`.
fn entities(n: usize) -> Vec<Entity> {
    let mut rng = StdRng::seed_from_u64(1);
    let side = (n as f64).cbrt();
    let mut coordinate = || rng.random_range(0.0..side);
    (0..n)
        .map(|_| Entity {
            position: Vec3::new(coordinate(), coordinate(), coordinate()),
            velocity: Vec3::ZERO,
            radius: 0.2,
            mass: 1.,
        })
        .collect()
}

fn tree(n: usize, theta: f64, multipole: Multipole) -> GravTree<Entity> {
    GravTree::builder(0.01)
        .theta(theta)
        .multipole(multipole)
        .softening(0.1)
        .build(entities(n))
        .unwrap()
}

fn construction(c: &mut Criterion) {
    let mut group = c.benchmark_group("construction");
    for n in [2_000, 20_000] {
        let data = entities(n);
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            b.iter_batched(
                || data.clone(),
                |data| GravTree::builder(0.01).build(data).unwrap(),
                BatchSize::LargeInput,
            )
        });
    }
}

fn accelerations(c: &mut Criterion) {
    let mut group = c.benchmark_group("accelerations");
    group.sample_size(20);
    for n in [2_000, 20_000] {
        for theta in [0.2, 0.5, 0.8] {
            for multipole in [Multipole::Monopole, Multipole::Quadrupole] {
                let tree = tree(n, theta, multipole);
                let id = BenchmarkId::new(format!("n={n}/{multipole:?}"), theta);
                group.bench_function(id, |b| b.iter(|| tree.accelerations()));
            }
        }
    }
}

criterion_group!(benches, construction, accelerations);
criterion_main!(benches);
