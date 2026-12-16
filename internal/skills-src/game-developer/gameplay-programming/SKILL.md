---
name: Gameplay Programming
description: Program game mechanics: player controllers, AI, physics interactions, and game state management.
version: 1.0.0
author: Auralyne
tags: []
---

# Gameplay Programming

## Purpose
Implement game mechanics — the code that makes games playable.

## Player controllers

### Input handling
```rust
struct Input {
    move_left: bool,
    move_right: bool,
    move_up: bool,
    move_down: bool,
    jump: bool,
    attack: bool,
    interact: bool,
}

impl Input {
    fn poll() -> Self {
        Input {
            move_left: is_key_pressed(KeyCode::A) || is_key_pressed(KeyCode::Left),
            move_right: is_key_pressed(KeyCode::D) || is_key_pressed(KeyCode::Right),
            move_up: is_key_pressed(KeyCode::W) || is_key_pressed(KeyCode::Up),
            move_down: is_key_pressed(KeyCode::S) || is_key_pressed(KeyCode::Down),
            jump: is_key_pressed(KeyCode::Space),
            attack: is_mouse_clicked(MouseButton::Left),
            interact: is_key_pressed(KeyCode::E),
        }
    }
}
```

### Character controller
```rust
struct CharacterController {
    position: Vec2,
    velocity: Vec2,
    is_grounded: bool,
}

impl CharacterController {
    fn update(&mut self, input: &Input, dt: f32) {
        // Horizontal movement
        let move_speed = 200.0;
        let acceleration = 1000.0;
        let friction = 0.85;

        if input.move_left {
            self.velocity.x -= acceleration * dt;
        } else if input.move_right {
            self.velocity.x += acceleration * dt;
        } else {
            self.velocity.x *= friction;
        }

        // Clamp horizontal speed
        self.velocity.x = self.velocity.x.clamp(-move_speed, move_speed);

        // Jumping
        if input.jump && self.is_grounded {
            self.velocity.y = -400.0;
            self.is_grounded = false;
        }

        // Gravity
        self.velocity.y += 980.0 * dt;

        // Terminal velocity
        self.velocity.y = self.velocity.y.min(1000.0);

        // Integrate position
        let new_position = self.position + self.velocity * dt;

        // Collision detection
        if !check_collision(new_position) {
            self.position = new_position;
        } else {
            // Handle collision
            if self.velocity.y > 0.0 {
                self.is_grounded = true;
            }
            self.velocity.y = 0.0;
        }
    }
}
```

## AI systems

### Finite state machine
```rust
enum AIState {
    Idle,
    Patrol,
    Chase,
    Attack,
    Flee,
}

struct Enemy {
    state: AIState,
    position: Vec2,
    health: f32,
    target: Option<Entity>,
}

impl Enemy {
    fn update(&mut self, dt: f32, player: &Player) {
        let distance_to_player = self.position.distance(player.position);

        match self.state {
            AIState::Idle => {
                if distance_to_player < 100.0 {
                    self.state = AIState::Chase;
                }
            }
            AIState::Patrol => {
                // Move along patrol path
                self.follow_path(dt);

                if distance_to_player < 100.0 {
                    self.state = AIState::Chase;
                }
            }
            AIState::Chase => {
                if distance_to_player > 200.0 {
                    self.state = AIState::Patrol;
                } else if distance_to_player < 50.0 {
                    self.state = AIState::Attack;
                } else {
                    self.move_towards(player.position, dt);
                }
            }
            AIState::Attack => {
                if distance_to_player > 60.0 {
                    self.state = AIState::Chase;
                } else {
                    self.attack(player);
                }
            }
            AIState::Flee => {
                if self.health > 50.0 {
                    self.state = AIState::Chase;
                }
            }
        }
    }
}
```

### Behavior trees (advanced)
```rust
enum BTNode {
    Sequence(Vec<BTNode>),
    Selector(Vec<BTNode>),
    Condition(Box<dyn Fn(&Enemy) -> bool>),
    Action(Box<dyn Fn(&mut Enemy, f32)>),
}

impl BTNode {
    fn execute(&mut self, enemy: &mut Enemy, dt: f32) -> bool {
        match self {
            BTNode::Sequence(children) => {
                for child in children {
                    if !child.execute(enemy, dt) {
                        return false;
                    }
                }
                true
            }
            BTNode::Selector(children) => {
                for child in children {
                    if child.execute(enemy, dt) {
                        return true;
                    }
                }
                false
            }
            BTNode::Condition(cond) => cond(enemy),
            BTNode::Action(action) => {
                action(enemy, dt);
                true
            }
        }
    }
}
```

## Game state management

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
    player: Player,
    level: Level,
}

impl Game {
    fn update(&mut self, dt: f32) {
        match self.state {
            GameState::Menu => {
                // Handle menu input
            }
            GameState::Playing => {
                self.player.update(dt);
                self.level.update(dt);
                self.check_game_over();
            }
            GameState::Paused => {
                // Don't update game
            }
            GameState::GameOver => {
                // Show game over screen
            }
        }
    }
}
```

### Save/load system
```rust
#[derive(Serialize, Deserialize)]
struct SaveData {
    player_position: Vec2,
    player_health: f32,
    inventory: Vec<Item>,
    level_progress: u32,
}

impl Game {
    fn save(&self) -> Result<(), std::io::Error> {
        let data = SaveData {
            player_position: self.player.position,
            player_health: self.player.health,
            inventory: self.player.inventory.clone(),
            level_progress: self.level.progress,
        };

        let json = serde_json::to_string(&data)?;
        std::fs::write("save.json", json)
    }

    fn load(&mut self) -> Result<(), std::io::Error> {
        let json = std::fs::read_to_string("save.json")?;
        let data: SaveData = serde_json::from_str(&json)?;

        self.player.position = data.player_position;
        self.player.health = data.player_health;
        self.player.inventory = data.inventory;
        self.level.progress = data.level_progress;

        Ok(())
    }
}
```
