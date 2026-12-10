//! Menus, settings and the in-game HUD, built with Bevy UI.

use crate::audio::{PlaySfx, Sfx};
use crate::game::{hex, Game, LoadLevel};
use crate::settings::*;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use zemmings_core::*;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_ui.after(crate::game::setup_scene))
            .add_systems(
                Update,
                (
                    scale_ui,
                    button_actions,
                    rebuild_ui,
                    update_hud,
                    button_hover,
                )
                    .chain(),
            );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Worlds,
    Levels,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Pause,
    Settings,
    Results,
    Help,
}

#[derive(Resource)]
pub struct UiState {
    pub screen: Screen,
    pub overlay: Overlay,
    pub dirty: bool,
    pub world: usize,
    pub nuke_armed: f32,
    pub notice: String,
    pub processor_at_start: usize,
}

#[derive(Resource)]
pub struct UiFont(pub Handle<Font>);

#[derive(Component)]
struct UiRoot;

#[derive(Component)]
struct ViewImage;

#[derive(Component, Clone, Copy, PartialEq)]
enum Hud {
    Title,
    Stats,
    Rate,
    Count(usize),
    SkillBtn(usize),
    PauseLbl,
    FastLbl,
    NukeLbl,
    Fps,
    Hint,
    Info,
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Action {
    Play,
    OpenSettings,
    OpenHelp,
    Quit,
    ToTitle,
    ToWorlds,
    World(usize),
    Level(usize, usize),
    Skill(usize),
    RateDown,
    RateUp,
    Pause,
    Fast,
    Nuke,
    Restart,
    Menu,
    Resume,
    Next,
    CloseOverlay,
    Set(Key, i32),
    RestartApp,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Display,
    Resolution,
    Processor,
    Preset,
    Shadows,
    Msaa,
    Bloom,
    Detail,
    Particles,
    Vsync,
    Fps,
    Volume,
    Unlock,
}

const PANEL: Color = Color::srgba(0.08, 0.07, 0.16, 0.86);
const BTN: Color = Color::srgba(1.0, 1.0, 1.0, 0.94);
const BTN_HOVER: Color = Color::srgb(1.0, 0.93, 0.62);
const INK: Color = Color::srgb(0.12, 0.09, 0.22);
const LIGHT: Color = Color::srgb(0.98, 0.97, 1.0);

pub fn skill_color(i: usize) -> Color {
    hex([
        "3b7bff", "3fbf5f", "ff4b4b", "ff8a00", "e0a800", "a46bff", "a0703f", "17b3b3",
    ][i])
}

fn setup_ui(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    view: Res<crate::game::RenderView>,
    settings: Res<Settings>,
) {
    let font =
        Font::try_from_bytes(include_bytes!("../assets/fonts/Fredoka-SemiBold.ttf").to_vec())
            .expect("font");
    commands.insert_resource(UiFont(fonts.add(font)));
    commands.spawn((
        ViewImage,
        ImageNode::new(view.image.clone()),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        GlobalZIndex(-10),
    ));
    commands.insert_resource(UiState {
        screen: Screen::Title,
        overlay: Overlay::None,
        dirty: true,
        world: 0,
        nuke_armed: 0.0,
        notice: String::new(),
        processor_at_start: settings.processor,
    });
}

/// Shrinks the whole interface on small screens such as phones.
fn scale_ui(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
) {
    let Ok(w) = windows.single() else { return };
    // Works for phones, tablets and foldables in any posture: fit the tighter side.
    let s = (w.width() / 1180.0).min(w.height() / 760.0).clamp(0.4, 1.0);
    if (scale.0 - s).abs() > 0.01 {
        scale.0 = s;
    }
}

const WEB: bool = cfg!(target_arch = "wasm32");

// ---------- helpers ----------

struct B<'a> {
    font: &'a Handle<Font>,
}

impl B<'_> {
    fn text(&self, s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(s),
            TextFont {
                font: self.font.clone(),
                font_size: size,
                ..default()
            },
            TextColor(color),
        )
    }
}

