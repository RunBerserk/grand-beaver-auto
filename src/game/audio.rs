//! Procedurally synthesized audio: every sound (and the music loop) is generated at startup
//! into in-memory WAVs, so the game ships with zero asset files.

use macroquad::audio::{
    PlaySoundParams, Sound, load_sound_from_bytes, play_sound, set_sound_volume, stop_sound,
};
use macroquad::prelude::*;

const SR: u32 = 44_100;
const TAU: f32 = std::f32::consts::TAU;

/// One-shot sound effects the simulation can request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    CrashSmall,
    CrashBig,
    Explosion,
    Pickup,
    Cash,
    Hack,
    Emp,
    Door,
    Thud,
    RedLight,
    StarUp,
    JobStart,
    JobFail,
    Cuffed,
    Flatlined,
    NearMiss,
    Combo,
    Honk,
}

impl Sfx {
    pub const ALL: [Sfx; 18] = [
        Sfx::CrashSmall,
        Sfx::CrashBig,
        Sfx::Explosion,
        Sfx::Pickup,
        Sfx::Cash,
        Sfx::Hack,
        Sfx::Emp,
        Sfx::Door,
        Sfx::Thud,
        Sfx::RedLight,
        Sfx::StarUp,
        Sfx::JobStart,
        Sfx::JobFail,
        Sfx::Cuffed,
        Sfx::Flatlined,
        Sfx::NearMiss,
        Sfx::Combo,
        Sfx::Honk,
    ];

    /// Render this effect to an in-memory WAV.
    fn synthesize(self) -> Vec<u8> {
        match self {
            Sfx::CrashSmall => crash(0.25, 11, 0.4),
            Sfx::CrashBig => crash(0.6, 12, 1.0),
            Sfx::Explosion => explosion(),
            Sfx::Pickup => jingle(&[(15.0, 0.06), (22.0, 0.12)], square, 0.5),
            Sfx::Cash => jingle(
                &[(3.0, 0.08), (7.0, 0.08), (10.0, 0.08), (15.0, 0.25)],
                square,
                0.5,
            ),
            Sfx::Hack => sweep(2400.0, 180.0, 0.45, square, true),
            Sfx::Emp => emp(),
            Sfx::Door => thud(21),
            Sfx::Thud => thud(22),
            Sfx::RedLight => jingle(&[(7.0, 0.09), (2.0, 0.14)], square, 0.4),
            Sfx::StarUp => sweep(500.0, 1500.0, 0.35, tri, false),
            Sfx::JobStart => jingle(&[(0.0, 0.08), (4.0, 0.08), (7.0, 0.16)], tri, 0.7),
            Sfx::JobFail => jingle(&[(7.0, 0.12), (3.0, 0.12), (-2.0, 0.3)], saw, 0.4),
            Sfx::Cuffed => jingle(&[(-5.0, 0.18), (-9.0, 0.18), (-17.0, 0.6)], saw, 0.45),
            Sfx::Flatlined => flatline(),
            Sfx::NearMiss => whoosh(77),
            Sfx::Combo => jingle(&[(12.0, 0.05), (19.0, 0.05), (24.0, 0.12)], square, 0.4),
            Sfx::Honk => horn(),
        }
    }
}

// ---------------------------------------------------------------- synthesis helpers

/// Tiny deterministic noise source (xorshift) so builds sound identical.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn saw(phase: f32) -> f32 {
    2.0 * (phase - (phase + 0.5).floor())
}

fn square(phase: f32) -> f32 {
    if phase.fract() < 0.5 { 1.0 } else { -1.0 }
}

fn tri(phase: f32) -> f32 {
    4.0 * (phase.fract() - 0.5).abs() - 1.0
}

fn env(t: f32, attack: f32, decay: f32) -> f32 {
    if t < attack {
        t / attack
    } else {
        (-(t - attack) / decay).exp()
    }
}

fn note(semitones_from_a4: f32) -> f32 {
    440.0 * 2f32.powf(semitones_from_a4 / 12.0)
}

