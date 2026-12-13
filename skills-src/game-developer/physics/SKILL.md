---
name: Physics
description: Implement game physics: rigid bodies, collisions, forces, constraints, and physics engines.
version: 1.0.0
author: Auralyne
tags: []
---

# Game Physics

## Purpose
Simulate realistic physics — movement, collisions, forces, and interactions.

## Physics fundamentals

### Newton's laws
1. **First law**: Objects at rest stay at rest, objects in motion stay in motion
   unless acted upon by force.
2. **Second law**: F = ma (force = mass × acceleration).
3. **Third law**: Every action has an equal and opposite reaction.

### Basic physics simulation

```rust
struct RigidBody {
    position: Vec2,
    velocity: Vec2,
    acceleration: Vec2,
    mass: f32,
    radius: f32,
}

impl RigidBody {
    fn integrate(&mut self, dt: f32) {
        // Apply forces: F = ma → a = F/m
        let force = Vec2::new(0.0, GRAVITY * self.mass);  // Gravity
        self.acceleration = force / self.mass;

        // Integrate velocity
        self.velocity += self.acceleration * dt;

        // Integrate position
        self.position += self.velocity * dt;

        // Apply damping
        self.velocity *= 0.99;
    }
}
```

## Collision detection

### Circle collision
```rust
fn circle_collision(a: &RigidBody, b: &RigidBody) -> bool {
    let distance = a.position.distance(b.position);
    let min_distance = a.radius + b.radius;
    distance < min_distance
}
```

### AABB collision (Axis-Aligned Bounding Box)
```rust
struct AABB {
    min: Vec2,
    max: Vec2,
}

impl AABB {
    fn intersects(&self, other: &AABB) -> bool {
        self.min.x < other.max.x &&
        self.max.x > other.min.x &&
        self.min.y < other.max.y &&
        self.max.y > other.min.y
    }
}
```

### SAT (Separating Axis Theorem)
```rust
fn sat_collision(poly1: &[Vec2], poly2: &[Vec2]) -> bool {
    // Check all axes
    for axis in get_axes(poly1).iter().chain(get_axes(poly2)) {
        let (min1, max1) = project_polygon(poly1, axis);
        let (min2, max2) = project_polygon(poly2, axis);

        if max1 < min2 || max2 < min1 {
            return false;  // Separated on this axis
        }
    }
    true  // Overlapping on all axes
}
```

## Collision response

### Elastic collision
```rust
fn elastic_collision(a: &mut RigidBody, b: &mut RigidBody) {
    let normal = (a.position - b.position).normalize();
    let relative_velocity = a.velocity - b.velocity;
    let velocity_along_normal = relative_velocity.dot(normal);

    if velocity_along_normal > 0.0 {
        return;  // Moving apart
    }

    // Impulse
    let restitution = 0.8;  // Bounciness
    let impulse = -(1.0 + restitution) * velocity_along_normal;
    let impulse_scalar = impulse / (1.0 / a.mass + 1.0 / b.mass);

    a.velocity += normal * impulse_scalar / a.mass;
    b.velocity -= normal * impulse_scalar / b.mass;
}
```

### Inelastic collision
```rust
fn inelastic_collision(a: &mut RigidBody, b: &mut RigidBody) {
    // Objects stick together
    let total_mass = a.mass + b.mass;
    let new_velocity = (a.velocity * a.mass + b.velocity * b.mass) / total_mass;

    a.velocity = new_velocity;
    b.velocity = new_velocity;
}
```

## Physics engines

### Popular engines

| Engine | Language | Features |
|--------|----------|----------|
| **Box2D** | C++ | 2D physics, widely used |
| **Bullet** | C++ | 3D physics, rigid bodies |
| **PhysX** | C++ | NVIDIA's 3D physics |
| **Jolt** | C++ | Modern, fast, deterministic |
| **Custom** | Any | Learning, specific needs |

### When to use physics engine

**Use engine when**:
- Complex physics (ragdolls, destruction, cloth).
- Time to market matters.
- Team has physics experience.

**Build custom when**:
- Simple physics (platformers, top-down).
- Learning physics programming.
- Specific technical requirements.
- Full control needed.