fn button(
    p: &mut ChildSpawnerCommands,
    b: &B,
    label: &str,
    action: Action,
    width: f32,
    primary: bool,
) {
    let bg = if primary { hex("ff6fa8") } else { BTN };
    let fg = if primary { Color::WHITE } else { INK };
    p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(width),
            min_height: Val::Px(48.0),
            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            margin: UiRect::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(bg),
        BorderRadius::all(Val::Px(14.0)),
    ))
    .with_children(|c| {
        c.spawn(b.text(label, 22.0, fg));
    });
}

fn panel(p: &mut ChildSpawnerCommands, width: f32, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            width: Val::Px(width),
            max_width: Val::Percent(94.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            padding: UiRect::all(Val::Px(24.0)),
            ..default()
        },
        BackgroundColor(PANEL),
        BorderRadius::all(Val::Px(22.0)),
        Interaction::default(),
    ))
    .with_children(f);
}

fn center_root(commands: &mut Commands, dim: bool) -> Entity {
    commands
        .spawn((
            UiRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(if dim {
                Color::srgba(0.03, 0.02, 0.08, 0.45)
            } else {
                Color::NONE
            }),
            GlobalZIndex(if dim { 10 } else { 1 }),
        ))
        .id()
}

// ---------- building screens ----------

#[allow(clippy::too_many_arguments)]
fn rebuild_ui(
    mut commands: Commands,
    mut ui: ResMut<UiState>,
    roots: Query<Entity, With<UiRoot>>,
    font: Res<UiFont>,
    game: Res<Game>,
    progress: Res<Progress>,
    settings: Res<Settings>,
    adapter: Option<Res<RenderAdapterInfo>>,
) {
    if !ui.dirty && !settings.is_changed() {
        return;
    }
    ui.dirty = false;
    for e in roots.iter() {
        commands.entity(e).despawn();
    }
    let b = B { font: &font.0 };
    match ui.screen {
        Screen::Title => {
            let root = center_root(&mut commands, false);
            commands.entity(root).with_children(|p| {
                p.spawn((Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(28.0)),
                    ..default()
                },))
                    .with_children(|t| {
                        t.spawn((
                            b.text("Zemmings", 112.0, Color::WHITE),
                            TextShadow {
                                offset: Vec2::new(4.0, 6.0),
                                color: Color::srgba(0.1, 0.05, 0.25, 0.6),
                            },
                        ));
                        t.spawn((
                            b.text("Guide the zemmings home", 30.0, Color::WHITE),
                            TextShadow::default(),
                        ));
                    });
                panel(p, 380.0, |q| {
                    button(q, &b, "Play", Action::Play, 300.0, true);
                    button(q, &b, "How to play", Action::OpenHelp, 300.0, false);
                    button(q, &b, "Settings", Action::OpenSettings, 300.0, false);
                    if !WEB {
                        button(q, &b, "Quit", Action::Quit, 300.0, false);
                    }
                });
            });
        }
        Screen::Worlds => {
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                p.spawn(b.text("Choose a world", 52.0, Color::WHITE));
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    margin: UiRect::vertical(Val::Px(20.0)),
                    ..default()
                })
                .with_children(|row| {
                    for w in 0..3 {
                        let open = progress.unlocked(&settings, w, 0);
                        let col = [hex("5fcf6a"), hex("7fb2ff"), hex("ff7a3d")][w];
                        row.spawn((
                            Button,
                            Action::World(w),
                            Node {
                                width: Val::Px(300.0),
                                height: Val::Px(240.0),
                                margin: UiRect::all(Val::Px(12.0)),
                                padding: UiRect::all(Val::Px(22.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            },
                            BackgroundColor(if open {
                                col
                            } else {
                                Color::srgba(0.3, 0.3, 0.38, 0.9)
                            }),
                            BorderRadius::all(Val::Px(22.0)),
                        ))
                        .with_children(|c| {
                            c.spawn(b.text(
                                format!("World {}", w + 1),
                                22.0,
                                Color::srgba(1.0, 1.0, 1.0, 0.85),
                            ));
                            c.spawn(b.text(WORLD_NAMES[w], 38.0, Color::WHITE));
                            c.spawn(b.text(WORLD_BLURB[w], 18.0, Color::WHITE));
                            let status = if open {
                                format!("{} of 10 complete", progress.completed_in(w))
                            } else {
                                "Locked: finish the previous world".into()
                            };
                            c.spawn(b.text(status, 20.0, Color::WHITE));
                        });
                    }
                });
                button(p, &b, "Back", Action::ToTitle, 220.0, false);
            });
        }
        Screen::Levels => {
            let w = ui.world;
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                p.spawn(b.text(WORLD_NAMES[w], 52.0, Color::WHITE));
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    width: Val::Px(1100.0),
                    max_width: Val::Percent(96.0),
                    margin: UiRect::vertical(Val::Px(18.0)),
                    ..default()
                })
                .with_children(|grid| {
                    for i in 0..10 {
                        let lv = &game.levels[w][i];
                        let open = progress.unlocked(&settings, w, i);
                        let done = progress.done[w][i];
                        let bg = if !open {
                            Color::srgba(0.3, 0.3, 0.38, 0.9)
                        } else if done {
                            hex("ffe28a")
                        } else {
                            BTN
                        };
                        grid.spawn((
                            Button,
                            Action::Level(w, if open { i } else { 99 }),
                            Node {
                                width: Val::Px(196.0),
                                height: Val::Px(120.0),
                                margin: UiRect::all(Val::Px(8.0)),
                                padding: UiRect::all(Val::Px(14.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            },
                            BackgroundColor(bg),
                            BorderRadius::all(Val::Px(16.0)),
                        ))
                        .with_children(|c| {
                            let ink = if open { INK } else { LIGHT };
                            c.spawn(b.text(format!("{}-{}", w + 1, i + 1), 18.0, ink));
                            c.spawn(b.text(lv.name.clone(), 22.0, ink));
                            let s = if !open {
                                "Locked".to_string()
                            } else if let Some(best) = progress.best[w][i] {
                                format!("Best {best}/{} {}", lv.count, if done { "✓" } else { "" })
                            } else {
                                format!("Save {} of {}", lv.need, lv.count)
                            };
                            c.spawn(b.text(s, 16.0, ink));
                        });
                    }
                });
                button(p, &b, "Back", Action::ToWorlds, 220.0, false);
            });
        }
        Screen::Play => build_hud(&mut commands, &b, &game),
    }

    match ui.overlay {
        Overlay::None => {}
        Overlay::Pause => {
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                panel(p, 380.0, |q| {
                    q.spawn(b.text("Paused", 44.0, Color::WHITE));
                    button(q, &b, "Resume", Action::Resume, 300.0, true);
                    button(q, &b, "Restart level", Action::Restart, 300.0, false);
                    button(q, &b, "How to play", Action::OpenHelp, 300.0, false);
                    button(q, &b, "Settings", Action::OpenSettings, 300.0, false);
                    button(
                        q,
                        &b,
                        "Level select",
                        Action::World(game.world),
                        300.0,
                        false,
                    );
                    button(q, &b, "Main menu", Action::ToTitle, 300.0, false);
                });
            });
        }
        Overlay::Results => {
            let sim = &game.sim;
            let ok = sim.success();
            let last = game.world == 2 && game.index == 9;
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                panel(p, 460.0, |q| {
                    q.spawn(b.text(
                        if ok { "Home sweet home!" } else { "Not quite" },
                        46.0,
                        if ok { hex("ffe28a") } else { Color::WHITE },
                    ));
                    q.spawn(b.text(
                        format!(
                            "You saved {} of {}. You needed {}.",
                            sim.saved, sim.level.count, sim.level.need
                        ),
                        22.0,
                        LIGHT,
                    ));
                    if sim.time_up {
                        q.spawn(b.text("Time ran out.", 20.0, hex("ffb0b0")));
                    }
                    q.spawn(Node {
                        height: Val::Px(14.0),
                        ..default()
                    });
                    if ok && !last {
                        button(q, &b, "Next level", Action::Next, 320.0, true);
                    }
                    if ok && last {
                        q.spawn(b.text(
                            "You finished every world. Thanks for playing!",
                            20.0,
                            hex("ffe28a"),
                        ));
                    }
                    button(q, &b, "Try again", Action::Restart, 320.0, !ok);
                    button(
                        q,
                        &b,
                        "Level select",
                        Action::World(game.world),
                        320.0,
                        false,
                    );
                });
            });
        }
        Overlay::Help => {
            let root = center_root(&mut commands, true);
            commands.entity(root).with_children(|p| {
                panel(p, 760.0, |q| {
                    q.spawn(b.text("How to play", 40.0, Color::WHITE));
                    q.spawn(b.text("Zemmings drop from the ring and walk until something turns them. Get enough of them into the glowing gate before time runs out. Pick a skill below, then click a zemming to give it that skill.", 19.0, LIGHT));
                    q.spawn(Node { height: Val::Px(10.0), ..default() });
                    for (i, s) in Skill::ALL.iter().enumerate() {
                        q.spawn(Node { flex_direction: FlexDirection::Row, width: Val::Percent(100.0), margin: UiRect::vertical(Val::Px(3.0)), ..default() })
                            .with_children(|r| {
                                r.spawn((Node { width: Val::Px(130.0), ..default() },)).with_children(|n| {
                                    n.spawn(b.text(format!("{}  {}", i + 1, s.name()), 20.0, skill_color(i).lighter(0.15)));
                                });
                                r.spawn(b.text(s.describe(), 18.0, LIGHT));
                            });
                    }
                    q.spawn(Node { height: Val::Px(10.0), ..default() });
                    q.spawn(b.text("Keys: 1-8 skills · Space pause · F fast · R restart · +/- release rate · Esc menu\nCamera: right-drag or WASD to pan · wheel to zoom · Q/E to turn · C to recentre", 17.0, hex("c9c3ff")));
                    button(q, &b, "Close", Action::CloseOverlay, 220.0, true);
                });
            });
        }
        Overlay::Settings => {
            let root = center_root(&mut commands, true);
            let gpu = adapter
                .map(|a| {
                    format!(
                        "Running on: {} ({:?}, {:?})",
                        a.name, a.device_type, a.backend
                    )
                })
                .unwrap_or_default();
            let restart_needed = settings.processor != ui.processor_at_start;
            let notice = ui.notice.clone();
            commands.entity(root).with_children(|p| {
                panel(p, 720.0, |q| {
                    q.spawn(b.text("Settings", 40.0, Color::WHITE));
                    let mut rows: Vec<(&str, String, Key)> = vec![
                        (
                            "Display mode",
                            DISPLAY_MODES[settings.display].into(),
                            Key::Display,
                        ),
                        (
                            "Render resolution",
                            RESOLUTIONS[settings.resolution].0.into(),
                            Key::Resolution,
                        ),
                        (
                            "Graphics processor",
                            PROCESSORS[settings.processor].into(),
                            Key::Processor,
                        ),
                        (
                            "Quality preset",
                            PRESETS[settings.preset].into(),
                            Key::Preset,
                        ),
                        ("Shadows", SHADOWS[settings.shadows].into(), Key::Shadows),
                        (
                            "Anti-aliasing",
                            if WEB && settings.msaa == 1 {
                                "4× MSAA".into()
                            } else {
                                MSAA[settings.msaa].into()
                            },
                            Key::Msaa,
                        ),
                        ("Bloom glow", onoff(settings.bloom), Key::Bloom),
                        (
                            "Scenery detail",
                            LEVELS4[settings.detail].into(),
                            Key::Detail,
                        ),
                        (
                            "Particles",
                            LEVELS4[settings.particles].into(),
                            Key::Particles,
                        ),
                        ("V-sync", onoff(settings.vsync), Key::Vsync),
                        ("Show FPS", onoff(settings.show_fps), Key::Fps),
                        (
                            "Sound volume",
                            format!("{}%", settings.volume * 10),
                            Key::Volume,
                        ),
                        ("Unlock all levels", onoff(settings.unlock_all), Key::Unlock),
                    ];
                    if WEB {
                        rows.retain(|r| !matches!(r.2, Key::Display | Key::Processor | Key::Vsync));
                    }
                    for (label, value, key) in rows {
                        q.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            margin: UiRect::vertical(Val::Px(1.0)),
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn(b.text(label, 20.0, LIGHT));
                            r.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|v| {
                                small(v, &b, "<", Action::Set(key, -1));
                                v.spawn(Node {
                                    width: Val::Px(260.0),
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                })
                                .with_children(|t| {
                                    t.spawn(b.text(value, 19.0, Color::WHITE));
                                });
                                small(v, &b, ">", Action::Set(key, 1));
                            });
                        });
                    }
                    q.spawn(Node {
                        height: Val::Px(8.0),
                        ..default()
                    });
                    q.spawn(b.text(gpu, 15.0, hex("c9c3ff")));
                    if !notice.is_empty() {
                        q.spawn(b.text(notice, 15.0, hex("ffd27a")));
                    }
                    if restart_needed {
                        q.spawn(b.text(
                            "The graphics processor changes after a restart.",
                            16.0,
                            hex("ffd27a"),
                        ));
                    }
                    q.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|r| {
                        if restart_needed {
                            button(r, &b, "Restart now", Action::RestartApp, 220.0, false);
                        }
                        button(r, &b, "Done", Action::CloseOverlay, 220.0, true);
                    });
                });
            });
        }
    }
}

