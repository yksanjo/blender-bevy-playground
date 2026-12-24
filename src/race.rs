//! Canyon Run: a hovercraft race against computer rivals.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{Controls, components::*};

const COUNTDOWN: f32 = 3.0;
const HOVER_RADIUS: f32 = 0.6;

pub fn plugin(app: &mut App) {
    app.init_resource::<RaceStatus>()
        .init_resource::<Route>()
        .add_systems(PreUpdate, (setup_craft, setup_rivals))
        .add_systems(
            FixedUpdate,
            (
                tick,
                plan_route,
                drive,
                boost,
                pass_checkpoints,
                rescue,
                rank,
            )
                .chain(),
        )
        .add_systems(Update, drive_rivals);
}

#[derive(Resource, Debug, Default, Clone, Reflect)]
#[reflect(Resource)]
pub struct RaceStatus {
    /// Negative while counting down to the start.
    pub clock: f32,
    /// Completed laps.
    pub lap: u32,
    pub laps: u32,
    /// The `order` of the gate to drive through next.
    pub next: u32,
    pub place: u32,
    pub racers: u32,
    pub speed: f32,
    pub finished: bool,
}

#[derive(Component)]
pub struct CraftState {
    pub yaw: f32,
    last_gate: Vec3,
}

#[derive(Component, Default)]
struct RivalState {
    distance: f32,
}

/// A closed curve through every checkpoint, used by the rivals and for ranking.
#[derive(Resource, Default)]
struct Route {
    points: Vec<Vec3>,
    /// Distance along the curve at each point.
    lengths: Vec<f32>,
    /// Distance along the curve at each checkpoint.
    gates: Vec<f32>,
    total: f32,
}

impl Route {
    const STEPS: usize = 24;

    fn through(gates: &[Vec3]) -> Self {
        let mut route = Self::default();
        let n = gates.len();
        if n < 3 {
            return route;
        }
        for i in 0..n {
            let [a, b, c, d] = [n - 1, 0, 1, 2].map(|k| gates[(i + k) % n]);
            route.gates.push(route.total);
            for step in 0..Self::STEPS {
                let t = step as f32 / Self::STEPS as f32;
                // Catmull-Rom spline.
                let point = 0.5
                    * (2.0 * b
                        + (c - a) * t
                        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                        + (3.0 * b - a - 3.0 * c + d) * t * t * t);
                if let Some(last) = route.points.last() {
                    route.total += point.distance(*last);
                }
                if step == 0 {
                    route.gates[i] = route.total;
                }
                route.points.push(point);
                route.lengths.push(route.total);
            }
        }
        route.total += route.points[route.points.len() - 1].distance(route.points[0]);
        route
    }

    /// Position and direction of travel, `distance` along the lap.
    fn at(&self, distance: f32) -> (Vec3, Vec3) {
        let distance = distance.rem_euclid(self.total);
        let next = self.lengths.partition_point(|&length| length <= distance);
        let from = next.max(1) - 1;
        let (a, b) = (self.points[from], self.points[next % self.points.len()]);
        let end = self.lengths.get(next).copied().unwrap_or(self.total);
        let t = (distance - self.lengths[from]) / (end - self.lengths[from]).max(0.001);
        (a.lerp(b, t), (b - a).normalize_or_zero())
    }
}

/// Also runs when the level hot-reloads, which restarts the race.
fn setup_craft(
    mut commands: Commands,
    mut status: ResMut<RaceStatus>,
    crafts: Query<(Entity, &Transform), Added<Craft>>,
) {
    for (entity, transform) in &crafts {
        *status = RaceStatus {
            clock: -COUNTDOWN,
            next: 1,
            ..default()
        };
        commands.insert_resource(Route::default());
        commands.entity(entity).insert((
            CraftState {
                yaw: transform.rotation.to_euler(EulerRot::YXZ).0,
                last_gate: transform.translation,
            },
            RigidBody::Dynamic,
            Collider::sphere(HOVER_RADIUS),
            Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
            Restitution::new(0.2),
            LockedAxes::ROTATION_LOCKED,
            SleepingDisabled,
        ));
    }
}

