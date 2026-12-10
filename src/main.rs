// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
mod dev;
mod game;
mod settings;
mod ui;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::render::renderer::{initialize_renderer, RenderInstance, WgpuWrapper};
#[cfg(not(target_arch = "wasm32"))]
use bevy::render::settings::{Backends, RenderResources};
use bevy::render::settings::{PowerPreference, RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::window::{
    MonitorSelection, PresentMode, VideoModeSelection, WindowMode, WindowResolution,
};
use settings::{Progress, Settings};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

fn main() {
    let mut settings = Settings::load();
    let args: Vec<String> = std::env::args().collect();
    let mut notice = String::new();

    // Safe mode, or the last CPU launch never reached its first frames: go back to automatic.
    if args.iter().any(|a| a == "--safe") || (settings.processor == 3 && settings.cpu_pending) {
        if settings.processor == 3 {
            notice = "Software rendering did not start last time, so the game switched back to automatic.".into();
        }
        settings.processor = 0;
        settings.cpu_pending = false;
    }
    if let Some(p) = args.iter().position(|a| a == "--processor") {
        if let Some(v) = args.get(p + 1).and_then(|v| v.parse::<usize>().ok()) {
            settings.processor = v.min(3);
        }
    }

    let power = match settings.processor {
        1 => PowerPreference::HighPerformance,
        2 | 3 => PowerPreference::LowPower,
        _ => PowerPreference::None,
    };
    let wgpu = WgpuSettings {
        power_preference: power,
        ..default()
    };
    #[cfg(target_arch = "wasm32")]
    let render_creation = {
        settings.processor = 0;
        RenderCreation::Automatic(wgpu)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let render_creation = if settings.processor == 3 {
        match cpu_renderer(&wgpu) {
            Some(r) => {
                settings.cpu_pending = true;
                r
            }
            None => {
                notice =
                    "No CPU (software) renderer was found on this system, so a GPU is used.".into();
                settings.processor = 0;
                RenderCreation::Automatic(wgpu)
            }
        }
    } else {
        RenderCreation::Automatic(wgpu)
    };
    settings.save();

    let mode = match settings.display {
        1 => WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
        2 => WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current),
        _ => WindowMode::Windowed,
    };
    let window = Window {
        title: "Zemmings".into(),
        resolution: std::env::var("ZEMMINGS_WIN")
            .ok()
            .and_then(|v| {
                let (a, b) = v.split_once("x")?;
                Some(WindowResolution::new(a.parse().ok()?, b.parse().ok()?))
            })
            .unwrap_or(WindowResolution::new(1600.0, 900.0)),
        present_mode: if settings.vsync {
            PresentMode::AutoVsync
        } else {
            PresentMode::AutoNoVsync
        },
        mode,
        canvas: Some("#zemmings".into()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..default()
    };

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(window),
                ..default()
            })
            .set(RenderPlugin {
                render_creation,
                ..default()
            }),
    )
    .add_plugins(FrameTimeDiagnosticsPlugin::default())
    .insert_resource(Progress::load())
    .insert_resource(settings)
    .insert_resource(AmbientLight {
        color: Color::WHITE,
        brightness: 600.0,
        ..default()
    })
    .add_plugins((
        audio::AudioFxPlugin,
        game::GamePlugin,
        ui::UiPlugin,
        dev::DevPlugin,
    ))
    .add_systems(Update, confirm_cpu_start);
    if !notice.is_empty() {
        app.add_systems(PostStartup, move |mut ui: ResMut<ui::UiState>| {
            ui.notice = notice.clone()
        });
    }
    app.run();
}

/// Builds a renderer on the system's software (CPU) adapter, if there is one.
#[cfg(not(target_arch = "wasm32"))]
fn cpu_renderer(settings: &WgpuSettings) -> Option<RenderCreation> {
    let backends = settings.backends.unwrap_or(Backends::all());
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends,
        flags: settings.instance_flags,
        ..default()
    });
    let options = wgpu::RequestAdapterOptions {
        power_preference: settings.power_preference,
        force_fallback_adapter: true,
        compatible_surface: None,
    };
    bevy::tasks::block_on(instance.request_adapter(&options))?;
    let (device, queue, info, adapter) =
        bevy::tasks::block_on(initialize_renderer(&instance, settings, &options));
    Some(RenderCreation::Manual(RenderResources(
        device,
        queue,
        info,
        adapter,
        RenderInstance(Arc::new(WgpuWrapper::new(instance))),
    )))
}

/// The CPU renderer made it to running frames: remember that it works.
fn confirm_cpu_start(mut settings: ResMut<Settings>, mut frames: Local<u32>) {
    if !settings.cpu_pending {
        return;
    }
    *frames += 1;
    if *frames > 30 {
        settings.cpu_pending = false;
        settings.save();
    }
}
