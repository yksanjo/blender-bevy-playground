//! Scrapyard Siege: a top-down shooter. Survive every wave.

use std::f32::consts::TAU;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{Controls, Sfx, SpawnPoint, Transient, components::*};

const WAVE_BREAK: f32 = 3.0;
const GUNNER_RADIUS: f32 = 0.4;

pub fn plugin(app: &mut App) {
    app.init_resource::<Siege>()
        .add_systems(Startup, make_effects)
        .add_systems(PreUpdate, (setup_gunner, setup_enemies, setup_explosives))
        .add_systems(
            FixedUpdate,
            (
                run_waves,
                move_gunner,
                shoot,
                move_enemies,
                fly_bullets,
                explode,
                bury_enemies,
                take_supplies,
                check_gunner,
            )
                .chain(),
        )
        .add_systems(Update, animate_debris);
}

/// Progress through the current siege.
#[derive(Resource, Debug, Default, Clone, Reflect)]
#[reflect(Resource)]
pub struct Siege {
    /// 0 before the first wave.
    pub wave: u32,
    pub waves: u32,
    /// The last wave with no enemies left.
    pub cleared: u32,
    pub enemies_left: u32,
    pub score: u32,
    pub health: f32,
    pub rapid_fire: f32,
    pub next_wave_in: f32,
    pub won: bool,
    pub lost: bool,
}

impl Siege {
    pub fn over(&self) -> bool {
        self.won || self.lost
    }
}

#[derive(Component, Default)]
struct Trigger {
    cooldown: f32,
}

#[derive(Component)]
pub(crate) struct Health(pub f32);

/// An actual enemy, as opposed to the hidden template it was copied from.
#[derive(Component)]
pub struct Alive {
    attack_cooldown: f32,
}

#[derive(Component, Default)]
struct SpawnerState {
    wave: u32,
    left: u32,
    timer: f32,
}

#[derive(Component)]
struct Bullet {
    velocity: Vec3,
    damage: f32,
    life: f32,
    hostile: bool,
}

#[derive(Component)]
struct Debris {
    velocity: Vec3,
    life: f32,
}

#[derive(Component)]
struct Restocking(f32);

#[derive(Resource)]
pub(crate) struct Effects {
    pub bullet: Handle<Mesh>,
    cube: Handle<Mesh>,
    pub friendly: Handle<StandardMaterial>,
    hostile: Handle<StandardMaterial>,
    scrap: Handle<StandardMaterial>,
    fire: Handle<StandardMaterial>,
}

fn make_effects(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |color: Color, strength: f32| {
        materials.add(StandardMaterial {
            base_color: color,
            emissive: color.to_linear() * strength,
            ..default()
        })
    };
    commands.insert_resource(Effects {
        friendly: glow(Color::srgb(1.0, 0.85, 0.3), 8.0),
        hostile: glow(Color::srgb(1.0, 0.2, 0.25), 8.0),
        scrap: glow(Color::srgb(0.45, 0.42, 0.45), 0.0),
        fire: glow(Color::srgb(1.0, 0.45, 0.1), 6.0),
        bullet: meshes.add(Cuboid::new(0.12, 0.12, 0.6)),
        cube: meshes.add(Cuboid::from_length(0.22)),
    });
}

/// Also runs when the level hot-reloads, which restarts the siege.
fn setup_gunner(
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    gunners: Query<(Entity, &Gunner, &Transform), Added<Gunner>>,
    leftovers: Query<Entity, With<Transient>>,
) {
    for (entity, gunner, transform) in &gunners {
        for leftover in &leftovers {
            commands.entity(leftover).despawn();
        }
        *siege = Siege {
            health: gunner.health,
            next_wave_in: WAVE_BREAK,
            ..default()
        };
        commands.entity(entity).insert((
            SpawnPoint(transform.translation),
            Trigger::default(),
            Health(gunner.health),
            RigidBody::Dynamic,
            Collider::capsule(GUNNER_RADIUS, 0.6),
            Friction::ZERO,
            LockedAxes::ROTATION_LOCKED,
            SleepingDisabled,
        ));
    }
}

fn setup_enemies(
    mut templates: Query<&mut Visibility, (Added<Enemy>, Without<Alive>)>,
    spawners: Query<Entity, Added<Spawner>>,
    mut commands: Commands,
) {
    for mut visibility in &mut templates {
        *visibility = Visibility::Hidden;
    }
    for spawner in &spawners {
        commands.entity(spawner).insert(SpawnerState::default());
    }
}

fn setup_explosives(mut commands: Commands, new: Query<(Entity, &Explosive), Added<Explosive>>) {
    for (entity, explosive) in &new {
        commands.entity(entity).insert(Health(explosive.health));
    }
}

