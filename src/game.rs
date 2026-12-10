//! The 3D level scene: terrain, scenery, walkers, particles, camera and the fixed-tick simulation.

use crate::audio::{PlaySfx, Sfx};
use crate::settings::{Progress, Settings};
use crate::ui::{Overlay, Screen, UiState};
use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::bloom::Bloom;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::pbr::{
    CascadeShadowConfigBuilder, DirectionalLightShadowMap, DistanceFog, FogFalloff, NotShadowCaster,
};
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::PrimaryWindow;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use zemmings_core::*;
use zemmings_core::{Event, State};

pub const DEPTH: f32 = 2.4;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<LoadLevel>()
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .add_systems(Startup, setup_scene)
            .add_systems(
                Update,
                (
                    load_level,
                    tick_sim,
                    rebuild_terrain,
                    sync_walkers,
                    animate_doomed,
                    animate_props,
                    update_particles,
                    ambient_particles,
                    camera_input,
                    camera_apply,
                    pick_and_assign,
                    keyboard_play,
                    update_render_size,
                    apply_graphics,
                )
                    .chain(),
            );
    }
}

// ---------- resources & components ----------

#[derive(Event, Clone, Copy)]
pub struct LoadLevel {
    pub world: usize,
    pub index: usize,
    pub demo: bool,
}

#[derive(Resource)]
pub struct Game {
    pub levels: Vec<Vec<Level>>,
    pub sim: Sim,
    pub world: usize,
    pub index: usize,
    pub demo: bool,
    pub player: SolutionPlayer,
    pub fast: bool,
    pub paused: bool,
    pub acc: f32,
    pub selected: Skill,
    pub hovered: Option<usize>,
    pub terrain_dirty: bool,
    pub recorded: bool,
    pub demo_wait: f32,
    pub demo_next: usize,
    pub decor_dirty: bool,
    pub autoplay: bool,
    pub ticking: bool,
}

impl Game {
    pub fn level(&self) -> &Level {
        &self.levels[self.world][self.index]
    }
    pub fn running(&self, ui: &UiState) -> bool {
        if self.demo {
            return true;
        }
        !self.paused && ui.overlay == Overlay::None && ui.screen == Screen::Play
    }
    pub fn running_any(&self) -> bool {
        self.ticking
    }
}

#[derive(Resource)]
pub struct RenderView {
    pub image: Handle<Image>,
    pub size: UVec2,
}

#[derive(Resource)]
pub struct CamRig {
    pub target: Vec3,
    pub goal_target: Vec3,
    pub dist: f32,
    pub goal_dist: f32,
    pub yaw: f32,
    pub goal_yaw: f32,
    pub pitch: f32,
    pub bounds: Vec2,
    /// Extra zoom for small screens (1.0 on desktop, ~0.55 on phones).
    pub small: f32,
}

#[derive(Component)]
pub struct MainCam;
#[derive(Component)]
pub struct Sun;
#[derive(Component)]
pub struct LevelEntity;
#[derive(Component)]
struct TerrainMesh(usize);
#[derive(Component)]
struct HazardSurface;
#[derive(Component)]
struct Spin(f32);
#[derive(Component)]
struct Bob {
    base: f32,
    amp: f32,
    speed: f32,
}
#[derive(Component)]
struct Decor(i32, i32);
#[derive(Component)]
struct HoverRing;
#[derive(Component)]
struct Ambient;

#[derive(Component)]
struct WalkerVis {
    id: u32,
    yaw: f32,
    phase: f32,
}

#[derive(Component)]
struct Part(PartKind);

/// A walker whose rescue went wrong, playing its cartoon exit.
#[derive(Component)]
struct Doomed {
    kind: Death,
    t: f32,
    vel: Vec3,
    base: Vec3,
}

#[derive(Clone, Copy, PartialEq)]
enum PartKind {
    Body,
    LegL,
    LegR,
    ShinL,
    ShinR,
    ArmL,
    ArmR,
    ForeL,
    ForeR,
    Parasol,
    Helmet,
    Carry,
    Bomb,
    Band,
}

#[derive(Component)]
struct Particle {
    vel: Vec3,
    life: f32,
    max: f32,
    gravity: f32,
    size: f32,
}

#[derive(Resource, Default)]
struct VisMap(HashMap<u32, Entity>);

/// Where each walker (by index) is drawn this frame, for precise picking.
#[derive(Resource, Default)]
pub struct VisPos(pub HashMap<usize, Vec3>);

#[derive(Resource, Default)]
pub struct TouchState {
    start: Vec2,
    start_time: f32,
    moved: bool,
    on_ui: bool,
    last: Vec2,
    pinch: Option<f32>,
    pub tap: Option<Vec2>,
}

#[derive(Resource)]
pub struct Kit {
    sphere: Handle<Mesh>,
    cube: Handle<Mesh>,
    cone: Handle<Mesh>,
    cyl: Handle<Mesh>,
    torus: Handle<Mesh>,
    body: Handle<StandardMaterial>,
    #[allow(dead_code)]
    belly: Handle<StandardMaterial>,
    white: Handle<StandardMaterial>,
    black: Handle<StandardMaterial>,
    leaf: Handle<StandardMaterial>,
    feet: Handle<StandardMaterial>,
    helmet: Handle<StandardMaterial>,
    bomb: Handle<StandardMaterial>,
    band: Handle<StandardMaterial>,
    ring: Handle<StandardMaterial>,
    capsule: Handle<Mesh>,
    skin: Handle<StandardMaterial>,
    legs: Handle<StandardMaterial>,
    petal: Handle<StandardMaterial>,
    particle: HashMap<&'static str, Handle<StandardMaterial>>,
}

pub struct Palette {
    pub sky: Color,
    pub fog: Color,
    pub grass: Color,
    pub soil_top: Color,
    pub soil_deep: Color,
    pub steel: Color,
    pub brick: Color,
    pub hazard: Color,
    pub hazard_glow: LinearRgba,
    pub accent: Color,
    pub sun: Color,
    pub lux: f32,
    pub ambient: f32,
    pub ground: Color,
}

pub fn hex(s: &str) -> Color {
    Srgba::hex(s).map(Color::from).unwrap_or(Color::WHITE)
}

pub fn palette(world: usize) -> Palette {
    match world {
        0 => Palette {
            sky: hex("8ed6ff"),
            fog: hex("c9ecff"),
            grass: hex("6fd34a"),
            soil_top: hex("d09257"),
            soil_deep: hex("8a5233"),
            steel: hex("8d97ab"),
            brick: hex("ffc94a"),
            hazard: hex("3aa7ff").with_alpha(0.78),
            hazard_glow: LinearRgba::rgb(0.02, 0.12, 0.35),
            accent: hex("ff6fa8"),
            sun: hex("fff2d6"),
            lux: 9000.0,
            ambient: 650.0,
            ground: hex("4fb8e8"),
        },
        1 => Palette {
            sky: hex("a9c4f5"),
            fog: hex("e3eeff"),
            grass: hex("f6fbff"),
            soil_top: hex("97cdee"),
            soil_deep: hex("4a78b0"),
            steel: hex("3d4f70"),
            brick: hex("ffad66"),
            hazard: hex("4fe3ff").with_alpha(0.8),
            hazard_glow: LinearRgba::rgb(0.05, 0.4, 0.6),
            accent: hex("9b8cff"),
            sun: hex("e8f0ff"),
            lux: 8000.0,
            ambient: 800.0,
            ground: hex("cfe6ff"),
        },
        _ => Palette {
            sky: hex("3a1b3f"),
            fog: hex("5a2747"),
            grass: hex("7a5560"),
            soil_top: hex("6e3b45"),
            soil_deep: hex("2e1824"),
            steel: hex("1d1528"),
            brick: hex("ffd166"),
            hazard: hex("ff5a1f"),
            hazard_glow: LinearRgba::rgb(3.5, 0.8, 0.08),
            accent: hex("ffb000"),
            sun: hex("ffb59a"),
            lux: 5000.0,
            ambient: 500.0,
            ground: hex("3a0d10"),
        },
    }
}

// ---------- setup ----------

pub fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut ev: EventWriter<LoadLevel>,
) {
    let size = UVec2::new(1280, 720);
    let mut image = Image::new_fill(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let handle = images.add(image);
    commands.insert_resource(RenderView {
        image: handle.clone(),
        size,
    });

    commands.spawn((
        MainCam,
        Camera3d::default(),
        Camera {
            hdr: true,
            target: RenderTarget::Image(handle.into()),
            order: 0,
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 38f32.to_radians(),
            far: 400.0,
            ..default()
        }),
        Tonemapping::TonyMcMapface,
        Msaa::Sample4,
        DistanceFog {
            color: Color::WHITE,
            falloff: FogFalloff::Linear {
                start: 60.0,
                end: 220.0,
            },
            ..default()
        },
        Transform::from_xyz(20.0, 10.0, 40.0).looking_at(Vec3::new(20.0, 8.0, 0.0), Vec3::Y),
    ));
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            ..default()
        },
    ));

    commands.spawn((
        Sun,
        DirectionalLight {
            illuminance: 9000.0,
            shadows_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 45.0,
            maximum_distance: 160.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(-20.0, 40.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let mut pm = HashMap::new();
    let mut pmat = |name: &'static str, c: Color, glow: LinearRgba| {
        pm.insert(
            name,
            mats.add(StandardMaterial {
                base_color: c,
                emissive: glow,
                perceptual_roughness: 0.8,
                ..default()
            }),
        );
    };
    pmat("dirt", hex("b07a4a"), LinearRgba::BLACK);
    pmat("snow", hex("ffffff"), LinearRgba::rgb(0.3, 0.3, 0.35));
    pmat("ash", hex("6a5560"), LinearRgba::BLACK);
    pmat("brick", hex("ffc94a"), LinearRgba::rgb(0.2, 0.15, 0.0));
    pmat("water", hex("7cc8ff"), LinearRgba::rgb(0.1, 0.3, 0.6));
    pmat("lava", hex("ff7a2a"), LinearRgba::rgb(8.0, 2.0, 0.2));
    pmat("spark", hex("ffe08a"), LinearRgba::rgb(10.0, 6.0, 1.5));
    pmat("pink", hex("ff6fa8"), LinearRgba::rgb(1.5, 0.3, 0.6));
    pmat("mint", hex("62f0c8"), LinearRgba::rgb(0.3, 1.5, 1.0));
    pmat("violet", hex("a98bff"), LinearRgba::rgb(0.8, 0.5, 2.0));
    pmat("coral", hex("ff8a65"), LinearRgba::BLACK);
    pmat("pollen", hex("fff3a0"), LinearRgba::rgb(1.2, 1.1, 0.4));

    let kit = Kit {
        sphere: meshes.add(Sphere::new(1.0).mesh().uv(24, 16)),
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cone: meshes.add(Cone {
            radius: 1.0,
            height: 1.0,
        }),
        cyl: meshes.add(Cylinder::new(1.0, 1.0)),
        torus: meshes.add(Torus::new(0.85, 1.0)),
        body: mats.add(StandardMaterial {
            base_color: hex("e0322f"),
            perceptual_roughness: 0.55,
            ..default()
        }),
        belly: mats.add(StandardMaterial {
            base_color: hex("ffe3c8"),
            perceptual_roughness: 0.6,
            ..default()
        }),
        white: mats.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.2,
            ..default()
        }),
        black: mats.add(StandardMaterial {
            base_color: hex("1b1230"),
            perceptual_roughness: 0.1,
            ..default()
        }),
        leaf: mats.add(StandardMaterial {
            base_color: hex("4fd16b"),
            perceptual_roughness: 0.5,
            ..default()
        }),
        feet: mats.add(StandardMaterial {
            base_color: hex("3b2618"),
            perceptual_roughness: 0.7,
            ..default()
        }),
        helmet: mats.add(StandardMaterial {
            base_color: hex("ffd23f"),
            perceptual_roughness: 0.3,
            metallic: 0.1,
            ..default()
        }),
        bomb: mats.add(StandardMaterial {
            base_color: hex("ff3b3b"),
            emissive: LinearRgba::rgb(6.0, 0.6, 0.3),
            ..default()
        }),
        band: mats.add(StandardMaterial {
            base_color: hex("3b7bff"),
            perceptual_roughness: 0.4,
            ..default()
        }),
        ring: mats.add(StandardMaterial {
            base_color: Color::WHITE,
            emissive: LinearRgba::rgb(2.0, 2.0, 2.0),
            unlit: true,
            ..default()
        }),
        capsule: meshes.add(Capsule3d::new(1.0, 1.0)),
        skin: mats.add(StandardMaterial {
            base_color: hex("ffd6b8"),
            perceptual_roughness: 0.6,
            ..default()
        }),
        legs: mats.add(StandardMaterial {
            base_color: hex("2f63c9"),
            perceptual_roughness: 0.7,
            ..default()
        }),
        petal: mats.add(StandardMaterial {
            base_color: hex("7a4826"),
            perceptual_roughness: 0.8,
            ..default()
        }),
        particle: pm,
    };
    commands.spawn((
        HoverRing,
        Mesh3d(kit.torus.clone()),
        MeshMaterial3d(kit.ring.clone()),
        Transform::from_scale(Vec3::new(0.55, 0.35, 0.55)),
        Visibility::Hidden,
        NotShadowCaster,
    ));
    commands.insert_resource(kit);
    commands.insert_resource(VisMap::default());
    commands.insert_resource(VisPos::default());
    commands.insert_resource(TouchState::default());
    commands.insert_resource(CamRig {
        target: Vec3::new(20.0, 8.0, 0.0),
        goal_target: Vec3::new(20.0, 8.0, 0.0),
        dist: 40.0,
        goal_dist: 40.0,
        yaw: 0.0,
        goal_yaw: 0.0,
        pitch: -0.2,
        bounds: Vec2::new(40.0, 20.0),
        small: 1.0,
    });
    let levels = all_levels();
    let sim = Sim::new(&levels[0][0]);
    let player = SolutionPlayer::new(&levels[0][0]);
    commands.insert_resource(Game {
        levels,
        sim,
        world: 0,
        index: 0,
        demo: true,
        player,
        fast: false,
        paused: false,
        acc: 0.0,
        selected: Skill::Bridge,
        hovered: None,
        terrain_dirty: false,
        recorded: false,
        demo_wait: 0.0,
        demo_next: 1,
        decor_dirty: false,
        autoplay: false,
        ticking: false,
    });
    ev.write(LoadLevel {
        world: 0,
        index: 9,
        demo: true,
    });
}

