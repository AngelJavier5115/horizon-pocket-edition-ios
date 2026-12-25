#!/usr/bin/env python3
"""Add an optional, headphone-only sidetone calibration path to the generated JK Voice Chat engine."""
from __future__ import annotations

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ENGINE = ROOT / "crates/horizon-client/src/voice_chat/engine"
NATIVE_AUDIO = ENGINE / "audio/native.rs"
MIC_WORKER = ENGINE / "net/worker.rs"
SETTINGS = ENGINE / "settings.rs"
VOICE = ENGINE / "voice.rs"
ENGINE_MOD = ENGINE / "mod.rs"
UI_MOD = ENGINE / "ui/mod.rs"
UI_SETTINGS = ENGINE / "ui/settings.rs"
MENU = ENGINE / "menu.rs"
AUDIO_BACKEND = ROOT / "crates/horizon-client/src/game/network/remote/voicechat_audio.rs"
AUDIO_SESSION = ROOT / "crates/horizon-gamecontroller/src/audio_session.rs"


def replace_once(path: Path, old: str, new: str) -> None:
    source = path.read_text(encoding="utf-8")
    if new in source:
        return
    count = source.count(old)
    if count != 1:
        raise SystemExit(
            f"{path.relative_to(ROOT)}: expected one sidetone insertion point, found {count}: {old[:100]!r}"
        )
    path.write_text(source.replace(old, new, 1), encoding="utf-8")


def require(path: Path, fragments: tuple[str, ...]) -> None:
    source = path.read_text(encoding="utf-8")
    missing = [fragment for fragment in fragments if fragment not in source]
    if missing:
        raise SystemExit(f"{path.relative_to(ROOT)}: sidetone integration incomplete: {missing!r}")


def patch_native_queue() -> None:
    replace_once(
        NATIVE_AUDIO,
        "use std::sync::atomic::{AtomicU32, Ordering};",
        "use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};",
    )
    replace_once(
        NATIVE_AUDIO,
        """pub struct MicQueue {
    pub samples: Mutex<VecDeque<f32>>,
    pub ready: Condvar,
    meter_level: AtomicU32,
}

impl Default for MicQueue {
    fn default() -> Self {
        Self { samples: Mutex::default(), ready: Condvar::new(), meter_level: AtomicU32::new((-80.0f32).to_bits()) }
    }
}""",
        """const SIDETONE_QUEUE_CAPACITY: usize = 16_384;

pub struct MicQueue {
    pub samples: Mutex<VecDeque<f32>>,
    pub ready: Condvar,
    meter_level: AtomicU32,
    sidetone_samples: Box<[AtomicU32]>,
    sidetone_read: AtomicUsize,
    sidetone_write: AtomicUsize,
    sidetone_route_available: AtomicBool,
}

impl Default for MicQueue {
    fn default() -> Self {
        Self {
            samples: Mutex::default(),
            ready: Condvar::new(),
            meter_level: AtomicU32::new((-80.0f32).to_bits()),
            sidetone_samples: std::iter::repeat_with(|| AtomicU32::new(0))
                .take(SIDETONE_QUEUE_CAPACITY).collect::<Vec<_>>().into_boxed_slice(),
            sidetone_read: AtomicUsize::new(0),
            sidetone_write: AtomicUsize::new(0),
            sidetone_route_available: AtomicBool::new(false),
        }
    }
}""",
    )
    replace_once(
        NATIVE_AUDIO,
        "    pub fn meter_level(&self) -> f32 { f32::from_bits(self.meter_level.load(Ordering::Relaxed)) }\n\n",
        """    pub fn meter_level(&self) -> f32 { f32::from_bits(self.meter_level.load(Ordering::Relaxed)) }
    pub fn set_sidetone_route_available(&self, available: bool) {
        self.sidetone_route_available.store(available, Ordering::Release);
    }
    pub fn sidetone_route_available(&self) -> bool {
        self.sidetone_route_available.load(Ordering::Acquire)
    }
    pub fn push_sidetone(&self, samples: &[i16], volume: f32) {
        let capacity = self.sidetone_samples.len();
        let mut write = self.sidetone_write.load(Ordering::Relaxed);
        let read = self.sidetone_read.load(Ordering::Acquire);
        let volume = volume.clamp(0.0, 1.0);
        for sample in samples {
            if write.wrapping_sub(read) >= capacity {
                break;
            }
            let value = ((*sample as f32 / 32768.0) * volume).clamp(-1.0, 1.0);
            self.sidetone_samples[write % capacity].store(value.to_bits(), Ordering::Relaxed);
            write = write.wrapping_add(1);
        }
        self.sidetone_write.store(write, Ordering::Release);
    }
    pub fn pop_sidetone(&self) -> Option<f32> {
        let capacity = self.sidetone_samples.len();
        loop {
            let read = self.sidetone_read.load(Ordering::Relaxed);
            let write = self.sidetone_write.load(Ordering::Acquire);
            if read == write {
                return None;
            }
            let value = f32::from_bits(
                self.sidetone_samples[read % capacity].load(Ordering::Relaxed)
            );
            if self.sidetone_read.compare_exchange_weak(
                read,
                read.wrapping_add(1),
                Ordering::AcqRel,
                Ordering::Relaxed,
            ).is_ok() {
                return Some(value);
            }
        }
    }
    pub fn clear_sidetone(&self) {
        loop {
            let read = self.sidetone_read.load(Ordering::Acquire);
            let write = self.sidetone_write.load(Ordering::Acquire);
            if read == write {
                return;
            }
            if self.sidetone_read.compare_exchange_weak(
                read, write, Ordering::AcqRel, Ordering::Relaxed
            ).is_ok() {
                return;
            }
        }
    }

""",
    )
    replace_once(
        NATIVE_AUDIO,
        "        self.set_meter_level(-80.0);\n",
        "        self.set_meter_level(-80.0);\n        self.clear_sidetone();\n        self.set_sidetone_route_available(false);\n",
    )


