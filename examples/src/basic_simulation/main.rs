//! A disc of light particles orbiting a heavy body, moved by gravity alone.

use bigbang::{AsEntity, GravTree, Integrate, Vec3};

#[derive(AsEntity, Integrate)]
struct Particle {
    position: Vec3,
    velocity: Vec3,
    radius: f64,
    mass: f64,
}

fn main() {
    let center = Particle {
        position: Vec3::ZERO,
        velocity: Vec3::ZERO,
        radius: 1.,
        mass: 1000.,
    };
    let mut particles = vec![center];
    particles.extend((0..5000).map(|_| {
        let distance = rand::random_range(20.0..100.0);
        let (sin, cos) = rand::random_range(0.0..std::f64::consts::TAU).sin_cos();
        // The speed of a circular orbit.
        let speed = (1000.0_f64 / distance).sqrt();
        Particle {
            position: Vec3::new(cos, sin, 0.) * distance,
            velocity: Vec3::new(-sin, cos, 0.) * speed,
            radius: 0.1,
            mass: 0.001,
        }
    }));

    let mut tree = GravTree::builder(0.05)
        .softening(0.1)
        .build(particles)
        .expect("all settings and entities are valid");

    let start = tree.diagnostics().total_energy();
    let mut time = 0.;
    for step in 1..=200 {
        time += tree.leapfrog_step_adaptive(0.03, 1e-5..=0.05);
        if step % 20 == 0 {
            let energy = tree.diagnostics().total_energy();
            println!(
                "step {step}: time {time:.2}, energy {energy:.3} ({:+.1e} relative to the start)",
                energy / start - 1.
            );
        }
    }
}