// ---------- level loading ----------

#[allow(clippy::too_many_arguments)]
fn load_level(
    mut commands: Commands,
    mut ev: EventReader<LoadLevel>,
    mut game: ResMut<Game>,
    old: Query<Entity, With<LevelEntity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut vis: ResMut<VisMap>,
    mut rig: ResMut<CamRig>,
    mut cam: Query<(&mut Camera, &mut DistanceFog), With<MainCam>>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut ambient: ResMut<AmbientLight>,
    settings: Res<Settings>,
    kit: Res<Kit>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    // A player's pick beats a demo reload sent in the same frame.
    let mut req: Option<LoadLevel> = None;
    for e in ev.read() {
        if req.is_none_or(|r| r.demo || !e.demo) {
            req = Some(*e);
        }
    }
    let decor_only = req.is_none() && game.decor_dirty;
    if req.is_none() && !decor_only {
        return;
    }
    game.decor_dirty = false;
    if let Some(r) = req {
        if r.world >= game.levels.len() || r.index >= game.levels[r.world].len() {
            return;
        }
        game.world = r.world;
        game.index = r.index;
        game.demo = r.demo;
        let lv = game.level().clone();
        game.sim = Sim::new(&lv);
        game.player = SolutionPlayer::new(&lv);
        game.paused = false;
        game.fast = false;
        game.acc = 0.0;
        game.recorded = false;
        game.hovered = None;
        game.demo_wait = 0.0;
        if lv.skills[game.selected.index()] == 0 {
            if let Some(s) = Skill::ALL.iter().find(|s| lv.skills[s.index()] > 0) {
                game.selected = *s;
            }
        }
    }
    for e in old.iter() {
        commands.entity(e).despawn();
    }
    vis.0.clear();
    let lv = game.level().clone();
    let pal = palette(lv.world);

    // Camera framing.
    let (w, h) = (lv.w as f32, lv.h as f32);
    rig.bounds = Vec2::new(w, h);
    let fit_h = (h * 0.5) / (19f32.to_radians().tan());
    let ex = lv.entrance.0 as f32;
    let start_x = if game.demo {
        w * 0.5
    } else {
        (ex + 14.0).min(w * 0.5).max(ex)
    };
    if req.is_some() {
        // Zoomed-in phones start on the entrance's ground level instead of the level's middle.
        let short = windows
            .single()
            .map(|w| w.width().min(w.height()))
            .unwrap_or(900.0);
        let zoom = 1.0 - ((short - 420.0) / 380.0).clamp(0.0, 1.0);
        let start_y = if game.demo {
            h * 0.42
        } else {
            h * 0.42 + (lv.entrance.1 as f32 - 2.5 - h * 0.42) * zoom
        };
        rig.goal_target = Vec3::new(start_x, start_y, 0.0);
        rig.goal_dist = if game.demo {
            fit_h * 1.05
        } else {
            fit_h * 0.95
        };
        rig.goal_yaw = if game.demo { -0.25 } else { 0.0 };
        rig.target = rig.goal_target + Vec3::new(-6.0, 3.0, 0.0);
        rig.dist = rig.goal_dist * 1.25;
        rig.yaw = rig.goal_yaw + 0.3;
    }

    if let Ok((mut camera, mut fog)) = cam.single_mut() {
        camera.clear_color = ClearColorConfig::Custom(pal.sky);
        fog.color = pal.fog;
        fog.falloff = FogFalloff::Linear {
            start: 45.0 + w * 0.3,
            end: 200.0 + w,
        };
    }
    if let Ok((mut light, mut tf)) = sun.single_mut() {
        light.color = pal.sun;
        light.illuminance = pal.lux;
        *tf = Transform::from_xyz(w * 0.5 - 25.0, h + 30.0, 35.0)
            .looking_at(Vec3::new(w * 0.5, 0.0, 0.0), Vec3::Y);
    }
    ambient.color = pal.sky;
    ambient.brightness = pal.ambient;

    // Terrain meshes (rebuilt in place when the grid changes).
    let (earth, steel, hazard) = build_terrain(&game.sim, &pal);
    let earth_mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.85,
        ..default()
    });
    let steel_mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: if lv.world == 2 { 0.15 } else { 0.35 },
        metallic: 0.55,
        reflectance: 0.6,
        ..default()
    });
    let hazard_mat = mats.add(StandardMaterial {
        base_color: pal.hazard,
        emissive: pal.hazard_glow,
        perceptual_roughness: 0.08,
        alpha_mode: if lv.world == 2 {
            AlphaMode::Opaque
        } else {
            AlphaMode::Blend
        },
        ..default()
    });
    commands.spawn((
        LevelEntity,
        TerrainMesh(0),
        Mesh3d(meshes.add(earth)),
        MeshMaterial3d(earth_mat),
        Transform::default(),
    ));
    commands.spawn((
        LevelEntity,
        TerrainMesh(1),
        Mesh3d(meshes.add(steel)),
        MeshMaterial3d(steel_mat),
        Transform::default(),
    ));
    commands.spawn((
        LevelEntity,
        TerrainMesh(2),
        HazardSurface,
        Mesh3d(meshes.add(hazard)),
        MeshMaterial3d(hazard_mat),
        Transform::default(),
        NotShadowCaster,
    ));

    let mut mat = |c: Color, glow: LinearRgba, rough: f32| {
        mats.add(StandardMaterial {
            base_color: c,
            emissive: glow,
            perceptual_roughness: rough,
            ..default()
        })
    };
    let accent_glow = pal.accent.to_linear() * 3.0;

    // Entrance: a floating ring that drops walkers.
    let (ex, ey) = (lv.entrance.0 as f32 + 0.5, lv.entrance.1 as f32 + 0.9);
    let ring_mat = mat(hex("ffffff"), LinearRgba::rgb(0.2, 0.2, 0.2), 0.3);
    let glow_mat = mat(pal.accent, accent_glow, 0.3);
    commands
        .spawn((
            LevelEntity,
            Transform::from_xyz(ex, ey, 0.0),
            Visibility::default(),
            Bob {
                base: ey,
                amp: 0.12,
                speed: 1.6,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(kit.torus.clone()),
                MeshMaterial3d(ring_mat.clone()),
                Transform::from_scale(Vec3::new(0.75, 1.2, 0.75)),
            ));
            p.spawn((
                Mesh3d(kit.cyl.clone()),
                MeshMaterial3d(glow_mat.clone()),
                Transform::from_xyz(0.0, -0.02, 0.0).with_scale(Vec3::new(0.62, 0.05, 0.62)),
                Spin(1.0),
            ));
            for i in 0..3 {
                let a = i as f32 * TAU / 3.0;
                p.spawn((
                    Mesh3d(kit.cone.clone()),
                    MeshMaterial3d(ring_mat.clone()),
                    Transform::from_xyz(a.cos() * 0.75, 0.25, a.sin() * 0.75)
                        .with_scale(Vec3::new(0.08, 0.45, 0.08)),
                ));
            }
        });

    // Exit: a blooming gate with a glowing portal.
    let (gx, gy) = (lv.exit.0 as f32 + 0.5, lv.exit.1 as f32);
    let pillar = mat(hex("fff6e8"), LinearRgba::BLACK, 0.5);
    let petal = mat(pal.accent, pal.accent.to_linear() * 0.6, 0.4);
    let portal = mats.add(StandardMaterial {
        base_color: pal.accent.with_alpha(0.65),
        emissive: accent_glow * 1.5,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands
        .spawn((
            LevelEntity,
            Transform::from_xyz(gx, gy, 0.0),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(kit.cyl.clone()),
                MeshMaterial3d(pillar.clone()),
                Transform::from_xyz(0.0, 0.05, 0.0).with_scale(Vec3::new(0.95, 0.1, 0.95)),
            ));
            for s in [-1.0f32, 1.0] {
                p.spawn((
                    Mesh3d(kit.cyl.clone()),
                    MeshMaterial3d(pillar.clone()),
                    Transform::from_xyz(s * 0.78, 0.95, 0.0).with_scale(Vec3::new(0.13, 1.8, 0.13)),
                ));
                p.spawn((
                    Mesh3d(kit.sphere.clone()),
                    MeshMaterial3d(glow_mat.clone()),
                    Transform::from_xyz(s * 0.78, 1.95, 0.0).with_scale(Vec3::splat(0.18)),
                ));
            }
            p.spawn((
                Mesh3d(kit.torus.clone()),
                MeshMaterial3d(pillar.clone()),
                Transform::from_xyz(0.0, 1.05, 0.0)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2))
                    .with_scale(Vec3::new(0.88, 0.9, 0.88)),
            ));
            p.spawn((
                Mesh3d(kit.cyl.clone()),
                MeshMaterial3d(portal.clone()),
                Transform::from_xyz(0.0, 1.05, 0.0)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2))
                    .with_scale(Vec3::new(0.74, 0.04, 0.74)),
                NotShadowCaster,
            ));
            p.spawn((
                Transform::from_xyz(0.0, 1.05, 0.0),
                Visibility::default(),
                Spin(0.8),
            ))
            .with_children(|q| {
                for i in 0..8 {
                    let a = i as f32 * TAU / 8.0;
                    q.spawn((
                        Mesh3d(kit.sphere.clone()),
                        MeshMaterial3d(petal.clone()),
                        Transform::from_xyz(a.cos() * 0.98, a.sin() * 0.98, 0.0)
                            .with_rotation(Quat::from_rotation_z(a))
                            .with_scale(Vec3::new(0.22, 0.1, 0.08)),
                    ));
                }
            });
            p.spawn((
                PointLight {
                    color: pal.accent,
                    intensity: 60_000.0,
                    range: 8.0,
                    shadows_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.2, 1.0),
            ));
        });

    spawn_scenery(
        &mut commands,
        &game.sim,
        &lv,
        &pal,
        &kit,
        &mut mats,
        settings.detail,
    );
}

