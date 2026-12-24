//! Frostline: a first-person mission through an ice station.
//!
//! Enemies, barrels, supplies and health are shared with [`crate::siege`].
//! This module adds looking around, weapons, zones and doors.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    Controls, Sfx, Transient,
    components::*,
    siege::{Effects, Health, Siege, burst, flat},
};

pub fn plugin(app: &mut App) {
    app.init_resource::<Arsenal>()
        .register_type::<Look>()
        .add_systems(PreUpdate, (setup_soldier, setup_weapons, setup_doors))
        .add_systems(
            FixedUpdate,
            (
                move_soldier,
                choose_weapon,
                fire_weapon,
                collect_weapons,
                enter_zones,
                slide_doors,
                extract,
            )
                .chain(),
        )
        .add_systems(Update, fade_tracers);
}

/// Where the player is looking, in radians.
#[derive(Component, Reflect, Debug, Default)]
#[reflect(Component)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}

impl Look {
    pub fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }
}

/// The player's weapons, and short-lived feedback for the camera and HUD.
#[derive(Resource, Debug, Default)]
pub struct Arsenal {
    pub slot: u32,
    pub rounds: u32,
    pub magazine: u32,
    /// Seconds left, or 0 when not reloading.
    pub reloading: f32,
    /// Both jump to 1 and fade to 0.
    pub recoil: f32,
    pub hit: f32,
    trigger_held: bool,
    shots: u32,
}

#[derive(Component)]
pub struct WeaponState {
    pub owned: bool,
    rounds: u32,
    cooldown: f32,
    reloading: f32,
}

#[derive(Component)]
struct DoorState {
    closed_height: f32,
    opening: bool,
}

#[derive(Component)]
struct Tracer(f32);

/// Also runs when the level hot-reloads, which restarts the mission.
fn setup_soldier(
    mut commands: Commands,
    mut arsenal: ResMut<Arsenal>,
    mut new: Query<(Entity, &Transform, &mut Visibility), Added<FirstPerson>>,
) {
    for (entity, transform, mut visibility) in &mut new {
        *visibility = Visibility::Hidden;
        *arsenal = Arsenal::default();
        commands.entity(entity).insert(Look {
            yaw: transform.rotation.to_euler(EulerRot::YXZ).0,
            pitch: 0.0,
        });
    }
}

fn setup_weapons(
    mut commands: Commands,
    mut new: Query<(Entity, &HeldWeapon, &mut Visibility), Added<HeldWeapon>>,
) {
    for (entity, weapon, mut visibility) in &mut new {
        *visibility = Visibility::Hidden;
        commands.entity(entity).insert(WeaponState {
            owned: weapon.owned,
            rounds: weapon.magazine,
            cooldown: 0.0,
            reloading: 0.0,
        });
    }
}

fn setup_doors(mut commands: Commands, new: Query<(Entity, &Transform), Added<Door>>) {
    for (entity, transform) in &new {
        commands.entity(entity).insert(DoorState {
            closed_height: transform.translation.y,
            opening: false,
        });
    }
}

fn move_soldier(
    time: Res<Time>,
    siege: Res<Siege>,
    controls: Res<Controls>,
    spatial: SpatialQuery,
    mut soldiers: Query<(
        Entity,
        &Gunner,
        &FirstPerson,
        &Look,
        &Transform,
        &mut LinearVelocity,
    )>,
) {
    for (entity, gunner, soldier, look, transform, mut velocity) in &mut soldiers {
        let stick = if siege.over() {
            Vec2::ZERO
        } else {
            controls.stick.clamp_length_max(1.0)
        };
        let pace = if controls.sprint { soldier.sprint } else { 1.0 };
        let wanted = Quat::from_rotation_y(look.yaw)
            * Vec3::new(stick.x, 0.0, -stick.y)
            * gunner.speed
            * pace;
        let grounded = spatial
            .cast_ray(
                transform.translation,
                Dir3::NEG_Y,
                0.85,
                true,
                &SpatialQueryFilter::from_excluded_entities([entity]),
            )
            .is_some();
        let grip = if grounded { 14.0 } else { 3.0 };
        let change = flat(wanted - velocity.0);
        velocity.0 += change * (grip * time.delta_secs()).min(1.0);
        if controls.jump && grounded && velocity.y < 1.0 && !siege.over() {
            velocity.y = soldier.jump_speed;
        }
    }
}

