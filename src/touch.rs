//! On-screen controls for phones and tablets. They appear at the first touch.
//!
//! The left thumb is a stick wherever it lands. The right thumb aims or looks
//! around, and there are buttons for everything else.

use bevy::{platform::collections::HashMap, prelude::*};
use blender_bevy_playground::{fps::Arsenal, *};

/// Finger travel, in logical pixels, for a full push of the stick.
const STICK_REACH: f32 = 55.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<TouchPad>()
        .add_systems(
            PreUpdate,
            read_touches
                .after(bevy::input::InputSystems)
                .before(crate::read_controls),
        )
        .add_systems(Update, (press_buttons, draw_pad));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Fire,
    Jump,
    Reload,
    NextWeapon,
    Brake,
    Rescue,
    Restart,
    Menu,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    Move,
    Look,
    Press(Action),
}

#[derive(Resource, Default)]
pub struct TouchPad {
    /// Whether this player is using touch at all.
    pub active: bool,
    pub stick: Vec2,
    /// Right thumb's offset from where it landed, for twin-stick aiming.
    pub aim: Vec2,
    /// Right thumb's movement this frame, for looking around.
    pub look: Vec2,
    /// Weapon slot to switch to while the button is held.
    pub slot: Option<u32>,
    just_pressed: Vec<Action>,
    fingers: HashMap<u64, Role>,
    /// Where each finger was last frame. `Touch::delta` can't be used for this: it
    /// keeps its old value while the finger rests, which would spin the view.
    last_seen: HashMap<u64, Vec2>,
    stick_center: Option<Vec2>,
}

impl TouchPad {
    pub fn held(&self, action: Action) -> bool {
        self.fingers
            .values()
            .any(|&role| role == Role::Press(action))
    }
}

struct PadButton {
    action: Action,
    label: &'static str,
    /// Distance from the right edge, and from the bottom (or top if negative).
    offset: Vec2,
    radius: f32,
}

impl PadButton {
    fn center(&self, window: Vec2) -> Vec2 {
        let y = if self.offset.y < 0.0 {
            -self.offset.y
        } else {
            window.y - self.offset.y
        };
        Vec2::new(window.x - self.offset.x, y)
    }
}

fn buttons(game: Game) -> Vec<PadButton> {
    let button = |action, label, x, y, radius| PadButton {
        action,
        label,
        offset: Vec2::new(x, y),
        radius,
    };
    let mut all = match game {
        Game::Menu => return Vec::new(),
        Game::Islands => vec![button(Action::Jump, "JUMP", 80.0, 80.0, 46.0)],
        // Aiming with the right thumb also fires.
        Game::Siege => vec![],
        // The throttle is automatic.
        Game::Race => vec![
            button(Action::Brake, "BRAKE", 80.0, 80.0, 46.0),
            button(Action::Rescue, "RESET", 180.0, 56.0, 30.0),
        ],
        Game::Fps => vec![
            button(Action::Fire, "FIRE", 90.0, 110.0, 46.0),
            button(Action::Jump, "JUMP", 190.0, 60.0, 32.0),
            button(Action::Reload, "LOAD", 62.0, 200.0, 28.0),
            button(Action::NextWeapon, "SWAP", 140.0, 200.0, 28.0),
        ],
    };
    all.push(button(Action::Menu, "MENU", 50.0, -44.0, 28.0));
    all.push(button(Action::Restart, "AGAIN", 122.0, -44.0, 28.0));
    all
}

fn read_touches(
    touches: Res<Touches>,
    windows: Query<&Window>,
    game: Res<State<Game>>,
    arsenal: Res<Arsenal>,
    mut pad: ResMut<TouchPad>,
) {
    let Some(window) = windows.iter().next().map(Window::size) else {
        return;
    };
    pad.just_pressed.clear();
    for touch in touches.iter_just_pressed() {
        pad.active = true;
        let at = touch.position();
        let button = buttons(*game.get())
            .into_iter()
            .find(|b| b.center(window).distance(at) < b.radius + 8.0);
        let role = match button {
            Some(button) => {
                pad.just_pressed.push(button.action);
                if button.action == Action::NextWeapon {
                    pad.slot = Some(arsenal.slot % 3 + 1);
                }
                Role::Press(button.action)
            }
            None if at.x < window.x * 0.45 => Role::Move,
            None => Role::Look,
        };
        pad.fingers.insert(touch.id(), role);
    }
    pad.fingers
        .retain(|&id, _| touches.get_pressed(id).is_some());
    pad.last_seen
        .retain(|&id, _| touches.get_pressed(id).is_some());

    (pad.stick, pad.aim, pad.look) = default();
    pad.stick_center = None;
    let fingers: Vec<_> = pad.fingers.iter().map(|(&id, &role)| (id, role)).collect();
    for (id, role) in fingers {
        let Some(touch) = touches.get_pressed(id) else {
            continue;
        };
        let before = pad.last_seen.insert(id, touch.position());
        let moved = touch.position() - before.unwrap_or(touch.start_position());
        let push = (touch.distance() / STICK_REACH).clamp_length_max(1.0) * Vec2::new(1.0, -1.0);
        match role {
            Role::Move => {
                pad.stick = push;
                pad.stick_center = Some(touch.start_position());
            }
            Role::Look => {
                pad.aim = push;
                pad.look += moved;
            }
            // Dragging the fire button aims too, so one thumb can do both.
            Role::Press(Action::Fire) => pad.look += moved,
            Role::Press(_) => {}
        }
    }
    if !pad.held(Action::NextWeapon) {
        pad.slot = None;
    }
}