def patch_settings_and_controls() -> None:
    replace_once(
        SETTINGS,
        "    pub noise_suppression: bool,\n",
        "    pub noise_suppression: bool,\n    pub sidetone: bool,\n    pub sidetone_volume: u32,\n",
    )
    replace_once(
        SETTINGS,
        "            noise_suppression: true,\n",
        "            noise_suppression: true,\n            sidetone: false,\n            sidetone_volume: 35,\n",
    )
    replace_once(
        SETTINGS,
        '    StoredField::text(\n        "input_device",',
        """    StoredField::value(
        "sidetone_volume",
        |settings, value| {
            if let Ok(value) = value.parse::<u32>() {
                settings.sidetone_volume = value.min(100);
            }
        },
        |settings| settings.sidetone_volume.to_string(),
    ),
    StoredField::text(
        "input_device",""",
    )

    replace_once(
        VOICE,
        "static NOISE_SUPPRESSION_MIC_GAIN: AtomicU32 = AtomicU32::new(1.0f32.to_bits());\n",
        """static NOISE_SUPPRESSION_MIC_GAIN: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static SIDETONE_ENABLED: AtomicBool = AtomicBool::new(false);
static SIDETONE_VOLUME: AtomicU32 = AtomicU32::new(35);
""",
    )
    replace_once(
        VOICE,
        """pub fn noise_suppression_enabled() -> bool {
    NOISE_SUPPRESSION.load(Ordering::Relaxed)
}

""",
        """pub fn noise_suppression_enabled() -> bool {
    NOISE_SUPPRESSION.load(Ordering::Relaxed)
}

pub fn sidetone_enabled() -> bool {
    SIDETONE_ENABLED.load(Ordering::Acquire)
}

pub fn sidetone_volume() -> f32 {
    SIDETONE_VOLUME.load(Ordering::Relaxed) as f32 / 100.0
}

""",
    )
    replace_once(
        VOICE,
        "        NOISE_SUPPRESSION.store(s.noise_suppression, Ordering::Relaxed);\n",
        "        NOISE_SUPPRESSION.store(s.noise_suppression, Ordering::Relaxed);\n"
        "        SIDETONE_ENABLED.store(s.sidetone, Ordering::Release);\n"
        "        SIDETONE_VOLUME.store(s.sidetone_volume.min(100), Ordering::Relaxed);\n",
    )
    replace_once(
        ENGINE_MOD,
        "noise_suppression_voice_mode, payload",
        "noise_suppression_voice_mode, sidetone_enabled, sidetone_volume, payload",
    )