fn choose_weapon(
    controls: Res<Controls>,
    mut arsenal: ResMut<Arsenal>,
    mut weapons: Query<(&HeldWeapon, &mut WeaponState)>,
) {
    let owned = |slot: u32, weapons: &Query<(&HeldWeapon, &mut WeaponState)>| {
        weapons
            .iter()
            .any(|(weapon, state)| weapon.slot == slot && state.owned)
    };
    let wanted = match controls.slot {
        Some(slot) if owned(slot, &weapons) => slot,
        _ if owned(arsenal.slot, &weapons) => return,
        // Nothing in hand yet: take the first weapon available.
        _ => weapons
            .iter()
            .filter(|(_, state)| state.owned)
            .map(|(weapon, _)| weapon.slot)
            .min()
            .unwrap_or(0),
    };
    if wanted != arsenal.slot {
        arsenal.slot = wanted;
        // Putting a weapon away cancels its reload.
        for (_, mut state) in &mut weapons {
            state.reloading = 0.0;
        }
    }
}

fn fire_weapon(
    time: Res<Time>,
    mut commands: Commands,
    siege: Res<Siege>,
    controls: Res<Controls>,
    effects: Res<Effects>,
    spatial: SpatialQuery,
    mut arsenal: ResMut<Arsenal>,
    mut weapons: Query<(&HeldWeapon, &mut WeaponState)>,
    soldiers: Query<(Entity, &FirstPerson, &Look, &Transform)>,
    colliders: Query<&ColliderOf>,
    mut healths: Query<&mut Health>,
) {
    let dt = time.delta_secs();
    arsenal.recoil = (arsenal.recoil - 7.0 * dt).max(0.0);
    arsenal.hit = (arsenal.hit - 6.0 * dt).max(0.0);
    let pulled = controls.fire && !arsenal.trigger_held;
    arsenal.trigger_held = controls.fire;

    let slot = arsenal.slot;
    let Some((weapon, mut state)) = weapons.iter_mut().find(|(w, _)| w.slot == slot) else {
        return;
    };
    let Ok((soldier, body, look, transform)) = soldiers.single() else {
        return;
    };

    state.cooldown -= dt;
    if state.reloading > 0.0 {
        state.reloading -= dt;
        if state.reloading <= 0.0 {
            state.rounds = weapon.magazine;
        }
    } else if state.rounds == 0 || (controls.reload && state.rounds < weapon.magazine) {
        state.reloading = weapon.reload_seconds;
        commands.trigger(Sfx::Reload);
    }

    let ready = state.reloading <= 0.0 && state.rounds > 0 && state.cooldown <= 0.0;
    let triggered = pulled || (weapon.automatic && controls.fire);
    if ready && triggered && !siege.over() {
        let boost = if siege.rapid_fire > 0.0 { 2.0 } else { 1.0 };
        state.cooldown = 1.0 / (weapon.shots_per_second.max(0.1) * boost);
        state.rounds -= 1;
        arsenal.recoil = 1.0;
        commands.trigger(if weapon.pellets > 1 {
            Sfx::HeavyShot
        } else {
            Sfx::Shot
        });

        let eye = transform.translation + Vec3::Y * body.eye_height;
        let aim = look.rotation();
        let muzzle = eye + aim * Vec3::new(0.25, -0.2, -1.0);
        let filter = SpatialQueryFilter::from_excluded_entities([soldier]);
        for _ in 0..weapon.pellets.max(1) {
            // Golden-angle spiral: scattered without needing random numbers.
            arsenal.shots = arsenal.shots.wrapping_add(1);
            let around = (arsenal.shots % 1000) as f32 * 2.4;
            let off = weapon.spread.to_radians() * ((arsenal.shots * 7 % 10) as f32 / 10.0).sqrt();
            let way = aim
                * Vec3::new(
                    around.cos() * off.sin(),
                    around.sin() * off.sin(),
                    -off.cos(),
                );
            let Ok(way) = Dir3::new(way) else { continue };

            let hit = spatial.cast_ray(eye, way, 120.0, true, &filter);
            let end = eye + way * hit.map_or(60.0, |hit| hit.distance);
            if let Some(hit) = hit {
                let target = colliders.get(hit.entity).map_or(hit.entity, |c| c.body);
                if let Ok(mut health) = healths.get_mut(target) {
                    health.0 -= weapon.damage;
                    arsenal.hit = 1.0;
                }
                burst(&mut commands, &effects, end, 2, 2.5, false);
            }
            let length = muzzle.distance(end);
            if length > 0.5 {
                commands.spawn((
                    Transient,
                    Tracer(0.06),
                    Mesh3d(effects.bullet.clone()),
                    MeshMaterial3d(effects.friendly.clone()),
                    Transform::from_translation(muzzle.midpoint(end))
                        .looking_at(end, Vec3::Y)
                        // The bullet mesh is 0.12 thick and 0.6 long.
                        .with_scale(Vec3::new(0.12, 0.12, length / 0.6)),
                ));
            }
        }
    }

    arsenal.rounds = state.rounds;
    arsenal.magazine = weapon.magazine;
    arsenal.reloading = state.reloading.max(0.0);
}

