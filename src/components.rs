//! Everything in this file shows up in Blender's Skein panel.
//!
//! Add a `#[derive(Component, Reflect)]` struct here, restart the game, run
//! *Edit > Fetch a Remote Type Registry* in Blender, and it becomes a form you
//! can fill in on any object. `Default` values are used as the initial values.

use bevy::prelude::*;

/// Put this on the Blender *scene*. Settings for the whole level.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Level {
    pub title: String,
    /// The player respawns after falling below this height.
    pub kill_height: f32,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            title: "Untitled".into(),
            kill_height: -15.0,
        }
    }
}

/// The rolling ball. Its starting position is wherever it sits in Blender.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Player {
    pub radius: f32,
    pub acceleration: f32,
    pub max_speed: f32,
    pub jump_speed: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            radius: 0.5,
            acceleration: 18.0,
            max_speed: 8.0,
            jump_speed: 7.0,
        }
    }
}

/// Makes an object collide, using its own mesh as the collision shape.
/// Combine with [`Patrol`] or [`Spin`] for a moving platform.
#[derive(Component, Reflect, Debug, Clone, Default)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Solid {
    pub shape: Shape,
    pub body: Body,
}

#[derive(Reflect, Debug, Clone, Copy, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "game"]
pub enum Shape {
    /// Fast. Fills in any concave parts of the mesh.
    #[default]
    ConvexHull,
    /// Exact triangles. Use for concave scenery that doesn't move.
    ExactMesh,
}

#[derive(Reflect, Debug, Clone, Copy, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "game"]
pub enum Body {
    /// Never pushed around by physics.
    #[default]
    Fixed,
    /// Falls, and can be knocked about by the player.
    Loose,
}

/// Rotates forever. The axis is in Bevy space, where Y is up.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Spin {
    pub axis: Vec3,
    pub turns_per_second: f32,
}

impl Default for Spin {
    fn default() -> Self {
        Self {
            axis: Vec3::Y,
            turns_per_second: 0.25,
        }
    }
}

/// Glides from its Blender position to `offset` and back.
/// The offset is in Bevy space: Blender's (x, y, z) is (x, z, -y) here.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Patrol {
    pub offset: Vec3,
    /// Time for one full there-and-back trip.
    pub seconds: f32,
}

impl Default for Patrol {
    fn default() -> Self {
        Self {
            offset: Vec3::new(0.0, 2.0, 0.0),
            seconds: 4.0,
        }
    }
}

/// Picked up when the player gets within `reach`.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Collectible {
    pub points: u32,
    pub reach: f32,
}

impl Default for Collectible {
    fn default() -> Self {
        Self {
            points: 1,
            reach: 1.1,
        }
    }
}

/// Launches the player upwards on contact.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct BouncePad {
    pub launch_speed: f32,
    pub reach: f32,
}

impl Default for BouncePad {
    fn default() -> Self {
        Self {
            launch_speed: 13.0,
            reach: 1.2,
        }
    }
}

/// Finishes the level once the player has `required_points`.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Goal {
    pub required_points: u32,
    pub reach: f32,
}

impl Default for Goal {
    fn default() -> Self {
        Self {
            required_points: 5,
            reach: 1.6,
        }
    }
}

// ---------------------------------------------------------------- Scrapyard Siege

/// The shooter's hero. Model it facing Blender's +Y, with its origin at gun height.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Gunner {
    pub health: f32,
    pub speed: f32,
    pub damage: f32,
    pub shots_per_second: f32,
}

impl Default for Gunner {
    fn default() -> Self {
        Self {
            health: 100.0,
            speed: 7.0,
            damage: 10.0,
            shots_per_second: 7.0,
        }
    }
}

/// A *template*: the object is hidden in the game, and spawners make copies of it.
/// Spawners refer to it by its Blender object name.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Enemy {
    pub health: f32,
    pub speed: f32,
    pub radius: f32,
    pub damage: f32,
    pub points: u32,
    /// Seconds between shots. 0 makes it a melee enemy that charges.
    pub shot_interval: f32,
}

impl Default for Enemy {
    fn default() -> Self {
        Self {
            health: 30.0,
            speed: 3.5,
            radius: 0.6,
            damage: 10.0,
            points: 10,
            shot_interval: 0.0,
        }
    }
}

/// Releases copies of an [`Enemy`] during one wave. Stack several for mixed waves.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Spawner {
    /// Blender object name of the enemy template.
    pub enemy: String,
    /// Waves count up from 1.
    pub wave: u32,
    pub count: u32,
    pub interval: f32,
}

impl Default for Spawner {
    fn default() -> Self {
        Self {
            enemy: "Crawler".into(),
            wave: 1,
            count: 4,
            interval: 1.5,
        }
    }
}

/// Blows up when shot, hurting everyone nearby and setting off its neighbours.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Explosive {
    pub health: f32,
    pub radius: f32,
    pub damage: f32,
}

impl Default for Explosive {
    fn default() -> Self {
        Self {
            health: 15.0,
            radius: 4.0,
            damage: 60.0,
        }
    }
}

