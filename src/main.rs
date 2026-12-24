mod first_person;
mod touch;

use bevy::{
    asset::AssetMetaCheck,
    input::common_conditions::input_just_pressed,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use bevy_skein::SkeinPlugin;
use blender_bevy_playground::{fps::Arsenal, islands::Progress, race::*, siege::Siege, *};
use touch::{Action, TouchPad};

const MENU: [(&str, &str); 4] = [
    ("Drifting Islands", "Roll, bounce and collect crystals"),
    ("Scrapyard Siege", "Survive the waves"),
    ("Canyon Run", "Race the canyon"),
    ("Frostline", "First-person mission"),
];

/// `cargo run -- siege`, or `?siege` at the end of the web address, skips the menu.
fn starting_game() -> Game {
    #[cfg(target_family = "wasm")]
    let wanted = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .map(|query| query.trim_start_matches('?').to_string());
    #[cfg(not(target_family = "wasm"))]
    let wanted = std::env::args().nth(1);
    Game::ALL
        .into_iter()
        .find(|game| wanted.as_deref() == Some(game.name()))
        .unwrap_or_default()
}

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins
                .set(AssetPlugin {
                    // There are no .meta files; don't ask the web server for them.
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Blender + Bevy playground".into(),
                        canvas: Some("#game".into()),
                        fit_canvas_to_parent: true,
                        ..default()
                    }),
                    ..default()
                }),
            // Reads components out of the glTF, and (in dev builds) serves the
            // component list to Blender on localhost:15702.
            SkeinPlugin::default(),
            GamePlugin,
            first_person::plugin,
            touch::plugin,
        ))
        .insert_state(starting_game())
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.8, 0.88, 1.0),
            brightness: 500.0,
            ..default()
        })
        .add_systems(Startup, spawn_camera_and_hud)
        .add_systems(OnEnter(Game::Menu), (paint_sky, spawn_menu))
        .add_systems(OnEnter(Game::Islands), paint_sky)
        .add_systems(OnEnter(Game::Siege), paint_sky)
        .add_systems(OnEnter(Game::Race), paint_sky)
        .add_systems(OnEnter(Game::Fps), paint_sky)
        .add_observer(play_sound)
        .add_systems(PreUpdate, read_controls.after(bevy::input::InputSystems))
        .add_systems(Update, (follow_player, update_hud, shortcuts))
        .add_systems(
            Update,
            restart_level
                .run_if(not(in_state(Game::Menu)))
                .run_if(input_just_pressed(KeyCode::KeyR)),
        )
        .run();
}

#[derive(Component, Default)]
pub struct FollowCamera {
    /// Turned with Q/E in Drifting Islands.
    yaw: f32,
}

#[derive(Component)]
struct Hud;

fn paint_sky(mut commands: Commands, game: Res<State<Game>>) {
    commands.insert_resource(ClearColor(match game.get() {
        Game::Menu => Color::srgb(0.10, 0.12, 0.18),
        Game::Islands => Color::srgb(0.55, 0.75, 0.88),
        Game::Siege => Color::srgb(0.13, 0.12, 0.17),
        Game::Race => Color::srgb(0.96, 0.74, 0.55),
        Game::Fps => Color::srgb(0.16, 0.22, 0.32),
    }));
}

fn spawn_camera_and_hud(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        FollowCamera::default(),
        Transform::from_xyz(0.0, 8.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Hud,
        Text::default(),
        TextFont::from_font_size(18.0),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(16.0),
            left: Val::Px(20.0),
            ..default()
        },
    ));
}