fn fade_tracers(
    time: Res<Time>,
    mut commands: Commands,
    mut tracers: Query<(Entity, &mut Tracer)>,
) {
    for (entity, mut tracer) in &mut tracers {
        tracer.0 -= time.delta_secs();
        if tracer.0 <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn collect_weapons(
    mut commands: Commands,
    mut arsenal: ResMut<Arsenal>,
    soldiers: Query<&Transform, With<FirstPerson>>,
    pickups: Query<(Entity, &WeaponPickup, &GlobalTransform)>,
    mut weapons: Query<(&HeldWeapon, &mut WeaponState)>,
) {
    for soldier in &soldiers {
        for (entity, pickup, position) in &pickups {
            if position.translation().distance(soldier.translation) > 1.4 {
                continue;
            }
            for (weapon, mut state) in &mut weapons {
                if weapon.slot == pickup.slot {
                    state.owned = true;
                    arsenal.slot = pickup.slot;
                }
            }
            commands.trigger(Sfx::Pickup);
            commands.entity(entity).despawn();
        }
    }
}

fn enter_zones(
    mut siege: ResMut<Siege>,
    soldiers: Query<&Transform, With<FirstPerson>>,
    zones: Query<(&Zone, &GlobalTransform)>,
) {
    for soldier in &soldiers {
        for (zone, position) in &zones {
            let inside = flat(position.translation() - soldier.translation).length() < zone.reach;
            if inside && zone.number == siege.wave + 1 && siege.cleared == siege.wave {
                siege.wave = zone.number;
            }
        }
    }
}

fn slide_doors(
    mut commands: Commands,
    siege: Res<Siege>,
    mut doors: Query<(&Door, &mut DoorState, &Transform, &mut LinearVelocity)>,
) {
    for (door, mut state, transform, mut velocity) in &mut doors {
        if siege.cleared >= door.opens_after_zone && !state.opening {
            state.opening = true;
            commands.trigger(Sfx::Door);
        }
        let left = state.closed_height + door.lift - transform.translation.y;
        velocity.0 = if state.opening && left > 0.02 {
            Vec3::Y * 2.5
        } else {
            Vec3::ZERO
        };
    }
}

fn extract(
    mut commands: Commands,
    mut siege: ResMut<Siege>,
    soldiers: Query<&Transform, With<FirstPerson>>,
    exits: Query<(&Extraction, &GlobalTransform)>,
) {
    for soldier in &soldiers {
        for (exit, position) in &exits {
            let there = flat(position.translation() - soldier.translation).length() < exit.reach;
            if there && siege.cleared >= siege.waves && siege.waves > 0 && !siege.over() {
                siege.won = true;
                commands.trigger(Sfx::Win);
            }
        }
    }
}
