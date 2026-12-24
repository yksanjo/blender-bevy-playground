//! Loads the levels Blender exported and has simple bots play them.
//! Fails if a component was renamed in Rust but not in the .blend file.

use std::time::{Duration, Instant};

use avian3d::prelude::*;
use bevy::{
    log::LogPlugin,
    prelude::*,
    render::{RenderPlugin, settings::WgpuSettings},
    time::TimeUpdateStrategy,
    window::ExitCondition,
    winit::WinitPlugin,
};
use bevy_skein::SkeinPlugin;
use blender_bevy_playground::*;

fn load(game: Game) -> App {
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins
            .build()
            .disable::<WinitPlugin>()
            .disable::<LogPlugin>()
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                render_creation: WgpuSettings {
                    backends: None,
                    ..default()
                }
                .into(),
                ..default()
            }),
        SkeinPlugin { handle_brp: false },
        GamePlugin,
    ))
    .insert_state(game);
    // Simulated time, so tests run faster than real time and don't depend on load.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    app.finish();
    app.cleanup();
    app
}

fn run_until(app: &mut App, what: &str, mut done: impl FnMut(&mut World) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(app.world_mut()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn count<C: Component>(world: &mut World) -> usize {
    world.query::<&C>().iter(world).count()
}

/// Every Solid must end up with a real collider on its mesh.
fn wait_for_colliders(app: &mut App) {
    run_until(app, "colliders to be built", |w| {
        count::<Player>(w) > 0 && count::<Collider>(w) > count::<Solid>(w)
    });
}

fn simulate(app: &mut App, seconds: f32) {
    for _ in 0..(seconds / 0.016) as u32 {
        app.update();
    }
}

#[test]
fn islands_level_is_playable() {
    let mut app = load(Game::Islands);
    run_until(&mut app, "the player to spawn", |w| count::<Player>(w) > 0);

    let world = app.world_mut();
    assert_eq!(count::<Player>(world), 1);
    assert_eq!(
        count::<Level>(world),
        1,
        "the scene needs a Level component"
    );
    let available: u32 = world
        .query::<&Collectible>()
        .iter(world)
        .map(|c| c.points)
        .sum();
    let goal = world
        .query::<&Goal>()
        .single(world)
        .expect("exactly one Goal")
        .clone();
    assert!(
        available >= goal.required_points,
        "goal needs {} points but the level only has {available}",
        goal.required_points
    );

    // The ball should land on something instead of falling out of the world.
    wait_for_colliders(&mut app);
    simulate(&mut app, 2.0);
    let world = app.world_mut();
    let (velocity, transform) = world
        .query_filtered::<(&LinearVelocity, &Transform), With<Player>>()
        .single(world)
        .unwrap();
    assert!(
        velocity.y.abs() < 0.5,
        "player is still falling at {}",
        transform.translation
    );
}

#[test]
fn moving_platform_carries_the_player() {
    let mut app = load(Game::Islands);
    wait_for_colliders(&mut app);
    simulate(&mut app, 0.5);

    let world = app.world_mut();
    let (platform, seconds) = world
        .query_filtered::<(&Transform, &Patrol), With<Solid>>()
        .iter(world)
        .map(|(transform, patrol)| (transform.translation, patrol.seconds))
        .next()
        .expect("the level has a moving platform");
    let mut players = world.query_filtered::<(&mut Transform, &mut LinearVelocity), With<Player>>();
    let (mut transform, mut velocity) = players.single_mut(world).unwrap();
    transform.translation = platform + Vec3::Y * 0.7;
    velocity.0 = Vec3::ZERO;

    simulate(&mut app, seconds);

    let world = app.world_mut();
    let platform = world
        .query_filtered::<&Transform, (With<Patrol>, With<Solid>)>()
        .iter(world)
        .next()
        .unwrap()
        .translation;
    let player = world
        .query_filtered::<&Transform, With<Player>>()
        .single(world)
        .unwrap()
        .translation;
    let offset = player - platform;
    println!("offset after one trip: {offset}");
    assert!(
        offset.length() < 1.2,
        "player slid off the platform by {offset}"
    );
}
fn flat_distance(a: Vec3, b: Vec3) -> f32 {
    a.xz().distance(b.xz())
}

/// Runs a siege for up to `seconds`, optionally with a bot that shoots back.
fn play_siege(fight: bool, seconds: f32) -> siege::Siege {
    let mut app = load(Game::Siege);
    run_until(&mut app, "the gunner to spawn", |w| count::<Gunner>(w) > 0);
    let mut last_wave = 0;
    for tick in 0..(seconds / 0.016) as u32 {
        app.update();
        let world = app.world_mut();
        let state = world.resource::<siege::Siege>().clone();
        if state.wave != last_wave {
            last_wave = state.wave;
            println!("{:5.1}s {state:?}", tick as f32 * 0.016);
        }
        if state.over() {
            println!("{:5.1}s {state:?}", tick as f32 * 0.016);
            return state;
        }
        if !fight {
            continue;
        }
        let here = world
            .query_filtered::<&Transform, With<Gunner>>()
            .single(world)
            .unwrap()
            .translation;
        let nearest = world
            .query_filtered::<&Transform, With<siege::Alive>>()
            .iter(world)
            .map(|t| t.translation)
            .min_by(|a, b| flat_distance(*a, here).total_cmp(&flat_distance(*b, here)));
        // Circle the middle of the yard, backing away from whatever is closest.
        let around = Vec3::new(-here.z, 0.0, here.x).normalize_or(Vec3::X);
        let mut direction = around + -here * Vec3::new(0.12, 0.0, 0.12);
        if let Some(enemy) = nearest
            && flat_distance(enemy, here) < 7.0
        {
            direction += (here - enemy).normalize_or_zero() * 2.0;
        }
        let mut controls = world.resource_mut::<Controls>();
        controls.direction = direction.normalize_or_zero();
        controls.aim = nearest;
        controls.fire = nearest.is_some();
    }
    panic!("siege was still going after {seconds}s");
}

#[test]
fn siege_can_be_won() {
    let end = play_siege(true, 400.0);
    assert!(end.won, "the bot lost in wave {}", end.wave);
    assert!(end.score > 0);
}

#[test]
fn siege_is_lost_by_standing_still() {
    assert!(play_siege(false, 200.0).lost);
}

#[test]
fn race_can_be_finished() {
    let mut app = load(Game::Race);
    run_until(&mut app, "the craft to spawn", |w| count::<Craft>(w) > 0);
    let mut seen = (0, 0);
    for _ in 0..(240.0 / 0.016) as u32 {
        app.update();
        let world = app.world_mut();
        let status = world.resource::<race::RaceStatus>().clone();
        if status.finished {
            println!("{status:?}");
            assert_eq!(status.lap, status.laps);
            assert!(status.racers > 1);
            return;
        }
        if (status.lap, status.next) != seen {
            seen = (status.lap, status.next);
            println!("{status:?}");
        }
        let target = world
            .query::<(&Checkpoint, &GlobalTransform)>()
            .iter(world)
            .find(|(gate, _)| gate.order == status.next)
            .map(|(_, position)| position.translation())
            .expect("checkpoints are numbered without gaps");
        let (transform, state) = world
            .query::<(&Transform, &race::CraftState)>()
            .single(world)
            .unwrap();
        let local = Quat::from_rotation_y(-state.yaw) * (target - transform.translation);
        let angle = local.x.atan2(-local.z);
        let mut controls = world.resource_mut::<Controls>();
        controls.stick = Vec2::new(
            (angle * 3.0).clamp(-1.0, 1.0),
            if angle.abs() > 0.7 { 0.3 } else { 1.0 },
        );
    }
    panic!(
        "race not finished: {:?}",
        app.world().resource::<race::RaceStatus>()
    );
}

/// Plays Frostline: fight whatever is in sight, otherwise head for the next objective.
#[test]
fn mission_can_be_completed() {
    let mut app = load(Game::Fps);
    run_until(&mut app, "the soldier to spawn", |w| {
        count::<FirstPerson>(w) > 0
    });
    let mut stuck = 0.0;
    let mut last = (u32::MAX, u32::MAX);
    for tick in 0..(300.0 / 0.016) as u32 {
        app.update();
        let seconds = tick as f32 * 0.016;
        let world = app.world_mut();
        let state = world.resource::<siege::Siege>().clone();
        let (here, speed) = world
            .query_filtered::<(&Transform, &LinearVelocity), With<FirstPerson>>()
            .single(world)
            .map(|(t, v)| (t.translation, v.xz().length()))
            .unwrap();
        if (state.wave, state.cleared) != last {
            last = (state.wave, state.cleared);
            println!("{seconds:5.1}s at {here:.1} {state:?}");
        }
        if state.over() {
            println!("{seconds:5.1}s at {here:.1} {state:?}");
            assert!(state.won, "the bot died in zone {}", state.wave);
            return;
        }

        let enemy = world
            .query_filtered::<&Transform, With<siege::Alive>>()
            .iter(world)
            .map(|t| t.translation)
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        // Zone 1, its door, zone 2, its door... and finally the extraction point.
        let door = world
            .query::<(&Door, &GlobalTransform)>()
            .iter(world)
            .find(|(door, _)| door.opens_after_zone == state.cleared)
            .map(|(_, t)| t.translation());
        let zone = world
            .query::<(&Zone, &GlobalTransform)>()
            .iter(world)
            .find(|(zone, _)| zone.number == state.wave + 1)
            .map(|(_, t)| t.translation());
        let exit = world
            .query_filtered::<&GlobalTransform, With<Extraction>>()
            .single(world)
            .unwrap()
            .translation();
        // Bevy's -Z is forward through the station.
        let goal = door
            .filter(|door| here.z > door.z + 0.5)
            .or(zone)
            .unwrap_or(exit);

        let eyes = here + Vec3::Y * 0.9;
        let target = enemy.unwrap_or(goal + Vec3::Y * 1.6);
        let aim = target - eyes;
        let yaw = (-aim.x).atan2(-aim.z);
        let pitch = aim.y.atan2(aim.xz().length());
        let side = if (seconds / 2.0) as u32 % 2 == 0 {
            1.0
        } else {
            -1.0
        };
        let mut stick = match enemy {
            Some(enemy) if enemy.distance(here) < 6.0 => Vec2::new(side, -1.0),
            Some(enemy) if enemy.distance(here) > 14.0 => Vec2::new(side * 0.3, 1.0),
            Some(_) => Vec2::new(side, 0.0),
            None => Vec2::Y,
        };
        // Sidestep whatever it has walked into.
        stuck = if speed < 0.8 {
            stuck + 0.016
        } else {
            stuck - 0.008
        };
        stuck = f32::clamp(stuck, 0.0, 1.0);
        if stuck > 0.3 {
            stick.x = side;
        }
        // When hurt, back off to the nearest repair kit while still shooting.
        let kit = world
            .query::<(&Supply, &GlobalTransform, &Visibility)>()
            .iter(world)
            .filter(|(supply, _, shown)| {
                supply.kind == SupplyKind::Repair && **shown != Visibility::Hidden
            })
            .map(|(_, t, _)| t.translation())
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)));
        if let Some(kit) = kit
            && state.health < 60.0
            && kit.distance(here) < 30.0
        {
            let way = Quat::from_rotation_y(-yaw) * (kit - here);
            stick = Vec2::new(way.x, -way.z).normalize_or_zero();
            if stuck > 0.3 {
                stick += stick.perp() * side * 1.5;
            }
        }
        let mut look = world.query::<&mut fps::Look>().single_mut(world).unwrap();
        (look.yaw, look.pitch) = (yaw, pitch);
        let mut controls = world.resource_mut::<Controls>();
        controls.stick = stick;
        // A new weapon for each zone, with separate trigger pulls for the semi-automatics.
        controls.slot = Some(state.wave.max(1));
        controls.fire = enemy.is_some() && tick % 4 < 2;
    }
    panic!(
        "mission unfinished: {:?}",
        app.world().resource::<siege::Siege>()
    );
}