pub fn read_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform, &FollowCamera)>,
    gunners: Query<&Transform, With<Gunner>>,
    game: Res<State<Game>>,
    pad: Res<TouchPad>,
    mut controls: ResMut<Controls>,
) {
    let axis = |plus: [KeyCode; 2], minus: [KeyCode; 2]| {
        keys.any_pressed(plus) as i8 as f32 - keys.any_pressed(minus) as i8 as f32
    };
    controls.stick = Vec2::new(
        axis(
            [KeyCode::KeyD, KeyCode::ArrowRight],
            [KeyCode::KeyA, KeyCode::ArrowLeft],
        ),
        axis(
            [KeyCode::KeyW, KeyCode::ArrowUp],
            [KeyCode::KeyS, KeyCode::ArrowDown],
        ),
    );
    controls.jump = keys.pressed(KeyCode::Space);
    // In Frostline, Space is needed for jumping.
    controls.fire = mouse.pressed(MouseButton::Left)
        || (keys.pressed(KeyCode::Space) && *game.get() == Game::Siege);
    controls.sprint = keys.pressed(KeyCode::ShiftLeft);
    controls.reload = keys.pressed(KeyCode::KeyF);
    controls.slot = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3]
        .into_iter()
        .zip(1..)
        .find_map(|(key, slot)| keys.pressed(key).then_some(slot));
    if pad.active {
        controls.stick = pad.stick;
        controls.jump = pad.held(Action::Jump) || pad.held(Action::Rescue);
        controls.reload = pad.held(Action::Reload);
        controls.slot = pad.slot;
        // Full tilt means run.
        controls.sprint = pad.stick.length() > 0.95;
        controls.fire = match game.get() {
            Game::Siege => pad.aim.length() > 0.3,
            _ => pad.held(Action::Fire),
        };
        if *game.get() == Game::Race {
            controls.stick.y = if pad.held(Action::Brake) { -1.0 } else { 1.0 };
        }
    }

    let Ok((camera, position, follow)) = cameras.single() else {
        return;
    };
    let yaw = if *game.get() == Game::Islands {
        follow.yaw
    } else {
        0.0
    };
    let stick = controls.stick.clamp_length_max(1.0);
    controls.direction = Quat::from_rotation_y(yaw) * Vec3::new(stick.x, 0.0, -stick.y);

    if pad.active {
        // Point the way the right thumb is pushed, or else the way we're walking.
        let push = if controls.fire { pad.aim } else { stick };
        let from = gunners.iter().next().map(|gunner| gunner.translation);
        controls.aim = from.map(|from| from + Vec3::new(push.x, 0.0, -push.y) * 10.0);
        return;
    }
    // Where the mouse ray crosses the gunner's height.
    let height = gunners.iter().next().map_or(0.0, |g| g.translation.y);
    controls.aim = windows
        .iter()
        .next()
        .and_then(|window| window.cursor_position())
        .and_then(|cursor| camera.viewport_to_world(position, cursor).ok())
        .map(|ray| ray.origin + ray.direction * ((height - ray.origin.y) / ray.direction.y));
}

