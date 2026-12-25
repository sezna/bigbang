//! Gravity and collisions in two dimensions, inside a box. The page polls for the current state.

use axum::{http::header, response::Html, routing::get, Router};
use bigbang::{
    collisions::soft_body, integrators::semi_implicit_euler, AsEntity, Entity, GravTree,
    Responsive, SimulationResult, Vec3,
};
use serde::Serialize;
use std::time::Duration;
use tokio::sync::watch;

const TIME_STEP: f64 = 0.002;
const STEPS_PER_FRAME: usize = 8;
const FRAME: Duration = Duration::from_millis(16);
/// Length of the sides of the box.
const SIZE: f64 = 20.;
const STIFFNESS: f64 = 500.;
/// The share of its speed that an entity keeps when it bounces off a wall.
const BOUNCE: f64 = 0.3;

#[derive(Clone, Serialize)]
struct Ball {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    radius: f64,
    colliding: bool,
}

impl AsEntity for Ball {
    fn as_entity(&self) -> Entity {
        Entity {
            position: Vec3::new(self.x, self.y, 0.),
            velocity: Vec3::new(self.vx, self.vy, 0.),
            radius: self.radius,
            mass: self.radius * 10.,
        }
    }
}

impl Responsive for Ball {
    fn respond(&self, result: SimulationResult<Self>, time_step: f64) -> Self {
        let mut acceleration = result.gravitational_acceleration;
        for other in &result.collisions {
            acceleration += soft_body(self, other.entity, STIFFNESS);
        }
        let (position, velocity) = semi_implicit_euler(self, acceleration, time_step);
        let (x, vx) = bounce(position.x, velocity.x, self.radius);
        let (y, vy) = bounce(position.y, velocity.y, self.radius);
        Ball {
            x,
            y,
            vx,
            vy,
            radius: self.radius,
            colliding: !result.collisions.is_empty(),
        }
    }
}

/// Keeps a coordinate inside the box, turning the velocity around at the walls.
fn bounce(position: f64, velocity: f64, radius: f64) -> (f64, f64) {
    let inside = position.clamp(radius, SIZE - radius);
    if inside == position {
        (position, velocity)
    } else {
        (inside, -velocity * BOUNCE)
    }
}

fn random_ball(radius: f64) -> Ball {
    Ball {
        x: rand::random_range(radius..SIZE - radius),
        y: rand::random_range(radius..SIZE - radius),
        vx: 0.,
        vy: 0.,
        radius,
        colliding: false,
    }
}

#[tokio::main]
async fn main() {
    let mut balls: Vec<Ball> = (0..100)
        .map(|_| random_ball(rand::random_range(0.05..0.15)))
        .collect();
    balls.extend([random_ball(1.), random_ball(1.)]);
    let mut tree = GravTree::builder(TIME_STEP)
        .softening(0.05)
        .build(balls)
        .expect("all settings and entities are valid");

    let (sender, receiver) = watch::channel(String::from("[]"));
    tokio::spawn(async move {
        let mut frames = tokio::time::interval(FRAME);
        loop {
            frames.tick().await;
            for _ in 0..STEPS_PER_FRAME {
                tree.advance();
            }
            let json = serde_json::to_string(tree.entities()).expect("balls are plain data");
            sender.send_replace(json);
        }
    });

    let app = Router::new()
        .route("/", get(Html(include_str!("visualize.html"))))
        .route(
            "/api",
            get(move || async move {
                let json = receiver.borrow().clone();
                ([(header::CONTENT_TYPE, "application/json")], json)
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4001")
        .await
        .expect("port 4001 should be free");
    println!("Open http://localhost:4001 to watch the simulation.");
    axum::serve(listener, app).await.expect("server failed");
}