def patch_microphone_worker() -> None:
    old_block = """        if talk {
            if let Ok(data) = encoder.encode(&pcm) {
                send(&Out::Mic {
                    data,
                    sequence,
                    whispering: c.whisper,
                });
                sequence += 1;
                sending = true;
            }
        } else if sending {
            send(&Out::Mic {
                data: Vec::new(),
                sequence,
                whispering: false,
            });
            sequence += 1;
            encoder.reset();
            sending = false;
            hold = 0;
        }"""
    new_block = """        if talk {
            if let Ok(data) = encoder.encode(&pcm) {
                let monitor_route = crate::voice_chat::engine::sidetone_enabled()
                    && horizon_gamecontroller::audio_session::sidetone_output_available();
                mic.set_sidetone_route_available(monitor_route);
                if monitor_route {
                    mic.push_sidetone(
                        &pcm,
                        crate::voice_chat::engine::sidetone_volume(),
                    );
                } else {
                    mic.clear_sidetone();
                }
                send(&Out::Mic {
                    data,
                    sequence,
                    whispering: c.whisper,
                });
                sequence += 1;
                sending = true;
            } else {
                mic.clear_sidetone();
                mic.set_sidetone_route_available(false);
            }
        } else {
            mic.clear_sidetone();
            mic.set_sidetone_route_available(false);
            if sending {
                send(&Out::Mic {
                    data: Vec::new(),
                    sequence,
                    whispering: false,
                });
                sequence += 1;
                encoder.reset();
                sending = false;
                hold = 0;
            }
        }"""
    replace_once(MIC_WORKER, old_block, new_block)
    replace_once(
        MIC_WORKER,
        "            if q.len() < FRAME {\n                drop(q);\n                if sending {\n",
        "            if q.len() < FRAME {\n                drop(q);\n"
        "                mic.clear_sidetone();\n"
        "                mic.set_sidetone_route_available(false);\n"
        "                if sending {\n",
    )


def patch_output_backend() -> None:
    replace_once(
        AUDIO_BACKEND,
        "        .and_then(|d| open_output(&d, mixer.clone()))",
        "        .and_then(|d| open_output(&d, mixer.clone(), mic.clone()))",
    )
    replace_once(
        AUDIO_BACKEND,
        """fn open_output(
    device: &cpal::Device,
    mixer: Arc<Mutex<Mixer>>,
) -> Result<(Stream, String), String> {""",
        """fn open_output(
    device: &cpal::Device,
    mixer: Arc<Mutex<Mixer>>,
    mic: Arc<MicQueue>,
) -> Result<(Stream, String), String> {""",
    )

    output_calls = (
        ("output::<f32>(device, &config, mixer, |v| v)",
         "output::<f32>(device, &config, mixer, mic.clone(), |v| v)"),
        ("output::<i16>(device, &config, mixer, |v| (v * 32767.0) as i16)",
         "output::<i16>(device, &config, mixer, mic.clone(), |v| (v * 32767.0) as i16)"),
        ("output::<i32>(device, &config, mixer, |v| (v as f64 * 2147483647.0) as i32)",
         "output::<i32>(device, &config, mixer, mic.clone(), |v| (v as f64 * 2147483647.0) as i32)"),
        ("output::<u16>(device, &config, mixer, |v| ((v + 1.0) * 32767.5) as u16)",
         "output::<u16>(device, &config, mixer, mic.clone(), |v| ((v + 1.0) * 32767.5) as u16)"),
    )
    for old, new in output_calls:
        replace_once(AUDIO_BACKEND, old, new)

    replace_once(
        AUDIO_BACKEND,
        """    mixer: Arc<Mutex<Mixer>>,
    convert: fn(f32) -> T,
) -> Result<Stream, String> {""",
        """    mixer: Arc<Mutex<Mixer>>,
    mic: Arc<MicQueue>,
    convert: fn(f32) -> T,
) -> Result<Stream, String> {""",
    )
    replace_once(
        AUDIO_BACKEND,
        "    let rate = config.sample_rate.0;\n    device\n        .build_output_stream(",
        "    let rate = config.sample_rate.0;\n    let mut sidetone = SidetoneResampler::new();\n"
        "    device\n        .build_output_stream(",
    )

    old_loop = """                let mut m = mixer.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let [l, r] = m.sample(rate);
                    match frame.len() {
                        1 => frame[0] = convert((l + r) * 0.5),
                        _ => {
                            frame[0] = convert(l);
                            frame[1] = convert(r);"""
    new_loop = """                let mut m = mixer.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let [l, r] = m.sample(rate);
                    let monitor_sample = sidetone.sample(&mic, rate);
                    let monitor = if crate::voice_chat::engine::sidetone_enabled()
                        && mic.sidetone_route_available()
                    {
                        monitor_sample
                    } else {
                        0.0
                    };
                    match frame.len() {
                        1 => frame[0] = convert(((l + r) * 0.5 + monitor).clamp(-1.0, 1.0)),
                        _ => {
                            frame[0] = convert((l + monitor).clamp(-1.0, 1.0));
                            frame[1] = convert((r + monitor).clamp(-1.0, 1.0));"""
    replace_once(AUDIO_BACKEND, old_loop, new_loop)

    resampler = """struct SidetoneResampler {
    phase: f64,
    previous: f32,
    next: f32,
}

impl SidetoneResampler {
    fn new() -> Self {
        Self { phase: 0.0, previous: 0.0, next: 0.0 }
    }

    fn sample(&mut self, mic: &MicQueue, rate: u32) -> f32 {
        if rate == SAMPLE_RATE {
            return mic.pop_sidetone().unwrap_or(0.0);
        }
        self.phase += f64::from(SAMPLE_RATE) / f64::from(rate.max(1));
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.previous = self.next;
            self.next = mic.pop_sidetone().unwrap_or(0.0);
        }
        self.previous + (self.next - self.previous) * self.phase as f32
    }
}

"""
    replace_once(
        AUDIO_BACKEND,
        "fn output<T: SizedSample + Send + 'static>(",
        resampler + "fn output<T: SizedSample + Send + 'static>(",
    )