fn press_buttons(mut commands: Commands, pad: Res<TouchPad>, mut next: ResMut<NextState<Game>>) {
    if pad.just_pressed.contains(&Action::Menu) {
        next.set(Game::Menu);
    } else if pad.just_pressed.contains(&Action::Restart) {
        commands.run_system_cached(restart_level);
    }
}

#[derive(Component)]
struct PadUi;

#[derive(Component)]
struct ButtonUi(Action);

#[derive(Component)]
struct StickUi {
    knob: bool,
}

fn draw_pad(
    mut commands: Commands,
    pad: Res<TouchPad>,
    game: Res<State<Game>>,
    mut drawn: Local<Option<Game>>,
    old: Query<Entity, With<PadUi>>,
    mut button_nodes: Query<(&ButtonUi, &mut BackgroundColor)>,
    mut sticks: Query<(&StickUi, &mut Node, &mut Visibility)>,
) {
    let wanted = pad.active.then_some(*game.get());
    if *drawn != wanted {
        *drawn = wanted;
        for entity in &old {
            commands.entity(entity).despawn();
        }
        if let Some(game) = wanted {
            spawn_pad(&mut commands, game);
        }
        return;
    }
    for (button, mut color) in &mut button_nodes {
        let glow = if pad.held(button.0) { 0.45 } else { 0.18 };
        color.set_if_neq(BackgroundColor(Color::srgba(1.0, 1.0, 1.0, glow)));
    }
    for (stick, mut node, mut visibility) in &mut sticks {
        let Some(center) = pad.stick_center else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let (radius, center) = if stick.knob {
            let push = pad.stick * Vec2::new(1.0, -1.0) * STICK_REACH;
            (26.0, center + push)
        } else {
            (STICK_REACH, center)
        };
        node.left = Val::Px(center.x - radius);
        node.top = Val::Px(center.y - radius);
    }
}

fn circle(radius: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Px(radius * 2.0),
        height: Val::Px(radius * 2.0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border_radius: BorderRadius::MAX,
        ..default()
    }
}

fn spawn_pad(commands: &mut Commands, game: Game) {
    for button in buttons(game) {
        let mut node = circle(button.radius);
        node.right = Val::Px(button.offset.x - button.radius);
        if button.offset.y < 0.0 {
            node.top = Val::Px(-button.offset.y - button.radius);
        } else {
            node.bottom = Val::Px(button.offset.y - button.radius);
        }
        commands.spawn((
            PadUi,
            ButtonUi(button.action),
            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.18)),
            node,
            children![(Text::new(button.label), TextFont::from_font_size(13.0))],
        ));
    }
    if game != Game::Menu {
        for (knob, radius, glow) in [(false, STICK_REACH, 0.12), (true, 26.0, 0.35)] {
            commands.spawn((
                PadUi,
                StickUi { knob },
                Visibility::Hidden,
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, glow)),
                circle(radius),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::{
        input::{
            InputPlugin,
            touch::{TouchInput, TouchPhase},
        },
        state::app::StatesPlugin,
    };

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, StatesPlugin))
            .insert_state(Game::Fps)
            .init_resource::<TouchPad>()
            .init_resource::<Arsenal>()
            .add_systems(PreUpdate, read_touches.after(bevy::input::InputSystems));
        app.world_mut().spawn(Window::default());
        app
    }

    fn finger(app: &mut App, id: u64, phase: TouchPhase, x: f32, y: f32) {
        app.world_mut().write_message(TouchInput {
            phase,
            position: Vec2::new(x, y),
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
    }

    #[test]
    fn view_stops_turning_when_the_thumb_rests() {
        let mut app = app();
        finger(&mut app, 1, TouchPhase::Started, 700.0, 200.0);
        app.update();
        finger(&mut app, 1, TouchPhase::Moved, 740.0, 190.0);
        app.update();
        let look = |app: &App| app.world().resource::<TouchPad>().look;
        assert_eq!(look(&app), Vec2::new(40.0, -10.0));
        app.update();
        assert_eq!(look(&app), Vec2::ZERO);
    }

    #[test]
    fn walking_and_firing_work_together() {
        let mut app = app();
        let window = Window::default().size();
        let fire = window - Vec2::new(90.0, 110.0);
        finger(&mut app, 1, TouchPhase::Started, 150.0, 400.0);
        finger(&mut app, 2, TouchPhase::Started, fire.x, fire.y);
        app.update();
        finger(&mut app, 1, TouchPhase::Moved, 150.0, 300.0);
        app.update();
        let pad = app.world().resource::<TouchPad>();
        assert_eq!(pad.stick, Vec2::Y);
        assert!(pad.held(Action::Fire));
        finger(&mut app, 2, TouchPhase::Ended, fire.x, fire.y);
        app.update();
        let pad = app.world().resource::<TouchPad>();
        assert_eq!(pad.stick, Vec2::Y);
        assert!(!pad.held(Action::Fire));
    }
}
