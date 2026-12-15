//! Sound effects: the ROM's own renderings (`sma4_assets::sound`, extracted by running its
//! sound driver), started by the core's `Game::sound_starts`. As in the driver
//! (0x080E7D54), a sound started in a slot stops the one playing there, and a positioned
//! one plays at the pan and volume its screen x gives (`sma4_core::sound::pan` / `volume`,
//! `SoundAsset::mix`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{AddAudioSource, ChannelCount, Decodable, Sample, SampleRate, Source};
use bevy::prelude::*;
use sma4_assets::sound::{SOUND_FULL, SOUND_RATE, SoundAsset, sound_ids};
use sma4_core::sound::{SoundStart, pan, volume};

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Pcm>()
            .init_resource::<SoundQueue>()
            .add_systems(Startup, load_sounds)
            .add_systems(Update, play_sounds);
    }
}

/// Sounds the core started since the last rendered frame (`input::step_game` may run
/// several core frames per rendered one).
#[derive(Resource, Default)]
pub struct SoundQueue(pub Vec<SoundStart>);

/// One effect: interleaved stereo samples at `SOUND_RATE`.
#[derive(Asset, TypePath, Clone)]
pub struct Pcm {
    samples: Arc<[Sample]>,
}

pub struct PcmDecoder {
    samples: Arc<[Sample]>,
    at: usize,
}

impl Iterator for PcmDecoder {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        let s = self.samples.get(self.at).copied();
        self.at += 1;
        s
    }
}

impl Source for PcmDecoder {
    fn current_span_len(&self) -> Option<usize> {
        Some(self.samples.len().saturating_sub(self.at))
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(SOUND_RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(self.samples.len() as f64 / 2.0 / SOUND_RATE as f64))
    }
}

impl Decodable for Pcm {
    type Decoder = PcmDecoder;
    fn decoder(&self) -> PcmDecoder {
        PcmDecoder { samples: self.samples.clone(), at: 0 }
    }
}

/// A rendering and, for one that is not positioned, its playable form.
struct Sound {
    asset: SoundAsset,
    fixed: Option<Handle<Pcm>>,
}

#[derive(Resource, Default)]
struct Sounds(HashMap<u8, Sound>);

fn pcm(samples: &[i16]) -> Pcm {
    // The GBA's 10-bit DAC: `SOUND_FULL` is the top.
    Pcm { samples: samples.iter().map(|&v| (v as Sample / SOUND_FULL).clamp(-1.0, 1.0)).collect() }
}

/// The sound playing in a driver slot.
#[derive(Component)]
struct Playing(u8);

fn load_sounds(mut commands: Commands, dir: Res<crate::AssetDir>, mut pcm_assets: ResMut<Assets<Pcm>>) {
    let mut sounds = HashMap::new();
    let mut missing = 0;
    for id in sound_ids() {
        match SoundAsset::read(&dir.0, id) {
            Ok(s) => {
                let fixed = (!s.positioned()).then(|| pcm_assets.add(pcm(&s.mix(0x40, 0x80))));
                sounds.insert(id, Sound { asset: s, fixed });
            }
            Err(_) => missing += 1,
        }
    }
    if missing > 0 {
        warn!("{missing} sound effects missing; re-run sma4-extract");
    }
    commands.insert_resource(Sounds(sounds));
}

fn play_sounds(
    mut commands: Commands,
    mut queue: ResMut<SoundQueue>,
    sounds: Res<Sounds>,
    mut pcm_assets: ResMut<Assets<Pcm>>,
    playing: Query<(Entity, &Playing)>,
) {
    for start in queue.0.drain(..) {
        let Some(sound) = sounds.0.get(&start.id) else { continue };
        let slot = sound.asset.slot;
        for (e, p) in &playing {
            if p.0 == slot {
                commands.entity(e).despawn();
            }
        }
        let handle = match &sound.fixed {
            Some(h) => h.clone(),
            // Silent (volume 0, far off the screen): it still took the slot.
            None if volume(start.x) == 0 => continue,
            None => pcm_assets.add(pcm(&sound.asset.mix(pan(start.x), volume(start.x)))),
        };
        commands.spawn((AudioPlayer(handle), PlaybackSettings::DESPAWN, Playing(slot)));
    }
}
