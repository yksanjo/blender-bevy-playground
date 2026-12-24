//! A series of small games whose levels are authored in Blender.
//!
//! `components.rs` lists what Blender can attach to objects. This file holds
//! what every game shares; each game has its own module.

pub mod components;
pub mod fps;
pub mod islands;
pub mod race;
pub mod siege;

use std::f32::consts::TAU;

use avian3d::prelude::*;
use bevy::prelude::*;

pub use components::*;

/// Which game is being played. Each one loads `assets/<name>.glb`.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Game {
    #[default]
    Menu,
    Islands,
    Siege,
    Race,
    Fps,
}

impl Game {
    pub const ALL: [Game; 4] = [Game::Islands, Game::Siege, Game::Race, Game::Fps];

    pub fn name(self) -> &'static str {
        match self {
            Game::Menu => "menu",
            Game::Islands => "islands",
            Game::Siege => "siege",
            Game::Race => "race",
            Game::Fps => "fps",
        }
    }
}

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            PhysicsPlugins::default().set(PhysicsInterpolationPlugin::interpolate_all()),
            islands::plugin,
            siege::plugin,
            race::plugin,
            fps::plugin,
        ))
        .init_state::<Game>()
        .insert_resource(Gravity(Vec3::NEG_Y * 16.0))
        .init_resource::<Controls>()
        .add_observer(enable_shadows)
        .add_systems(PreUpdate, setup_solids)
        .add_systems(FixedUpdate, (patrol, respawn))
        .add_systems(Update, spin);
        for game in Game::ALL {
            app.add_systems(OnEnter(game), restart_level)
                .add_systems(OnExit(game), clear_level);
        }
    }
}

/// What the player wants to do. Filled in from keyboard and mouse by `main.rs`.
#[derive(Resource, Debug, Default)]
pub struct Controls {
    /// Movement in world space, already adjusted for the camera.
    pub direction: Vec3,
    /// The same keys unadjusted: x is right, y is forward.
    pub stick: Vec2,
    pub jump: bool,
    /// World position under the mouse.
    pub aim: Option<Vec3>,
    pub fire: bool,
    pub sprint: bool,
    pub reload: bool,
    /// Number key being held, for switching weapons.
    pub slot: Option<u32>,
}

/// Something worth hearing. Triggered by the games; `main.rs` plays the sound.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub enum Sfx {
    Shot,
    HeavyShot,
    EnemyShot,
    Reload,
    Explosion,
    EnemyDown,
    Hurt,
    Pickup,
    Door,
    Win,
    Lose,
}

/// Top of the loaded Blender scene.
#[derive(Component)]
pub struct LevelRoot;

/// Spawned by code while playing (bullets, enemies), so cleared on restart.
#[derive(Component, Default)]
pub struct Transient;

/// Where to put the player back after a fall.
#[derive(Component)]
pub struct SpawnPoint(pub Vec3);

#[derive(Component)]
struct PatrolState {
    origin: Vec3,
    elapsed: f32,
}

fn clear_level(mut commands: Commands, old: Query<Entity, Or<(With<LevelRoot>, With<Transient>)>>) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
}

/// Loads the current game's level from scratch.
pub fn restart_level(
    mut commands: Commands,
    old: Query<Entity, Or<(With<LevelRoot>, With<Transient>)>>,
    assets: Res<AssetServer>,
    game: Res<State<Game>>,
) {
    clear_level(commands.reborrow(), old);
    let path = format!("{}.glb", game.name());
    commands.spawn((
        LevelRoot,
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
    ));
}

/// Blender's glTF export has no shadow setting, so Bevy leaves shadows off.
fn enable_shadows(add: On<Add<DirectionalLight>>, mut lights: Query<&mut DirectionalLight>) {
    if let Ok(mut light) = lights.get_mut(add.entity) {
        light.shadow_maps_enabled = true;
    }
}

fn setup_solids(
    mut commands: Commands,
    solids: Query<
        (
            Entity,
            &Solid,
            &Transform,
            Option<&Patrol>,
            Option<&Spin>,
            Has<Door>,
        ),
        Added<Solid>,
    >,
) {
    for (entity, solid, transform, patrol, spin, door) in &solids {
        let body = match solid.body {
            Body::Loose => RigidBody::Dynamic,
            Body::Fixed if patrol.is_some() || spin.is_some() || door => RigidBody::Kinematic,
            Body::Fixed => RigidBody::Static,
        };
        let shape = match solid.shape {
            Shape::ConvexHull => ColliderConstructor::ConvexHullFromMesh,
            Shape::ExactMesh => ColliderConstructor::TrimeshFromMesh,
        };
        let mut entity = commands.entity(entity);
        // The mesh sits on a child of the object's entity, hence the hierarchy variant.
        entity.insert((body, ColliderConstructorHierarchy::new(shape)));
        if patrol.is_some() {
            entity.insert(PatrolState {
                origin: transform.translation,
                elapsed: 0.0,
            });
        }
        if let Some(spin) = spin {
            entity.insert(AngularVelocity(
                spin.axis.normalize_or_zero() * spin.turns_per_second * TAU,
            ));
        }
    }
}

fn spin(time: Res<Time>, mut spinners: Query<(&Spin, &mut Transform), Without<Solid>>) {
    for (spin, mut transform) in &mut spinners {
        if let Ok(axis) = Dir3::new(spin.axis) {
            transform.rotate(Quat::from_axis_angle(
                *axis,
                spin.turns_per_second * TAU * time.delta_secs(),
            ));
        }
    }
}

/// Platforms are driven by velocity rather than position so they carry the player.
fn patrol(
    time: Res<Time>,
    mut platforms: Query<(&Patrol, &mut PatrolState, &Transform, &mut LinearVelocity)>,
) {
    let dt = time.delta_secs();
    if dt == 0.0 {
        return;
    }
    for (patrol, mut state, transform, mut velocity) in &mut platforms {
        state.elapsed += dt;
        let phase = state.elapsed / patrol.seconds.max(0.1) * TAU;
        let target = state.origin + patrol.offset * (0.5 - 0.5 * phase.cos());
        velocity.0 = (target - transform.translation) / dt;
    }
}

fn respawn(
    levels: Query<&Level>,
    mut players: Query<(
        &SpawnPoint,
        &mut Transform,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
) {
    let kill_height = levels
        .iter()
        .next()
        .map_or(Level::default().kill_height, |level| level.kill_height);
    for (spawn, mut transform, mut linear, mut angular) in &mut players {
        if transform.translation.y < kill_height {
            transform.translation = spawn.0;
            linear.0 = Vec3::ZERO;
            angular.0 = Vec3::ZERO;
        }
    }
}
