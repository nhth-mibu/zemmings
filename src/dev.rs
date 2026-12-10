//! Developer hooks, driven by environment variables (used for automated screenshots):
//! ZEMMINGS_AUTOPLAY=2-5  starts level 2-5 and plays its built-in solution.
//! ZEMMINGS_SHOT=a.png@4,b.png@9  saves screenshots at those times (seconds), then quits.

use crate::game::{Game, LoadLevel};
use crate::ui::{Overlay, Screen, UiState};
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};

pub struct DevPlugin;

#[derive(Resource, Default)]
struct Shots(Vec<(String, f32)>);

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        let shots = std::env::var("ZEMMINGS_SHOT")
            .ok()
            .map(|v| {
                v.split(',')
                    .filter_map(|s| {
                        let (p, t) = s.split_once('@')?;
                        Some((p.to_string(), t.parse().ok()?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        app.insert_resource(Shots(shots))
            .add_systems(PostStartup, autoplay)
            .add_systems(Update, take_shots);
    }
}

fn autoplay(mut game: ResMut<Game>, mut ui: ResMut<UiState>, mut load: EventWriter<LoadLevel>) {
    let Ok(v) = std::env::var("ZEMMINGS_AUTOPLAY") else {
        return;
    };
    let Some((w, i)) = v.split_once('-') else {
        return;
    };
    let (Ok(w), Ok(i)) = (w.parse::<usize>(), i.parse::<usize>()) else {
        return;
    };
    if w == 0 || i == 0 || w > game.levels.len() || i > game.levels[w - 1].len() {
        return;
    }
    game.autoplay = std::env::var("ZEMMINGS_NOSOLVE").is_err();
    ui.screen = Screen::Play;
    ui.overlay = Overlay::None;
    ui.dirty = true;
    load.write(LoadLevel {
        world: w - 1,
        index: i - 1,
        demo: false,
    });
}

fn take_shots(
    mut commands: Commands,
    mut shots: ResMut<Shots>,
    time: Res<Time>,
    mut exit: EventWriter<AppExit>,
    mut done: Local<bool>,
    mut quit_at: Local<f32>,
) {
    if *done {
        if time.elapsed_secs() > *quit_at {
            exit.write(AppExit::Success);
        }
        return;
    }
    let t = time.elapsed_secs();
    let mut i = 0;
    while i < shots.0.len() {
        if t >= shots.0[i].1 {
            let (path, _) = shots.0.remove(i);
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
            if shots.0.is_empty() {
                *done = true;
                *quit_at = t + 3.0;
            }
        } else {
            i += 1;
        }
    }
}