fn run_waves(
    time: Res<Time>,
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    mut spawners: Query<(&Spawner, &mut SpawnerState, &GlobalTransform)>,
    templates: Query<(&Name, &Enemy, &Transform, &Children), Without<Alive>>,
    parts: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>, &Transform)>,
    alive: Query<(), With<Alive>>,
    gunners: Query<(), With<Gunner>>,
    zones: Query<(), With<Zone>>,
) {
    if gunners.is_empty() || siege.over() {
        return;
    }
    let dt = time.delta_secs();
    siege.waves = spawners.iter().map(|(s, ..)| s.wave).max().unwrap_or(0);

    let waiting: u32 = spawners
        .iter()
        .map(|(spawner, state, _)| {
            let about_to_start = spawner.wave == siege.wave && state.wave != siege.wave;
            if about_to_start {
                spawner.count
            } else {
                state.left
            }
        })
        .sum();
    siege.enemies_left = waiting + alive.iter().count() as u32;
    if siege.enemies_left == 0 {
        siege.cleared = siege.wave;
        // In levels with zones, walking into the next one starts its wave.
        if !zones.is_empty() {
            return;
        }
        if siege.wave > 0 && siege.wave >= siege.waves {
            siege.won = true;
            commands.trigger(Sfx::Win);
            return;
        }
        siege.next_wave_in -= dt;
        if siege.next_wave_in > 0.0 {
            return;
        }
        siege.wave += 1;
        siege.next_wave_in = WAVE_BREAK;
    }

    for (spawner, mut state, position) in &mut spawners {
        if spawner.wave == siege.wave && state.wave != siege.wave {
            *state = SpawnerState {
                wave: siege.wave,
                left: spawner.count,
                timer: 0.0,
            };
        }
        state.timer -= dt;
        if state.left == 0 || state.timer > 0.0 {
            continue;
        }
        state.left -= 1;
        state.timer = spawner.interval;

        let Some((_, enemy, shape, children)) = templates
            .iter()
            .find(|(name, ..)| name.as_str() == spawner.enemy)
        else {
            warn!("no Enemy object is named {:?}", spawner.enemy);
            state.left = 0;
            continue;
        };
        let mut position = position.translation();
        position.y += enemy.radius;
        let mut copy = commands.spawn((
            Transient,
            enemy.clone(),
            Alive {
                attack_cooldown: enemy.shot_interval,
            },
            Health(enemy.health),
            Transform::from_translation(position).with_scale(shape.scale),
            Visibility::default(),
            RigidBody::Dynamic,
            Collider::sphere(enemy.radius),
            Friction::ZERO,
            LockedAxes::ROTATION_LOCKED,
            SleepingDisabled,
        ));
        copy.with_children(|copy| {
            for (mesh, material, transform) in parts.iter_many(children).flatten() {
                copy.spawn((mesh.clone(), material.clone(), *transform));
            }
        });
    }
}

pub(crate) fn facing(direction: Vec3) -> Quat {
    Quat::from_rotation_y((-direction.x).atan2(-direction.z))
}

pub(crate) fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn move_gunner(
    time: Res<Time>,
    siege: Res<Siege>,
    controls: Res<Controls>,
    mut gunners: Query<
        (&Gunner, &Transform, &mut Rotation, &mut LinearVelocity),
        Without<FirstPerson>,
    >,
) {
    for (gunner, transform, mut rotation, mut velocity) in &mut gunners {
        let wanted = if siege.over() {
            Vec3::ZERO
        } else {
            controls.direction.clamp_length_max(1.0) * gunner.speed
        };
        let change = flat(wanted - velocity.0);
        velocity.0 += change * (12.0 * time.delta_secs()).min(1.0);

        if let Some(aim) = controls.aim {
            let direction = flat(aim - transform.translation);
            if direction.length() > 0.3 {
                rotation.0 = facing(direction);
            }
        }
    }
}

fn spawn_bullet(commands: &mut Commands, effects: &Effects, from: Vec3, bullet: Bullet) {
    let material = if bullet.hostile {
        effects.hostile.clone()
    } else {
        effects.friendly.clone()
    };
    commands.spawn((
        Transient,
        Mesh3d(effects.bullet.clone()),
        MeshMaterial3d(material),
        Transform::from_translation(from).looking_to(bullet.velocity, Vec3::Y),
        bullet,
    ));
}