fn setup_rivals(mut commands: Commands, rivals: Query<Entity, Added<Rival>>) {
    for rival in &rivals {
        commands.entity(rival).insert(RivalState::default());
    }
}

fn tick(
    time: Res<Time>,
    mut status: ResMut<RaceStatus>,
    races: Query<&Race>,
    crafts: Query<(), With<Craft>>,
) {
    if !crafts.is_empty() && !status.finished {
        status.clock += time.delta_secs();
        status.laps = races.iter().next().map_or(3, |race| race.laps);
    }
}

fn plan_route(
    mut route: ResMut<Route>,
    gates: Query<(&Checkpoint, &GlobalTransform)>,
    status: Res<RaceStatus>,
) {
    if !route.points.is_empty() || status.clock < -COUNTDOWN + 0.1 {
        return;
    }
    let mut gates: Vec<_> = gates.iter().collect();
    gates.sort_by_key(|(gate, _)| gate.order);
    let positions: Vec<_> = gates.iter().map(|(_, p)| p.translation()).collect();
    *route = Route::through(&positions);
}

fn drive(
    time: Res<Time>,
    controls: Res<Controls>,
    mut status: ResMut<RaceStatus>,
    spatial: SpatialQuery,
    mut crafts: Query<(
        Entity,
        &Craft,
        &mut CraftState,
        &mut Transform,
        &mut LinearVelocity,
    )>,
) {
    let dt = time.delta_secs();
    let stick = if status.clock < 0.0 || status.finished {
        Vec2::ZERO
    } else {
        controls.stick
    };
    for (entity, craft, mut state, mut transform, mut velocity) in &mut crafts {
        let heading = Quat::from_rotation_y(state.yaw);
        let forward = velocity.dot(heading * Vec3::NEG_Z);
        // Needs some speed to turn, and steers the natural way round in reverse.
        let authority = (forward / 6.0).clamp(-1.0, 1.0);
        state.yaw -= stick.x * craft.turn_rate * authority * dt;

        let heading = Quat::from_rotation_y(state.yaw);
        let (ahead, right) = (heading * Vec3::NEG_Z, heading * Vec3::X);
        let forward = velocity.dot(ahead);
        let sideways = velocity.dot(right);
        let push = if stick.y < 0.0 && forward < 0.0 {
            0.4
        } else {
            1.0
        };
        let drag = craft.acceleration / craft.top_speed.max(1.0);
        velocity.0 += ahead * (stick.y * push * craft.acceleration - forward * drag) * dt;
        velocity.0 -= right * sideways * (craft.grip * dt).min(1.0);
        status.speed = forward.max(0.0);

        // Tilt with the road and lean into corners.
        let up = spatial
            .cast_ray(
                transform.translation,
                Dir3::NEG_Y,
                3.0,
                true,
                &SpatialQueryFilter::from_excluded_entities([entity]),
            )
            .map_or(Vec3::Y, |hit| hit.normal * hit.normal.y.signum());
        let lean = Quat::from_rotation_z(-stick.x * authority * 0.3);
        let target = Quat::from_rotation_arc(Vec3::Y, up) * heading * lean;
        transform.rotation = transform.rotation.slerp(target, (9.0 * dt).min(1.0));
    }
}

fn boost(
    pads: Query<(&BoostPad, &GlobalTransform)>,
    mut crafts: Query<(&CraftState, &Transform, &mut LinearVelocity)>,
) {
    for (state, transform, mut velocity) in &mut crafts {
        let ahead = Quat::from_rotation_y(state.yaw) * Vec3::NEG_Z;
        for (pad, position) in &pads {
            let forward = velocity.dot(ahead);
            let close = position.translation().distance(transform.translation) < pad.reach;
            if close && forward > 1.0 && forward < pad.speed {
                velocity.0 += ahead * (pad.speed - forward);
            }
        }
    }
}

