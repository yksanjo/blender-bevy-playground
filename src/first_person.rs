//! Camera, mouse look, crosshair and weapon model for Frostline.

use crate::touch::TouchPad;
use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use blender_bevy_playground::{fps::*, siege::Siege, *};

const MOUSE_SPEED: f32 = 0.0022;
const TOUCH_SPEED: f32 = 0.0065;
const FIELD_OF_VIEW: f32 = 1.25;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Game::Fps), enter)
        .add_systems(OnExit(Game::Fps), leave)
        .add_systems(
            Update,
            (recapture_mouse, look, hold_camera, draw_overlay)
                .chain()
                .run_if(in_state(Game::Fps)),
        );
}

#[derive(Component)]
struct Crosshair;

/// Red flash over the whole screen when hurt.
#[derive(Component, Default)]
struct HurtFlash {
    strength: f32,
    last_health: f32,
}

fn grab(cursors: &mut Query<&mut CursorOptions>, grabbed: bool) {
    for mut cursor in cursors {
        cursor.visible = !grabbed;
        cursor.grab_mode = if grabbed {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
    }
}

fn enter(
    mut commands: Commands,
    pad: Res<TouchPad>,
    mut cursors: Query<&mut CursorOptions>,
    mut cameras: Query<&mut Projection, With<Camera3d>>,
) {
    grab(&mut cursors, !pad.active);
    for mut projection in &mut cameras {
        *projection = Projection::Perspective(PerspectiveProjection {
            fov: FIELD_OF_VIEW,
            near: 0.05,
            ..default()
        });
    }
    commands.spawn((
        DespawnOnExit(Game::Fps),
        HurtFlash::default(),
        BackgroundColor(Color::NONE),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            Crosshair,
            BackgroundColor(Color::WHITE),
            Node {
                width: Val::Px(5.0),
                height: Val::Px(5.0),
                ..default()
            },
        )],
    ));
}

fn leave(
    mut cursors: Query<&mut CursorOptions>,
    mut cameras: Query<&mut Projection, With<Camera3d>>,
) {
    grab(&mut cursors, false);
    for mut projection in &mut cameras {
        *projection = Projection::default();
    }
}

/// Switching to Blender and back can release the mouse; clicking takes it again.
fn recapture_mouse(
    pad: Res<TouchPad>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut cursors: Query<&mut CursorOptions>,
) {
    if buttons.just_pressed(MouseButton::Left) && !pad.active {
        grab(&mut cursors, true);
    }
}

fn look(
    mouse: Res<AccumulatedMouseMotion>,
    pad: Res<TouchPad>,
    siege: Res<Siege>,
    mut soldiers: Query<&mut Look>,
) {
    let turn = mouse.delta * MOUSE_SPEED + pad.look * TOUCH_SPEED;
    if siege.over() || turn == Vec2::ZERO {
        return;
    }
    for mut look in &mut soldiers {
        look.yaw -= turn.x;
        look.pitch = (look.pitch - turn.y).clamp(-1.5, 1.5);
    }
}

fn hold_camera(
    time: Res<Time>,
    arsenal: Res<Arsenal>,
    soldiers: Query<(&Transform, &FirstPerson, &Look), Without<Camera3d>>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
    mut weapons: Query<
        (&HeldWeapon, &mut Transform, &mut Visibility),
        (Without<Camera3d>, Without<FirstPerson>),
    >,
    mut stride: Local<(Vec3, f32)>,
) {
    let (Ok((soldier, body, look)), Ok(mut camera)) = (soldiers.single(), cameras.single_mut())
    else {
        return;
    };
    *camera = Transform::from_translation(soldier.translation + Vec3::Y * body.eye_height)
        .with_rotation(look.rotation() * Quat::from_rotation_x(arsenal.recoil * 0.012));

    // Bob the weapon with distance walked.
    let step = (soldier.translation - stride.0) * Vec3::new(1.0, 0.0, 1.0);
    let moving = step.length() / time.delta_secs().max(0.001) > 0.5;
    stride.0 = soldier.translation;
    if moving {
        stride.1 += step.length().min(1.0) * 1.6;
    }
    let bob = Vec3::new(stride.1.cos() * 0.012, stride.1.sin().abs() * -0.016, 0.0);
    // Dip out of sight and back while reloading.
    let dip = (arsenal.reloading * 5.0).min(1.0);
    let place = Vec3::new(0.26, -0.26 - 0.35 * dip, -0.55 + 0.09 * arsenal.recoil) + bob;
    let tilt = Quat::from_rotation_x(arsenal.recoil * 0.1 - dip * 0.7);

    for (weapon, mut transform, mut visibility) in &mut weapons {
        let held = weapon.slot == arsenal.slot;
        *visibility = if held {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if held {
            transform.translation = camera.transform_point(place);
            transform.rotation = camera.rotation * tilt;
        }
    }
}

fn draw_overlay(
    time: Res<Time>,
    siege: Res<Siege>,
    arsenal: Res<Arsenal>,
    mut flashes: Query<(&mut HurtFlash, &mut BackgroundColor), Without<Crosshair>>,
    mut crosshairs: Query<(&mut Node, &mut BackgroundColor), With<Crosshair>>,
) {
    for (mut flash, mut color) in &mut flashes {
        if siege.health < flash.last_health {
            flash.strength = 0.35;
        }
        flash.last_health = siege.health;
        flash.strength = (flash.strength - time.delta_secs()).max(0.0);
        let strength = if siege.lost { 0.45 } else { flash.strength };
        color.0 = Color::srgba(0.8, 0.05, 0.05, strength);
    }
    for (mut node, mut color) in &mut crosshairs {
        let size = 5.0 + 7.0 * arsenal.hit;
        node.width = Val::Px(size);
        node.height = Val::Px(size);
        color.0 = if arsenal.hit > 0.0 {
            Color::srgb(1.0, 0.35, 0.2)
        } else {
            Color::WHITE
        };
    }
}
