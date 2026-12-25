//! Gravity and collisions in three dimensions, streamed to every connected page over a websocket.
//!
//! Each message holds the x, y, z and radius of every entity as little-endian 32-bit floats.

use axum::{
    body::Bytes,
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    response::Html,
    routing::get,
    Router,
};
use bigbang::{
    collisions::soft_body, integrators::semi_implicit_euler, AsEntity, GravTree, Integrate,
    Responsive, SimulationResult, Vec3,
};
use std::time::Duration;
use tokio::sync::watch;

const ENTITY_COUNT: usize = 1000;
const TIME_STEP: f64 = 0.02;
const FRAME: Duration = Duration::from_millis(16);
const STIFFNESS: f64 = 200.;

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
            acceleration += soft_body(self, other.entity, STIFFNESS);
        }
        let (position, velocity) = semi_implicit_euler(self, acceleration, time_step);
        let mut next = self.clone();
        next.set_motion(position, velocity);
        next
    }
}

/// A heavy ball in the middle, with light ones orbiting it in a thick disc.
fn balls() -> Vec<Ball> {
    let center = Ball {
        position: Vec3::ZERO,
        velocity: Vec3::ZERO,
        radius: 25.,
        mass: 5000.,
    };
    let mut balls = vec![center.clone()];
    balls.extend((0..ENTITY_COUNT).map(|_| {
        let distance = rand::random_range(60.0..200.0);
        let (sin, cos) = rand::random_range(0.0..std::f64::consts::TAU).sin_cos();
        let mass = rand::random_range(0.1..2.5);
        Ball {
            position: Vec3::new(
                cos * distance,
                sin * distance,
                rand::random_range(-15.0..15.0),
            ),
            velocity: Vec3::new(-sin, cos, 0.) * (center.mass / distance).sqrt(),
            radius: mass,
            mass,
        }
    }));
    balls
}

fn encode(balls: &[Ball]) -> Bytes {
    balls
        .iter()
        .flat_map(|ball| {
            let Vec3 { x, y, z } = ball.position;
            [x, y, z, ball.radius]
        })
        .flat_map(|value| (value as f32).to_le_bytes())
        .collect()
}

/// Sends the newest state whenever there is one. A slow client skips states.
async fn stream(mut socket: WebSocket, mut states: watch::Receiver<Bytes>) {
    while states.changed().await.is_ok() {
        let state = states.borrow_and_update().clone();
        if socket.send(Message::Binary(state)).await.is_err() {
            // The page was closed.
            return;
        }
    }
}

#[tokio::main]
async fn main() {
    let mut tree = GravTree::builder(TIME_STEP)
        .softening(0.5)
        .build(balls())
        .expect("all settings and entities are valid");

    let (sender, receiver) = watch::channel(encode(tree.entities()));
    tokio::spawn(async move {
        let mut frames = tokio::time::interval(FRAME);
        loop {
            frames.tick().await;
            tree.advance();
            sender.send_replace(encode(tree.entities()));
        }
    });

    let app = Router::new()
        .route("/", get(Html(include_str!("index.html"))))
        .route(
            "/state",
            get(move |upgrade: WebSocketUpgrade| async move {
                upgrade.on_upgrade(move |socket| stream(socket, receiver))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3355")
        .await
        .expect("port 3355 should be free");
    println!("Open http://localhost:3355 to watch the simulation.");
    axum::serve(listener, app).await.expect("server failed");
}