fn onoff(b: bool) -> String {
    if b {
        "On".into()
    } else {
        "Off".into()
    }
}

fn small(p: &mut ChildSpawnerCommands, b: &B, label: &str, action: Action) {
    p.spawn((
        Button,
        action,
        Node {
            width: Val::Px(40.0),
            height: Val::Px(34.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(BTN),
        BorderRadius::all(Val::Px(10.0)),
    ))
    .with_children(|c| {
        c.spawn(b.text(label, 20.0, INK));
    });
}

fn build_hud(commands: &mut Commands, b: &B, game: &Game) {
    let lv = game.level();
    commands
        .spawn((
            UiRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            },
            GlobalZIndex(1),
        ))
        .with_children(|root| {
            // Top bar.
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            })
            .with_children(|top| {
                top.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderRadius::all(Val::Px(16.0)),
                    Interaction::default(),
                ))
                .with_children(|t| {
                    t.spawn((
                        Hud::Title,
                        b.text(
                            format!("{}-{}  {}", lv.world + 1, lv.index + 1, lv.name),
                            26.0,
                            Color::WHITE,
                        ),
                    ));
                    t.spawn((Hud::Hint, b.text(lv.hint.clone(), 17.0, hex("c9c3ff"))));
                });
                top.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderRadius::all(Val::Px(16.0)),
                    Interaction::default(),
                ))
                .with_children(|t| {
                    t.spawn((Hud::Stats, b.text("", 24.0, Color::WHITE)));
                    t.spawn((Hud::Fps, b.text("", 15.0, hex("c9c3ff"))));
                });
            });
            root.spawn((Node {
                justify_content: JustifyContent::Center,
                ..default()
            },))
                .with_children(|m| {
                    m.spawn((
                        Hud::Info,
                        b.text("", 22.0, Color::WHITE),
                        TextShadow::default(),
                    ));
                });
            // Bottom bar.
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(12.0)),
                ..default()
            })
            .with_children(|bar| {
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::all(Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderRadius::all(Val::Px(20.0)),
                    Interaction::default(),
                ))
                .with_children(|row| {
                    for (i, s) in Skill::ALL.iter().enumerate() {
                        row.spawn((
                            Button,
                            Action::Skill(i),
                            Hud::SkillBtn(i),
                            Node {
                                width: Val::Px(92.0),
                                height: Val::Px(84.0),
                                margin: UiRect::all(Val::Px(4.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(skill_color(i)),
                            BorderColor(Color::NONE),
                            BorderRadius::all(Val::Px(14.0)),
                        ))
                        .with_children(|c| {
                            c.spawn((Hud::Count(i), b.text("0", 30.0, Color::WHITE)));
                            c.spawn(b.text(format!("{} {}", i + 1, s.name()), 15.0, Color::WHITE));
                        });
                    }
                    row.spawn(Node {
                        width: Val::Px(14.0),
                        ..default()
                    });
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn(b.text("Release", 14.0, LIGHT));
                        c.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|r| {
                            small(r, b, "-", Action::RateDown);
                            r.spawn(Node {
                                width: Val::Px(40.0),
                                justify_content: JustifyContent::Center,
                                ..default()
                            })
                            .with_children(|t| {
                                t.spawn((Hud::Rate, b.text("50", 20.0, Color::WHITE)));
                            });
                            small(r, b, "+", Action::RateUp);
                        });
                    });
                    for (label, action, hud) in [
                        ("Pause", Action::Pause, Hud::PauseLbl),
                        ("Fast", Action::Fast, Hud::FastLbl),
                        ("Burst all", Action::Nuke, Hud::NukeLbl),
                    ] {
                        row.spawn((
                            Button,
                            action,
                            Node {
                                min_width: Val::Px(84.0),
                                height: Val::Px(48.0),
                                margin: UiRect::all(Val::Px(4.0)),
                                padding: UiRect::horizontal(Val::Px(10.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(BTN),
                            BorderRadius::all(Val::Px(12.0)),
                        ))
                        .with_children(|c| {
                            c.spawn((hud, b.text(label, 18.0, INK)));
                        });
                    }
                    button(row, b, "Menu", Action::Menu, 90.0, false);
                });
            });
        });
}

