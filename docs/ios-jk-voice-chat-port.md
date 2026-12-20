# JKearnsl Voice Chat 1.0.3 — iOS port assessment

Status: research branch `jk-voice-chat-ios`; no mod integration or IPA build has been claimed.

## Confirmed compatibility facts

- The upstream mod is `voice_chat` 1.0.3, Minecraft 26.3, Simple Voice Chat protocol 2.6.x/2.7.x.
- Its manifest pins Horizon commit `0a875da91dbb0fdcb7ba8c42c11341aa229af51a` and mixins revision `e59da9094f0c2fdda6c627fe9eff22dec6a906f0`.
- The iOS port's current `tools/ios_native_sdk.py` explicitly refuses packages with any `[native.module]` or `[native.mixin]` entries. JK's manifest contains two native modules and six native mixins. Therefore the existing `ios_native_sdk.py add` flow cannot package this mod unchanged.
- The mod's audio engine exposes an `AudioBackend` trait and a one-time `install_backend` hook. Its current implementation is CPAL-based in `src/mixins/audio.rs`; that mixin installs the backend and integrates it into the game.
- The iOS app currently has an audio-capable build feature and sets an iOS `PlayAndRecord` audio session, but that alone does not install JK's audio backend or hook its game integration.
- JK's pinned Horizon/mixins revisions must be compared against this fork before porting the mixins. The iOS branch is not assumed to match those pins.

## Required port work

1. Compare the pinned Horizon and mixins revisions with this fork's source and identify each changed/renamed target and API.
2. Port the two native modules and six mixins into the fork's native build rather than passing them through the catalog-only mod installer.
3. Replace the CPAL audio backend with an iOS-capable backend (or prove CPAL's CoreAudio input/output works in this app). It must support microphone capture, playback, device enumeration/selection, stream restart, and clean shutdown.
4. Install the backend before the first voice-chat tick, request/verify microphone permission, and ensure the app's audio session remains recording-capable while voice chat is enabled.
5. Add build-time checks that fail if the expected voice-chat hooks/backend are absent; package the mod assets and manifest in the app bundle.
6. Build and test microphone meter, local mic loopback, PTT, receive audio, reconnect, and app interruption/audio-route changes on-device.

## Starfay server compatibility

The hostname `starfay.net` alone does not establish that the server runs Simple Voice Chat or reveal its voice UDP endpoint. JK's client requires a server-side Simple Voice Chat 2.6.x/2.7.x service and a reachable UDP voice port. Do not treat a Minecraft TCP status response or a microphone icon as proof of UDP voice support.

## Build status

No IPA has been built from this branch. This branch is intentionally separate from `earshot-ios`; the existing Earshot work remains preserved.


## Source-level inspection (2026-12-20)

The source tree was inspected against JKearnsl/voice-chat main (manifest and audio backend):

- The upstream audio mixin is not a thin wrapper: it installs a process-wide `AudioBackend` once, owns a worker thread, opens independent input/output streams, enumerates devices, detects route/device changes, and restarts streams. A replacement must preserve these lifecycle semantics; swapping only the CPAL calls is insufficient.
- The upstream `tick` mixin installs the audio backend before each remote tick, reads player positions/listener orientation from the remote game, advances the voice engine, and sends the protocol payloads through the game connection. This is coupled to upstream internal types and packet APIs.
- The upstream `hud`, `options`, and `key_labels` mixins also depend on Horizon internals. They cannot be copied into this fork without validating every target signature and binding.
- The iOS app's `install_platform()` sets up the generic mod runtime, but this does not register JK's source-level native modules or mixins. The iOS catalog packager explicitly rejects packages containing `[native.module]` and `[native.mixin]` tables.
- The fork's remote-game source is organized under `crates/horizon-client/src/game/network/remote/`; upstream JK declares source hooks under `horizon_client::game::remote`. Treat this as a likely source-layout/API divergence to resolve against the exact pinned Horizon revision, not as a safe path substitution.

## Implementation gate

Do not publish a purported iOS-ready `.hmod` or ask for a device build until all of the following exist in this branch:

1. A reproducible source comparison against JK's pinned Horizon and mixins revisions.
2. A native integration path that compiles the modules/mixins into the iOS app (the existing catalog-only packager is not that path).
3. A tested iOS audio backend satisfying the upstream `AudioBackend` / `AudioStream` contract, including permission handling and interruption/route changes.
4. Build checks proving that the voice engine, audio backend, tick/network hooks, HUD and key labels are all linked.

No functional mod or IPA is claimed at this stage. The separate `jk-voice-chat-ios` branch and the Earshot branch remain preserved.