fn samples(seconds: f32) -> usize {
    (seconds * SR as f32) as usize
}

/// Encode mono float samples as a 16-bit stereo WAV (optionally with a slight stereo width).
fn wav(left: &[f32], right: &[f32]) -> Vec<u8> {
    let n = left.len().min(right.len());
    let data_len = (n * 4) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&SR.to_le_bytes());
    out.extend_from_slice(&(SR * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        for s in [left[i], right[i]] {
            let v = (s.tanh() * 32000.0) as i16;
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

fn mono(buf: &[f32]) -> Vec<u8> {
    wav(buf, buf)
}

fn render(seconds: f32, mut f: impl FnMut(f32, usize) -> f32) -> Vec<f32> {
    (0..samples(seconds))
        .map(|i| f(i as f32 / SR as f32, i))
        .collect()
}

/// One-pole low-pass in place.
fn lowpass(buf: &mut [f32], cutoff: f32) {
    let a = 1.0 - (-TAU * cutoff / SR as f32).exp();
    let mut y = 0.0;
    for s in buf.iter_mut() {
        y += a * (*s - y);
        *s = y;
    }
}

// ---------------------------------------------------------------- instruments

/// Engine loop at a fixed base pitch. 1 s long with integer cycle counts, so it loops cleanly.
fn engine(freq: f32, seed: u32) -> Vec<u8> {
    let mut noise = Noise(seed);
    let mut buf = render(1.0, |t, _| {
        let p = freq * t;
        let firing = 0.6 + 0.4 * square(p * 0.5).max(0.0);
        let body = saw(p) * 0.5 + square(p * 0.5) * 0.25 + (TAU * p * 2.0).sin() * 0.2;
        (body * firing + noise.next() * 0.12) * 0.55
    });
    lowpass(&mut buf, 900.0 + freq * 4.0);
    mono(&buf)
}

fn siren() -> Vec<u8> {
    // Two-second wail; phase is accumulated so the sweep stays continuous.
    let mut phase = 0.0;
    let buf = render(2.0, |t, _| {
        let sweep = 0.5 - 0.5 * (TAU * t / 2.0).cos();
        let f = 620.0 + 620.0 * sweep;
        phase += f / SR as f32;
        (tri(phase) * 0.7 + square(phase) * 0.15) * 0.45
    });
    mono(&buf)
}

fn skid() -> Vec<u8> {
    let mut noise = Noise(99);
    let mut buf = render(1.0, |t, _| {
        let squeal = (TAU * 1150.0 * t + (TAU * 7.0 * t).sin() * 3.0).sin() * 0.25;
        squeal + noise.next() * 0.35
    });
    lowpass(&mut buf, 3500.0);
    mono(&buf)
}

fn crash(seconds: f32, seed: u32, thump: f32) -> Vec<u8> {
    let mut noise = Noise(seed);
    let mut buf = render(seconds, |t, _| {
        let e = env(t, 0.002, seconds * 0.25);
        let metal = ((TAU * 310.0 * t).sin()
            + (TAU * 467.0 * t).sin() * 0.7
            + (TAU * 813.0 * t).sin() * 0.4)
            * env(t, 0.001, 0.12)
            * 0.35;
        let low = (TAU * (90.0 - 40.0 * t / seconds) * t).sin() * env(t, 0.003, 0.15) * thump;
        noise.next() * e * 0.9 + metal + low
    });
    lowpass(&mut buf, 5000.0);
    mono(&buf)
}

fn explosion() -> Vec<u8> {
    let mut noise = Noise(7);
    let mut brown = 0.0;
    let buf = render(1.8, |t, _| {
        brown = (brown + noise.next() * 0.12) * 0.985;
        let rumble = brown * 4.0 * env(t, 0.005, 0.55);
        let boom = (TAU * (70.0 * (-t * 3.0).exp() + 30.0) * t).sin() * env(t, 0.002, 0.35) * 1.2;
        let crackle = noise.next() * env(t, 0.001, 0.08) * 0.8;
        (rumble + boom + crackle) * 0.9
    });
    mono(&buf)
}

/// Short melodic sequence of square-wave notes (semitones from A4, seconds each).
fn jingle(notes: &[(f32, f32)], wave: fn(f32) -> f32, volume: f32) -> Vec<u8> {
    let mut buf = Vec::new();
    for &(n, dur) in notes {
        let f = note(n);
        let len = samples(dur);
        for i in 0..len {
            let t = i as f32 / SR as f32;
            let e = env(t, 0.004, dur * 0.45);
            buf.push((wave(f * t) * 0.6 + (TAU * f * 2.0 * t).sin() * 0.15) * e * volume);
        }
    }
    let tail = buf.len() / 6;
    buf.extend(std::iter::repeat_n(0.0, tail));
    mono(&buf)
}

fn sweep(from: f32, to: f32, seconds: f32, wave: fn(f32) -> f32, crush: bool) -> Vec<u8> {
    let mut phase = 0.0;
    let buf = render(seconds, |t, _| {
        let k = t / seconds;
        let f = from * (to / from).powf(k);
        phase += f / SR as f32;
        let mut s = wave(phase) * env(t, 0.003, seconds * 0.5) * 0.6;
        if crush {
            s = (s * 6.0).round() / 6.0;
        }
        s
    });
    mono(&buf)
}

fn emp() -> Vec<u8> {
    let mut noise = Noise(42);
    let mut lp = 0.0;
    let buf = render(1.1, |t, _| {
        let cutoff = 0.02 + 0.5 * (-((t - 0.25) * 6.0).powi(2)).exp();
        lp += cutoff * (noise.next() - lp);
        let wub = (TAU * (180.0 - 120.0 * t) * t).sin() * env(t, 0.01, 0.4);
        (lp * 1.8 + wub * 0.6) * env(t, 0.02, 0.45)
    });
    mono(&buf)
}

fn whoosh(seed: u32) -> Vec<u8> {
    let mut noise = Noise(seed);
    let mut lp = 0.0;
    let n = samples(0.45);
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / SR as f32;
        let k = t / 0.45;
        let cutoff = 0.05 + 0.4 * (k * std::f32::consts::PI).sin();
        lp += cutoff * (noise.next() - lp);
        let e = (k * std::f32::consts::PI).sin();
        left.push(lp * e * 1.6 * (1.0 - k));
        right.push(lp * e * 1.6 * k);
    }
    wav(&left, &right)
}

fn horn() -> Vec<u8> {
    let buf = render(0.38, |t, _| {
        let e = if t < 0.32 { 1.0 } else { (0.38 - t) / 0.06 };
        (square(392.0 * t) * 0.3 + square(494.0 * t) * 0.3) * e * 0.5
    });
    let mut buf = buf;
    lowpass(&mut buf, 2500.0);
    mono(&buf)
}

fn thud(seed: u32) -> Vec<u8> {
    let mut noise = Noise(seed);
    let mut buf = render(0.18, |t, _| {
        (TAU * 110.0 * t).sin() * env(t, 0.002, 0.05) + noise.next() * env(t, 0.001, 0.025) * 0.5
    });
    lowpass(&mut buf, 1800.0);
    mono(&buf)
}

fn flatline() -> Vec<u8> {
    let buf = render(1.6, |t, _| {
        let beep = if t < 0.12 || (0.35..0.47).contains(&t) || t > 0.7 {
            1.0
        } else {
            0.0
        };
        let e = if t > 1.4 { (1.6 - t) / 0.2 } else { 1.0 };
        (TAU * 988.0 * t).sin() * beep * e * 0.35
    });
    mono(&buf)
}

/// Synthwave loop: Am - F - C - G at 105 BPM, bass, drums, arp and pad (4 bars).
fn music() -> Vec<u8> {
    let bpm = 105.0;
    let beat = 60.0 / bpm;
    let bars = 4;
    let total = beat * 4.0 * bars as f32;
    let n = samples(total);
    // Chords as semitones from A4: root (bass), then triad.
    let chords: [(f32, [f32; 3]); 4] = [
        (-24.0, [0.0, 3.0, 7.0]),  // Am
        (-28.0, [-4.0, 0.0, 3.0]), // F
        (-21.0, [3.0, 7.0, 10.0]), // C
        (-26.0, [-2.0, 2.0, 5.0]), // G
    ];
    let mut noise = Noise(1234);
    let mut left = vec![0.0f32; n];
    let mut right = vec![0.0f32; n];
    let mut bass_lp = 0.0;
    let mut hat_hp = 0.0;
    for i in 0..n {
        let t = i as f32 / SR as f32;
        let bar = ((t / (beat * 4.0)) as usize).min(bars - 1);
        let (root, triad) = chords[bar];
        let tb = t % beat;
        let beat_idx = (t / beat) as usize;
        let eighth = t % (beat * 0.5);
        let sixteenth_idx = (t / (beat * 0.25)) as usize;
        let ts = t % (beat * 0.25);

        // Kick on every beat.
        let kick = (TAU * (50.0 + 110.0 * (-tb * 30.0).exp()) * tb).sin() * (-tb * 7.0).exp() * 0.9;
        // Snare on 2 and 4.
        let nz = noise.next();
        let snare = if beat_idx % 2 == 1 {
            (nz * 0.6 + (TAU * 190.0 * tb).sin() * 0.3) * (-tb * 14.0).exp() * 0.55
        } else {
            0.0
        };
        // Off-beat hats (high-passed noise).
        hat_hp = nz - hat_hp * 0.2;
        let hat = if eighth > beat * 0.25 {
            hat_hp * (-(eighth - beat * 0.25) * 60.0).exp() * 0.12
        } else {
            0.0
        };
        // Pumping eighth-note bass.
        let bf = note(root);
        let pump = 1.0 - (-eighth * 18.0).exp() * 0.8;
        let raw_bass =
            (saw(bf * t) * 0.7 + saw(bf * 1.005 * t) * 0.5) * pump * (-eighth * 3.0).exp().max(0.4);
        bass_lp += 0.08 * (raw_bass - bass_lp);
        let bass = bass_lp * 0.75;
        // Sixteenth-note arpeggio, octave up, ping-ponged in stereo.
        let arp_note = triad[sixteenth_idx % 3]
            + if (sixteenth_idx / 3).is_multiple_of(2) {
                12.0
            } else {
                0.0
            };
        let arp = square(note(arp_note) * t) * (-ts * 22.0).exp() * 0.1;
        // Soft detuned pad.
        let pad: f32 = triad
            .iter()
            .map(|&s| saw(note(s - 12.0) * t) + saw(note(s - 12.0) * 1.004 * t))
            .sum::<f32>()
            * 0.025
            * pump;

        let center = kick + snare + bass;
        let (al, ar) = if sixteenth_idx.is_multiple_of(2) {
            (arp, arp * 0.4)
        } else {
            (arp * 0.4, arp)
        };
        left[i] = (center + hat * 0.8 + pad + al) * 0.6;
        right[i] = (center + hat + pad * 0.9 + ar) * 0.6;
    }
    let mut l = left;
    let mut r = right;
    lowpass(&mut l, 9000.0);
    lowpass(&mut r, 9000.0);
    wav(&l, &r)
}

// ---------------------------------------------------------------- runtime

pub struct Audio {
    engines: [Sound; 4],
    engine_vol: [f32; 4],
    siren: Sound,
    siren_vol: f32,
    skid: Sound,
    skid_vol: f32,
    music: Sound,
    /// One-shot effects, indexed by `Sfx as usize`.
    sfx: Vec<Sound>,
    pub music_on: bool,
    pub muted: bool,
}

async fn load(bytes: Vec<u8>) -> Sound {
    load_sound_from_bytes(&bytes)
        .await
        .expect("synthesized wav")
}

impl Audio {
    pub async fn new() -> Self {
        let engines = [
            load(engine(42.0, 1)).await,
            load(engine(63.0, 2)).await,
            load(engine(92.0, 3)).await,
            load(engine(131.0, 4)).await,
        ];
        let siren = load(siren()).await;
        let skid = load(skid()).await;
        let music = load(music()).await;
        let mut sfx = Vec::with_capacity(Sfx::ALL.len());
        for kind in Sfx::ALL {
            sfx.push(load(kind.synthesize()).await);
        }

        let looped = |s: &Sound| {
            play_sound(
                s,
                PlaySoundParams {
                    looped: true,
                    volume: 0.0,
                },
            );
        };
        for e in &engines {
            looped(e);
        }
        looped(&siren);
        looped(&skid);
        play_sound(
            &music,
            PlaySoundParams {
                looped: true,
                volume: 0.32,
            },
        );

        Self {
            engines,
            engine_vol: [0.0; 4],
            siren,
            siren_vol: 0.0,
            skid,
            skid_vol: 0.0,
            music,
            sfx,
            music_on: true,
            muted: false,
        }
    }

    pub fn toggle_music(&mut self) {
        self.music_on = !self.music_on;
        self.apply_music();
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.apply_music();
    }

    fn apply_music(&self) {
        let v = if self.music_on && !self.muted {
            0.32
        } else {
            0.0
        };
        set_sound_volume(&self.music, v);
    }

    pub fn play(&self, kind: Sfx, volume: f32) {
        if self.muted || volume <= 0.02 {
            return;
        }
        play_sound(
            &self.sfx[kind as usize],
            PlaySoundParams {
                looped: false,
                volume: volume.min(1.0),
            },
        );
    }

    /// Continuous layers: engine crossfade by speed, siren by nearest pursuer, tire squeal.
    pub fn update_loops(&mut self, engine: Option<(f32, f32)>, siren: f32, skid: f32) {
        let master = if self.muted { 0.0 } else { 1.0 };
        let mut target = [0.0; 4];
        if let Some((speed_frac, throttle)) = engine {
            let p = speed_frac.clamp(0.0, 1.0) * 3.0;
            let loud = 0.22 + 0.18 * throttle.abs();
            for (k, t) in target.iter_mut().enumerate() {
                *t = (1.0 - (p - k as f32).abs()).max(0.0) * loud;
            }
        }
        for ((sound, vol), t) in self
            .engines
            .iter()
            .zip(self.engine_vol.iter_mut())
            .zip(target)
        {
            let v = smooth(*vol, t * master);
            if (v - *vol).abs() > 0.002 {
                set_sound_volume(sound, v);
                *vol = v;
            }
        }
        let s = smooth(self.siren_vol, siren * 0.35 * master);
        if (s - self.siren_vol).abs() > 0.002 {
            set_sound_volume(&self.siren, s);
            self.siren_vol = s;
        }
        let k = smooth(self.skid_vol, skid * 0.3 * master);
        if (k - self.skid_vol).abs() > 0.002 {
            set_sound_volume(&self.skid, k);
            self.skid_vol = k;
        }
    }

    pub fn silence_loops(&mut self) {
        self.update_loops(None, 0.0, 0.0);
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        for e in &self.engines {
            stop_sound(e);
        }
        stop_sound(&self.siren);
        stop_sound(&self.skid);
        stop_sound(&self.music);
    }
}

fn smooth(current: f32, target: f32) -> f32 {
    current + (target - current) * 0.2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfx_table_matches_discriminants() {
        for (i, kind) in Sfx::ALL.iter().enumerate() {
            assert_eq!(*kind as usize, i, "{kind:?} out of order in Sfx::ALL");
        }
    }

    #[test]
    fn wav_header_is_valid() {
        let bytes = mono(&[0.0, 0.5, -0.5]);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(bytes.len(), 44 + 3 * 4);
    }

    #[test]
    fn music_loop_has_expected_length() {
        let bytes = music();
        let frames = (bytes.len() - 44) / 4;
        let expected = samples(60.0 / 105.0 * 16.0);
        assert_eq!(frames, expected);
    }
}