fn shoot(
    time: Res<Time>,
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    effects: Res<Effects>,
    controls: Res<Controls>,
    mut gunners: Query<(&Gunner, &mut Trigger, &Transform, &Rotation), Without<FirstPerson>>,
) {
    let dt = time.delta_secs();
    siege.rapid_fire = (siege.rapid_fire - dt).max(0.0);
    for (gunner, mut trigger, transform, rotation) in &mut gunners {
        trigger.cooldown -= dt;
        if !controls.fire || trigger.cooldown > 0.0 || siege.over() {
            continue;
        }
        let rate = if siege.rapid_fire > 0.0 { 2.0 } else { 1.0 };
        trigger.cooldown = 1.0 / (gunner.shots_per_second.max(0.1) * rate);
        commands.trigger(Sfx::Shot);
        // Starts inside the gunner, so enemies at point-blank range are still hit.
        spawn_bullet(
            &mut commands,
            &effects,
            transform.translation,
            Bullet {
                velocity: rotation.0 * Vec3::NEG_Z * 32.0,
                damage: gunner.damage,
                life: 1.2,
                hostile: false,
            },
        );
    }
}

fn move_enemies(
    time: Res<Time>,
    mut commands: Commands,
    effects: Res<Effects>,
    spatial: SpatialQuery,
    mut gunners: Query<(Entity, &Transform, &mut Health), (With<Gunner>, Without<Alive>)>,
    mut enemies: Query<(
        Entity,
        &Enemy,
        &mut Alive,
        &mut Transform,
        &mut LinearVelocity,
    )>,
) {
    let Ok((gunner, target, mut health)) = gunners.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    // Enemies steer around scenery but not around each other.
    let ignored = SpatialQueryFilter::from_excluded_entities(
        enemies.iter().map(|(entity, ..)| entity).chain([gunner]),
    );
    for (_, enemy, mut alive, mut transform, mut velocity) in &mut enemies {
        alive.attack_cooldown -= dt;
        let here = transform.translation;
        let to_target = flat(target.translation - here);
        let distance = to_target.length();
        let Ok(direction) = Dir3::new(to_target) else {
            continue;
        };
        let ranged = enemy.shot_interval > 0.0;
        let sees_target = spatial
            .cast_ray(here, direction, distance, true, &ignored)
            .is_none();

        let touching = distance < enemy.radius + GUNNER_RADIUS + 0.25;
        if ranged && sees_target && distance < 14.0 && alive.attack_cooldown <= 0.0 {
            alive.attack_cooldown = enemy.shot_interval;
            commands.trigger(Sfx::EnemyShot);
            let muzzle = here + direction * (enemy.radius + 0.4);
            spawn_bullet(
                &mut commands,
                &effects,
                muzzle,
                Bullet {
                    velocity: (target.translation - muzzle).normalize_or_zero() * 12.0,
                    damage: enemy.damage,
                    life: 2.0,
                    hostile: true,
                },
            );
        } else if !ranged && touching && alive.attack_cooldown <= 0.0 {
            alive.attack_cooldown = 0.8;
            health.0 -= enemy.damage;
        }

        // Shooters hold their distance; everyone else takes the clearest path in.
        let wanted = if touching || (ranged && sees_target && distance < 8.0) {
            Vec3::ZERO
        } else {
            let look = distance.min(enemy.radius + 2.0);
            [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.2, -2.2]
                .into_iter()
                .map(|angle| Quat::from_rotation_y(angle) * *direction)
                .find(|&way| {
                    // Two feelers, one per shoulder, so wide enemies don't clip corners.
                    let shoulder = way.cross(Vec3::Y) * enemy.radius * 0.9;
                    [shoulder, -shoulder].into_iter().all(|side| {
                        Dir3::new(way).is_ok_and(|way| {
                            spatial
                                .cast_ray(here + side, way, look, true, &ignored)
                                .is_none()
                        })
                    })
                })
                .unwrap_or(*direction)
                * enemy.speed
        };
        let change = flat(wanted - velocity.0);
        velocity.0 += change * (6.0 * dt).min(1.0);
        transform.rotation = transform
            .rotation
            .slerp(facing(to_target), (8.0 * dt).min(1.0));
    }
}

fn fly_bullets(
    time: Res<Time>,
    mut commands: Commands,
    effects: Res<Effects>,
    spatial: SpatialQuery,
    gunners: Query<Entity, With<Gunner>>,
    enemies: Query<Entity, With<Alive>>,
    colliders: Query<&ColliderOf>,
    mut healths: Query<&mut Health>,
    mut bullets: Query<(Entity, &mut Bullet, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (entity, mut bullet, mut transform) in &mut bullets {
        bullet.life -= dt;
        let Ok(direction) = Dir3::new(bullet.velocity) else {
            commands.entity(entity).despawn();
            continue;
        };
        let step = bullet.velocity.length() * dt;
        let own_side = if bullet.hostile {
            SpatialQueryFilter::from_excluded_entities(enemies.iter())
        } else {
            SpatialQueryFilter::from_excluded_entities(gunners.iter())
        };
        let hit = spatial.cast_ray(transform.translation, direction, step, true, &own_side);
        if let Some(hit) = hit {
            let body = colliders.get(hit.entity).map_or(hit.entity, |c| c.body);
            if let Ok(mut health) = healths.get_mut(body) {
                health.0 -= bullet.damage;
            }
            let point = transform.translation + direction * hit.distance;
            burst(&mut commands, &effects, point, 3, 3.0, false);
            commands.entity(entity).despawn();
        } else if bullet.life <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            transform.translation += bullet.velocity * dt;
        }
    }
}