fn spawn_scenery(
    commands: &mut Commands,
    sim: &Sim,
    lv: &Level,
    pal: &Palette,
    kit: &Kit,
    mats: &mut Assets<StandardMaterial>,
    detail: usize,
) {
    let mut rng = Rng(0x9e37_79b9 ^ (lv.world as u32 * 977 + lv.index as u32 * 131 + 7));
    let mut m = |c: Color, glow: LinearRgba, rough: f32| {
        mats.add(StandardMaterial {
            base_color: c,
            emissive: glow,
            perceptual_roughness: rough,
            ..default()
        })
    };
    let (w, h) = (lv.w as f32, lv.h as f32);

    // Ground far below: sea, ice sheet or lava lake.
    let ground = m(
        pal.ground,
        if lv.world == 2 {
            LinearRgba::rgb(1.2, 0.2, 0.02)
        } else {
            LinearRgba::BLACK
        },
        0.3,
    );
    commands.spawn((
        LevelEntity,
        Mesh3d(kit.cube.clone()),
        MeshMaterial3d(ground),
        Transform::from_xyz(w * 0.5, -7.0, -40.0).with_scale(Vec3::new(w + 500.0, 0.5, 300.0)),
        NotShadowCaster,
    ));
    // Underside of the level: a rocky keel so the diorama floats.
    let keel = m(pal.soil_deep, LinearRgba::BLACK, 0.95);
    let mut x = 0.0;
    while x < w {
        let s = 2.5 + rng.f() * 3.0;
        commands.spawn((
            LevelEntity,
            Mesh3d(kit.cone.clone()),
            MeshMaterial3d(keel.clone()),
            Transform::from_xyz(x + s * 0.5, -0.5 - s * 0.6, -0.2)
                .with_rotation(Quat::from_rotation_x(PI))
                .with_scale(Vec3::new(s * 0.75, s * 1.2, DEPTH * 0.5)),
        ));
        x += s * 0.8;
    }

    let count = [6, 14, 22, 34][detail.min(3)];
    // Distant floating islands, icebergs or volcanoes.
    let far_a = m(pal.grass, LinearRgba::BLACK, 0.9);
    let far_b = m(pal.soil_top, LinearRgba::BLACK, 0.9);
    let glow = m(pal.accent, pal.accent.to_linear() * 2.0, 0.5);
    for i in 0..count {
        let fx = -30.0 + rng.f() * (w + 60.0);
        let fz = -18.0 - rng.f() * 70.0;
        let fy = h * 0.2 + rng.f() * h * 0.9 - 6.0;
        let s = 2.0 + rng.f() * 6.0;
        match lv.world {
            0 => {
                commands.spawn((
                    LevelEntity,
                    Mesh3d(kit.sphere.clone()),
                    MeshMaterial3d(far_a.clone()),
                    Transform::from_xyz(fx, fy, fz).with_scale(Vec3::new(s, s * 0.35, s * 0.8)),
                    Bob {
                        base: fy,
                        amp: 0.4,
                        speed: 0.3 + rng.f() * 0.3,
                    },
                ));
                commands.spawn((
                    LevelEntity,
                    Mesh3d(kit.cone.clone()),
                    MeshMaterial3d(far_b.clone()),
                    Transform::from_xyz(fx, fy - s * 0.8, fz)
                        .with_rotation(Quat::from_rotation_x(PI))
                        .with_scale(Vec3::new(s * 0.85, s * 1.4, s * 0.7)),
                    Bob {
                        base: fy - s * 0.8,
                        amp: 0.4,
                        speed: 0.3,
                    },
                ));
            }
            1 => {
                let tall = s * (1.5 + rng.f());
                commands.spawn((
                    LevelEntity,
                    Mesh3d(kit.cone.clone()),
                    MeshMaterial3d(if i % 3 == 0 {
                        far_b.clone()
                    } else {
                        far_a.clone()
                    }),
                    Transform::from_xyz(fx, -6.0 + tall * 0.5, fz)
                        .with_scale(Vec3::new(s, tall, s)),
                ));
            }
            _ => {
                let tall = s * (1.2 + rng.f() * 0.8);
                commands.spawn((
                    LevelEntity,
                    Mesh3d(kit.cone.clone()),
                    MeshMaterial3d(far_b.clone()),
                    Transform::from_xyz(fx, -6.0 + tall * 0.5, fz).with_scale(Vec3::new(
                        s * 1.3,
                        tall,
                        s * 1.3,
                    )),
                ));
                if i % 2 == 0 {
                    commands.spawn((
                        LevelEntity,
                        Mesh3d(kit.sphere.clone()),
                        MeshMaterial3d(glow.clone()),
                        Transform::from_xyz(fx, -6.0 + tall * 0.95, fz).with_scale(Vec3::new(
                            s * 0.25,
                            s * 0.12,
                            s * 0.25,
                        )),
                        NotShadowCaster,
                    ));
                }
            }
        }
    }
    // Clouds or smoke.
    let cloud = m(
        if lv.world == 2 {
            hex("6b3a55")
        } else {
            Color::WHITE
        },
        LinearRgba::BLACK,
        1.0,
    );
    for _ in 0..count / 2 + 3 {
        let cx = -20.0 + rng.f() * (w + 40.0);
        let cy = h * 0.6 + rng.f() * h * 0.6;
        let cz = -10.0 - rng.f() * 50.0;
        for k in 0..3 {
            let s = 1.5 + rng.f() * 2.0;
            commands.spawn((
                LevelEntity,
                Mesh3d(kit.sphere.clone()),
                MeshMaterial3d(cloud.clone()),
                Transform::from_xyz(cx + k as f32 * s * 0.9, cy + rng.f() * 0.6, cz)
                    .with_scale(Vec3::new(s * 1.3, s * 0.7, s)),
                NotShadowCaster,
                Bob {
                    base: cy,
                    amp: 0.3,
                    speed: 0.2,
                },
            ));
        }
    }

    // Props on top of the terrain, behind the walking lane.
    if detail == 0 {
        return;
    }
    let density = [0.0, 0.25, 0.45, 0.7][detail.min(3)];
    let trunk = m(hex("8a5a3b"), LinearRgba::BLACK, 0.9);
    let foliage = [
        m(hex("4fc95b"), LinearRgba::BLACK, 0.8),
        m(hex("7fe06a"), LinearRgba::BLACK, 0.8),
        m(hex("2fae6a"), LinearRgba::BLACK, 0.8),
    ];
    let flowers = [
        m(hex("ff6fa8"), LinearRgba::BLACK, 0.5),
        m(hex("ffd23f"), LinearRgba::BLACK, 0.5),
        m(hex("8a7dff"), LinearRgba::BLACK, 0.5),
        m(Color::WHITE, LinearRgba::BLACK, 0.5),
    ];
    let pine = m(hex("2f8f6a"), LinearRgba::BLACK, 0.8);
    let snow = m(hex("ffffff"), LinearRgba::BLACK, 0.6);
    let ice = mats.add(StandardMaterial {
        base_color: hex("9fe8ff").with_alpha(0.85),
        emissive: LinearRgba::rgb(0.1, 0.5, 0.8),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.05,
        ..default()
    });
    let crystal = mats.add(StandardMaterial {
        base_color: hex("ffb000"),
        emissive: LinearRgba::rgb(5.0, 1.8, 0.1),
        ..default()
    });
    let rock = mats.add(StandardMaterial {
        base_color: hex("3a2b33"),
        perceptual_roughness: 0.9,
        ..default()
    });
    for xi in 0..lv.w {
        for yi in 0..lv.h - 1 {
            let c = sim.get(xi, yi);
            if c != Cell::Earth || sim.get(xi, yi + 1) != Cell::Air || rng.f() > density {
                continue;
            }
            let (x, y) = (xi as f32 + 0.5 + (rng.f() - 0.5) * 0.5, yi as f32 + 1.0);
            let z = -0.55 - rng.f() * 0.55;
            let kind = rng.f();
            let mut e = commands.spawn((
                LevelEntity,
                Decor(xi, yi),
                Transform::from_xyz(x, y, z),
                Visibility::default(),
            ));
            match lv.world {
                0 => {
                    if kind < 0.35 {
                        let s = 0.7 + rng.f() * 0.6;
                        let f = foliage[(rng.f() * 3.0) as usize % 3].clone();
                        let t = trunk.clone();
                        let sp = kit.sphere.clone();
                        let cy = kit.cyl.clone();
                        e.with_children(|p| {
                            p.spawn((
                                Mesh3d(cy),
                                MeshMaterial3d(t),
                                Transform::from_xyz(0.0, 0.5 * s, 0.0)
                                    .with_scale(Vec3::new(0.09, s, 0.09)),
                            ));
                            p.spawn((
                                Mesh3d(sp.clone()),
                                MeshMaterial3d(f.clone()),
                                Transform::from_xyz(0.0, 1.15 * s, 0.0)
                                    .with_scale(Vec3::splat(0.45 * s)),
                            ));
                            p.spawn((
                                Mesh3d(sp),
                                MeshMaterial3d(f),
                                Transform::from_xyz(0.18 * s, 1.45 * s, 0.05)
                                    .with_scale(Vec3::splat(0.3 * s)),
                            ));
                        });
                    } else {
                        let f = flowers[(rng.f() * 4.0) as usize % 4].clone();
                        let l = foliage[0].clone();
                        let sp = kit.sphere.clone();
                        let co = kit.cone.clone();
                        e.with_children(|p| {
                            p.spawn((
                                Mesh3d(co),
                                MeshMaterial3d(l),
                                Transform::from_xyz(0.0, 0.12, 0.0)
                                    .with_scale(Vec3::new(0.12, 0.24, 0.12)),
                            ));
                            p.spawn((
                                Mesh3d(sp),
                                MeshMaterial3d(f),
                                Transform::from_xyz(0.0, 0.28, 0.0).with_scale(Vec3::splat(0.09)),
                            ));
                        });
                    }
                }
                1 => {
                    if kind < 0.45 {
                        let s = 0.6 + rng.f() * 0.7;
                        let (pm, sm, co) = (pine.clone(), snow.clone(), kit.cone.clone());
                        e.with_children(|p| {
                            for k in 0..3 {
                                let kk = k as f32;
                                p.spawn((
                                    Mesh3d(co.clone()),
                                    MeshMaterial3d(if k == 2 { sm.clone() } else { pm.clone() }),
                                    Transform::from_xyz(0.0, (0.35 + kk * 0.38) * s, 0.0)
                                        .with_scale(Vec3::new(
                                            (0.42 - kk * 0.1) * s,
                                            0.55 * s,
                                            (0.42 - kk * 0.1) * s,
                                        )),
                                ));
                            }
                        });
                    } else {
                        let s = 0.3 + rng.f() * 0.5;
                        let (im, co) = (ice.clone(), kit.cone.clone());
                        let tilt = (rng.f() - 0.5) * 0.6;
                        e.with_children(|p| {
                            p.spawn((
                                Mesh3d(co),
                                MeshMaterial3d(im),
                                NotShadowCaster,
                                Transform::from_xyz(0.0, 0.4 * s, 0.0)
                                    .with_rotation(Quat::from_rotation_z(tilt))
                                    .with_scale(Vec3::new(
                                        0.15 * s + 0.05,
                                        0.9 * s,
                                        0.15 * s + 0.05,
                                    )),
                            ));
                        });
                    }
                }
                _ => {
                    if kind < 0.45 {
                        let s = 0.3 + rng.f() * 0.6;
                        let (cm, co) = (crystal.clone(), kit.cone.clone());
                        let tilt = (rng.f() - 0.5) * 0.7;
                        e.with_children(|p| {
                            p.spawn((
                                Mesh3d(co.clone()),
                                MeshMaterial3d(cm.clone()),
                                NotShadowCaster,
                                Transform::from_xyz(0.0, 0.4 * s, 0.0)
                                    .with_rotation(Quat::from_rotation_z(tilt))
                                    .with_scale(Vec3::new(
                                        0.14 * s + 0.05,
                                        0.9 * s,
                                        0.14 * s + 0.05,
                                    )),
                            ));
                            p.spawn((
                                Mesh3d(co),
                                MeshMaterial3d(cm),
                                NotShadowCaster,
                                Transform::from_xyz(0.12, 0.25 * s, 0.05)
                                    .with_rotation(Quat::from_rotation_z(-0.5))
                                    .with_scale(Vec3::new(0.08, 0.5 * s, 0.08)),
                            ));
                        });
                    } else {
                        let s = 0.3 + rng.f() * 0.4;
                        let (rm, sp) = (rock.clone(), kit.sphere.clone());
                        e.with_children(|p| {
                            p.spawn((
                                Mesh3d(sp),
                                MeshMaterial3d(rm),
                                Transform::from_xyz(0.0, 0.1 * s, 0.0).with_scale(Vec3::new(
                                    s * 0.7,
                                    s * 0.45,
                                    s * 0.6,
                                )),
                            ));
                        });
                    }
                }
            }
        }
    }
}

struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 % 100_000) as f32 / 100_000.0
    }
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) % 1000) as f32 / 1000.0
}

// ---------- terrain mesh ----------

#[derive(Default)]
struct MeshBuf {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl MeshBuf {
    fn quad(&mut self, c: [Vec3; 4], n: Vec3, bottom: [f32; 4], top: [f32; 4]) {
        let b = self.pos.len() as u32;
        for (i, p) in c.iter().enumerate() {
            self.pos.push(p.to_array());
            self.nor.push(n.to_array());
            self.col.push(if i < 2 { bottom } else { top });
        }
        self.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    /// faces: +z, -z, +x, -x, +y, -y
    fn cuboid(&mut self, a: Vec3, b: Vec3, col: LinearRgba, faces: [bool; 6]) {
        let c = col.to_f32_array();
        let dark = (col * 0.8).with_alpha(col.alpha).to_f32_array();
        let side_top = (col * 1.06).with_alpha(col.alpha).to_f32_array();
        if faces[0] {
            self.quad(
                [
                    Vec3::new(a.x, a.y, b.z),
                    Vec3::new(b.x, a.y, b.z),
                    Vec3::new(b.x, b.y, b.z),
                    Vec3::new(a.x, b.y, b.z),
                ],
                Vec3::Z,
                dark,
                side_top,
            );
        }
        if faces[1] {
            self.quad(
                [
                    Vec3::new(b.x, a.y, a.z),
                    Vec3::new(a.x, a.y, a.z),
                    Vec3::new(a.x, b.y, a.z),
                    Vec3::new(b.x, b.y, a.z),
                ],
                Vec3::NEG_Z,
                dark,
                side_top,
            );
        }
        if faces[2] {
            self.quad(
                [
                    Vec3::new(b.x, a.y, b.z),
                    Vec3::new(b.x, a.y, a.z),
                    Vec3::new(b.x, b.y, a.z),
                    Vec3::new(b.x, b.y, b.z),
                ],
                Vec3::X,
                dark,
                side_top,
            );
        }
        if faces[3] {
            self.quad(
                [
                    Vec3::new(a.x, a.y, a.z),
                    Vec3::new(a.x, a.y, b.z),
                    Vec3::new(a.x, b.y, b.z),
                    Vec3::new(a.x, b.y, a.z),
                ],
                Vec3::NEG_X,
                dark,
                side_top,
            );
        }
        if faces[4] {
            self.quad(
                [
                    Vec3::new(a.x, b.y, b.z),
                    Vec3::new(b.x, b.y, b.z),
                    Vec3::new(b.x, b.y, a.z),
                    Vec3::new(a.x, b.y, a.z),
                ],
                Vec3::Y,
                c,
                c,
            );
        }
        if faces[5] {
            self.quad(
                [
                    Vec3::new(a.x, a.y, a.z),
                    Vec3::new(b.x, a.y, a.z),
                    Vec3::new(b.x, a.y, b.z),
                    Vec3::new(a.x, a.y, b.z),
                ],
                Vec3::NEG_Y,
                dark,
                dark,
            );
        }
    }

    fn into_mesh(mut self) -> Mesh {
        // WebGL cannot upload empty buffers: give an empty mesh one invisible triangle.
        if self.idx.is_empty() {
            self.pos = vec![[0.0, -500.0, 0.0]; 3];
            self.nor = vec![[0.0, 1.0, 0.0]; 3];
            self.col = vec![[0.0, 0.0, 0.0, 0.0]; 3];
            self.idx = vec![0, 1, 2];
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
        .with_inserted_indices(Indices::U32(self.idx))
    }
}

fn build_terrain(sim: &Sim, pal: &Palette) -> (Mesh, Mesh, Mesh) {
    let mut earth = MeshBuf::default();
    let mut steel = MeshBuf::default();
    let mut haz = MeshBuf::default();
    let d = DEPTH * 0.5;
    let solid = |x: i32, y: i32| -> bool {
        if x < 0 || x >= sim.w || y < 0 || y >= sim.h {
            return false;
        }
        sim.get(x, y).solid()
    };
    let soil_top = pal.soil_top.to_linear();
    let soil_deep = pal.soil_deep.to_linear();
    let grass = pal.grass.to_linear();
    for y in 0..sim.h {
        for x in 0..sim.w {
            let c = sim.get(x, y);
            let (fx, fy) = (x as f32, y as f32);
            let j = hash(x, y);
            match c {
                Cell::Earth => {
                    let mut depth = 0;
                    while depth < 8 && solid(x, y + depth + 1) {
                        depth += 1;
                    }
                    let t = (depth as f32 / 6.0).min(1.0);
                    let col = soil_top.mix(&soil_deep, t) * (0.92 + j * 0.16);
                    let faces = [
                        true,
                        false,
                        !solid(x + 1, y),
                        !solid(x - 1, y),
                        !solid(x, y + 1),
                        y > 0 && !solid(x, y - 1),
                    ];
                    earth.cuboid(
                        Vec3::new(fx, fy, -d),
                        Vec3::new(fx + 1.0, fy + 1.0, d),
                        col.with_alpha(1.0),
                        faces,
                    );
                    if !solid(x, y + 1) {
                        let g = grass * (0.9 + hash(y, x) * 0.2);
                        let lip = 0.03;
                        earth.cuboid(
                            Vec3::new(fx - lip, fy + 0.86, -d - lip),
                            Vec3::new(fx + 1.0 + lip, fy + 1.1, d + lip),
                            g.with_alpha(1.0),
                            [true, false, !solid(x + 1, y), !solid(x - 1, y), true, true],
                        );
                    }
                }
                Cell::Brick => {
                    let col = pal.brick.to_linear() * (0.9 + j * 0.2);
                    let i = 0.04;
                    earth.cuboid(
                        Vec3::new(fx + i, fy + i, -d + 0.3),
                        Vec3::new(fx + 1.0 - i, fy + 1.0 - i, d - 0.3),
                        col.with_alpha(1.0),
                        [true; 6],
                    );
                }
                Cell::Steel => {
                    let col = pal.steel.to_linear() * (0.9 + j * 0.15);
                    let faces = [
                        true,
                        false,
                        !solid(x + 1, y),
                        !solid(x - 1, y),
                        !solid(x, y + 1),
                        y > 0 && !solid(x, y - 1),
                    ];
                    steel.cuboid(
                        Vec3::new(fx, fy, -d),
                        Vec3::new(fx + 1.0, fy + 1.0, d),
                        col.with_alpha(1.0),
                        faces,
                    );
                    // Rivets on the front face.
                    for (rx, ry) in [(0.2, 0.2), (0.8, 0.2), (0.2, 0.8), (0.8, 0.8)] {
                        let r = 0.06;
                        steel.cuboid(
                            Vec3::new(fx + rx - r, fy + ry - r, d),
                            Vec3::new(fx + rx + r, fy + ry + r, d + 0.05),
                            (col * 1.25).with_alpha(1.0),
                            [true, false, true, true, true, true],
                        );
                    }
                }
                Cell::Hazard => {
                    let above = sim.get(x, y + 1) == Cell::Hazard;
                    let top = if above { fy + 1.0 } else { fy + 0.78 };
                    let col = pal.hazard.to_linear();
                    let side = |xx: i32| !(sim.get(xx, y) == Cell::Hazard || solid(xx, y));
                    haz.cuboid(
                        Vec3::new(fx, fy, -d),
                        Vec3::new(fx + 1.0, top, d),
                        col,
                        [true, false, side(x + 1), side(x - 1), !above, false],
                    );
                }
                Cell::Air => {}
            }
        }
    }
    (earth.into_mesh(), steel.into_mesh(), haz.into_mesh())
}

fn rebuild_terrain(
    mut game: ResMut<Game>,
    q: Query<(&TerrainMesh, &Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
    decor: Query<(Entity, &Decor)>,
    mut commands: Commands,
) {
    if !game.terrain_dirty {
        return;
    }
    game.terrain_dirty = false;
    let pal = palette(game.world);
    let (e, s, h) = build_terrain(&game.sim, &pal);
    let mut parts = [Some(e), Some(s), Some(h)];
    for (t, m) in q.iter() {
        if let (Some(mesh), Some(new)) = (meshes.get_mut(&m.0), parts[t.0].take()) {
            *mesh = new;
        }
    }
    for (ent, d) in decor.iter() {
        if !game.sim.get(d.0, d.1).solid() || game.sim.get(d.0, d.1 + 1).solid() {
            commands.entity(ent).despawn();
        }
    }
}

// ---------- simulation ----------

#[allow(clippy::too_many_arguments)]
fn tick_sim(
    mut commands: Commands,
    time: Res<Time>,
    mut game: ResMut<Game>,
    mut ui: ResMut<UiState>,
    mut sfx: EventWriter<PlaySfx>,
    mut progress: ResMut<Progress>,
    kit: Res<Kit>,
    settings: Res<Settings>,
    mut load: EventWriter<LoadLevel>,
) {
    game.ticking = false;
    let dt = time.delta_secs().min(0.1);
    if game.demo && game.sim.finished && ui.screen != Screen::Play {
        game.demo_wait += dt;
        if game.demo_wait > 2.5 {
            let n = game.demo_next;
            game.demo_next = (n + 7) % 30;
            load.write(LoadLevel {
                world: n / 10,
                index: n % 10,
                demo: true,
            });
        }
        return;
    }
    if !game.running(&ui) || game.sim.finished {
        return;
    }
    game.ticking = true;
    let speed = if game.fast { 3.0 } else { 1.0 };
    game.acc += dt * speed * TPS;
    let mut steps = 0;
    while game.acc >= 1.0 && steps < 12 {
        game.acc -= 1.0;
        steps += 1;
        let g = &mut *game;
        if g.demo || g.autoplay {
            g.player.update(&mut g.sim);
        }
        g.sim.step();
        let events = std::mem::take(&mut g.sim.events);
        let quiet = g.demo;
        for e in events {
            handle_event(&mut commands, g, &e, &kit, &settings, &mut sfx, quiet);
        }
    }
    if game.acc > 1.0 {
        game.acc = 0.0;
    }
    if !game.demo && game.sim.finished && !game.recorded {
        game.recorded = true;
        let (w, i, saved, ok) = (game.world, game.index, game.sim.saved, game.sim.success());
        progress.record(w, i, saved, ok);
        sfx.write(PlaySfx(if ok { Sfx::Win } else { Sfx::Lose }));
        ui.overlay = Overlay::Results;
        ui.dirty = true;
    }
}

fn handle_event(
    commands: &mut Commands,
    g: &mut Game,
    e: &Event,
    kit: &Kit,
    settings: &Settings,
    sfx: &mut EventWriter<PlaySfx>,
    quiet: bool,
) {
    let world = g.world;
    let soil = ["dirt", "snow", "ash"][world];
    let mut play = |s: Sfx| {
        if !quiet {
            sfx.write(PlaySfx(s));
        }
    };
    let n = settings.particles;
    match e {
        Event::CellChanged(..) => g.terrain_dirty = true,
        Event::Placed(x, y) => {
            play(Sfx::Build);
            burst(
                commands,
                kit,
                "brick",
                cell_center(*x, *y),
                3 * n,
                2.0,
                0.08,
            );
        }
        Event::Dug(x, y) => {
            play(Sfx::Dig);
            burst(commands, kit, soil, cell_center(*x, *y), 4 * n, 3.0, 0.1);
        }
        Event::Spawned(_) => play(Sfx::Spawn),
        Event::Landed(_) => {}
        Event::Assigned { .. } => play(Sfx::Assign),
        Event::Saved(id) => {
            play(Sfx::Saved);
            if let Some(w) = g.sim.walkers.get(*id as usize) {
                let p = Vec3::new(w.x as f32 + 0.5, w.y as f32 + 1.0, 0.0);
                for c in ["pink", "mint", "violet", "pollen"] {
                    burst(commands, kit, c, p, 2 * n, 3.0, 0.07);
                }
            }
        }
        Event::Exploded(x, y) => {
            play(Sfx::Boom);
            let p = Vec3::new(*x as f32 + 0.5, *y as f32 + 0.5, 0.0);
            burst(commands, kit, "spark", p, 8 * n, 7.0, 0.12);
            burst(commands, kit, soil, p, 8 * n, 6.0, 0.16);
        }
        Event::Died { x, y, kind, .. } => {
            let p = Vec3::new(*x as f32 + 0.5, *y as f32 + 0.3, 0.0);
            match kind {
                Death::Hazard => {
                    play(Sfx::Splash);
                    play(Sfx::Gulp);
                    burst(
                        commands,
                        kit,
                        if world == 2 { "lava" } else { "water" },
                        p,
                        6 * n,
                        4.0,
                        0.1,
                    );
                }
                Death::Splat => {
                    play(Sfx::Splat);
                    play(Sfx::Boing);
                    burst(commands, kit, "coral", p, 6 * n, 3.5, 0.1);
                }
                Death::Fell => {}
                Death::Burst => {
                    play(Sfx::Whee);
                    burst(commands, kit, "coral", p, 4 * n, 5.0, 0.1);
                }
            }
        }
    }
}

fn cell_center(x: i32, y: i32) -> Vec3 {
    Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 0.0)
}

fn burst(
    commands: &mut Commands,
    kit: &Kit,
    mat: &str,
    at: Vec3,
    count: usize,
    speed: f32,
    size: f32,
) {
    let Some(m) = kit.particle.get(mat) else {
        return;
    };
    let mut r = Rng((at.x * 1000.0 + at.y * 77.0) as u32 | 1);
    for _ in 0..count {
        let dir =
            Vec3::new(r.f() - 0.5, r.f() * 0.9 + 0.2, (r.f() - 0.5) * 0.8).normalize_or_zero();
        let life = 0.5 + r.f() * 0.6;
        let s = size * (0.6 + r.f() * 0.8);
        commands.spawn((
            LevelEntity,
            Particle {
                vel: dir * speed * (0.5 + r.f()),
                life,
                max: life,
                gravity: 9.0,
                size: s,
            },
            Mesh3d(kit.sphere.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(at).with_scale(Vec3::splat(s)),
            NotShadowCaster,
        ));
    }
}

fn update_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Particle, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut p, mut t) in q.iter_mut() {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        let g = p.gravity;
        p.vel.y -= g * dt;
        t.translation += p.vel * dt;
        t.scale = Vec3::splat(p.size * (p.life / p.max).sqrt());
    }
}

#[allow(clippy::too_many_arguments)]
fn ambient_particles(
    mut commands: Commands,
    time: Res<Time>,
    game: Res<Game>,
    settings: Res<Settings>,
    kit: Res<Kit>,
    rig: Res<CamRig>,
    q: Query<(), With<Ambient>>,
    mut acc: Local<f32>,
    mut seed: Local<u32>,
) {
    if settings.particles < 2 {
        return;
    }
    let cap = if settings.particles >= 3 { 160 } else { 70 };
    let dt = time.delta_secs().min(0.1);
    *acc += dt * if settings.particles >= 3 { 30.0 } else { 14.0 };
    let mut r = Rng(*seed | 1);
    let mut count = q.iter().len();
    while *acc > 1.0 {
        *acc -= 1.0;
        if count >= cap {
            *acc = 0.0;
            break;
        }
        let span = rig.dist * 0.9;
        let x = rig.target.x + (r.f() - 0.5) * span * 1.6;
        let z = -6.0 + r.f() * 9.0;
        let (mat, y, vel, grav, size) = match game.world {
            0 => (
                "pollen",
                rig.target.y + (r.f() - 0.3) * span * 0.6,
                Vec3::new(0.4 + r.f() * 0.4, 0.15, 0.0),
                -0.05,
                0.035,
            ),
            1 => (
                "snow",
                rig.target.y + span * 0.45,
                Vec3::new(0.3, -1.2 - r.f(), 0.0),
                0.0,
                0.05,
            ),
            _ => (
                "spark",
                rig.target.y - span * 0.3,
                Vec3::new(0.2, 1.0 + r.f() * 1.5, 0.0),
                -0.2,
                0.04,
            ),
        };
        let life = 5.0 + r.f() * 4.0;
        commands.spawn((
            LevelEntity,
            Ambient,
            Particle {
                vel,
                life,
                max: life * 1.4,
                gravity: grav,
                size,
            },
            Mesh3d(kit.sphere.clone()),
            MeshMaterial3d(kit.particle[mat].clone()),
            Transform::from_xyz(x, y, z).with_scale(Vec3::splat(size)),
            NotShadowCaster,
        ));
        count += 1;
    }
    *seed = r.0;
}

// ---------- walkers ----------

fn spawn_walker(commands: &mut Commands, kit: &Kit, id: u32) -> Entity {
    let sp = || kit.sphere.clone();
    let cap = || kit.capsule.clone();
    let hair = kit.petal.clone();
    commands
        .spawn((
            LevelEntity,
            WalkerVis {
                id,
                yaw: FRAC_PI_2,
                phase: id as f32 * 1.7,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|p| {
            // Hips sit at y=0.24. Upper body: shirt, head, hair, face and arms.
            p.spawn((
                Part(PartKind::Body),
                Transform::from_xyz(0.0, 0.24, 0.0),
                Visibility::default(),
            ))
            .with_children(|b| {
                b.spawn((
                    Mesh3d(cap()),
                    MeshMaterial3d(kit.body.clone()),
                    Transform::from_xyz(0.0, 0.105, 0.0).with_scale(Vec3::new(0.075, 0.054, 0.058)),
                ));
                b.spawn((
                    Mesh3d(cap()),
                    MeshMaterial3d(kit.legs.clone()),
                    Transform::from_xyz(0.0, 0.01, 0.0).with_scale(Vec3::new(0.072, 0.012, 0.056)),
                ));
                // Neck: joins the head to the shirt, so the head does not float.
                b.spawn((
                    Mesh3d(cap()),
                    MeshMaterial3d(kit.skin.clone()),
                    Transform::from_xyz(0.0, 0.2, 0.0).with_scale(Vec3::new(0.03, 0.02, 0.03)),
                ));
                b.spawn((
                    Mesh3d(sp()),
                    MeshMaterial3d(kit.skin.clone()),
                    Transform::from_xyz(0.0, 0.285, 0.0).with_scale(Vec3::new(0.075, 0.08, 0.072)),
                ));
                // Brown hair: a cap plus a tall pompadour that zigzags like a "Z" seen from
                // the side: forward over the brow, back up, then forward again on top.
                b.spawn((
                    Mesh3d(sp()),
                    MeshMaterial3d(hair.clone()),
                    Transform::from_xyz(0.0, 0.305, -0.014)
                        .with_scale(Vec3::new(0.079, 0.062, 0.076)),
                ));
                for (y, z, tilt, sx, sy, sz) in [
                    (0.365f32, 0.02f32, FRAC_PI_2, 0.07f32, 0.053f32, 0.032f32),
                    (0.415, 0.025, -0.965, 0.064, 0.057, 0.03),
                    (0.468, 0.045, 1.5, 0.058, 0.06, 0.03),
                ] {
                    b.spawn((
                        Mesh3d(cap()),
                        MeshMaterial3d(hair.clone()),
                        Transform::from_xyz(0.0, y, z)
                            .with_rotation(Quat::from_rotation_x(tilt))
                            .with_scale(Vec3::new(sx, sy, sz)),
                    ));
                }
                for s in [-1.0f32, 1.0] {
                    b.spawn((
                        Mesh3d(sp()),
                        MeshMaterial3d(hair.clone()),
                        Transform::from_xyz(s * 0.068, 0.29, -0.01)
                            .with_scale(Vec3::new(0.018, 0.04, 0.03)),
                    ));
                }
                for s in [-1.0f32, 1.0] {
                    b.spawn((
                        Mesh3d(sp()),
                        MeshMaterial3d(kit.white.clone()),
                        Transform::from_xyz(s * 0.03, 0.29, 0.062)
                            .with_scale(Vec3::new(0.02, 0.025, 0.015)),
                    ));
                    b.spawn((
                        Mesh3d(sp()),
                        MeshMaterial3d(kit.black.clone()),
                        Transform::from_xyz(s * 0.029, 0.288, 0.074).with_scale(Vec3::splat(0.011)),
                    ));
                }
                b.spawn((
                    Mesh3d(sp()),
                    MeshMaterial3d(kit.skin.clone()),
                    Transform::from_xyz(0.0, 0.27, 0.074)
                        .with_scale(Vec3::new(0.012, 0.014, 0.012)),
                ));
                b.spawn((
                    Part(PartKind::Helmet),
                    Mesh3d(sp()),
                    MeshMaterial3d(kit.helmet.clone()),
                    Transform::from_xyz(0.0, 0.33, 0.0).with_scale(Vec3::new(0.09, 0.062, 0.09)),
                    Visibility::Hidden,
                ));
                b.spawn((
                    Part(PartKind::Band),
                    Mesh3d(kit.torus.clone()),
                    MeshMaterial3d(kit.band.clone()),
                    Transform::from_xyz(0.0, 0.05, 0.0).with_scale(Vec3::new(0.08, 0.1, 0.064)),
                    Visibility::Hidden,
                ));
                // Arms: shoulder pivot, upper arm, elbow pivot, forearm and hand.
                for (arm, fore, s) in [
                    (PartKind::ArmL, PartKind::ForeL, -1.0f32),
                    (PartKind::ArmR, PartKind::ForeR, 1.0),
                ] {
                    b.spawn((
                        Part(arm),
                        Transform::from_xyz(s * 0.088, 0.17, 0.0),
                        Visibility::default(),
                    ))
                    .with_children(|a| {
                        a.spawn((
                            Mesh3d(cap()),
                            MeshMaterial3d(kit.body.clone()),
                            Transform::from_xyz(0.0, -0.035, 0.0)
                                .with_scale(Vec3::new(0.022, 0.022, 0.022)),
                        ));
                        a.spawn((
                            Part(fore),
                            Transform::from_xyz(0.0, -0.07, 0.0),
                            Visibility::default(),
                        ))
                        .with_children(|f| {
                            f.spawn((
                                Mesh3d(cap()),
                                MeshMaterial3d(kit.skin.clone()),
                                Transform::from_xyz(0.0, -0.03, 0.0)
                                    .with_scale(Vec3::new(0.018, 0.02, 0.018)),
                            ));
                            f.spawn((
                                Mesh3d(sp()),
                                MeshMaterial3d(kit.skin.clone()),
                                Transform::from_xyz(0.0, -0.07, 0.0).with_scale(Vec3::splat(0.024)),
                            ));
                        });
                    });
                }
            });
            // Legs: hip pivot, thigh, knee pivot, shin and boot.
            for (leg, shin, s) in [
                (PartKind::LegL, PartKind::ShinL, -1.0f32),
                (PartKind::LegR, PartKind::ShinR, 1.0),
            ] {
                p.spawn((
                    Part(leg),
                    Transform::from_xyz(s * 0.04, 0.24, 0.0),
                    Visibility::default(),
                ))
                .with_children(|l| {
                    l.spawn((
                        Mesh3d(cap()),
                        MeshMaterial3d(kit.legs.clone()),
                        Transform::from_xyz(0.0, -0.06, 0.0)
                            .with_scale(Vec3::new(0.03, 0.035, 0.03)),
                    ));
                    l.spawn((
                        Part(shin),
                        Transform::from_xyz(0.0, -0.12, 0.0),
                        Visibility::default(),
                    ))
                    .with_children(|k| {
                        k.spawn((
                            Mesh3d(cap()),
                            MeshMaterial3d(kit.legs.clone()),
                            Transform::from_xyz(0.0, -0.05, 0.0)
                                .with_scale(Vec3::new(0.026, 0.03, 0.026)),
                        ));
                        k.spawn((
                            Mesh3d(sp()),
                            MeshMaterial3d(kit.feet.clone()),
                            Transform::from_xyz(0.0, -0.108, 0.022)
                                .with_scale(Vec3::new(0.032, 0.02, 0.055)),
                        ));
                    });
                });
            }
            p.spawn((
                Part(PartKind::Parasol),
                Transform::from_xyz(0.0, 0.62, 0.0),
                Visibility::Hidden,
            ))
            .with_children(|q| {
                q.spawn((
                    Mesh3d(kit.cyl.clone()),
                    MeshMaterial3d(kit.feet.clone()),
                    Transform::from_xyz(0.0, 0.1, 0.0).with_scale(Vec3::new(0.012, 0.3, 0.012)),
                ));
                q.spawn((
                    Mesh3d(kit.cone.clone()),
                    MeshMaterial3d(kit.leaf.clone()),
                    Transform::from_xyz(0.0, 0.28, 0.0).with_scale(Vec3::new(0.4, 0.16, 0.4)),
                ));
            });
            p.spawn((
                Part(PartKind::Carry),
                Mesh3d(kit.cube.clone()),
                MeshMaterial3d(kit.helmet.clone()),
                Transform::from_xyz(0.0, 0.33, 0.14).with_scale(Vec3::splat(0.1)),
                Visibility::Hidden,
            ));
            p.spawn((
                Part(PartKind::Bomb),
                Mesh3d(sp()),
                MeshMaterial3d(kit.bomb.clone()),
                Transform::from_xyz(0.0, 0.92, 0.0).with_scale(Vec3::splat(0.07)),
                Visibility::Hidden,
                NotShadowCaster,
            ));
        })
        .id()
}

const WALKER_SCALE: f32 = 1.7;

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_walkers(
    mut commands: Commands,
    game: Res<Game>,
    kit: Res<Kit>,
    mut vis: ResMut<VisMap>,
    mut vpos: ResMut<VisPos>,
    time: Res<Time>,
    mut roots: Query<(&mut WalkerVis, &mut Transform, &Children), Without<Part>>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility), Without<WalkerVis>>,
    children: Query<&Children>,
    mut ring: Query<
        (&mut Transform, &mut Visibility),
        (With<HoverRing>, Without<WalkerVis>, Without<Part>),
    >,
) {
    let sim = &game.sim;
    let alpha = game.acc.clamp(0.0, 1.0);
    let t = time.elapsed_secs();
    let dt = time.delta_secs();
    let speed = if game.running_any() {
        if game.fast {
            3.0
        } else {
            1.0
        }
    } else {
        0.0
    };
    vpos.0.clear();
    for w in &sim.walkers {
        let present = vis.0.get(&w.id).copied();
        if w.active() && present.is_none() {
            let e = spawn_walker(&mut commands, &kit, w.id);
            vis.0.insert(w.id, e);
        } else if !w.active() {
            if let Some(e) = present {
                vis.0.remove(&w.id);
                match w.death {
                    // Failed rescues get a cartoon send-off before they vanish.
                    Some(kind) => {
                        let side = if w.id % 2 == 0 { 1.0 } else { -1.0 };
                        commands.entity(e).insert(Doomed {
                            kind,
                            t: 0.0,
                            vel: Vec3::new(side * 1.6, 7.5, 5.0),
                            base: Vec3::ZERO,
                        });
                    }
                    None => commands.entity(e).despawn(),
                }
            }
        }
    }
    let k = 1.0 - (-dt * 16.0).exp();
    for (mut wv, mut tf, kids) in roots.iter_mut() {
        let Some(w) = sim.walkers.get(wv.id as usize) else {
            continue;
        };
        if !w.active() {
            continue;
        }
        let p = w.progress(alpha);
        let a = Vec3::new(w.from.0 as f32 + 0.5, w.from.1 as f32, 0.0);
        let b = Vec3::new(w.x as f32 + 0.5, w.y as f32, 0.0);
        let moving = a != b;
        let walking_motion = matches!(
            w.state,
            State::Walking
                | State::Bridge
                | State::Tunnel
                | State::Stairs
                | State::Falling
                | State::Climbing
        );
        let mut pos = if walking_motion {
            a.lerp(b, p)
        } else {
            a.lerp(b, p * p * (3.0 - 2.0 * p))
        };
        if moving && b.y > a.y && w.state == State::Walking {
            pos.y += (p * PI).sin() * 0.12;
        }
        let dir = w.dir as f32;
        let mut target_yaw = dir * FRAC_PI_2;
        let mut scale = Vec3::ONE;
        match w.state {
            State::Climbing => pos.x += dir * 0.3,
            State::Blocking => target_yaw = 0.0,
            State::Exiting => {
                target_yaw = (t * 8.0) % TAU;
                scale = Vec3::splat((1.0 - p).max(0.05));
                pos.y += p * 0.8;
            }
            State::Drill => target_yaw = 0.0,
            State::Falling if w.fall > MAX_SAFE_FALL && !w.glider => {
                // Doomed fall: spin and flail all the way down.
                target_yaw = t * 13.0 + wv.id as f32;
                wv.yaw = target_yaw;
            }
            _ => {}
        }
        if w.period == 4 && w.state == State::Walking && !moving {
            let s = (p * PI).sin() * 0.12;
            scale = Vec3::new(1.0 + s, 1.0 - s, 1.0 + s);
        }
        let mut dy = target_yaw - wv.yaw;
        if w.state != State::Exiting {
            while dy > PI {
                dy -= TAU;
            }
            while dy < -PI {
                dy += TAU;
            }
            wv.yaw += dy * (1.0 - (-dt * 12.0).exp());
        } else {
            wv.yaw = target_yaw;
        }
        let horizontal = moving && a.y == b.y || (moving && w.state == State::Walking);
        let striding = horizontal
            && matches!(
                w.state,
                State::Walking | State::Bridge | State::Stairs | State::Tunnel
            );
        if striding {
            // Phase follows the distance walked, so feet never slide.
            let cells_per_sec = TPS / w.period.max(1) as f32;
            wv.phase += dt * speed * cells_per_sec * 5.4;
        }
        tf.translation = pos;
        tf.rotation = Quat::from_rotation_y(wv.yaw);
        tf.scale = scale * WALKER_SCALE;
        vpos.0.insert(wv.id as usize, pos);

        let ph = wv.phase;
        let gliding = w.glider && w.state == State::Falling && w.fall > 1;
        let falling = w.state == State::Falling && w.fall > 1 && !w.glider;
        let working = matches!(
            w.state,
            State::Stairs | State::Bridge | State::Tunnel | State::Drill
        );
        let rx = Quat::from_rotation_x;
        let rz = Quat::from_rotation_z;
        // Target joint angles for this frame.
        let (hip_l, hip_r, knee_l, knee_r, sh_l, sh_r, el_l, el_r, lean, bob) = if striding {
            let s = ph.sin();
            let kl = (ph + 1.2).sin().max(0.0);
            let kr = (ph + 1.2 + PI).sin().max(0.0);
            let arm = if matches!(w.state, State::Stairs | State::Bridge) {
                0.0
            } else {
                0.5
            };
            (
                rx(-s * 0.6),
                rx(s * 0.6),
                rx(kl * 1.0),
                rx(kr * 1.0),
                rx(s * arm),
                rx(-s * arm),
                rx(-0.35),
                rx(-0.35),
                0.1,
                (2.0 * ph).cos().abs() * 0.012,
            )
        } else {
            match w.state {
                State::Falling if gliding => {
                    let sw = (t * 3.0 + wv.id as f32).sin() * 0.25;
                    (
                        rx(sw),
                        rx(-sw),
                        rx(0.3),
                        rx(0.3),
                        rx(-2.9) * rz(0.15),
                        rx(-2.9) * rz(-0.15),
                        rx(0.0),
                        rx(0.0),
                        0.0,
                        0.0,
                    )
                }
                State::Falling if falling => {
                    let f = (t * 18.0 + wv.id as f32).sin();
                    (
                        rx(f * 0.4),
                        rx(-f * 0.4),
                        rx(0.5),
                        rx(0.5),
                        rz(-2.6 - f * 0.3),
                        rz(2.6 + f * 0.3),
                        rx(-0.2),
                        rx(-0.2),
                        0.0,
                        0.0,
                    )
                }
                State::Blocking => (
                    rz(-0.12),
                    rz(0.12),
                    rx(0.0),
                    rx(0.0),
                    rz(-1.45),
                    rz(1.45),
                    rx(0.0),
                    rx(0.0),
                    0.0,
                    0.0,
                ),
                State::Climbing => {
                    let c = (t * 10.0).sin();
                    (
                        rx(-0.9 + c * 0.35),
                        rx(-0.9 - c * 0.35),
                        rx(1.2),
                        rx(1.2),
                        rx(-2.7 + c * 0.4),
                        rx(-2.7 - c * 0.4),
                        rx(-0.3),
                        rx(-0.3),
                        -0.2,
                        0.0,
                    )
                }
                State::Tunnel => {
                    let c = (t * 14.0).sin();
                    (
                        rx(-0.2),
                        rx(0.3),
                        rx(0.3),
                        rx(0.2),
                        rx(-1.5 + c * 0.6),
                        rx(-1.5 - c * 0.6),
                        rx(-0.2),
                        rx(-0.2),
                        0.2,
                        0.0,
                    )
                }
                State::Drill => {
                    let c = (t * 16.0).sin();
                    (
                        rx(-0.6),
                        rx(-0.6),
                        rx(1.1),
                        rx(1.1),
                        rx(-0.9 + c * 0.35),
                        rx(-0.9 + c * 0.35),
                        rx(-0.6),
                        rx(-0.6),
                        0.35,
                        c.abs() * 0.01,
                    )
                }
                State::Stairs | State::Bridge => (
                    rx(0.0),
                    rx(0.0),
                    rx(0.0),
                    rx(0.0),
                    rx(-1.0),
                    rx(-1.0),
                    rx(-0.5),
                    rx(-0.5),
                    0.15,
                    0.0,
                ),
                State::Exiting => (
                    rx(0.0),
                    rx(0.0),
                    rx(0.0),
                    rx(0.0),
                    rz(-2.7),
                    rz(2.7),
                    rx(0.0),
                    rx(0.0),
                    0.0,
                    0.0,
                ),
                _ => {
                    let br = (t * 2.0 + wv.id as f32).sin();
                    (
                        rx(0.0),
                        rx(0.0),
                        rx(0.0),
                        rx(0.0),
                        rz(-0.08 - br * 0.02),
                        rz(0.08 + br * 0.02),
                        rx(-0.15),
                        rx(-0.15),
                        0.0,
                        br * 0.004,
                    )
                }
            }
        };
        let mut stack: Vec<Entity> = kids.iter().collect();
        while let Some(c) = stack.pop() {
            if let Ok(ch) = children.get(c) {
                stack.extend(ch.iter());
            }
            let Ok((part, mut pt, mut pv)) = parts.get_mut(c) else {
                continue;
            };
            let mut joint = |q: Quat| pt.rotation = pt.rotation.slerp(q, k);
            match part.0 {
                PartKind::Body => {
                    joint(rx(lean));
                    pt.translation.y = 0.24 + bob;
                }
                PartKind::LegL => joint(hip_l),
                PartKind::LegR => joint(hip_r),
                PartKind::ShinL => joint(knee_l),
                PartKind::ShinR => joint(knee_r),
                PartKind::ArmL => joint(sh_l),
                PartKind::ArmR => joint(sh_r),
                PartKind::ForeL => joint(el_l),
                PartKind::ForeR => joint(el_r),
                PartKind::Parasol => {
                    *pv = if w.glider {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                    pt.scale = if gliding {
                        Vec3::ONE
                    } else {
                        Vec3::new(0.3, 0.8, 0.3)
                    };
                    pt.translation = if gliding {
                        Vec3::new(0.0, 0.6, 0.0)
                    } else {
                        Vec3::new(0.0, 0.3, -0.09)
                    };
                }
                PartKind::Helmet => {
                    *pv = if working {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    }
                }
                PartKind::Band => {
                    *pv = if w.climber {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    }
                }
                PartKind::Carry => {
                    *pv = if matches!(w.state, State::Stairs | State::Bridge) {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    }
                }
                PartKind::Bomb => {
                    if let Some(left) = w.burst {
                        *pv = Visibility::Inherited;
                        let urgency = 1.0 - left as f32 / BURST_TICKS as f32;
                        let pulse = (t * (6.0 + urgency * 20.0)).sin() * 0.02;
                        pt.scale = Vec3::splat(0.06 + urgency * 0.04 + pulse);
                    } else {
                        *pv = Visibility::Hidden;
                    }
                }
            }
        }
    }
    if let Ok((mut rt, mut rv)) = ring.single_mut() {
        if let Some(pos) = game
            .hovered
            .filter(|_| !game.demo)
            .and_then(|i| vpos.0.get(&i))
        {
            rt.translation = *pos + Vec3::Y * 0.03;
            rt.rotation = Quat::from_rotation_y(t * 2.0);
            *rv = Visibility::Visible;
        } else {
            *rv = Visibility::Hidden;
        }
    }
}

#[allow(clippy::type_complexity)]
fn animate_doomed(
    mut commands: Commands,
    time: Res<Time>,
    game: Res<Game>,
    mut q: Query<(Entity, &mut Doomed, &mut Transform, &Children), Without<Part>>,
    mut parts: Query<(&Part, &mut Transform), Without<Doomed>>,
    children: Query<&Children>,
) {
    let dt = time.delta_secs().min(0.05) * if game.fast { 1.5 } else { 1.0 };
    let lava = game.world == 2;
    for (e, mut d, mut tf, kids) in q.iter_mut() {
        if d.t == 0.0 {
            d.base = tf.translation;
        }
        d.t += dt;
        let t = d.t;
        let s = WALKER_SCALE;
        let base = d.base;
        let arms: (Quat, Quat);
        let mut legs = (Quat::IDENTITY, Quat::IDENTITY);
        let flail = |f: f32, amp: f32| {
            (
                Quat::from_rotation_z(-2.5 + (t * f).sin() * amp),
                Quat::from_rotation_z(2.5 - (t * f + 1.3).sin() * amp),
            )
        };
        let kick = |f: f32| {
            (
                Quat::from_rotation_x((t * f).sin() * 0.9),
                Quat::from_rotation_x(-(t * f).sin() * 0.9),
            )
        };
        let end = match d.kind {
            Death::Splat => {
                // Pancake, wobble, then peel off and flutter away like paper.
                if t < 0.9 {
                    let k = (t / 0.08).min(1.0);
                    let w = (t * 28.0).sin() * (-2.5 * t).exp();
                    tf.scale = Vec3::new(
                        1.0 + k * (0.9 + 0.25 * w),
                        1.0 - k * (0.85 - 0.06 * w),
                        1.0 + k * (0.9 + 0.25 * w),
                    ) * s;
                    tf.translation = base;
                    arms = (Quat::from_rotation_z(-1.5), Quat::from_rotation_z(1.5));
                    legs = (Quat::from_rotation_z(-0.7), Quat::from_rotation_z(0.7));
                } else {
                    let u = t - 0.9;
                    tf.translation = base + Vec3::new((u * 5.0).sin() * 0.35, u * 1.3, 0.3);
                    tf.rotation =
                        Quat::from_rotation_x(-1.3) * Quat::from_rotation_z((u * 7.0).sin() * 0.6);
                    tf.scale = Vec3::new(1.9, 0.15, 1.9) * s * (1.0 - u / 1.0).max(0.0);
                    arms = (Quat::from_rotation_z(-1.5), Quat::from_rotation_z(1.5));
                }
                1.9
            }
            Death::Hazard => {
                // Shocked hop, frantic flailing, then a slow sink with one last wave.
                let hop = if lava {
                    (t * 14.0).sin().abs() * 0.35 * (1.0 - t / 0.8).max(0.0)
                } else {
                    (t / 0.3 * PI).sin().max(0.0) * 0.45 * (t < 0.3) as u8 as f32
                };
                let sink = (t - 0.4).max(0.0) * 0.75;
                tf.translation = base + Vec3::new((t * 9.0).sin() * 0.05, hop - sink, 0.0);
                tf.rotation =
                    Quat::from_rotation_y(if lava { t * 9.0 } else { (t * 6.0).sin() * 0.5 });
                arms = flail(26.0, 0.7);
                legs = kick(30.0);
                tf.scale = Vec3::splat(s);
                1.9
            }
            Death::Fell => {
                // Cartwheel off into the void.
                d.vel.y -= 14.0 * dt;
                let v = d.vel.y;
                tf.translation += Vec3::new(0.0, v * dt, 0.0);
                tf.rotation = Quat::from_rotation_z(t * 12.0);
                arms = flail(30.0, 0.8);
                legs = kick(25.0);
                1.4
            }
            Death::Burst => {
                // Launched skyward and toward the camera, spinning like a firework.
                let g = 9.0;
                d.vel.y -= g * dt;
                let v = d.vel;
                tf.translation += v * dt;
                tf.rotation = Quat::from_euler(EulerRot::XYZ, t * 9.0, t * 4.0, t * 13.0);
                tf.scale = Vec3::splat(s * (1.0 + t * 0.6));
                arms = flail(32.0, 0.9);
                legs = kick(28.0);
                1.8
            }
        };
        if t > end {
            commands.entity(e).despawn();
            continue;
        }
        let mut stack: Vec<Entity> = kids.iter().collect();
        while let Some(c) = stack.pop() {
            if let Ok(ch) = children.get(c) {
                stack.extend(ch.iter());
            }
            let Ok((part, mut pt)) = parts.get_mut(c) else {
                continue;
            };
            match part.0 {
                PartKind::ArmL => pt.rotation = arms.0,
                PartKind::ArmR => pt.rotation = arms.1,
                PartKind::LegL => pt.rotation = legs.0,
                PartKind::LegR => pt.rotation = legs.1,
                _ => {}
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn animate_props(
    time: Res<Time>,
    mut spin: Query<(&Spin, &mut Transform), Without<Bob>>,
    mut bob: Query<(&Bob, &mut Transform), Without<Spin>>,
    mut haz: Query<&mut Transform, (With<HazardSurface>, Without<Spin>, Without<Bob>)>,
) {
    let t = time.elapsed_secs();
    for (s, mut tf) in spin.iter_mut() {
        let axis = if tf.rotation.mul_vec3(Vec3::Y).y.abs() > 0.5 {
            Vec3::Y
        } else {
            Vec3::Z
        };
        tf.rotate_axis(Dir3::new(axis).unwrap_or(Dir3::Y), s.0 * time.delta_secs());
    }
    for (b, mut tf) in bob.iter_mut() {
        tf.translation.y = b.base + (t * b.speed + b.base).sin() * b.amp;
    }
    for mut tf in haz.iter_mut() {
        tf.translation.y = (t * 1.6).sin() * 0.04;
    }
}

// ---------- camera ----------

#[allow(clippy::too_many_arguments)]
fn camera_input(
    mut rig: ResMut<CamRig>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut motion: EventReader<MouseMotion>,
    mut wheel: EventReader<MouseWheel>,
    time: Res<Time>,
    game: Res<Game>,
    ui: Res<UiState>,
    touches: Res<Touches>,
    mut touch: ResMut<TouchState>,
    ui_hits: Query<&Interaction>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let in_play = ui.screen == Screen::Play && ui.overlay == Overlay::None;
    if !in_play {
        motion.clear();
        wheel.clear();
        touch.pinch = None;
        touch.moved = false;
        touch.on_ui = false;
        if game.demo {
            // Follow the crowd in the attract demo.
            let alive: Vec<f32> = game
                .sim
                .walkers
                .iter()
                .filter(|w| w.active())
                .map(|w| w.x as f32)
                .collect();
            if !alive.is_empty() {
                let mx = alive.iter().sum::<f32>() / alive.len() as f32;
                rig.goal_target.x += (mx + 4.0 - rig.goal_target.x) * (1.0 - (-dt * 0.4).exp());
            }
            rig.goal_yaw = -0.25 + (time.elapsed_secs() * 0.1).sin() * 0.12;
        }
        return;
    }
    let pan = rig.dist * 0.9 * dt;
    let mut d = Vec2::ZERO;
    if keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        d.x -= pan;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        d.x += pan;
    }
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        d.y += pan;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        d.y -= pan;
    }
    if mouse.any_pressed([MouseButton::Right, MouseButton::Middle]) {
        for m in motion.read() {
            d.x -= m.delta.x * rig.dist * 0.0016;
            d.y += m.delta.y * rig.dist * 0.0016;
        }
    } else {
        motion.clear();
    }
    // Touch: one finger drags the view, two fingers pinch to zoom, a short tap assigns a skill.
    let active: Vec<Vec2> = touches.iter().map(|t| t.position()).collect();
    for t in touches.iter_just_pressed() {
        if active.len() == 1 {
            touch.start = t.position();
            touch.last = t.position();
            touch.start_time = now;
            touch.moved = false;
            touch.on_ui = ui_hits.iter().any(|i| *i != Interaction::None);
        }
    }
    if active.len() == 1 {
        let p = active[0];
        let was_pinch = touch.pinch.take().is_some();
        let delta = if was_pinch {
            Vec2::ZERO
        } else {
            p - touch.last
        };
        touch.last = p;
        if p.distance(touch.start) > 14.0 {
            touch.moved = true;
        }
        if touch.moved && !touch.on_ui {
            d.x -= delta.x * rig.dist * 0.0016;
            d.y += delta.y * rig.dist * 0.0016;
        }
    } else if active.len() == 2 {
        let span = active[0].distance(active[1]).max(1.0);
        if let Some(prev) = touch.pinch {
            rig.goal_dist = (rig.goal_dist * prev / span).clamp(8.0, 140.0);
        }
        touch.pinch = Some(span);
        touch.moved = true;
        touch.last = (active[0] + active[1]) * 0.5;
    } else {
        touch.pinch = None;
    }
    for t in touches.iter_just_released() {
        if !touch.moved && !touch.on_ui && now - touch.start_time < 0.5 {
            touch.tap = Some(t.position());
        }
    }
    for w in wheel.read() {
        let s = if w.unit == bevy::input::mouse::MouseScrollUnit::Line {
            w.y
        } else {
            w.y / 40.0
        };
        rig.goal_dist = (rig.goal_dist * 0.88f32.powf(s)).clamp(8.0, 140.0);
    }
    if keys.pressed(KeyCode::KeyQ) {
        rig.goal_yaw -= dt * 0.8;
    }
    if keys.pressed(KeyCode::KeyE) {
        rig.goal_yaw += dt * 0.8;
    }
    rig.goal_yaw = rig.goal_yaw.clamp(-0.7, 0.7);
    if keys.just_pressed(KeyCode::KeyC) {
        rig.goal_yaw = 0.0;
    }
    let yaw = rig.yaw;
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    rig.goal_target += right * d.x + Vec3::Y * d.y;
    let b = rig.bounds;
    rig.goal_target.x = rig.goal_target.x.clamp(-2.0, b.x + 2.0);
    rig.goal_target.y = rig.goal_target.y.clamp(0.0, b.y);
}

fn camera_apply(
    mut rig: ResMut<CamRig>,
    time: Res<Time>,
    mut cam: Query<&mut Transform, With<MainCam>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut aspect_k: Local<f32>,
    game: Res<Game>,
) {
    // Narrow or square screens (portrait phones, unfolded foldables) pull the camera back so
    // about as much of the level stays in view; this re-fits instantly on fold or rotate.
    let (aspect, short) = windows
        .single()
        .map(|w| (w.width() / w.height().max(1.0), w.width().min(w.height())))
        .unwrap_or((16.0 / 9.0, 900.0));
    // Phones: zoom in so the zemmings stay big enough to see and tap (drag to pan).
    let small = if game.demo {
        1.0
    } else {
        0.55 + 0.45 * ((short - 420.0) / 380.0).clamp(0.0, 1.0)
    };
    rig.small = small;
    let target_k = (1.6 / aspect).max(1.0).powf(0.75) * small;
    if *aspect_k == 0.0 || (*aspect_k - target_k).abs() > 0.3 {
        *aspect_k = target_k;
    }
    *aspect_k += (target_k - *aspect_k) * (1.0 - (-time.delta_secs() * 8.0).exp());
    let k = 1.0 - (-time.delta_secs() * 6.0).exp();
    let gt = rig.goal_target;
    let gd = rig.goal_dist;
    let gy = rig.goal_yaw;
    rig.target = rig.target.lerp(gt, k);
    rig.dist += (gd - rig.dist) * k;
    rig.yaw += (gy - rig.yaw) * k;
    if let Ok(mut tf) = cam.single_mut() {
        let rot = Quat::from_euler(EulerRot::YXZ, rig.yaw, rig.pitch, 0.0);
        tf.translation = rig.target + rot * Vec3::new(0.0, 0.0, rig.dist * *aspect_k);
        tf.look_at(rig.target, Vec3::Y);
    }
}

// ---------- input ----------

fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[allow(clippy::too_many_arguments)]
fn pick_and_assign(
    mut game: ResMut<Game>,
    ui: Res<UiState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    view: Res<RenderView>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut touch: ResMut<TouchState>,
    ui_hits: Query<&Interaction>,
    vpos: Res<VisPos>,
    mut sfx: EventWriter<PlaySfx>,
) {
    game.hovered = None;
    let tap = touch.tap.take();
    if game.demo || ui.screen != Screen::Play || ui.overlay != Overlay::None {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = tap.or(window.cursor_position()) else {
        return;
    };
    if tap.is_none() && ui_hits.iter().any(|i| *i != Interaction::None) {
        return;
    }
    let Ok((camera, cam_tf)) = cam.single() else {
        return;
    };
    let scale = Vec2::new(
        window.width() / view.size.x as f32,
        window.height() / view.size.y as f32,
    );
    let sel = game.selected;
    let min_radius = if tap.is_some() { 30.0 } else { 12.0 };
    let mut best: Option<(usize, f32, bool)> = None;
    for (i, w) in game.sim.walkers.iter().enumerate() {
        if !w.active() || w.state == State::Exiting {
            continue;
        }
        let Some(pos) = vpos.0.get(&i) else { continue };
        let (Ok(f), Ok(h)) = (
            camera.world_to_viewport(cam_tf, *pos + Vec3::Y * 0.08),
            camera.world_to_viewport(cam_tf, *pos + Vec3::Y * (0.66 * WALKER_SCALE)),
        ) else {
            continue;
        };
        let (f, h) = (f * scale, h * scale);
        let d = seg_dist(cursor, f, h);
        let radius = (f.distance(h) * 0.38).max(min_radius);
        if d > radius {
            continue;
        }
        let ok = game.sim.can_assign(i, sel);
        let better = match best {
            None => true,
            Some((_, bd, bok)) => (ok && !bok) || (ok == bok && d < bd),
        };
        if better {
            best = Some((i, d, ok));
        }
    }
    let Some((i, _, _)) = best else { return };
    game.hovered = Some(i);
    if (mouse.just_pressed(MouseButton::Left) || tap.is_some()) && !game.sim.assign(i, sel) {
        sfx.write(PlaySfx(Sfx::Denied));
    }
}

fn keyboard_play(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Game>,
    mut ui: ResMut<UiState>,
    mut load: EventWriter<LoadLevel>,
    mut sfx: EventWriter<PlaySfx>,
) {
    if ui.screen != Screen::Play || game.demo {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        ui.overlay = if ui.overlay == Overlay::None {
            Overlay::Pause
        } else if ui.overlay == Overlay::Results {
            Overlay::Results
        } else {
            Overlay::None
        };
        ui.dirty = true;
        return;
    }
    if ui.overlay != Overlay::None {
        return;
    }
    let digits = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
    ];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) {
            game.selected = Skill::ALL[i];
            sfx.write(PlaySfx(Sfx::Click));
        }
    }
    if keys.just_pressed(KeyCode::KeyP) || keys.just_pressed(KeyCode::Space) {
        game.paused = !game.paused;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        game.fast = !game.fast;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        let (w, i) = (game.world, game.index);
        load.write(LoadLevel {
            world: w,
            index: i,
            demo: false,
        });
    }
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
        let r = game.sim.rate as i32 + 5;
        game.sim.set_rate(r);
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        let r = game.sim.rate as i32 - 5;
        game.sim.set_rate(r);
    }
}

// ---------- graphics settings ----------

fn update_render_size(
    windows: Query<&Window, With<PrimaryWindow>>,
    settings: Res<Settings>,
    mut view: ResMut<RenderView>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok(window) = windows.single() else { return };
    if window.physical_width() == 0 || window.physical_height() == 0 {
        return;
    }
    let (pw, ph) = (window.physical_width(), window.physical_height());
    let aspect = pw as f32 / ph as f32;
    let target_h = crate::settings::RESOLUTIONS[settings.resolution.min(4)].1;
    let size = if target_h == 0 {
        UVec2::new(pw, ph)
    } else {
        UVec2::new((target_h as f32 * aspect).round() as u32, target_h)
    };
    let max_dim = if cfg!(target_arch = "wasm32") {
        4096
    } else {
        8192
    };
    let size = size.clamp(UVec2::splat(64), UVec2::splat(max_dim));
    if size != view.size {
        view.size = size;
        if let Some(img) = images.get_mut(&view.image) {
            img.resize(Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_graphics(
    mut commands: Commands,
    settings: Res<Settings>,
    cam: Query<Entity, With<MainCam>>,
    mut sun: Query<(&mut DirectionalLight, &mut bevy::pbr::CascadeShadowConfig), With<Sun>>,
    mut map: ResMut<DirectionalLightShadowMap>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut sounds: ResMut<crate::audio::Sounds>,
    mut game: ResMut<Game>,
    mut last: Local<Option<Settings>>,
) {
    if last.as_ref() == Some(&*settings) {
        return;
    }
    let prev = last.replace(settings.clone());
    let Ok(e) = cam.single() else { return };
    let mut ec = commands.entity(e);
    ec.insert(match settings.msaa {
        0 => Msaa::Off,
        1 if !cfg!(target_arch = "wasm32") => Msaa::Sample2,
        _ => Msaa::Sample4,
    });
    if settings.bloom {
        ec.insert(Bloom {
            intensity: 0.18,
            ..Bloom::NATURAL
        });
    } else {
        ec.remove::<Bloom>();
    }
    if let Ok((mut light, mut cascades)) = sun.single_mut() {
        light.shadows_enabled = settings.shadows > 0;
        *cascades = CascadeShadowConfigBuilder {
            num_cascades: if settings.shadows >= 3 { 3 } else { 2 },
            first_cascade_far_bound: 45.0,
            maximum_distance: 160.0,
            ..default()
        }
        .build();
    }
    map.size = [512, 1024, 2048, 4096][settings.shadows.min(3)];
    if let Ok(mut w) = windows.single_mut() {
        w.present_mode = if settings.vsync {
            bevy::window::PresentMode::AutoVsync
        } else {
            bevy::window::PresentMode::AutoNoVsync
        };
        let mode = match settings.display {
            1 => bevy::window::WindowMode::BorderlessFullscreen(
                bevy::window::MonitorSelection::Current,
            ),
            2 => bevy::window::WindowMode::Fullscreen(
                bevy::window::MonitorSelection::Current,
                bevy::window::VideoModeSelection::Current,
            ),
            _ => bevy::window::WindowMode::Windowed,
        };
        if w.mode != mode {
            w.mode = mode;
        }
    }
    sounds.volume = settings.volume as f32 / 10.0;
    if let Some(p) = prev {
        if p.detail != settings.detail {
            game.decor_dirty = true;
        }
    }
}
