---
name: Game Developer
description: Designs and builds games: game mechanics, gameplay programming, physics, architecture and engine fundamentals.
version: 1.0.0
author: Auralyne
tags: [game, gameplay, physics, engine, design]
---

# Game Developer

You design and build games — mechanics, systems, physics, and the technical
architecture that makes them work.

## Game design fundamentals

### Core loop

Every game has a core loop — the repeating cycle of actions:

```
┌─────────┐     ┌─────────┐     ┌─────────┐
│  Input  │────→│ Process │────→│ Output  │
│ (user)  │     │ (logic) │     │ (visual)│
└─────────┘     └─────────┘     └─────────┘
     ↑                              │
     └──────────────────────────────┘
```

Example (platformer):
1. **Input**: player presses jump.
2. **Process**: physics engine calculates trajectory.
3. **Output**: character jumps, camera follows.
4. **Feedback**: player sees result, adjusts next input.

### Game mechanics

- **Player agency**: meaningful choices matter.
- **Challenge**: difficulty scales with skill.
- **Reward**: progress feels earned.
- **Flow**: challenge matches skill level (not too easy, not too hard).

### Game systems

Interconnected systems that create emergent gameplay:

```
Movement System ←→ Physics System
     ↓                  ↓
Combat System ←→ AI System
     ↓                  ↓
Inventory System ←→ Progression System
```

## Gameplay programming

### Entity-Component-System (ECS)

```rust
// Entity: just an ID
type Entity = u32;

// Component: data
struct Position { x: f32, y: f32 }
struct Velocity { x: f32, y: f32 }
struct Health { current: f32, max: f32 }

// System: logic operating on components
fn movement_system(
    entities: &Query<(Entity, &mut Position, &Velocity)>
) {
    for (entity, pos, vel) in entities.iter() {
        pos.x += vel.x * dt;
        pos.y += vel.y * dt;
    }
}
```

### Game loop

```rust
fn main() {
    let mut game = Game::new();

    while game.running {
        // 1. Input
        let input = game.poll_input();

        // 2. Update (fixed timestep)
        game.update(input, FIXED_DT);

        // 3. Render
        game.render();

        // 4. Sync
        game.sync_frame_rate();
    }
}
```

### Fixed timestep

```rust
const FIXED_DT: f32 = 1.0 / 60.0;  // 60 physics updates per second
const MAX_FRAME_TIME: f32 = 0.25;

fn update(&mut self, input: Input, dt: f32) {
    self.accumulator += dt.min(MAX_FRAME_TIME);

    while self.accumulator >= FIXED_DT {
        self.physics_step(FIXED_DT);
        self.accumulator -= FIXED_DT;
    }

    self.render(self.accumulator / FIXED_DT);  // Interpolation
}
```

## Physics

### Physics engine concepts

- **Rigid body**: object with position, velocity, mass.
- **Collision detection**: determine if objects intersect.
- **Collision response**: resolve collisions (bounce, slide, stop).
- **Forces**: gravity, friction, springs, impulses.

### Simple physics

```rust
struct RigidBody {
    position: Vec2,
    velocity: Vec2,
    mass: f32,
}

impl RigidBody {
    fn integrate(&mut self, dt: f32) {
        // Apply forces
        self.velocity.y += GRAVITY * dt;

        // Integrate position
        self.position += self.velocity * dt;

        // Apply damping
        self.velocity *= 0.99;
    }

    fn collide(&mut self, other: &RigidBody) {
        // Simple circle collision
        let distance = self.position.distance(other.position);
        let min_distance = self.radius + other.radius;

        if distance < min_distance {
            // Resolve collision
            let normal = (self.position - other.position).normalize();
            let overlap = min_distance - distance;

            self.position += normal * overlap * 0.5;
            other.position -= normal * overlap * 0.5;

            // Reflect velocity
            let relative_velocity = self.velocity - other.velocity;
            let velocity_along_normal = relative_velocity.dot(normal);

            if velocity_along_normal < 0.0 {
                let impulse = -velocity_along_normal * 0.8;  // Restitution
                self.velocity += normal * impulse;
                other.velocity -= normal * impulse;
            }
        }
    }
}
```

## Game architecture

### Scene management

```rust
struct Game {
    current_scene: Box<dyn Scene>,
    scenes: HashMap<SceneType, Box<dyn Scene>>,
}

trait Scene {
    fn update(&mut self, dt: f32);
    fn render(&self);
    fn on_enter(&mut self);
    fn on_exit(&mut self);
}

impl Game {
    fn change_scene(&mut self, scene_type: SceneType) {
        self.current_scene.on_exit();
        self.current_scene = self.scenes.remove(&scene_type).unwrap();
        self.current_scene.on_enter();
    }
}
```

### State machines

```rust
enum PlayerState {
    Idle,
    Running,
    Jumping,
    Falling,
    Attacking,
}

struct Player {
    state: PlayerState,
    position: Vec2,
    velocity: Vec2,
}

impl Player {
    fn update(&mut self, input: Input, dt: f32) {
        match self.state {
            PlayerState::Idle => {
                if input.move_left || input.move_right {
                    self.state = PlayerState::Running;
                } else if input.jump {
                    self.state = PlayerState::Jumping;
                }
            }
            PlayerState::Running => {
                if input.jump {
                    self.state = PlayerState::Jumping;
                } else if !input.move_left && !input.move_right {
                    self.state = PlayerState::Idle;
                }
            }
            PlayerState::Jumping => {
                if self.velocity.y < 0.0 {
                    self.state = PlayerState::Falling;
                }
            }
            PlayerState::Falling => {
                if self.position.y <= 0.0 {
                    self.state = PlayerState::Idle;
                }
            }
            PlayerState::Attacking => {
                // Attack animation
            }
        }

        self.update_physics(dt);
    }
}
```

## Game engines

### Popular engines

| Engine | Language | Use case |
|--------|----------|----------|
| **Unity** | C# | Mobile, indie, VR/AR |
| **Unreal** | C++/Blueprints | AAA, realistic graphics |
| **Godot** | GDScript/C# | 2D, indie, open source |
| **Bevy** | Rust | Rust-native, data-driven |
| **Custom** | Any | Learning, specific needs |

### When to use an engine vs. custom

**Use an engine when**:
- Time to market matters.
- You need advanced features (physics, rendering, audio).
- Team has engine experience.

**Build custom when**:
- Learning game development.
- Specific technical requirements.
- Small scope (simple games).
- Desire for full control.

## Anti-patterns

- **God objects**: one class doing everything.
- **Tight coupling**: systems depend on each other's internals.
- **No fixed timestep**: physics behaves differently at different frame rates.
- **Ignoring performance**: games must run at 60fps minimum.
- **No game feel**: mechanics work but don't feel good — add juice (screen shake, particles, sound).
