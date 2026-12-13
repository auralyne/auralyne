---
name: Game Architecture
description: Architect game systems: ECS, scene management, state machines, and engine design patterns.
version: 1.0.0
author: Auralyne
tags: []
---

# Game Architecture

## Purpose
Structure game code so it scales — systems stay decoupled, state stays
manageable, performance stays high.

## Entity-Component-System (ECS)

### Core concepts
- **Entity**: just an ID, no data.
- **Component**: data (Position, Velocity, Health).
- **System**: logic operating on components.

```rust
// Entity = ID
type Entity = u32;

// Components = data
struct Position { x: f32, y: f32 }
struct Velocity { x: f32, y: f32 }
struct Health { current: f32, max: f32 }

// Systems = logic
fn movement_system(query: &mut Query<(&mut Position, &Velocity)>) {
    for (pos, vel) in query.iter_mut() {
        pos.x += vel.x * DT;
        pos.y += vel.y * DT;
    }
}

fn health_system(query: &mut Query<(&mut Health, &Damage)>) {
    for (health, damage) in query.iter_mut() {
        health.current -= damage.amount;
    }
}
```

### ECS benefits
- **Data-oriented**: cache-friendly, SIMD-friendly.
- **Decoupled**: systems don't know about each other.
- **Parallelizable**: systems can run in parallel.
- **Flexible**: add/remove components dynamically.

## Scene management

### Scene graph
```rust
struct Scene {
    entities: Vec<Entity>,
    systems: Vec<Box<dyn System>>,
}

struct Game {
    current_scene: Scene,
    scenes: HashMap<SceneType, Scene>,
}

impl Game {
    fn change_scene(&mut self, scene_type: SceneType) {
        self.current_scene.cleanup();
        self.current_scene = self.scenes.remove(&scene_type).unwrap();
        self.current_scene.setup();
    }
}
```

### State machines
```rust
enum GameState {
    Menu,
    Playing,
    Paused,
    GameOver,
}

struct Game {
    state: GameState,
    scene: Scene,
}

impl Game {
    fn update(&mut self, dt: f32) {
        match self.state {
            GameState::Menu => self.update_menu(dt),
            GameState::Playing => self.update_game(dt),
            GameState::Paused => {},  // Don't update
            GameState::GameOver => self.update_game_over(dt),
        }
    }
}
```

## Engine design patterns

### Game loop
```rust
fn main() {
    let mut game = Game::new();

    while game.running {
        // 1. Process input
        let input = game.poll_input();

        // 2. Update game state
        game.update(input, FIXED_DT);

        // 3. Render
        game.render();

        // 4. Sync frame rate
        game.sync_frame_rate();
    }
}
```

### Fixed timestep
```rust
const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_FRAME_TIME: f32 = 0.25;

struct GameLoop {
    accumulator: f32,
    last_time: Instant,
}

impl GameLoop {
    fn update(&mut self, game: &mut Game) {
        let now = Instant::now();
        let frame_time = now.duration_since(self.last_time).as_secs_f32();
        self.last_time = now;

        self.accumulator += frame_time.min(MAX_FRAME_TIME);

        while self.accumulator >= FIXED_DT {
            game.update(FIXED_DT);
            self.accumulator -= FIXED_DT;
        }

        game.render(self.accumulator / FIXED_DT);  // Interpolation
    }
}
```

### Event system
```rust
enum GameEvent {
    PlayerDied,
    LevelComplete,
    PowerUpCollected(PowerUpType),
}

struct EventBus {
    subscribers: HashMap<TypeId, Vec<Box<dyn Fn(&GameEvent)>>>,
}

impl EventBus {
    fn emit(&self, event: GameEvent) {
        if let Some(subscribers) = self.subscribers.get(&event.type_id()) {
            for subscriber in subscribers {
                subscriber(&event);
            }
        }
    }
}
```

## Performance considerations

### Object pooling
```rust
struct ObjectPool<T> {
    pool: Vec<T>,
    factory: Box<dyn Fn() -> T>,
}

impl<T> ObjectPool<T> {
    fn acquire(&mut self) -> T {
        self.pool.pop().unwrap_or_else(|| (self.factory)())
    }

    fn release(&mut self, obj: T) {
        self.pool.push(obj);
    }
}

// Usage
let mut bullet_pool = ObjectPool::new(|| Bullet::new());
let bullet = bullet_pool.acquire();
// ... use bullet ...
bullet_pool.release(bullet);  // Reuse instead of allocate
```

### Spatial partitioning
```rust
struct SpatialGrid {
    cell_size: f32,
    grid: HashMap<(i32, i32), Vec<Entity>>,
}

impl SpatialGrid {
    fn insert(&mut self, entity: Entity, position: Vec2) {
        let cell = self.world_to_cell(position);
        self.grid.entry(cell).or_default().push(entity);
    }

    fn query(&self, position: Vec2, radius: f32) -> Vec<Entity> {
        let mut results = Vec::new();
        let min_cell = self.world_to_cell(position - Vec2::new(radius, radius));
        let max_cell = self.world_to_cell(position + Vec2::new(radius, radius));

        for x in min_cell.0..=max_cell.0 {
            for y in min_cell.1..=max_cell.1 {
                if let Some(entities) = self.grid.get(&(x, y)) {
                    results.extend(entities);
                }
            }
        }
        results
    }
}
```