/// Runs once per tick, so a chain of barrels goes off one after another.
fn explode(
    mut commands: Commands,
    effects: Res<Effects>,
    explosives: Query<(Entity, &Explosive, &GlobalTransform)>,
    mut healths: Query<(&mut Health, &GlobalTransform)>,
) {
    for (entity, explosive, position) in &explosives {
        if healths.get(entity).is_ok_and(|(health, _)| health.0 > 0.0) {
            continue;
        }
        let center = position.translation();
        for (mut health, other) in &mut healths {
            if other.translation().distance(center) < explosive.radius {
                health.0 -= explosive.damage;
            }
        }
        commands.trigger(Sfx::Explosion);
        burst(&mut commands, &effects, center, 28, 9.0, true);
        commands.entity(entity).despawn();
    }
}

fn bury_enemies(
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    effects: Res<Effects>,
    enemies: Query<(Entity, &Enemy, &Health, &Transform), With<Alive>>,
) {
    for (entity, enemy, health, transform) in &enemies {
        // An enemy knocked out of the arena counts too, or the wave would never end.
        if health.0 <= 0.0 || transform.translation.y < -10.0 {
            siege.score += enemy.points;
            commands.trigger(Sfx::EnemyDown);
            burst(
                &mut commands,
                &effects,
                transform.translation,
                10,
                5.0,
                false,
            );
            commands.entity(entity).despawn();
        }
    }
}

fn take_supplies(
    time: Res<Time>,
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    mut gunners: Query<(&Gunner, &Transform, &mut Health)>,
    mut supplies: Query<(
        Entity,
        &Supply,
        &GlobalTransform,
        &mut Visibility,
        Option<&mut Restocking>,
    )>,
) {
    for (gunner, transform, mut health) in &mut gunners {
        for (entity, supply, position, mut visibility, restocking) in &mut supplies {
            if let Some(mut restocking) = restocking {
                restocking.0 -= time.delta_secs();
                if restocking.0 <= 0.0 {
                    *visibility = Visibility::Inherited;
                    commands.entity(entity).remove::<Restocking>();
                }
                continue;
            }
            if flat(position.translation() - transform.translation).length() > 1.2 {
                continue;
            }
            match supply.kind {
                // Leave repairs on the floor until they're useful.
                SupplyKind::Repair if health.0 >= gunner.health => continue,
                SupplyKind::Repair => {
                    health.0 = (health.0 + supply.amount).min(gunner.health);
                }
                SupplyKind::RapidFire => siege.rapid_fire = supply.amount,
            }
            *visibility = Visibility::Hidden;
            commands.trigger(Sfx::Pickup);
            commands
                .entity(entity)
                .insert(Restocking(supply.respawn_seconds));
        }
    }
}

fn check_gunner(
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    gunners: Query<&Health, With<Gunner>>,
) {
    for health in &gunners {
        if health.0 < siege.health && !siege.over() {
            commands.trigger(Sfx::Hurt);
        }
        siege.health = health.0.max(0.0);
        if health.0 <= 0.0 && !siege.over() {
            siege.lost = true;
            commands.trigger(Sfx::Lose);
        }
    }
}

pub(crate) fn burst(
    commands: &mut Commands,
    effects: &Effects,
    center: Vec3,
    count: u32,
    speed: f32,
    fiery: bool,
) {
    for i in 0..count {
        // Golden-angle spiral: evenly spread without needing random numbers.
        let angle = i as f32 * 2.4;
        let height = (i as f32 + 0.5) / count as f32;
        let out = Vec3::new(angle.cos(), height * 1.4, angle.sin());
        let material = if fiery && i % 3 != 0 {
            effects.fire.clone()
        } else {
            effects.scrap.clone()
        };
        commands.spawn((
            Transient,
            Mesh3d(effects.cube.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(center),
            Debris {
                velocity: out * speed * (0.5 + 0.5 * height),
                life: if fiery { 0.9 } else { 0.5 },
            },
        ));
    }
}

fn animate_debris(
    time: Res<Time>,
    mut commands: Commands,
    mut debris: Query<(Entity, &mut Debris, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (entity, mut piece, mut transform) in &mut debris {
        piece.life -= dt;
        if piece.life <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        piece.velocity.y -= 14.0 * dt;
        transform.translation += piece.velocity * dt;
        transform.rotate_y(TAU * dt);
        transform.scale = Vec3::splat((piece.life * 3.0).min(1.0));
    }
}