def patch_ios_route_guard() -> None:
    replace_once(
        AUDIO_SESSION,
        "/// Snapshot of the iOS recording session at the moment voice chat asks for input.",
        """/// True only while every active output is a known headphone-style route.
pub fn sidetone_output_available() -> bool {
    #[cfg(target_os = "ios")]
    { ios::sidetone_output_available() }
    #[cfg(not(target_os = "ios"))]
    { false }
}

/// Snapshot of the iOS recording session at the moment voice chat asks for input.""",
    )
    replace_once(
        AUDIO_SESSION,
        "    /// Read live AVAudioSession state immediately before CPAL enumerates RemoteIO.",
        """    /// A speaker or receiver route is deliberately rejected to prevent acoustic feedback.
    pub fn sidetone_output_available() -> bool {
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else { return false; };
        let route: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*session, currentRoute] };
        let Some(route) = route else { return false; };
        let outputs: Retained<AnyObject> =
            unsafe { msg_send![&*route, outputs] };
        let count: usize = unsafe { msg_send![&*outputs, count] };
        if count == 0 {
            return false;
        }
        for index in 0..count {
            let port: Retained<AnyObject> =
                unsafe { msg_send![&*outputs, objectAtIndex: index] };
            let port_type: Retained<NSString> =
                unsafe { msg_send![&*port, portType] };
            let name = port_type.to_string();
            if !matches!(
                name.as_str(),
                "Headphones" | "BluetoothA2DP" | "BluetoothHFP" | "BluetoothLE" | "USBAudio"
            ) {
                return false;
            }
        }
        true
    }

    /// Read live AVAudioSession state immediately before CPAL enumerates RemoteIO.""",
    )