fn follow_player(
    time: Res<Time>,
    pad: Res<TouchPad>,
    keys: Res<ButtonInput<KeyCode>>,
    balls: Query<&Transform, (With<Player>, Without<FollowCamera>)>,
    gunners: Query<&Transform, (With<Gunner>, Without<FirstPerson>, Without<FollowCamera>)>,
    crafts: Query<(&Transform, &CraftState), Without<FollowCamera>>,
    mut cameras: Query<(&mut FollowCamera, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (mut camera, mut transform) in &mut cameras {
        let turn = keys.pressed(KeyCode::KeyE) as i8 - keys.pressed(KeyCode::KeyQ) as i8;
        camera.yaw += turn as f32 * 2.0 * dt - pad.look.x * 0.006;

        // Offset from the target, a point to look at relative to it, and stiffness.
        let (target, offset, look, stiffness) = if let Some(ball) = balls.iter().next() {
            let offset = Quat::from_rotation_y(camera.yaw) * Vec3::new(0.0, 7.0, 11.0);
            (ball.translation, offset, Vec3::Y, 6.0)
        } else if let Some(gunner) = gunners.iter().next() {
            (
                gunner.translation,
                Vec3::new(0.0, 17.0, 9.0),
                Vec3::ZERO,
                6.0,
            )
        } else if let Some((craft, state)) = crafts.iter().next() {
            let heading = Quat::from_rotation_y(state.yaw);
            let look = heading * Vec3::new(0.0, 1.0, -6.0);
            (
                craft.translation,
                heading * Vec3::new(0.0, 3.6, 8.0),
                look,
                9.0,
            )
        } else {
            continue;
        };
        let blend = 1.0 - (-stiffness * dt).exp();
        transform.translation = transform.translation.lerp(target + offset, blend);
        let focus = transform.translation - offset + look;
        transform.look_at(focus, Vec3::Y);
    }
}

fn update_hud(
    pad: Res<TouchPad>,
    game: Res<State<Game>>,
    progress: Res<Progress>,
    siege: Res<Siege>,
    race: Res<RaceStatus>,
    arsenal: Res<Arsenal>,
    levels: Query<&Level>,
    goals: Query<&Goal>,
    mut huds: Query<&mut Text, With<Hud>>,
) {
    let title = levels.iter().next().map_or("Loading...", |l| &l.title);
    let (status, help) = match game.get() {
        Game::Menu => (String::new(), ""),
        Game::Islands => {
            let required = goals.iter().next().map_or(0, |g| g.required_points);
            let status = if progress.finished {
                "Level complete! Press R to play again".into()
            } else if progress.points >= required {
                format!("{} crystals - the beacon is open!", progress.points)
            } else {
                format!("{} / {required} crystals", progress.points)
            };
            (status, "WASD roll | Space jump | Q/E camera")
        }
        Game::Siege => {
            let headline = if siege.won {
                "The yard is safe! Press R to play again".into()
            } else if siege.lost {
                format!("Overrun in wave {}. Press R to try again", siege.wave)
            } else if siege.enemies_left == 0 {
                format!("Next wave in {:.0}", siege.next_wave_in.ceil())
            } else {
                format!(
                    "Wave {} / {}   {} left",
                    siege.wave, siege.waves, siege.enemies_left
                )
            };
            let bar = "|".repeat((siege.health / 4.0).ceil() as usize);
            let rapid = if siege.rapid_fire > 0.0 {
                format!("   RAPID FIRE {:.0}", siege.rapid_fire.ceil())
            } else {
                String::new()
            };
            let status = format!(
                "{headline}\nHealth {:>3.0} {bar}\nScore {}{rapid}",
                siege.health, siege.score
            );
            (status, "WASD move | Mouse aim | Click or Space fire")
        }
        Game::Fps => {
            let headline = if siege.won {
                "Mission complete! Press R to play again".into()
            } else if siege.lost {
                "You froze out there. Press R to try again".into()
            } else if siege.enemies_left > 0 {
                format!(
                    "Zone {} / {}   {} hostiles",
                    siege.wave, siege.waves, siege.enemies_left
                )
            } else if siege.wave > 0 && siege.cleared >= siege.waves {
                "All clear - get to the extraction point".into()
            } else {
                "Move forward".into()
            };
            let ammo = if arsenal.reloading > 0.0 {
                "reloading".into()
            } else {
                format!("{} / {}", arsenal.rounds, arsenal.magazine)
            };
            let status = format!("{headline}\nHealth {:.0}   Ammo {ammo}", siege.health);
            (
                status,
                "WASD move | Mouse look | Click fire | F reload | 1-3 weapons | Shift sprint | Space jump",
            )
        }
        Game::Race => {
            let status = if race.finished {
                format!(
                    "Finished {} of {} in {:.1}s! Press R to race again",
                    race.place, race.racers, race.clock
                )
            } else if race.clock < 0.0 {
                format!("Starting in {:.0}", (-race.clock).ceil())
            } else {
                format!(
                    "Lap {} / {}   Place {} / {}\n{:.1}s   {:.0} km/h",
                    race.lap + 1,
                    race.laps,
                    race.place,
                    race.racers,
                    race.clock,
                    race.speed * 6.0
                )
            };
            (status, "W/S throttle | A/D steer | Space back to track")
        }
    };
    let text = if *game.get() == Game::Menu {
        String::new()
    } else if pad.active {
        format!("{title}\n{status}").replace("Press R", "Tap AGAIN")
    } else {
        format!("{title}\n{status}\n{help} | R restart | Esc menu")
    };
    for mut hud in &mut huds {
        if hud.0 != text {
            hud.0.clone_from(&text);
        }
    }
}

fn spawn_menu(mut commands: Commands) {
    commands
        .spawn((
            DespawnOnExit(Game::Menu),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                // Two columns on a wide screen, one on a narrow one.
                flex_wrap: FlexWrap::Wrap,
                align_content: AlignContent::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                column_gap: Val::Px(12.0),
                ..default()
            },
        ))
        .with_children(|menu| {
            menu.spawn((
                Text::new("Blender + Bevy playground"),
                TextFont::from_font_size(24.0),
                TextLayout::justify(Justify::Center),
                Node {
                    width: Val::Percent(100.0),
                    ..default()
                },
            ));
            for ((title, about), game) in MENU.into_iter().zip(Game::ALL) {
                menu.spawn((
                    BackgroundColor(MENU_COLOR),
                    Node {
                        width: Val::Px(360.0),
                        max_width: Val::Percent(90.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(9.0)),
                        border_radius: BorderRadius::all(Val::Px(10.0)),
                        ..default()
                    },
                ))
                .observe(
                    move |_: On<PointerClick>, mut next: ResMut<NextState<Game>>| next.set(game),
                )
                .observe(
                    |event: On<PointerEnter>, mut colors: Query<&mut BackgroundColor>| {
                        if let Ok(mut color) = colors.get_mut(event.entity) {
                            color.0 = Color::srgb(0.25, 0.32, 0.47);
                        }
                    },
                )
                .observe(
                    |event: On<PointerLeave>, mut colors: Query<&mut BackgroundColor>| {
                        if let Ok(mut color) = colors.get_mut(event.entity) {
                            color.0 = MENU_COLOR;
                        }
                    },
                )
                .with_children(|choice| {
                    choice.spawn((Text::new(title), TextFont::from_font_size(18.0)));
                    choice.spawn((
                        Text::new(about),
                        TextFont::from_font_size(13.0),
                        TextColor(Color::srgb(0.65, 0.72, 0.82)),
                    ));
                });
            }
        });
}