// ---------- per-frame HUD ----------

#[allow(clippy::type_complexity)]
fn update_hud(
    game: Res<Game>,
    mut ui: ResMut<UiState>,
    time: Res<Time>,
    settings: Res<Settings>,
    diagnostics: Res<DiagnosticsStore>,
    mut texts: Query<(&Hud, &mut Text, &mut TextColor)>,
    mut btns: Query<(&Hud, &mut BorderColor, &mut BackgroundColor), Without<Text>>,
) {
    if ui.nuke_armed > 0.0 {
        ui.nuke_armed -= time.delta_secs();
    }
    if ui.screen != Screen::Play {
        return;
    }
    let sim = &game.sim;
    for (h, mut t, mut c) in texts.iter_mut() {
        match h {
            Hud::Stats => {
                let secs = sim.time_left_secs();
                t.0 = format!(
                    "Out {}   Home {}/{}   {}:{:02}",
                    sim.out(),
                    sim.saved,
                    sim.level.need,
                    secs / 60,
                    secs % 60
                );
                c.0 = if sim.saved >= sim.level.need {
                    hex("ffe28a")
                } else {
                    Color::WHITE
                };
            }
            Hud::Rate => t.0 = format!("{}", sim.rate),
            Hud::Count(i) => t.0 = format!("{}", sim.skills[*i]),
            Hud::PauseLbl => {
                t.0 = if game.paused {
                    "Play".into()
                } else {
                    "Pause".into()
                }
            }
            Hud::FastLbl => {
                t.0 = if game.fast {
                    "Normal".into()
                } else {
                    "Fast".into()
                }
            }
            Hud::NukeLbl => {
                t.0 = if ui.nuke_armed > 0.0 {
                    "Sure?".into()
                } else {
                    "Burst all".into()
                }
            }
            Hud::Fps => {
                t.0 = if settings.show_fps {
                    diagnostics
                        .get(&FrameTimeDiagnosticsPlugin::FPS)
                        .and_then(|d| d.smoothed())
                        .map(|f| format!("{f:.0} fps"))
                        .unwrap_or_default()
                } else {
                    String::new()
                }
            }
            Hud::Hint => {
                if sim.tick > 20 * 20 {
                    t.0.clear();
                }
            }
            Hud::Info => {
                t.0 = if game.paused {
                    "Paused".into()
                } else {
                    String::new()
                };
            }
            _ => {}
        }
    }
    for (h, mut border, mut bg) in btns.iter_mut() {
        if let Hud::SkillBtn(i) = h {
            let sel = game.selected.index() == *i;
            border.0 = if sel { Color::WHITE } else { Color::NONE };
            let base = skill_color(*i);
            bg.0 = if sim.skills[*i] == 0 {
                base.with_alpha(0.35)
            } else {
                base
            };
        }
    }
}

