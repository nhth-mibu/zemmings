//! Tiny synthesizer: every sound effect is generated at startup, so the game needs no audio files.

use bevy::audio::{AudioSource, PlaybackSettings, Volume};
use bevy::prelude::*;
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 44_100;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Spawn,
    Assign,
    Land,
    Splat,
    Splash,
    Boom,
    Saved,
    Build,
    Dig,
    Click,
    Win,
    Lose,
    Denied,
    Boing,
    Whee,
    Gulp,
}

const ALL: [Sfx; 16] = [
    Sfx::Boing,
    Sfx::Whee,
    Sfx::Gulp,
    Sfx::Spawn,
    Sfx::Assign,
    Sfx::Land,
    Sfx::Splat,
    Sfx::Splash,
    Sfx::Boom,
    Sfx::Saved,
    Sfx::Build,
    Sfx::Dig,
    Sfx::Click,
    Sfx::Win,
    Sfx::Lose,
    Sfx::Denied,
];

#[derive(Resource)]
pub struct Sounds {
    handles: Vec<(Sfx, Handle<AudioSource>)>,
    last: Vec<(Sfx, f32)>,
    pub volume: f32,
}

#[derive(Event)]
pub struct PlaySfx(pub Sfx);

pub struct AudioFxPlugin;

impl Plugin for AudioFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_event::<PlaySfx>()
            .add_systems(Startup, setup)
            .add_systems(Update, play);
    }
}

fn setup(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    let handles = ALL
        .iter()
        .map(|s| {
            let bytes = wav(&synth(*s));
            (
                *s,
                sources.add(AudioSource {
                    bytes: Arc::from(bytes.into_boxed_slice()),
                }),
            )
        })
        .collect();
    commands.insert_resource(Sounds {
        handles,
        last: Vec::new(),
        volume: 0.7,
    });
}

fn play(
    mut commands: Commands,
    mut ev: EventReader<PlaySfx>,
    mut sounds: ResMut<Sounds>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs();
    for PlaySfx(s) in ev.read() {
        if sounds.volume <= 0.001 {
            continue;
        }
        if let Some((_, t)) = sounds.last.iter().find(|(k, _)| k == s) {
            if now - *t < 0.06 {
                continue;
            }
        }
        sounds.last.retain(|(k, _)| k != s);
        sounds.last.push((*s, now));
        if let Some((_, h)) = sounds.handles.iter().find(|(k, _)| k == s) {
            let v = sounds.volume;
            commands.spawn((
                AudioPlayer::new(h.clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(v)),
            ));
        }
    }
}

fn env(t: f32, attack: f32, len: f32) -> f32 {
    if t < attack {
        t / attack
    } else {
        (1.0 - (t - attack) / (len - attack)).max(0.0).powf(2.0)
    }
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn tone(len: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = (len * RATE as f32) as usize;
    (0..n).map(|i| f(i as f32 / RATE as f32)).collect()
}

fn notes(seq: &[(f32, f32)], dur: f32) -> Vec<f32> {
    let mut out = Vec::new();
    for (freq, vol) in seq {
        out.extend(tone(dur, |t| {
            let e = env(t, 0.01, dur);
            vol * e * ((TAU * freq * t).sin() * 0.7 + (TAU * freq * 2.0 * t).sin() * 0.2)
        }));
    }
    out
}

fn synth(s: Sfx) -> Vec<f32> {
    let mut n = Noise(0x1234_5678);
    match s {
        Sfx::Spawn => tone(0.12, |t| {
            let f = 500.0 + 900.0 * t / 0.12;
            0.35 * env(t, 0.005, 0.12) * (TAU * f * t).sin()
        }),
        Sfx::Assign => tone(0.1, |t| {
            0.3 * env(t, 0.003, 0.1) * ((TAU * 880.0 * t).sin() + 0.5 * (TAU * 1320.0 * t).sin())
        }),
        Sfx::Click => tone(0.05, |t| {
            0.25 * env(t, 0.002, 0.05) * (TAU * 1200.0 * t).sin()
        }),
        Sfx::Denied => tone(0.14, |t| {
            0.25 * env(t, 0.003, 0.14) * ((TAU * 180.0 * t).sin().signum() * 0.4)
        }),
        Sfx::Land => tone(0.08, |t| {
            0.3 * env(t, 0.002, 0.08) * (TAU * (160.0 - 600.0 * t) * t).sin()
        }),
        Sfx::Splat => tone(0.25, |t| {
            0.4 * env(t, 0.002, 0.25)
                * ((TAU * (220.0 - 500.0 * t) * t).sin() * 0.6 + n.next() * 0.4)
        }),
        Sfx::Splash => tone(0.4, |t| {
            0.35 * env(t, 0.01, 0.4) * n.next() * (0.5 + 0.5 * (TAU * 30.0 * t).sin())
        }),
        Sfx::Boom => tone(0.6, |t| {
            0.6 * env(t, 0.003, 0.6) * (n.next() * 0.7 + (TAU * (90.0 - 60.0 * t) * t).sin() * 0.6)
        }),
        Sfx::Saved => notes(&[(784.0, 0.3), (1175.0, 0.3)], 0.09),
        Sfx::Build => tone(0.07, |t| {
            0.3 * env(t, 0.002, 0.07) * ((TAU * 420.0 * t).sin() * 0.7 + n.next() * 0.3)
        }),
        Sfx::Dig => tone(0.09, |t| {
            0.3 * env(t, 0.002, 0.09) * n.next() * (TAU * 90.0 * t).sin().abs()
        }),
        Sfx::Win => notes(
            &[(523.0, 0.3), (659.0, 0.3), (784.0, 0.3), (1047.0, 0.35)],
            0.14,
        ),
        Sfx::Boing => tone(0.55, |t| {
            let f = 180.0 + 120.0 * (TAU * 14.0 * t).sin() * (1.0 - t / 0.55);
            0.4 * env(t, 0.005, 0.55) * (TAU * f * t).sin()
        }),
        Sfx::Whee => tone(0.8, |t| {
            let f = 500.0 + 1700.0 * (t / 0.8).powf(0.7);
            0.3 * env(t, 0.02, 0.8) * (TAU * f * t + 3.0 * (TAU * 6.0 * t).sin()).sin()
        }),
        Sfx::Gulp => tone(0.5, |t| {
            let f = 260.0 - 180.0 * t + 60.0 * (TAU * 9.0 * t).sin();
            0.35 * env(t, 0.01, 0.5) * (TAU * f * t).sin()
        }),
        Sfx::Lose => notes(&[(440.0, 0.3), (392.0, 0.3), (330.0, 0.3)], 0.2),
    }
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}
