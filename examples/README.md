# Bigbang examples

Run an example from anywhere in the repository with:

```bash
cargo run --release --bin <name>
```

| Name | What it shows |
| --- | --- |
| `basic_simulation` | A disc of particles orbiting a heavy body, moved by gravity alone with adaptive time steps. Prints the energy as it goes. |
| `2d_js` | Gravity and collisions in two dimensions, with a custom `Responsive` type. Open <http://localhost:4001>. |
| `websocket_3d_server` | Gravity and collisions in three dimensions, streamed over a websocket. Open <http://localhost:3355>, drag to rotate and scroll to zoom. |

The original 3d example was contributed by [Casey Primozic](https://cprimozic.net/).