fn button_hover(mut q: Query<(&Interaction, &mut BackgroundColor, &Action), Changed<Interaction>>) {
    for (i, mut bg, a) in q.iter_mut() {
        if matches!(a, Action::Skill(_) | Action::World(_) | Action::Level(..)) {
            continue;
        }
        let primary = bg.0 == hex("ff6fa8") || bg.0 == hex("ff8fbc");
        bg.0 = match (i, primary) {
            (Interaction::Hovered, true) => hex("ff8fbc"),
            (Interaction::None, true) | (Interaction::Pressed, true) => hex("ff6fa8"),
            (Interaction::Hovered, false) => BTN_HOVER,
            _ => BTN,
        };
    }
}

// ---------- actions ----------

#[allow(clippy::too_many_arguments)]
fn button_actions(
    q: Query<(&Interaction, &Action), Changed<Interaction>>,
    mut ui: ResMut<UiState>,
    mut game: ResMut<Game>,
    mut settings: ResMut<Settings>,
    progress: Res<Progress>,
    mut load: EventWriter<LoadLevel>,
    mut sfx: EventWriter<PlaySfx>,
    mut exit: EventWriter<AppExit>,
) {
    for (i, a) in q.iter() {
        if *i != Interaction::Pressed {
            continue;
        }
        sfx.write(PlaySfx(Sfx::Click));
        match *a {
            Action::Play => {
                ui.screen = Screen::Worlds;
                ui.overlay = Overlay::None;
            }
            Action::OpenSettings => {
                ui.overlay = Overlay::Settings;
                ui.notice.clear();
            }
            Action::OpenHelp => ui.overlay = Overlay::Help,
            Action::Quit => {
                exit.write(AppExit::Success);
            }
            Action::ToTitle => {
                if ui.screen == Screen::Play {
                    load.write(LoadLevel {
                        world: game.world,
                        index: game.index,
                        demo: true,
                    });
                }
                ui.screen = Screen::Title;
                ui.overlay = Overlay::None;
            }
            Action::ToWorlds => ui.screen = Screen::Worlds,
            Action::World(w) => {
                if progress.unlocked(&settings, w, 0) {
                    if ui.screen == Screen::Play {
                        load.write(LoadLevel {
                            world: game.world,
                            index: game.index,
                            demo: true,
                        });
                    }
                    ui.world = w;
                    ui.screen = Screen::Levels;
                    ui.overlay = Overlay::None;
                } else {
                    sfx.write(PlaySfx(Sfx::Denied));
                }
            }
            Action::Level(w, i) => {
                if i < 10 {
                    load.write(LoadLevel {
                        world: w,
                        index: i,
                        demo: false,
                    });
                    ui.screen = Screen::Play;
                    ui.overlay = Overlay::Help;
                    if progress.best[w][i].is_some() || w > 0 || i > 1 {
                        ui.overlay = Overlay::None;
                    }
                } else {
                    sfx.write(PlaySfx(Sfx::Denied));
                }
            }
            Action::Skill(i) => {
                game.selected = Skill::ALL[i];
                continue;
            }
            Action::RateDown => {
                let r = game.sim.rate as i32 - 5;
                game.sim.set_rate(r);
                continue;
            }
            Action::RateUp => {
                let r = game.sim.rate as i32 + 5;
                game.sim.set_rate(r);
                continue;
            }
            Action::Pause => {
                game.paused = !game.paused;
                continue;
            }
            Action::Fast => {
                game.fast = !game.fast;
                continue;
            }
            Action::Nuke => {
                if ui.nuke_armed > 0.0 {
                    game.sim.nuke();
                    ui.nuke_armed = 0.0;
                } else {
                    ui.nuke_armed = 2.0;
                }
                continue;
            }
            Action::Restart => {
                load.write(LoadLevel {
                    world: game.world,
                    index: game.index,
                    demo: false,
                });
                ui.screen = Screen::Play;
                ui.overlay = Overlay::None;
            }
            Action::Menu => ui.overlay = Overlay::Pause,
            Action::Resume => ui.overlay = Overlay::None,
            Action::Next => {
                let (w, i) = if game.index == 9 {
                    (game.world + 1, 0)
                } else {
                    (game.world, game.index + 1)
                };
                if w < 3 {
                    load.write(LoadLevel {
                        world: w,
                        index: i,
                        demo: false,
                    });
                    ui.overlay = Overlay::None;
                }
            }
            Action::CloseOverlay => {
                ui.overlay = if ui.screen == Screen::Play && ui.overlay != Overlay::Help {
                    Overlay::Pause
                } else {
                    Overlay::None
                };
                if ui.screen == Screen::Play && game.sim.finished {
                    ui.overlay = Overlay::Results;
                }
            }
            Action::Set(key, d) => {
                change_setting(&mut settings, key, d);
                settings.save();
            }
            Action::RestartApp => {
                settings.save();
                let ok = std::env::current_exe()
                    .ok()
                    .and_then(|exe| std::process::Command::new(exe).spawn().ok())
                    .is_some();
                if ok {
                    exit.write(AppExit::Success);
                } else {
                    ui.notice = "Could not restart automatically. Please reopen the game.".into();
                }
            }
        }
        ui.dirty = true;
    }
}