fn pass_checkpoints(
    mut status: ResMut<RaceStatus>,
    gates: Query<(&Checkpoint, &GlobalTransform)>,
    mut crafts: Query<(&mut CraftState, &Transform)>,
) {
    if status.finished {
        return;
    }
    let count = gates.iter().count() as u32;
    for (mut state, transform) in &mut crafts {
        for (gate, position) in &gates {
            let position = position.translation();
            if gate.order != status.next || position.distance(transform.translation) > gate.reach {
                continue;
            }
            state.last_gate = position;
            if gate.order == 0 {
                status.lap += 1;
                status.finished = status.lap >= status.laps;
            }
            status.next = (gate.order + 1) % count;
            break;
        }
    }
}

/// Puts the craft back on the road after a fall, or when the player asks.
fn rescue(
    controls: Res<Controls>,
    status: Res<RaceStatus>,
    levels: Query<&Level>,
    gates: Query<(&Checkpoint, &GlobalTransform)>,
    mut crafts: Query<(&mut CraftState, &mut Transform, &mut LinearVelocity)>,
) {
    let floor = levels.iter().next().map_or(-15.0, |l| l.kill_height);
    for (mut state, mut transform, mut velocity) in &mut crafts {
        let asked = controls.jump && status.clock > 0.0 && !status.finished;
        if transform.translation.y > floor && !asked {
            continue;
        }
        transform.translation = state.last_gate + Vec3::Y;
        velocity.0 = Vec3::ZERO;
        if let Some((_, next)) = gates.iter().find(|(gate, _)| gate.order == status.next) {
            let way = next.translation() - state.last_gate;
            state.yaw = (-way.x).atan2(-way.z);
        }
    }
}

fn drive_rivals(
    time: Res<Time>,
    status: Res<RaceStatus>,
    route: Res<Route>,
    mut rivals: Query<(&Rival, &mut RivalState, &mut Transform)>,
) {
    if route.points.is_empty() || status.clock < 0.0 {
        return;
    }
    for (rival, mut state, mut transform) in &mut rivals {
        if state.distance == 0.0 {
            // Start from the grid slot it was given in Blender.
            let (line, along) = route.at(0.0);
            state.distance = (transform.translation - line).dot(along);
        }
        // Ease off the line, then slow for corners by comparing headings ahead.
        let (_, now) = route.at(state.distance);
        let (_, soon) = route.at(state.distance + 14.0);
        let corner = 0.7 + 0.3 * now.dot(soon).max(0.0);
        let launch = (status.clock / 2.5).min(1.0);
        let speed = if status.finished { 0.5 } else { launch } * rival.top_speed * corner;
        state.distance += speed * time.delta_secs();

        let (center, ahead) = route.at(state.distance);
        let right = ahead.cross(Vec3::Y).normalize_or_zero();
        let target = center + right * rival.lane;
        let blend = (6.0 * time.delta_secs()).min(1.0);
        transform.translation = transform.translation.lerp(target, blend.max(launch * 0.5));
        let facing = Transform::default().looking_to(ahead, Vec3::Y).rotation;
        transform.rotation = transform.rotation.slerp(facing, blend);
    }
}

fn rank(
    mut status: ResMut<RaceStatus>,
    route: Res<Route>,
    gates: Query<(&Checkpoint, &GlobalTransform)>,
    crafts: Query<&Transform, With<Craft>>,
    rivals: Query<&RivalState>,
) {
    let Some(craft) = crafts.iter().next() else {
        return;
    };
    if status.finished || route.gates.is_empty() {
        return;
    }
    let next = status.next as usize;
    let end = if next == 0 {
        route.total
    } else {
        route.gates[next]
    };
    let Some((_, gate)) = gates.iter().find(|(gate, _)| gate.order == status.next) else {
        return;
    };
    let to_go = gate.translation().distance(craft.translation);
    let mine = status.lap as f32 * route.total + end - to_go;
    status.racers = 1 + rivals.iter().count() as u32;
    status.place = 1 + rivals.iter().filter(|r| r.distance > mine).count() as u32;
}
