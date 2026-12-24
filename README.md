# Blender + Bevy playground

A series of small games whose levels are made entirely in Blender. Objects get
Bevy components through a form in Blender, and saving the `.blend` file
hot-reloads the running game.

Built on [Skein](https://bevyskein.dev), Bevy 0.20 and Avian physics.

**[Play in your browser](https://yksanjo.github.io/blender-bevy-playground/)**, on a phone or a computer.

| Frostline | Scrapyard Siege |
| --- | --- |
| ![First-person view of a snowy yard with enemies](docs/screenshots/frostline.png) | ![Top-down view of the scrapyard](docs/screenshots/siege.png) |
| **Canyon Run** | **Drifting Islands** |
| ![Hovercraft on a canyon track](docs/screenshots/race.png) | ![Ball next to the golden beacon](docs/screenshots/islands.png) |

The same levels are ordinary Blender files:

![The Drifting Islands level open in Blender](docs/screenshots/blender.png)

| Game             | Name      | Goal                                              | Controls                               |
| ---------------- | --------- | ------------------------------------------------- | -------------------------------------- |
| Drifting Islands | `islands` | Roll across islands, collect crystals             | WASD, Space jump, Q/E camera           |
| Scrapyard Siege  | `siege`   | Survive five waves of a top-down shooter          | WASD, mouse aim, click or Space fire   |
| Canyon Run       | `race`    | Three hovercraft laps against rivals              | W/S throttle, A/D steer, Space rescue  |
| Frostline        | `fps`     | First-person mission: clear three zones, get out  | WASD, mouse, click fire, F reload, 1-3 weapons, Shift, Space |

R restarts, Esc returns to the menu, F12 saves `screenshot.png`.

## Run it

You need [Rust](https://rustup.rs). The first build compiles Bevy, which takes a
while. Blender is only needed for editing levels.

```sh
cargo run             # menu
cargo run -- siege    # straight into one game
./edit.sh siege       # that game's level, in Blender
```

With both open, change something in Blender and press Cmd+S.

`edit.sh` needs Blender 5.2 or newer with the Skein extension (0.1.16 or newer)
[installed](https://bevyskein.dev/docs/installation). Opening a file from Blender's own menu works too, but saving won't
export the level.

## Edit components

Select an object and press N for the 3D view's sidebar, then open the *skein*
tab. The same form is at the bottom of the Object properties. Scene components
are in the Scene properties.

Any game can use these:

| Component  | What it does                                                         |
| ---------- | -------------------------------------------------------------------- |
| `Level`    | On the scene: title, and the height that counts as falling off       |
| `Solid`    | Collides, using the object's own mesh                                |
| `Patrol`   | Moves back and forth; add `Solid` for a platform                     |
| `Spin`     | Rotates                                                              |

Drifting Islands: `Player`, `Collectible`, `BouncePad`, `Goal`.

Scrapyard Siege:

| Component   | What it does                                                        |
| ----------- | ------------------------------------------------------------------- |
| `Gunner`    | The player                                                          |
| `Enemy`     | A template that spawners copy; hidden in the game                   |
| `Spawner`   | Sends `count` copies of the named enemy during one wave             |
| `Explosive` | Blows up when shot                                                  |
| `Supply`    | Repair or rapid-fire pickup                                         |

To add a wave, duplicate a spawner and raise its `wave`. To add an enemy type,
duplicate a template, rename it, and use that name in a spawner.

Canyon Run:

| Component    | What it does                                                       |
| ------------ | ------------------------------------------------------------------ |
| `Race`       | On the scene: number of laps                                       |
| `Craft`      | The player                                                         |
| `Rival`      | A computer racer; `lane` is its distance from the road's centre    |
| `Checkpoint` | Gates numbered from 0 (the start line) with no gaps                |
| `BoostPad`   | A burst of speed                                                   |

Frostline uses `Enemy`, `Spawner`, `Explosive` and `Supply` from Scrapyard Siege, plus:

| Component      | What it does                                                     |
| -------------- | ---------------------------------------------------------------- |
| `Gunner` + `FirstPerson` | The player                                             |
| `HeldWeapon`   | A weapon's stats, on the model shown in the player's hands       |
| `WeaponPickup` | Unlocks the weapon with the same `slot`                          |
| `Zone`         | Walking in starts the spawners whose `wave` is the zone's number |
| `Door`         | With `Solid`: opens once a zone is cleared                       |
| `Extraction`   | Ends the mission once every zone is cleared                      |

Vectors use Bevy's axes: Blender's (x, y, z) is Bevy's (x, z, -y).

## Sounds

The effects in `assets/sounds` are generated by `tools/make_sounds.py`. Replace
any `.ogg` file with your own to change it.

## Add a component

1. Add a struct to `src/components.rs`, copying the derives on the others.
2. Give it behaviour in that game's module, or `src/lib.rs` if games share it.
3. Restart `cargo run`.
4. In Blender, choose *Edit > Fetch a Remote Type Registry*.

## Add a game

Add it to the `Game` enum in `src/lib.rs`, give it a module and plugin like
`src/race.rs`, add its menu line, sky colour, camera and HUD in `src/main.rs`,
and save its level as `art/<name>.blend`.

## Tests

`cargo test` loads every exported level and has simple bots play the siege,
the race and the Frostline mission. It fails if a level can't be finished, or if the essential components
in a `.blend` file no longer match the code.

## Phones and browsers

`web/build.sh` builds a browser version into `dist/`, and `web/build.sh serve` also
serves it on port 8080, so a phone on the same Wi-Fi can open
`http://<this computer's address>:8080`. The script lists the tools it needs.

Touch controls appear at the first tap. The left thumb is a stick wherever it lands:

| Game | Right thumb |
| --- | --- |
| Drifting Islands | Drag to turn the camera, JUMP |
| Scrapyard Siege | Push towards a target to aim and fire |
| Canyon Run | Throttle is automatic; BRAKE, and RESET to return to the track |
| Frostline | Drag to look, FIRE (drag it to aim while firing), JUMP, LOAD, SWAP |

Add `?siege` (or `?islands`, `?race`, `?fps`) to the address to skip the menu.

## License

[MIT](LICENSE)