def patch_ui_and_menu() -> None:
    replace_once(UI_MOD, "    Gain(i32),\n", "    Gain(i32),\n    Sidetone,\n    SidetoneVolume(i32),\n")
    replace_once(UI_MOD, "    Volumes,\n", "    Volumes,\n    Sidetone,\n")
    replace_once(
        UI_MOD,
        "            Screen::Settings | Screen::Groups | Screen::Volumes => {\n",
        "            Screen::Settings | Screen::Groups | Screen::Volumes | Screen::Sidetone => {\n",
    )
    replace_once(
        UI_MOD,
        "            Screen::Volumes => strings().player_volumes,\n            Screen::Main => strings().voice_chat,\n",
        "            Screen::Volumes => strings().player_volumes,\n"
        "            Screen::Sidetone => \"Autoescucha\",\n"
        "            Screen::Main => strings().voice_chat,\n",
    )
    replace_once(
        UI_MOD,
        "            Screen::Volumes => self.draw_volumes(out, view, cx, y0 + 24.0, cw, y0 + h - 8.0),\n"
        "            Screen::Main => {}\n",
        "            Screen::Volumes => self.draw_volumes(out, view, cx, y0 + 24.0, cw, y0 + h - 8.0),\n"
        "            Screen::Sidetone => self.draw_sidetone(out, view, cx, y0 + 24.0, cw),\n"
        "            Screen::Main => {}\n",
    )

    replace_once(
        UI_SETTINGS,
        """        out.button(
            [ix, y + if compact { 53.0 } else { 55.0 }, iw, 12.0],
            &format!("RNNoise: {}", if s.noise_suppression { strings().on } else { strings().off }),
            Action::NoiseSuppression,
            Some(s.noise_suppression),
        );
        y += devices_h + gap;

        out.settings_card([x, y, w, levels_h], strings().levels);""",
        """        out.button(
            [ix, y + if compact { 53.0 } else { 55.0 }, iw * 0.48, 12.0],
            &format!("RNNoise: {}", if s.noise_suppression { strings().on } else { strings().off }),
            Action::NoiseSuppression,
            Some(s.noise_suppression),
        );
        out.button(
            [ix + iw * 0.50, y + if compact { 53.0 } else { 55.0 }, iw * 0.50, 12.0],
            "Autoescucha",
            Action::Open(super::Screen::Sidetone),
            None,
        );
        y += devices_h + gap;

        out.settings_card([x, y, w, levels_h], strings().levels);""",
    )

    replace_once(
        UI_SETTINGS,
        "    /// The open device list: a dark popup under its picker with the OS\n",
        """    pub(super) fn draw_sidetone(
        &self,
        out: &mut Out<'_>,
        view: &View,
        x: f32,
        top: f32,
        w: f32,
    ) {
        let ix = x + 8.0;
        let iw = w - 16.0;
        let mut y = top;
        out.settings_card([x, y, w, 44.0], "Autoescucha del micrófono");
        out.button(
            [ix, y + 21.0, iw, 14.0],
            &format!("Monitor: {}", if view.settings.sidetone { strings().on } else { strings().off }),
            Action::Sidetone,
            Some(view.settings.sidetone),
        );
        y += 51.0;
        out.settings_card([x, y, w, 48.0], "Volumen independiente");
        out.stepper(
            [ix, y + 23.0],
            iw,
            "Volumen de autoescucha",
            &format!("{}%", view.settings.sidetone_volume),
            Action::SidetoneVolume(-5),
            Action::SidetoneVolume(5),
        );
        y += 55.0;
        out.text("Solo se escucha mientras transmites.", [ix, y], INK_SOFT);
        out.text("Conecta audífonos para activarlo.", [ix, y + 13.0], INK_FAINT);
    }

    /// The open device list: a dark popup under its picker with the OS
""",
    )

    replace_once(
        MENU,
        "            A::Gain(d) => {\n",
        """            A::Sidetone => {
                self.settings.sidetone = !self.settings.sidetone;
                self.save();
                self.mic.clear_sidetone();
                self.mic.set_sidetone_route_available(false);
            }
            A::SidetoneVolume(d) => {
                self.settings.sidetone_volume =
                    (self.settings.sidetone_volume as i32 + d).clamp(0, 100) as u32;
                self.save();
            }
            A::Gain(d) => {
""",
    )


def main() -> None:
    required = (ENGINE, NATIVE_AUDIO, MIC_WORKER, SETTINGS, VOICE, ENGINE_MOD,
                UI_MOD, UI_SETTINGS, MENU, AUDIO_BACKEND, AUDIO_SESSION)
    missing = [str(path.relative_to(ROOT)) for path in required if not path.exists()]
    if missing:
        raise SystemExit("Run tools/prepare_jk_voice_chat.py --finish first; missing: " + ", ".join(missing))

    patch_native_queue()
    patch_settings_and_controls()
    patch_microphone_worker()
    patch_output_backend()
    patch_ios_route_guard()
    patch_ui_and_menu()

    require(NATIVE_AUDIO, (
        "sidetone_samples: Box<[AtomicU32]>",
        "pub fn push_sidetone(&self, samples: &[i16], volume: f32)",
        "pub fn pop_sidetone(&self) -> Option<f32>",
        "self.set_sidetone_route_available(false);",
    ))
    require(MIC_WORKER, (
        "crate::voice_chat::engine::sidetone_enabled()",
        "crate::voice_chat::engine::sidetone_volume()",
        "mic.push_sidetone(",
        "sidetone_output_available()",
        "mic.clear_sidetone();",
    ))
    require(SETTINGS, ("sidetone: false", "sidetone_volume: 35", '"sidetone_volume"'))
    require(VOICE, ("SIDETONE_ENABLED", "sidetone_enabled()", "sidetone_volume()"))
    require(ENGINE_MOD, ("sidetone_enabled", "sidetone_volume"))
    require(AUDIO_BACKEND, (
        "struct SidetoneResampler",
        "mic.sidetone_route_available()",
        "crate::voice_chat::engine::sidetone_enabled()",
    ))
    require(AUDIO_SESSION, (
        "pub fn sidetone_output_available() -> bool",
        '"Headphones" | "BluetoothA2DP" | "BluetoothHFP" | "BluetoothLE" | "USBAudio"',
    ))
    require(UI_MOD, ("Screen::Sidetone", "SidetoneVolume(i32)"))
    require(UI_SETTINGS, ("pub(super) fn draw_sidetone", "Action::SidetoneVolume(5)"))
    require(MENU, ("A::Sidetone =>", "A::SidetoneVolume(d)"))
    print("JK Voice Chat sidetone calibration path prepared and statically checked.", flush=True)


if __name__ == "__main__":
    main()
