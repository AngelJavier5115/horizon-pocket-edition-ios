#!/usr/bin/env python3
"""Prepare JKearnsl Voice Chat 1.0.3 for the Horizon PE iOS source build.

Run after packaging/ios/native_stage.sh. The native mixins are staged first; this
step vendors the pinned engine/Opus source into horizon-client, wires the mod
entry and copies its runtime manifest/assets into the iOS app bundle inputs.
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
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


def add_dependency(manifest: Path, line: str) -> None:
    text = manifest.read_text(encoding="utf-8")
    name = line.split("=", 1)[0].strip()
    if re.search(rf"(?m)^{re.escape(name)}\s*=", text):
        return
    marker = "[dependencies]\n"
    if marker not in text:
        raise SystemExit(f"{manifest}: missing [dependencies]")
    manifest.write_text(text.replace(marker, marker + line + "\n", 1), encoding="utf-8")


def add_target_dependency(manifest: Path, target: str, line: str) -> None:
    text = manifest.read_text(encoding="utf-8")
    name = line.split("=", 1)[0].strip()
    section = f"[target.'cfg(target_os = \"{target}\")'.dependencies]"
    if section not in text:
        raise SystemExit(f"{manifest}: missing {section}")
    before, after = text.split(section, 1)
    section_body = after.split("\n[", 1)[0]
    if re.search(rf"(?m)^{re.escape(name)}\s*=", section_body):
        return
    text = text.replace(section + "\n", section + "\n" + line + "\n", 1)
    manifest.write_text(text, encoding="utf-8")

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle-only", action="store_true",
                        help="patch the native mixin helpers before native_stage.sh")
    parser.add_argument("--finish", action="store_true",
                        help="install the engine, dependencies and runtime package after native_stage.sh")
    args = parser.parse_args()
    if args.bundle_only == args.finish:
        parser.error("choose exactly one of --bundle-only or --finish")

    work = ROOT / ".local/jk-voice-chat-upstream"
    if not work.exists():
        work.parent.mkdir(parents=True, exist_ok=True)
        run("git", "clone", "--filter=blob:none", "--no-checkout", UPSTREAM, str(work))
        run("git", "checkout", "--detach", REVISION, cwd=work)
    actual = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=work, text=True).strip()
    if actual != REVISION:
        raise SystemExit(f"JK source pin mismatch: expected {REVISION}, got {actual}")

    # Helpers are inlined by horizon-mixins, so rewrite them before native_stage.sh.
    substitutions = {
        "voice_chat::engine": "crate::voice_chat::engine",
        "voice_chat::config": "crate::voice_chat::config",
        "crate::game::remote::voicechat_audio": "crate::game::network::remote::voicechat_audio",
    }
    for helper in MOD.glob("*.rs"):
        text = helper.read_text(encoding="utf-8")
        for old, new in substitutions.items():
            text = text.replace(old, new)
        helper.write_text(text, encoding="utf-8")
    if args.bundle_only:
        print(f"JK Voice Chat helper paths prepared for native_stage ({REVISION[:12]}).", flush=True)
        return

    client = ROOT / "crates/horizon-client"
    voice = client / "src/voice_chat"
    if voice.exists():
        shutil.rmtree(voice)
    shutil.copytree(work / "src/engine", voice / "engine")
    (voice / "config.rs").write_text(
        (work / "src/config.rs").read_text(encoding="utf-8").replace(
            "crate::engine", "crate::voice_chat::engine"
        ),
        encoding="utf-8",
    )
    (voice / "hooks.rs").write_text(
        (work / "src/hooks.rs").read_text(encoding="utf-8").replace(
            "crate::engine", "crate::voice_chat::engine"
        ),
        encoding="utf-8",
    )
    (voice / "mod.rs").write_text(
        "//! JKearnsl Voice Chat 1.0.3 engine and native mod hooks.\n"
        "pub mod config;\n"
        "pub mod engine;\n"
        'include!("hooks.rs");\n',
        encoding="utf-8",
    )

    # The upstream engine's crate root is now horizon_client::voice_chat::engine.
    for source in (voice / "engine").rglob("*.rs"):
        text = source.read_text(encoding="utf-8")
        source.write_text(
            text.replace("crate::", "crate::voice_chat::engine::"),
            encoding="utf-8",
        )
    engine_root = voice / "engine/mod.rs"
    engine_text = engine_root.read_text(encoding="utf-8")
    engine_text = engine_text.replace(
        'pub const ID: &str = env!("CARGO_PKG_NAME");',
        'pub const ID: &str = "voice_chat";',
    )
    engine_root.write_text(engine_text, encoding="utf-8")

    # Opus is JK's bundled, pure-Rust implementation. Keep it as a normal workspace crate.
    opus = ROOT / "crates/opus-rs"
    if opus.exists():
        shutil.rmtree(opus)
    shutil.copytree(work / "src/opus-rs", opus)
    root_manifest = ROOT / "Cargo.toml"
    replace_once(
        root_manifest,
        '    "crates/horizon-mod-api",\n',
        '    "crates/horizon-mod-api",\n    "crates/opus-rs",\n',
    )

    client_manifest = client / "Cargo.toml"
    add_target_dependency(client_manifest, "ios", 'aes-gcm = "0.10"')
    add_target_dependency(client_manifest, "ios", 'cpal = { version = "0.16.0", default-features = false }')
    add_target_dependency(client_manifest, "ios", 'opus-rs = { path = "../opus-rs" }')
    replace_once(
        client / "src/lib.rs",
        "pub mod game;\n",
        "pub mod game;\n/// JKearnsl Voice Chat 1.0.3, built into the iOS game.\n#[cfg(target_os = \"ios\")]\npub mod voice_chat;\n",
    )

    # The native module is injected into game::network::remote by native_stage.sh.
    audio = work / "src/mixins/audio.rs"
    audio_text = audio.read_text(encoding="utf-8").replace(
        "voice_chat::engine", "crate::voice_chat::engine"
    )
    remote = client / "src/game/network/remote/voicechat_audio.rs"
    remote.parent.mkdir(parents=True, exist_ok=True)
    remote.write_text(audio_text, encoding="utf-8")

    # Runtime package: the app loads the checked manifest and the mod's translations/sprites.
    package = ROOT / ".local/ios/horizon-native-mods/voice_chat"
    if package.exists():
        shutil.rmtree(package)
    package.mkdir(parents=True, exist_ok=True)
    shutil.copy2(work / "horizon-mod.toml", package / "horizon-mod.toml")
    shutil.copy2(work / "Cargo.toml", package / "Cargo.toml")
    shutil.copytree(work / "src", package / "src")
    if (work / "LICENSE").is_file():
        shutil.copy2(work / "LICENSE", package / "LICENSE")
    if (work / "icon.png").is_file():
        shutil.copy2(work / "icon.png", package / "icon.png")
    if (work / "assets").is_dir():
        shutil.copytree(work / "assets", package / "assets")
    manifest = package / "horizon-mod.toml"
    text = manifest.read_text(encoding="utf-8")
    text = text.replace(
        'file = "crates/horizon-client/src/game/network/remote/mod.rs"',
        'file = "crates/horizon-client/src/game/network/remote/mod.rs"',
    )
    horizon_revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    mixins_revision = re.search(
        r"(?m)^MIXINS_REV=([0-9a-f]{40})$",
        (ROOT / "packaging/android/native_build.sh").read_text(encoding="utf-8"),
    )
    if not mixins_revision:
        raise SystemExit("could not find the pinned horizon-mixins revision")
    text = re.sub(r'(?m)^horizon = "[0-9a-f]{40}"    text = text.replace(
        'horizon_client::game::remote::Game',
        'horizon_client::game::network::remote::Game',
    )
    text = text.replace(
        'horizon_client::game::options::Game',
        'horizon_client::game::interface::options::Game',
    )
    text = text.replace(
        'horizon_client::game::extras::Game',
        'horizon_client::game::interface::extras::Game',
    )
    text = text.replace(
        'horizon_client::game::names::Game',
        'horizon_client::game::interface::names::Game',
    )
    manifest.write_text(text, encoding="utf-8")

    # This mod is compiled into the app; register its code entry and checked package.
    built = ROOT / "crates/horizon-ios-game/src/built_mods.rs"
    built.write_text(
        '//! JKearnsl Voice Chat 1.0.3, compiled into this Horizon PE app.\n'
        'static BUILT: &[mod_platform::__private::native::BuiltMod] = &[\n'
        '    mod_platform::__private::native::BuiltMod {\n'
        '        id: "voice_chat", version: "1.0.3", side: mod_platform::Side::Client,\n'
        '    },\n'
        '];\n\n'
        'pub fn built() -> (\n'
        '    Vec<mod_platform::ModEntry>,\n'
        '    Vec<horizon_mod_host::SlotListener>,\n'
        '    horizon_mod_package::runtime::Runtime,\n'
        ') {\n'
        '    let packages = std::env::current_exe()\n'
        '        .map_err(|error| error.to_string())\n'
        '        .and_then(|program| horizon_mod_package::runtime::Runtime::load(&program, BUILT)\n'
        '            .map_err(|error| error.to_string()));\n'
        '    match packages {\n'
        '        Ok(packages) => (\n'
        '            vec![mod_platform::ModEntry::new(\n'
        '                "voice_chat", horizon_client::voice_chat::hooks(),\n'
        '            )],\n'
        '            Vec::new(), packages,\n'
        '        ),\n'
        '        Err(error) => {\n'
        '            eprintln!("Horizon: JK Voice Chat package could not load: {error}");\n'
        '            Default::default()\n'
        '        }\n'
        '    }\n'
        '}\n',
        encoding="utf-8",
    )

    print(f"JK Voice Chat {REVISION[:12]} prepared: engine, Opus, CPAL, hooks and runtime assets.", flush=True)


if __name__ == "__main__":
    main()
,
                  f'horizon = "{horizon_revision}"', text)
    text = re.sub(r'(?m)^mixins = "[0-9a-f]{40}"    text = text.replace(
        'horizon_client::game::remote::Game',
        'horizon_client::game::network::remote::Game',
    )
    text = text.replace(
        'horizon_client::game::options::Game',
        'horizon_client::game::interface::options::Game',
    )
    text = text.replace(
        'horizon_client::game::extras::Game',
        'horizon_client::game::interface::extras::Game',
    )
    text = text.replace(
        'horizon_client::game::names::Game',
        'horizon_client::game::interface::names::Game',
    )
    manifest.write_text(text, encoding="utf-8")

    # This mod is compiled into the app; register its code entry and checked package.
    built = ROOT / "crates/horizon-ios-game/src/built_mods.rs"
    built.write_text(
        '//! JKearnsl Voice Chat 1.0.3, compiled into this Horizon PE app.\n'
        'static BUILT: &[mod_platform::__private::native::BuiltMod] = &[\n'
        '    mod_platform::__private::native::BuiltMod {\n'
        '        id: "voice_chat", version: "1.0.3", side: mod_platform::Side::Client,\n'
        '    },\n'
        '];\n\n'
        'pub fn built() -> (\n'
        '    Vec<mod_platform::ModEntry>,\n'
        '    Vec<horizon_mod_host::SlotListener>,\n'
        '    horizon_mod_package::runtime::Runtime,\n'
        ') {\n'
        '    let packages = std::env::current_exe()\n'
        '        .map_err(|error| error.to_string())\n'
        '        .and_then(|program| horizon_mod_package::runtime::Runtime::load(&program, BUILT)\n'
        '            .map_err(|error| error.to_string()));\n'
        '    match packages {\n'
        '        Ok(packages) => (\n'
        '            vec![mod_platform::ModEntry::new(\n'
        '                "voice_chat", horizon_client::voice_chat::hooks(),\n'
        '            )],\n'
        '            Vec::new(), packages,\n'
        '        ),\n'
        '        Err(error) => {\n'
        '            eprintln!("Horizon: JK Voice Chat package could not load: {error}");\n'
        '            Default::default()\n'
        '        }\n'
        '    }\n'
        '}\n',
        encoding="utf-8",
    )

    print(f"JK Voice Chat {REVISION[:12]} prepared: engine, Opus, CPAL, hooks and runtime assets.", flush=True)


if __name__ == "__main__":
    main()
,
                  f'mixins = "{mixins_revision.group(1)}"', text)
    text = text.replace(
        'horizon_client::game::remote::Game',
        'horizon_client::game::network::remote::Game',
    )
    text = text.replace(
        'horizon_client::game::options::Game',
        'horizon_client::game::interface::options::Game',
    )
    text = text.replace(
        'horizon_client::game::extras::Game',
        'horizon_client::game::interface::extras::Game',
    )
    text = text.replace(
        'horizon_client::game::names::Game',
        'horizon_client::game::interface::names::Game',
    )
    manifest.write_text(text, encoding="utf-8")

    # This mod is compiled into the app; register its code entry and checked package.
    built = ROOT / "crates/horizon-ios-game/src/built_mods.rs"
    built.write_text(
        '//! JKearnsl Voice Chat 1.0.3, compiled into this Horizon PE app.\n'
        'static BUILT: &[mod_platform::__private::native::BuiltMod] = &[\n'
        '    mod_platform::__private::native::BuiltMod {\n'
        '        id: "voice_chat", version: "1.0.3", side: mod_platform::Side::Client,\n'
        '    },\n'
        '];\n\n'
        'pub fn built() -> (\n'
        '    Vec<mod_platform::ModEntry>,\n'
        '    Vec<horizon_mod_host::SlotListener>,\n'
        '    horizon_mod_package::runtime::Runtime,\n'
        ') {\n'
        '    let packages = std::env::current_exe()\n'
        '        .map_err(|error| error.to_string())\n'
        '        .and_then(|program| horizon_mod_package::runtime::Runtime::load(&program, BUILT)\n'
        '            .map_err(|error| error.to_string()));\n'
        '    match packages {\n'
        '        Ok(packages) => (\n'
        '            vec![mod_platform::ModEntry::new(\n'
        '                "voice_chat", horizon_client::voice_chat::hooks(),\n'
        '            )],\n'
        '            Vec::new(), packages,\n'
        '        ),\n'
        '        Err(error) => {\n'
        '            eprintln!("Horizon: JK Voice Chat package could not load: {error}");\n'
        '            Default::default()\n'
        '        }\n'
        '    }\n'
        '}\n',
        encoding="utf-8",
    )

    print(f"JK Voice Chat {REVISION[:12]} prepared: engine, Opus, CPAL, hooks and runtime assets.", flush=True)


if __name__ == "__main__":
    main()
