#!/usr/bin/env python3
"""Prepare JKearnsl Voice Chat 1.0.3 for the Horizon PE iOS source build.

Run --bundle-only before packaging/ios/native_stage.sh, then --finish after it.
The first pass rewrites helpers that horizon-mixins inlines; the second vendors
the pinned engine/Opus source, wires iOS dependencies and registers the runtime package.
"""
from __future__ import annotations

import argparse
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UPSTREAM = "https://github.com/JKearnsl/voice-chat.git"
REVISION = "eb390a8cf75e2d23f7b0613fc473293d3dc49cb0"
MOD = ROOT / "native-mods/voice_chat/mixins/voice_chat"


def run(*args: str, cwd: Path | None = None) -> None:
    print("+", " ".join(args), flush=True)
    subprocess.run(args, cwd=cwd, check=True)


def replace_once(path: Path, old: str, new: str) -> None:
    text = path.read_text(encoding="utf-8")
    if new in text:
        return
    if text.count(old) != 1:
        raise SystemExit(f"{path}: expected exactly one insertion point: {old!r}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


def add_target_dependency(manifest: Path, target: str, line: str) -> None:
    text = manifest.read_text(encoding="utf-8")
    name = line.split("=", 1)[0].strip()
    section = f"[target.'cfg(target_os = \"{target}\")'.dependencies]"
    if section not in text:
        raise SystemExit(f"{manifest}: missing {section}")
    _, after = text.split(section, 1)
    section_body = after.split("\n[", 1)[0]
    if re.search(rf"(?m)^{re.escape(name)}\s*=", section_body):
        return
    text = text.replace(section + "\n", section + "\n" + line + "\n", 1)
    manifest.write_text(text, encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle-only", action="store_true",
                        help="patch native mixin helpers before native_stage.sh")
    parser.add_argument("--finish", action="store_true",
                        help="install engine, dependencies and runtime package after native_stage.sh")
    args = parser.parse_args()
    if args.bundle_only == args.finish:
        parser.error("choose exactly one of --bundle-only or --finish")

    work = ROOT / ".local/jk-voice-chat-upstream"
    if not work.exists():
        work.parent.mkdir(parents=True, exist_ok=True)
        run("git", "clone", "--filter=blob:none", "--no-checkout", UPSTREAM, str(work))
        run("git", "checkout", "--detach", REVISION, cwd=work)
    actual = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=work, text=True
    ).strip()
    if actual != REVISION:
        raise SystemExit(f"JK source pin mismatch: expected {REVISION}, got {actual}")

    # horizon-mixins inlines these helpers, so adapt them before native_stage.sh.
    substitutions = {
        "voice_chat::engine": "crate::voice_chat::engine",
        "voice_chat::config": "crate::voice_chat::config",
    }
    for helper in MOD.glob("*.rs"):
        text = helper.read_text(encoding="utf-8")
        for old, new in substitutions.items():
            text = text.replace(old, new)
        helper.write_text(text, encoding="utf-8")
    if args.bundle_only:
        print(f"JK Voice Chat helpers prepared ({REVISION[:12]}).", flush=True)
        return

    client = ROOT / "crates/horizon-client"
    voice = client / "src/voice_chat"
    if voice.exists():
        shutil.rmtree(voice)
    shutil.copytree(work / "src/engine", voice / "engine")

    # Publish the raw microphone peak independently from VAD-gated samples.
    native_audio = voice / "engine/audio/native.rs"
    replace_once(native_audio,
        "use std::sync::{Arc, Condvar, Mutex, OnceLock};\n",
        "use std::sync::{Arc, Condvar, Mutex, OnceLock};\n"
        "use std::sync::atomic::{AtomicU32, Ordering};\n")
    replace_once(native_audio,
        "#[derive(Default)]\npub struct MicQueue {\n    pub samples: Mutex<VecDeque<f32>>,\n    pub ready: Condvar,\n}\n",
        "pub struct MicQueue {\n    pub samples: Mutex<VecDeque<f32>>,\n    pub ready: Condvar,\n    meter_level: AtomicU32,\n}\n\n"
        "impl Default for MicQueue {\n    fn default() -> Self {\n"
        "        Self { samples: Mutex::default(), ready: Condvar::new(), meter_level: AtomicU32::new((-80.0f32).to_bits()) }\n"
        "    }\n}\n")
    replace_once(native_audio,
        "impl MicQueue {\n    pub fn push(&self, samples: &[f32]) {\n",
        "impl MicQueue {\n"
        "    pub fn set_meter_level(&self, level_db: f32) { self.meter_level.store(level_db.to_bits(), Ordering::Relaxed); }\n"
        "    pub fn meter_level(&self) -> f32 { f32::from_bits(self.meter_level.load(Ordering::Relaxed)) }\n\n"
        "    pub fn push(&self, samples: &[f32]) {\n")
    replace_once(native_audio,
        "    pub fn clear(&self) {\n        self.samples.lock().unwrap().clear();\n    }\n",
        "    pub fn clear(&self) {\n        self.samples.lock().unwrap().clear();\n        self.set_meter_level(-80.0);\n    }\n")

    mic_worker = voice / "engine/net/worker.rs"
    replace_once(mic_worker,
        "                shared\n                    .mic_level\n                    .store(IDLE_LEVEL_DB.to_bits(), Ordering::Relaxed);\n",
        "                shared.mic_level.store(mic.meter_level().to_bits(), Ordering::Relaxed);\n")
    replace_once(mic_worker,
        "        shared.mic_level.store(db.to_bits(), Ordering::Relaxed);\n",
        "        shared.mic_level.store(mic.meter_level().to_bits(), Ordering::Relaxed);\n")

    # Persist and expose RNNoise as an optional setting in the voice menu.
    settings_file = voice / "engine/settings.rs"
    replace_once(settings_file, "    pub hud: bool,\n", "    pub hud: bool,\n    pub noise_suppression: bool,\n")
    replace_once(settings_file, "            hud: true,\n", "            hud: true,\n            noise_suppression: true,\n")
    replace_once(
        settings_file,
        '    StoredField::text(\n        "input_device",',
        '    StoredField::value(\n        "noise_suppression",\n'
        '        |settings, value| {\n'
        '            if let Ok(value) = value.parse() {\n'
        '                settings.noise_suppression = value;\n'
        '            }\n'
        '        },\n'
        '        |settings| settings.noise_suppression.to_string(),\n'
        '    ),\n'
        '    StoredField::text(\n        "input_device",',
    )
    replace_once(
        settings_file,
        '            format!("{}: {}", strings().status_on_screen, on_off(self.hud)),\n',
        '            format!("{}: {}", strings().status_on_screen, on_off(self.hud)),\n'
        '            format!("RNNoise: {}", on_off(self.noise_suppression)),\n',
    )
    replace_once(
        settings_file,
        "            7 => self.hud = !self.hud,\n",
        "            7 => self.hud = !self.hud,\n            8 => self.noise_suppression = !self.noise_suppression,\n",
    )

    voice_file = voice / "engine/voice.rs"
    replace_once(
        voice_file,
        "use crate::net::{Conn, IDLE_LEVEL_DB, Redirect, Shared, Status};\n",
        "use crate::net::{Conn, Controls, IDLE_LEVEL_DB, Mode, Redirect, Shared, Status};\n",
    )
    replace_once(
        voice_file,
        "use std::sync::atomic::{AtomicBool, Ordering};\n",
        "use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};\n",
    )
    replace_once(
        voice_file,
        "static SOUND_CARD: AtomicBool = AtomicBool::new(true);\n",
        "static SOUND_CARD: AtomicBool = AtomicBool::new(true);\n"
        "static NOISE_SUPPRESSION: AtomicBool = AtomicBool::new(true);\n"
        "static NOISE_SUPPRESSION_ACTIVE: AtomicBool = AtomicBool::new(false);\n"
        "static NOISE_SUPPRESSION_VOICE_MODE: AtomicBool = AtomicBool::new(false);\n"
        "static NOISE_SUPPRESSION_GENERATION: AtomicU64 = AtomicU64::new(0);\n"
        "static NOISE_SUPPRESSION_THRESHOLD_DB: AtomicU32 = AtomicU32::new((-50.0f32).to_bits());\n"
        "static NOISE_SUPPRESSION_MIC_GAIN: AtomicU32 = AtomicU32::new(1.0f32.to_bits());\n\n"
        "pub fn noise_suppression_enabled() -> bool {\n"
        "    NOISE_SUPPRESSION.load(Ordering::Relaxed)\n"
        "}\n\n"
        "pub fn noise_suppression_active() -> bool {\n"
        "    NOISE_SUPPRESSION_ACTIVE.load(Ordering::Acquire)\n"
        "}\n\n"
        "pub fn noise_suppression_voice_mode() -> bool {\n"
        "    NOISE_SUPPRESSION_VOICE_MODE.load(Ordering::Acquire)\n"
        "}\n\n"
        "pub fn noise_suppression_generation() -> u64 {\n"
        "    NOISE_SUPPRESSION_GENERATION.load(Ordering::Acquire)\n"
        "}\n\n"
        "pub fn noise_suppression_threshold_db() -> f32 {\n"
        "    f32::from_bits(NOISE_SUPPRESSION_THRESHOLD_DB.load(Ordering::Relaxed))\n"
        "}\n\n"
        "pub fn noise_suppression_mic_gain() -> f32 {\n"
        "    f32::from_bits(NOISE_SUPPRESSION_MIC_GAIN.load(Ordering::Relaxed))\n"
        "}\n\n"
        "fn update_noise_suppression_activity(controls: &Controls) {\n"
        "    NOISE_SUPPRESSION_THRESHOLD_DB.store(controls.threshold_db.to_bits(), Ordering::Relaxed);\n"
        "    NOISE_SUPPRESSION_MIC_GAIN.store(controls.mic_gain.to_bits(), Ordering::Relaxed);\n"
        "    let voice_mode = matches!(controls.mode, Mode::Voice);\n"
        "    let mode_changed = NOISE_SUPPRESSION_VOICE_MODE.swap(voice_mode, Ordering::AcqRel) != voice_mode;\n"
        "    let active = NOISE_SUPPRESSION.load(Ordering::Relaxed)\n"
        "        && !controls.muted\n"
        "        && !controls.disabled\n"
        "        && match controls.mode {\n"
        "            Mode::PushToTalk => controls.ptt || controls.whisper,\n"
        "            Mode::Voice => true,\n"
        "        };\n"
        "    let active_changed = NOISE_SUPPRESSION_ACTIVE.swap(active, Ordering::AcqRel) != active;\n"
        "    if mode_changed || active_changed {\n"
        "        NOISE_SUPPRESSION_GENERATION.fetch_add(1, Ordering::Release);\n"
        "    }\n"
        "}\n",
    )
    replace_once(
        voice_file,
        "        let s = &self.settings;\n        let mut c = self.shared.controls.lock().unwrap();\n",
        "        let s = &self.settings;\n"
        "        NOISE_SUPPRESSION.store(s.noise_suppression, Ordering::Relaxed);\n"
        "        let mut c = self.shared.controls.lock().unwrap();\n",
    )
    replace_once(
        voice_file,
        "        c.player_volumes = s\n            .player_volumes\n            .iter()\n            .map(|(uuid, volume)| (*uuid, *volume as f32 / 100.0))\n            .collect();\n",
        "        c.player_volumes = s\n            .player_volumes\n            .iter()\n            .map(|(uuid, volume)| (*uuid, *volume as f32 / 100.0))\n            .collect();\n"
        "        update_noise_suppression_activity(&c);\n",
    )
    replace_once(
        voice_file,
        "        Key::PushToTalk => v.shared.controls.lock().unwrap().ptt = down,\n"
        "        Key::Whisper => v.shared.controls.lock().unwrap().whisper = down,\n",
        "        Key::PushToTalk => {\n"
        "            let mut controls = v.shared.controls.lock().unwrap();\n"
        "            controls.ptt = down;\n"
        "            update_noise_suppression_activity(&controls);\n"
        "        }\n"
        "        Key::Whisper => {\n"
        "            let mut controls = v.shared.controls.lock().unwrap();\n"
        "            controls.whisper = down;\n"
        "            update_noise_suppression_activity(&controls);\n"
        "        }\n",
    )

    engine_file = voice / "engine/mod.rs"
    replace_once(
        engine_file,
        "    Tick, key, load, mic_queue, mixer, payload, reload, set_language, settings_buttons,\n",
        "    Tick, key, load, mic_queue, mixer, noise_suppression_active, noise_suppression_enabled, noise_suppression_generation, noise_suppression_mic_gain, noise_suppression_threshold_db, noise_suppression_voice_mode, payload, reload, set_language, settings_buttons,\n",
    )

    ui_mod = voice / "engine/ui/mod.rs"
    replace_once(ui_mod, "    Gain(i32),\n", "    Gain(i32),\n    NoiseSuppression,\n")

    ui_settings = voice / "engine/ui/settings.rs"
    replace_once(
        ui_settings,
        "            (53.0, 76.0, 71.0, 5.0)\n",
        "            (68.0, 76.0, 68.0, 0.0)\n",
    )
    replace_once(
        ui_settings,
        "            (55.0, 76.0, 97.0, 3.0)\n",
        "            (70.0, 76.0, 90.0, 0.0)\n",
    )
    replace_once(
        ui_settings,
        "        y += devices_h + gap;\n\n        out.settings_card([x, y, w, levels_h], strings().levels);",
        """        out.button(
            [ix, y + if compact { 53.0 } else { 55.0 }, iw, 12.0],
            &format!("RNNoise: {}", if s.noise_suppression { strings().on } else { strings().off }),
            Action::NoiseSuppression,
            Some(s.noise_suppression),
        );
        y += devices_h + gap;

        out.settings_card([x, y, w, levels_h], strings().levels);""",
    )

    menu_file = voice / "engine/menu.rs"
    replace_once(
        menu_file,
        "        let before = (self.settings.muted, self.settings.disabled);\n",
        "        let before = (self.settings.muted, self.settings.disabled);\n"
        "        let noise_before = self.settings.noise_suppression;\n",
    )
    replace_once(
        menu_file,
        "        if before.1 != self.settings.disabled {\n            self.restart_audio();\n        }\n",
        "        if before.1 != self.settings.disabled || noise_before != self.settings.noise_suppression {\n"
        "            self.restart_audio();\n        }\n",
    )
    replace_once(
        menu_file,
        "            A::Gain(d) => {\n",
        "            A::NoiseSuppression => self.click(8),\n            A::Gain(d) => {\n",
    )
    (voice / "config.rs").write_text(
        (work / "src/config.rs").read_text(encoding="utf-8").replace(
            "crate::engine", "crate::voice_chat::engine"
        ),
        encoding="utf-8",
    )
    hooks_source = (work / "src/hooks.rs").read_text(encoding="utf-8")
    hooks_source = hooks_source.replace(
        "crate::engine", "crate::voice_chat::engine"
    ).replace(
        "#[mod_api::horizon_mod]",
        "#[horizon_mod_api_macros::horizon_mod]",
    )
    (voice / "hooks.rs").write_text(hooks_source, encoding="utf-8")
    (voice / "mod.rs").write_text(
        "//! JKearnsl Voice Chat 1.0.3 engine and native mod hooks.\n"
        "pub mod config;\n"
        "pub mod engine;\n"
        'include!("hooks.rs");\n',
        encoding="utf-8",
    )

    # The upstream engine's crate root is now horizon_client::voice_chat::engine.
    for source in (voice / "engine").rglob("*.rs"):
        source_text = source.read_text(encoding="utf-8")
        # Preserve the upstream crate-root NAME reference while relocating the engine.
        # A plain crate:: prefix rewrite would otherwise produce engine::engine::NAME.
        # Upstream crate::engine::NAME means the NAME constant in its
        # engine module. After nesting the source under voice_chat::engine,
        # the correct relocated path is crate::voice_chat::engine::NAME.
        source_text = source_text.replace(
            "crate::engine::NAME", "crate::NAME"
        )
        source_text = source_text.replace(
            "crate::", "crate::voice_chat::engine::"
        )
        source.write_text(source_text, encoding="utf-8")
    engine_root = voice / "engine/mod.rs"
    engine_text = engine_root.read_text(encoding="utf-8").replace(
        'pub const ID: &str = env!("CARGO_PKG_NAME");',
        'pub const ID: &str = "voice_chat";',
    )
    engine_root.write_text(engine_text, encoding="utf-8")

    # JK bundles a pure-Rust Opus implementation; build it as a workspace crate.
    opus = ROOT / "crates/opus-rs"
    if opus.exists():
        shutil.rmtree(opus)
    shutil.copytree(work / "src/opus-rs", opus)
    replace_once(
        ROOT / "Cargo.toml",
        '    "crates/horizon-mod-api",\n',
        '    "crates/horizon-mod-api",\n    "crates/opus-rs",\n',
    )

    client_manifest = client / "Cargo.toml"
    add_target_dependency(client_manifest, "ios", 'aes-gcm = "0.10"')
    add_target_dependency(
        client_manifest, "ios",
        'cpal = { version = "0.16.0", default-features = false }',
    )
    add_target_dependency(
        client_manifest, "ios", 'opus-rs = { path = "../opus-rs" }'
    )
    add_target_dependency(client_manifest, "ios", 'nnnoiseless = "0.5.2"')
    add_target_dependency(client_manifest, "ios", 'rtrb = "0.4.1"')
    replace_once(
        client / "src/lib.rs",
        "pub mod game;\n",
        "pub mod game;\n"
        "/// JKearnsl Voice Chat 1.0.3, built into the iOS game.\n"
        '#[cfg(target_os = "ios")]\n'
        "pub mod voice_chat;\n",
    )

    # This backend module is injected into game::network::remote by native_stage.sh.
    audio_text = (work / "src/mixins/audio.rs").read_text(encoding="utf-8")
    audio_text = audio_text.replace(
        "voice_chat::engine", "crate::voice_chat::engine"
    )
    # Configure and activate iOS recording before CPAL starts the speaker stream.
    # Starting output first can initialize RemoteIO with a playback-only session.
    audio_text = audio_text.replace(
        """    let (output, out_info) = match pick_device(host, &choice.1, false)""",
        """    let microphone_permission =
        horizon_gamecontroller::audio_session::request_microphone_permission();
    let (output, out_info) = match pick_device(host, &choice.1, false)""",
    )
    if "let microphone_permission =" not in audio_text:
        raise SystemExit("failed to configure the iOS microphone session before CPAL output startup")
    # CPAL output startup can alter the shared iOS audio session. Reapply
    # PlayAndRecord only after the speaker stream has been opened, and before
    # CPAL enumerates RemoteIO input formats. open_streams is also used for
    # device restarts and rescans, so this covers those paths too.
    audio_text = audio_text.replace(
        """    let (input, in_info) = match pick_device(host, &choice.0, true)
        .ok_or_else(|| "no microphone".into())
        .and_then(|d| open_input(&d, mic.clone()))
    {""",
        """    let microphone_session = microphone_permission.and_then(|()| {
        horizon_gamecontroller::audio_session::activate_microphone_session()
    });
    let (input, in_info) = match microphone_session
        .and_then(|diagnostics| {
            eprintln!("voice_chat: iOS microphone session before CPAL input: {diagnostics}");
            pick_device(host, &choice.0, true).ok_or_else(|| "no microphone".into())
        })
        .and_then(|d| open_input(&d, mic.clone()))
    {""",
    )
    if "request_microphone_permission()" not in audio_text:
        raise SystemExit("failed to request microphone permission before CPAL input enumeration")
    if "activate_microphone_session()" not in audio_text:
        raise SystemExit("failed to reactivate PlayAndRecord after CPAL output startup")
    if audio_text.index("activate_microphone_session()") > audio_text.index("pick_device(host, &choice.0, true)"):
        raise SystemExit("microphone session is reactivated after CPAL input-device enumeration")
    if audio_text.index("request_microphone_permission()") > audio_text.index("let (output, out_info)"):
        raise SystemExit("microphone session is configured after the CPAL output stream starts")
    if audio_text.index("microphone_permission") > audio_text.index("pick_device(host, &choice.0, true)"):
        raise SystemExit("microphone permission gate is after CPAL input-device enumeration")
    # RNNoise runs on its own worker. The CPAL callback only resamples and
    # writes into a bounded, wait-free SPSC queue; it never runs the neural net.
    audio_text = audio_text.replace(
        "use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};",
        "use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};" + chr(10)
        + "use nnnoiseless::DenoiseState;" + chr(10)
        + "use rtrb::RingBuffer;",
    )
    audio_text = audio_text.replace(
        "fn open_input(device: &cpal::Device, mic: Arc<MicQueue>) -> Result<(Stream, String), String> {",
        "fn open_input(device: &cpal::Device, mic: Arc<MicQueue>) -> Result<(InputStream, String), String> {",
    )
    open_streams_signature = ") -> (Option<Stream>, Option<Stream>, Devices) {"
    if audio_text.count(open_streams_signature) != 1:
        raise SystemExit("upstream open_streams signature changed; refusing an unsafe InputStream type rewrite")
    audio_text = audio_text.replace(
        open_streams_signature,
        ") -> (Option<InputStream>, Option<Stream>, Devices) {",
        1,
    )
    worker_source = r"""
const RNNOISE_QUEUE_CAPACITY: usize = 4_800;
const RNNOISE_VOICE_VAD_THRESHOLD: f32 = 0.50;
const RNNOISE_VOICE_HANGOVER_FRAMES: u8 = 25;
const RNNOISE_VOICE_ENERGY_FLOOR: f32 = 0.0005;
const RNNOISE_SILENCE_FRAME: [f32; DenoiseState::FRAME_SIZE] =
    [0.0; DenoiseState::FRAME_SIZE];

struct RnNoiseWorker {
    stop: Arc<AtomicBool>,
    wake: std::thread::Thread,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for RnNoiseWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.wake.unpark();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct InputStream {
    stream: Option<Stream>,
    worker: Option<RnNoiseWorker>,
}

impl InputStream {
    fn play(&self) -> Result<(), String> {
        self.stream
            .as_ref()
            .expect("input stream is present")
            .play()
            .map_err(|error| error.to_string())
    }
}

impl Drop for InputStream {
    fn drop(&mut self) {
        // Stop CoreAudio callbacks before joining the processing worker.
        drop(self.stream.take());
        drop(self.worker.take());
    }
}

struct RnNoiseProcessor {
    state: Box<DenoiseState<'static>>,
    input: [f32; DenoiseState::FRAME_SIZE],
    output: [f32; DenoiseState::FRAME_SIZE],
    pending: [f32; DenoiseState::FRAME_SIZE],
    filled: usize,
    first: bool,
    has_pending: bool,
    voice_was_active: bool,
    voice_hold_frames: u8,
    quiet_frames: u16,
    quiet_state_reset: bool,
}

impl RnNoiseProcessor {
    fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            input: [0.0; DenoiseState::FRAME_SIZE],
            output: [0.0; DenoiseState::FRAME_SIZE],
            pending: [0.0; DenoiseState::FRAME_SIZE],
            filled: 0,
            first: true,
            has_pending: false,
            voice_was_active: false,
            voice_hold_frames: 0,
            quiet_frames: 0,
            quiet_state_reset: false,
        }
    }

    fn reset(&mut self) {
        self.state = DenoiseState::new();
        self.filled = 0;
        self.first = true;
        self.pending.fill(0.0);
        self.has_pending = false;
        self.voice_was_active = false;
        self.voice_hold_frames = 0;
        self.quiet_frames = 0;
        self.quiet_state_reset = false;
    }

    fn push_sample(&mut self, sample: f32, mic: &MicQueue, voice_mode: bool) {
        self.input[self.filled] = sample.clamp(-1.0, 1.0) * 32767.0;
        self.filled += 1;
        if self.filled != DenoiseState::FRAME_SIZE {
            return;
        }

        // In Voice Activation, skip inference for near-digital silence. The low
        // floor is intentionally conservative so quiet speech is not discarded.
        let rms = (self.input.iter().map(|sample| {
            let normalized = *sample / 32767.0;
            normalized * normalized
        }).sum::<f32>() / DenoiseState::FRAME_SIZE as f32).sqrt();
        let mic_gain = crate::voice_chat::engine::noise_suppression_mic_gain().max(0.0);
        let threshold_db = crate::voice_chat::engine::noise_suppression_threshold_db();
        let effective_peak = self.input.iter()
            .map(|sample| (*sample / 32767.0 * mic_gain).abs())
            .fold(0.0f32, f32::max);
        let effective_peak_db = if effective_peak > 0.0 { 20.0 * effective_peak.log10() } else { -127.0 };
        // Skip expensive inference only when safely below the configured threshold.
        // The 12 dB margin protects quiet speech onset; PTT never uses this gate.
        let below_dynamic_threshold = voice_mode && effective_peak_db < threshold_db - 12.0;
        let below_energy_floor = voice_mode
            && (rms < RNNOISE_VOICE_ENERGY_FLOOR || below_dynamic_threshold);

        let speech_active = if below_energy_floor {
            self.output.fill(0.0);
            self.quiet_frames = self.quiet_frames.saturating_add(1);
            self.voice_hold_frames = self.voice_hold_frames.saturating_sub(1);

            // Reinitialize temporal state after a full second of quiet, so a
            // new phrase does not inherit stale features from old audio.
            if self.quiet_frames >= 100 && !self.quiet_state_reset {
                self.state = DenoiseState::new();
                self.first = true;
                self.quiet_state_reset = true;
            }
            self.voice_hold_frames > 0
        } else {
            self.quiet_frames = 0;
            self.quiet_state_reset = false;

            let vad_probability = self.state.process_frame(&mut self.output, &self.input);
            // Preserve the established first-frame behavior to avoid a startup transient.
            if self.first {
                for (out, input) in self.output.iter_mut().zip(self.input.iter()) {
                    *out = *input / 32768.0;
                }
                self.first = false;
            } else {
                for sample in &mut self.output {
                    *sample /= 32768.0;
                }
            }

            if voice_mode {
                if vad_probability >= RNNOISE_VOICE_VAD_THRESHOLD {
                    self.voice_hold_frames = RNNOISE_VOICE_HANGOVER_FRAMES;
                } else {
                    self.voice_hold_frames = self.voice_hold_frames.saturating_sub(1);
                }
                vad_probability >= RNNOISE_VOICE_VAD_THRESHOLD || self.voice_hold_frames > 0
            } else {
                true
            }
        };

        if voice_mode {
            if speech_active {
                // One-frame pre-roll protects the first consonant while VAD
                // confirms a new phrase.
                if !self.voice_was_active && self.has_pending {
                    mic.push(&self.pending);
                }
                mic.push(&self.output);
            } else {
                // Keep the level meter and voice hangover advancing, but do not
                // let non-speech ambience open Voice Activation.
                mic.push(&RNNOISE_SILENCE_FRAME);
            }
            self.voice_was_active = speech_active;
        } else {
            // Push-to-Talk remains unaffected by speech classification.
            mic.push(&self.output);
            self.voice_was_active = false;
        }

        self.pending.copy_from_slice(&self.output);
        self.has_pending = true;
        self.filled = 0;
    }
}

fn start_rnnoise_worker(
    mic: Arc<MicQueue>,
) -> Result<(rtrb::Producer<f32>, RnNoiseWorker), String> {
    let (producer, mut consumer) = RingBuffer::<f32>::new(RNNOISE_QUEUE_CAPACITY);
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let thread = std::thread::Builder::new()
        .name("voice_chat-rnnoise".into())
        .spawn(move || {
            let mut processor = RnNoiseProcessor::new();
            let mut generation =
                crate::voice_chat::engine::noise_suppression_generation();

            while !worker_stop.load(Ordering::Acquire) {
                let current_generation =
                    crate::voice_chat::engine::noise_suppression_generation();
                if current_generation != generation {
                    processor.reset();
                    generation = current_generation;
                }

                if !crate::voice_chat::engine::noise_suppression_active() {
                    while consumer.pop().is_ok() {}
                    std::thread::park_timeout(Duration::from_millis(100));
                    continue;
                }

                let voice_mode =
                    crate::voice_chat::engine::noise_suppression_voice_mode();
                let mut consumed = false;
                while let Ok(sample) = consumer.pop() {
                    if !crate::voice_chat::engine::noise_suppression_active() {
                        break;
                    }
                    processor.push_sample(sample, &mic, voice_mode);
                    consumed = true;
                }
                if !consumed {
                    // The capture callback unparks this worker after queuing samples.
                    // A timeout is a low-cost fallback if a wake is ever missed.
                    std::thread::park_timeout(Duration::from_millis(100));
                }
            }
        })
        .map_err(|error| format!("starting RNNoise worker: {error}"))?;
    let wake = thread.thread().clone();
    Ok((
        producer,
        RnNoiseWorker {
            stop,
            wake,
            thread: Some(thread),
        },
    ))
}
"""
    audio_text = audio_text.replace(
        "fn input<T: SizedSample + Send + 'static>(",
        worker_source + chr(10) + "fn input<T: SizedSample + Send + 'static>(",
        1,
    )
    old_input = """fn input<T: SizedSample + Send + 'static>(
    device: &cpal::Device,
    config: &StreamConfig,
    mic: Arc<MicQueue>,
    convert: fn(T) -> f32,
) -> Result<Stream, String> {
    let channels = config.channels as usize;
    let mut resampler = Resampler::new(config.sample_rate.0);
    let mut mono = Vec::new();
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                mono.clear();
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().map(|s| convert(*s)).sum();
                    resampler.push(sum / frame.len() as f32, &mut mono);
                }
                mic.push(&mono);
            },
            |e| eprintln!("voice_chat: microphone error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}"""
    new_input = """fn input<T: SizedSample + Send + 'static>(
    device: &cpal::Device,
    config: &StreamConfig,
    mic: Arc<MicQueue>,
    convert: fn(T) -> f32,
) -> Result<InputStream, String> {
    let channels = config.channels as usize;
    let mut resampler = Resampler::new(config.sample_rate.0);
    let mut mono = Vec::with_capacity(2048);
    let (mut producer, worker) =
        if crate::voice_chat::engine::noise_suppression_enabled() {
            let (producer, worker) = start_rnnoise_worker(mic.clone())?;
            (Some(producer), Some(worker))
        } else {
            (None, None)
        };
    let wake = worker.as_ref().map(|worker| worker.wake.clone());

    let stream = device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                mono.clear();
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().map(|s| convert(*s)).sum();
                    resampler.push(sum / frame.len() as f32, &mut mono);
                }

                let mic_gain = crate::voice_chat::engine::noise_suppression_mic_gain().max(0.0);
                let raw_peak = mono.iter()
                    .map(|sample| (*sample * mic_gain).clamp(-1.0, 1.0).abs())
                    .fold(0.0f32, f32::max);
                let raw_db = if raw_peak > 0.0 { 20.0 * raw_peak.log10() } else { -127.0 };
                mic.set_meter_level(raw_db);

                if let Some(producer) = producer.as_mut() {
                    // In PTT mode the worker sleeps between presses. In voice mode
                    // the atomic remains true so silence can still be analysed.
                    if crate::voice_chat::engine::noise_suppression_active() {
                        for sample in &mono {
                            if producer.push(*sample).is_err() {
                                // Bounded queue: drop newest samples rather than block CoreAudio.
                                break;
                            }
                        }
                        if let Some(wake) = &wake {
                            wake.unpark();
                        }
                    }
                } else {
                    mic.push(&mono);
                }
            },
            |e| eprintln!("voice_chat: microphone error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;

    Ok(InputStream {
        stream: Some(stream),
        worker,
    })
}"""
    if old_input not in audio_text:
        raise SystemExit("upstream CPAL input function changed; refusing unsafe RNNoise replacement")
    audio_text = audio_text.replace(old_input, new_input, 1)
    required_worker_fragments = (
        "struct RnNoiseWorker",
        "struct InputStream",
        "fn start_rnnoise_worker(",
        "voice_chat-rnnoise",
        "RingBuffer::<f32>::new",
        "noise_suppression_active()",
        "noise_suppression_enabled()",
        "noise_suppression_voice_mode()",
        "processor.push_sample(sample, &mic, voice_mode)",
        "RNNOISE_VOICE_VAD_THRESHOLD",
        "RNNOISE_VOICE_ENERGY_FLOOR",
        "RNNOISE_VOICE_HANGOVER_FRAMES: u8 = 25",
        "noise_suppression_threshold_db()",
        "noise_suppression_mic_gain()",
        "below_dynamic_threshold",
        "mic.set_meter_level(raw_db)",
        "park_timeout(Duration::from_millis(100))",
        ") -> (Option<InputStream>, Option<Stream>, Devices) {",
    )
    missing_worker_fragments = [
        fragment for fragment in required_worker_fragments if fragment not in audio_text
    ]
    if missing_worker_fragments:
        raise SystemExit(
            "worker-based RNNoise pipeline is incomplete: "
            + ", ".join(missing_worker_fragments)
        )
    # CPAL 0.16's iOS CoreAudio backend exposes F32; the failure is
    # in RemoteIO configuration/permission, not a missing PCM conversion.
    audio_text = audio_text.replace(
        """    let configs = device
        .supported_input_configs()
        .map(|c| c.collect())
        .unwrap_or_default();
    let supported =
        choose(configs, device.default_input_config().ok()).ok_or("no usable microphone format")?;""",
        """    let configs_result = device.supported_input_configs();
    let (configs, configs_error) = match configs_result {
        Ok(configs) => (configs.collect::<Vec<_>>(), "ok".to_string()),
        Err(error) => (Vec::new(), error.to_string()),
    };
    let default_result = device.default_input_config();
    let default_info = match &default_result {
        Ok(config) => format!(
            "{:?}/{}Hz/{}ch",
            config.sample_format(),
            config.sample_rate().0,
            config.channels()
        ),
        Err(error) => format!("error: {error}"),
    };
    let config_info = configs
        .iter()
        .map(|config| format!(
            "{:?}:{}-{}Hz/{}ch",
            config.sample_format(),
            config.min_sample_rate().0,
            config.max_sample_rate().0,
            config.channels()
        ))
        .collect::<Vec<_>>()
        .join(", ");
    let supported = choose(configs, default_result.ok()).ok_or_else(|| {
        format!(
            "no usable microphone format; configs=[{}]; enumeration={}; default={}; iOS-session=[{}]",
            config_info,
            configs_error,
            default_info,
            horizon_gamecontroller::audio_session::microphone_diagnostics()
        )
    })?;""",
    )
    if "let configs_result = device.supported_input_configs();" not in audio_text:
        raise SystemExit("failed to add CoreAudio microphone configuration diagnostics")
    if "default_info" not in audio_text or "configs_error" not in audio_text:
        raise SystemExit("microphone diagnostics are incomplete")
    remote_audio = client / "src/game/network/remote/voicechat_audio.rs"
    remote_audio.parent.mkdir(parents=True, exist_ok=True)
    remote_audio.write_text(audio_text, encoding="utf-8")

    # Runtime package: the app validates its manifest, source marker and assets at startup.
    package = ROOT / ".local/ios/horizon-native-mods/voice_chat"
    if package.exists():
        shutil.rmtree(package)
    package.mkdir(parents=True, exist_ok=True)
    shutil.copy2(work / "horizon-mod.toml", package / "horizon-mod.toml")
    shutil.copy2(work / "Cargo.toml", package / "Cargo.toml")
    shutil.copytree(work / "src", package / "src")
    for filename in ("LICENSE", "icon.png"):
        source = work / filename
        if source.is_file():
            shutil.copy2(source, package / filename)
    if (work / "assets").is_dir():
        shutil.copytree(work / "assets", package / "assets")

    manifest = package / "horizon-mod.toml"
    manifest_text = manifest.read_text(encoding="utf-8")
    horizon_revision = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    native_build = (ROOT / "packaging/android/native_build.sh").read_text(
        encoding="utf-8"
    )
    mixins_revision = re.search(
        r"(?m)^MIXINS_REV=([0-9a-f]{40})$", native_build
    )
    if not mixins_revision:
        raise SystemExit("could not find the pinned horizon-mixins revision")
    manifest_text = re.sub(
        r'(?m)^horizon = "[0-9a-f]{40}"$',
        f'horizon = "{horizon_revision}"',
        manifest_text,
    )
    manifest_text = re.sub(
        r'(?m)^mixins = "[0-9a-f]{40}"$',
        f'mixins = "{mixins_revision.group(1)}"',
        manifest_text,
    )
    manifest.write_text(manifest_text, encoding="utf-8")

    # Register the compiled Hooks implementation and its adjacent native package.
    built = ROOT / "crates/horizon-ios-game/src/built_mods.rs"
    built.write_text(
        "//! JKearnsl Voice Chat 1.0.3, compiled into this Horizon PE app.\n"
        "static BUILT: &[mod_platform::__private::native::BuiltMod] = &[\n"
        "    mod_platform::__private::native::BuiltMod {\n"
        '        id: "voice_chat", version: "1.0.3", side: mod_platform::Side::Client,\n'
        "    },\n"
        "];\n\n"
        "pub fn built() -> (\n"
        "    Vec<mod_platform::ModEntry>,\n"
        "    Vec<horizon_mod_host::SlotListener>,\n"
        "    horizon_mod_package::runtime::Runtime,\n"
        ") {\n"
        "    let packages = std::env::current_exe()\n"
        "        .map_err(|error| error.to_string())\n"
        "        .and_then(|program| horizon_mod_package::runtime::Runtime::load(&program, BUILT)\n"
        "            .map_err(|error| error.to_string()));\n"
        "    match packages {\n"
        "        Ok(packages) => (\n"
        "            vec![mod_platform::ModEntry::new(\n"
        '                "voice_chat", horizon_client::voice_chat::hooks(),\n'
        "            )],\n"
        "            Vec::new(), packages,\n"
        "        ),\n"
        "        Err(error) => {\n"
        '            eprintln!("Horizon: JK Voice Chat package could not load: {error}");\n'
        "            Default::default()\n"
        "        }\n"
        "    }\n"
        "}\n",
        encoding="utf-8",
    )

    print(
        f"JK Voice Chat 1.0.3 prepared from {REVISION[:12]}: engine, Opus, CPAL, hooks and runtime assets.",
        flush=True,
    )


if __name__ == "__main__":
    main()