/// A pickup that comes back after a while.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Supply {
    pub kind: SupplyKind,
    /// Health restored, or seconds of rapid fire.
    pub amount: f32,
    pub respawn_seconds: f32,
}

impl Default for Supply {
    fn default() -> Self {
        Self {
            kind: SupplyKind::Repair,
            amount: 30.0,
            respawn_seconds: 20.0,
        }
    }
}

#[derive(Reflect, Debug, Clone, Copy, Default, PartialEq)]
#[reflect(Default)]
#[type_path = "game"]
pub enum SupplyKind {
    #[default]
    Repair,
    RapidFire,
}

// ---------------------------------------------------------------- Canyon Run

/// Put this on the Blender *scene* of a race track.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Race {
    pub laps: u32,
}

impl Default for Race {
    fn default() -> Self {
        Self { laps: 3 }
    }
}

/// The player's hovercraft. Model it facing Blender's +Y.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Craft {
    pub top_speed: f32,
    pub acceleration: f32,
    /// Radians per second.
    pub turn_rate: f32,
    /// How quickly sideways drift dies out.
    pub grip: f32,
}

impl Default for Craft {
    fn default() -> Self {
        Self {
            top_speed: 24.0,
            acceleration: 14.0,
            turn_rate: 1.9,
            grip: 3.5,
        }
    }
}

/// Gates numbered 0, 1, 2... around the track. 0 is the start and finish line.
/// Rivals drive a smooth curve through them, so keep them centred on the road.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Checkpoint {
    pub order: u32,
    pub reach: f32,
}

impl Default for Checkpoint {
    fn default() -> Self {
        Self {
            order: 0,
            reach: 7.0,
        }
    }
}

/// A computer-controlled racer.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Rival {
    pub top_speed: f32,
    /// Distance to the right of the road's centre (negative for left).
    pub lane: f32,
}

impl Default for Rival {
    fn default() -> Self {
        Self {
            top_speed: 20.0,
            lane: 0.0,
        }
    }
}

/// Kicks the hovercraft up to this speed.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct BoostPad {
    pub speed: f32,
    pub reach: f32,
}

impl Default for BoostPad {
    fn default() -> Self {
        Self {
            speed: 36.0,
            reach: 2.5,
        }
    }
}

// ---------------------------------------------------------------- Frostline

/// Add to a [`Gunner`] to play it in first person. Its speed and health come
/// from `Gunner`; its weapons are the level's [`HeldWeapon`] objects.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct FirstPerson {
    /// Height of the eyes above the object's origin.
    pub eye_height: f32,
    pub jump_speed: f32,
    /// Speed multiplier while holding Shift.
    pub sprint: f32,
}

impl Default for FirstPerson {
    fn default() -> Self {
        Self {
            eye_height: 0.9,
            jump_speed: 6.5,
            sprint: 1.5,
        }
    }
}

/// A weapon and its model, shown in the player's hands while selected.
/// Model it facing Blender's +Y with the origin at the grip.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct HeldWeapon {
    /// The number key that selects it.
    pub slot: u32,
    /// Whether the player starts with it, rather than finding a [`WeaponPickup`].
    pub owned: bool,
    /// Keeps firing while the button is held.
    pub automatic: bool,
    pub damage: f32,
    /// Shots fired at once, as in a shotgun.
    pub pellets: u32,
    /// Degrees off-centre a shot can go.
    pub spread: f32,
    pub shots_per_second: f32,
    pub magazine: u32,
    pub reload_seconds: f32,
}

impl Default for HeldWeapon {
    fn default() -> Self {
        Self {
            slot: 1,
            owned: false,
            automatic: true,
            damage: 10.0,
            pellets: 1,
            spread: 1.0,
            shots_per_second: 8.0,
            magazine: 30,
            reload_seconds: 1.4,
        }
    }
}

/// Unlocks the [`HeldWeapon`] with the same slot number.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct WeaponPickup {
    pub slot: u32,
}

impl Default for WeaponPickup {
    fn default() -> Self {
        Self { slot: 2 }
    }
}

/// Walking in starts the [`Spawner`]s whose `wave` equals `number`.
/// Zones are played in order, starting from 1.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Zone {
    pub number: u32,
    pub reach: f32,
}

impl Default for Zone {
    fn default() -> Self {
        Self {
            number: 1,
            reach: 3.5,
        }
    }
}

/// Slides up once every enemy in a zone is gone. Combine with [`Solid`].
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Door {
    pub opens_after_zone: u32,
    pub lift: f32,
}

impl Default for Door {
    fn default() -> Self {
        Self {
            opens_after_zone: 1,
            lift: 2.9,
        }
    }
}

/// Reaching this with every zone cleared completes the mission.
#[derive(Component, Reflect, Debug, Clone)]
#[reflect(Component, Default)]
#[type_path = "game"]
pub struct Extraction {
    pub reach: f32,
}

impl Default for Extraction {
    fn default() -> Self {
        Self { reach: 2.5 }
    }
}
