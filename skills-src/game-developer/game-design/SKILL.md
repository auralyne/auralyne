---
name: Game Design
description: Design game mechanics, balance gameplay, create engaging loops, and design player experiences.
version: 1.0.0
author: Auralyne
tags: []
---

# Game Design

## Purpose
Create games that are fun, engaging, and replayable — design is about
player experience, not just mechanics.

## Core game design principles

### 1. Player agency
Players should feel their choices matter:
- **Meaningful decisions**: choices have consequences.
- **Skill expression**: better players perform better.
- **Emergent gameplay**: systems interact to create unexpected outcomes.

### 2. Challenge and flow
```
Challenge
    ↑
    │     Flow Channel
    │    ╱───────────╮
    │   ╱             ╲
    │  ╱   Boredom     ╲  Anxiety
    │ ╱                 ╲
    │╱___________________╲
    └─────────────────────→ Skill
```

- **Too easy**: boredom.
- **Too hard**: anxiety, frustration.
- **Just right**: flow state — engaged and challenged.

### 3. Reward and progression
- **Intrinsic rewards**: mastery, discovery, creativity.
- **Extrinsic rewards**: points, items, unlocks.
- **Progression**: visible growth over time.

## Game mechanics design

### Core mechanics
Every game has 1-3 core mechanics that define it:
- **Platformer**: run, jump.
- **RPG**: combat, leveling, inventory.
- **Puzzle**: manipulation, pattern recognition.
- **Strategy**: resource management, planning.

### Mechanic examples

#### Movement
```rust
// Simple platformer movement
fn update_movement(player: &mut Player, input: Input, dt: f32) {
    // Horizontal movement
    let acceleration = 2000.0;
    let max_speed = 300.0;
    let friction = 0.9;

    if input.move_left {
        player.velocity.x -= acceleration * dt;
    } else if input.move_right {
        player.velocity.x += acceleration * dt;
    } else {
        player.velocity.x *= friction;
    }

    // Clamp speed
    player.velocity.x = player.velocity.x.clamp(-max_speed, max_speed);

    // Jumping
    if input.jump && player.is_grounded {
        player.velocity.y = -500.0;  // Jump impulse
        player.is_grounded = false;
    }

    // Gravity
    player.velocity.y += 1000.0 * dt;

    // Integrate position
    player.position += player.velocity * dt;
}
```

#### Combat
```rust
struct Attack {
    damage: f32,
    range: f32,
    cooldown: f32,
    current_cooldown: f32,
}

impl Attack {
    fn try_attack(&mut self, attacker: &Entity, target: &Entity) -> bool {
        if self.current_cooldown > 0.0 {
            return false;  // On cooldown
        }

        let distance = attacker.position.distance(target.position);
        if distance > self.range {
            return false;  // Out of range
        }

        // Apply damage
        target.health -= self.damage;
        self.current_cooldown = self.cooldown;
        true
    }
}
```

## Game balancing

### Difficulty curves
```
Difficulty
    ↑
    │     ╱╲
    │    ╱  ╲
    │   ╱    ╲
    │  ╱      ╲
    │ ╱        ╲
    │╱__________╲____
    └─────────────────→ Time
```

- **Early game**: easy, teach mechanics.
- **Mid game**: increasing challenge.
- **Late game**: peak difficulty.
- **Post-game**: optional challenges.

### Economy balancing
- **Resource scarcity**: enough to progress, not enough to trivialize.
- **Opportunity cost**: every choice has a cost.
- **Risk/reward**: harder challenges = better rewards.

## Player psychology

### Motivation types
- **Autonomy**: player feels in control.
- **Competence**: player feels skilled.
- **Relatedness**: player feels connected.

### Engagement loops
```
Action → Feedback → Reward → Motivation → Action
```

Example (RPG):
1. **Action**: fight enemy.
2. **Feedback**: damage numbers, sound effects.
3. **Reward**: XP, loot.
4. **Motivation**: level up, new abilities.
5. **Action**: fight stronger enemy.