const MENU_COLOR: Color = Color::srgb(0.17, 0.21, 0.31);

fn shortcuts(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    game: Res<State<Game>>,
    mut next: ResMut<NextState<Game>>,
) {
    if *game.get() == Game::Menu {
        for (key, game) in [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
        ]
        .into_iter()
        .zip(Game::ALL)
        {
            if keys.just_pressed(key) {
                next.set(game);
            }
        }
    } else if keys.just_pressed(KeyCode::Escape) {
        next.set(Game::Menu);
    }
    if keys.just_pressed(KeyCode::F12) {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk("screenshot.png"));
    }
}

fn play_sound(
    sound: On<Sfx>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    game: Res<State<Game>>,
) {
    if *game.get() == Game::Menu {
        return;
    }
    let (file, volume) = match sound.event() {
        Sfx::Shot => ("shot", 0.35),
        Sfx::HeavyShot => ("heavy_shot", 0.6),
        Sfx::EnemyShot => ("enemy_shot", 0.3),
        Sfx::Reload => ("reload", 0.5),
        Sfx::Explosion => ("explosion", 0.8),
        Sfx::EnemyDown => ("enemy_down", 0.5),
        Sfx::Hurt => ("hurt", 0.5),
        Sfx::Pickup => ("pickup", 0.5),
        Sfx::Door => ("door", 0.6),
        Sfx::Win => ("win", 0.6),
        Sfx::Lose => ("lose", 0.6),
    };
    commands.spawn((
        AudioPlayer::new(assets.load(format!("sounds/{file}.ogg"))),
        PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(volume)),
    ));
}
