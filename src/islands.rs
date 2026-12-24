//! Drifting Islands: roll the ball, collect crystals, reach the beacon.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{Controls, SpawnPoint, components::*};

pub fn plugin(app: &mut App) {
    app.init_resource::<Progress>()
        .add_systems(PreUpdate, setup_player)
        .add_systems(
            FixedUpdate,
            (roll_player, bounce, collect, reach_goal).chain(),
        );
}

/// How the player is doing on the current level.
#[derive(Resource, Debug, Default, Clone, PartialEq, Reflect)]
#[reflect(Resource)]
pub struct Progress {
    pub points: u32,
    pub finished: bool,
}

/// Also runs when the level hot-reloads, so progress starts over with it.
fn setup_player(
    mut commands: Commands,
    mut progress: ResMut<Progress>,
    players: Query<(Entity, &Player, &Transform), Added<Player>>,
) {
    for (entity, player, transform) in &players {
        *progress = Progress::default();
        commands.entity(entity).insert((
            SpawnPoint(transform.translation),
            RigidBody::Dynamic,
            Collider::sphere(player.radius),
            Friction::new(1.0),
            AngularDamping(1.0),
            SleepingDisabled,
        ));
    }
}

fn roll_player(
    time: Res<Time>,
    controls: Res<Controls>,
    spatial: SpatialQuery,
    colliders: Query<&ColliderOf>,
    bodies: Query<&LinearVelocity, Without<Player>>,
    mut players: Query<(Entity, &Player, &Transform, &mut LinearVelocity)>,
) {
    let dt = time.delta_secs();
    for (entity, player, transform, mut velocity) in &mut players {
        let direction = controls.direction.clamp_length_max(1.0);
        let ground = spatial.cast_ray(
            transform.translation,
            Dir3::NEG_Y,
            player.radius + 0.15,
            true,
            &SpatialQueryFilter::from_excluded_entities([entity]),
        );

        // Drag is relative to the ground, so a moving platform carries the ball
        // along. It is stronger when not steering, to make stopping easy.
        if let Some(ground) = &ground {
            let ground_velocity = colliders
                .get(ground.entity)
                .and_then(|collider| bodies.get(collider.body))
                .map_or(Vec3::ZERO, |velocity| velocity.0);
            let drag = if direction == Vec3::ZERO { 5.0 } else { 0.5 };
            let slip = (ground_velocity - velocity.0) * Vec3::new(1.0, 0.0, 1.0);
            velocity.0 += slip * (drag * dt).min(1.0);
        }

        if velocity.dot(direction) < player.max_speed {
            velocity.0 += direction * player.acceleration * dt;
        }
        if controls.jump && ground.is_some() && velocity.y < 1.0 {
            velocity.y = player.jump_speed;
        }
    }
}

fn bounce(
    pads: Query<(&BouncePad, &GlobalTransform)>,
    mut players: Query<(&Transform, &mut LinearVelocity), With<Player>>,
) {
    for (player, mut velocity) in &mut players {
        for (pad, position) in &pads {
            let close = position.translation().distance(player.translation) < pad.reach;
            if close && velocity.y < pad.launch_speed * 0.5 {
                velocity.y = pad.launch_speed;
            }
        }
    }
}

fn collect(
    mut commands: Commands,
    mut progress: ResMut<Progress>,
    players: Query<&Transform, With<Player>>,
    items: Query<(Entity, &Collectible, &GlobalTransform)>,
) {
    for player in &players {
        for (entity, item, position) in &items {
            if position.translation().distance(player.translation) < item.reach {
                progress.points += item.points;
                commands.entity(entity).despawn();
            }
        }
    }
}

fn reach_goal(
    mut progress: ResMut<Progress>,
    players: Query<&Transform, With<Player>>,
    goals: Query<(&Goal, &GlobalTransform)>,
) {
    if progress.finished {
        return;
    }
    for player in &players {
        for (goal, position) in &goals {
            if progress.points >= goal.required_points
                && position.translation().distance(player.translation) < goal.reach
            {
                progress.finished = true;
            }
        }
    }
}