fn cycle(v: usize, n: usize, d: i32) -> usize {
    ((v as i32 + d).rem_euclid(n as i32)) as usize
}

fn change_setting(s: &mut Settings, key: Key, d: i32) {
    let custom = |s: &mut Settings| s.preset = 4;
    match key {
        Key::Display => s.display = cycle(s.display, 3, d),
        Key::Resolution => s.resolution = cycle(s.resolution, RESOLUTIONS.len(), d),
        Key::Processor => {
            s.processor = cycle(s.processor, 4, d);
            if s.processor == 3 {
                // Software rendering is slow: suggest light settings.
                s.apply_preset(0);
                s.resolution = 1;
            }
        }
        Key::Preset => {
            let p = cycle(s.preset.min(3), 4, d);
            s.apply_preset(p);
        }
        Key::Shadows => {
            s.shadows = cycle(s.shadows, 4, d);
            custom(s)
        }
        Key::Msaa => {
            if WEB {
                s.msaa = if s.msaa == 0 { 2 } else { 0 };
            } else {
                s.msaa = cycle(s.msaa, 3, d);
            }
            custom(s)
        }
        Key::Bloom => {
            s.bloom = !s.bloom;
            custom(s)
        }
        Key::Detail => {
            s.detail = cycle(s.detail, 4, d);
            custom(s)
        }
        Key::Particles => {
            s.particles = cycle(s.particles, 4, d);
            custom(s)
        }
        Key::Vsync => s.vsync = !s.vsync,
        Key::Fps => s.show_fps = !s.show_fps,
        Key::Volume => s.volume = (s.volume as i32 + d).clamp(0, 10) as u32,
        Key::Unlock => s.unlock_all = !s.unlock_all,
    }
}
