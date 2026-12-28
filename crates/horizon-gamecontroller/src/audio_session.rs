//! Horizon PE: the game's sound beside other apps', on iPhone and iPad.
//!
//! An app that never names its audio session's category gets "solo ambient": the moment it makes
//! a sound, the system stops whatever else was playing. That is why music from another app (a
//! player's own, a podcast) went silent when the game was opened. "Ambient" is the same in every
//! other way (the ring switch still silences the game, it plays nothing in the background) and
//! lets the other app play on, with the game's sound over it.
//!
//! How loud the two are is the player's: the game's own sliders (Options > Music & Sounds) set
//! the game's side, and the other app's volume is that app's and the phone's buttons'. One app
//! may not set another's volume.
//!
//! Elsewhere this answers "nothing": only an iPhone has a session to set.

/// Prepares iOS for JK Voice Chat: microphone input and game audio, while
/// letting other apps' audio continue. Call before the game opens its own sound.
/// PlayAndRecord follows the iPhone's Silent switch: voice chat remains audible.
#[track_caller]
pub fn voice_chat_beside_others() -> bool {
    #[cfg(target_os = "ios")]
    {
        let caller = std::panic::Location::caller();
        let success = ios::voice_chat_beside_others();
        ios::log_session_change("voice_chat_beside_others", caller, success);
        success
    }
    #[cfg(not(target_os = "ios"))]
    {
        false
    }
}

/// Requests iOS microphone authorization before CPAL queries the RemoteIO input unit.
/// Call from the audio worker: the permission dialog can be handled by the main run loop.
#[track_caller]
pub fn request_microphone_permission() -> Result<(), String> {
    #[cfg(target_os = "ios")]
    {
        let caller = std::panic::Location::caller();
        let result = ios::request_microphone_permission();
        ios::log_session_change("request_microphone_permission", caller, result.is_ok());
        result
    }
    #[cfg(not(target_os = "ios"))]
    {
        Ok(())
    }
}


/// Reassert the recording-capable session after CPAL has opened playback.
/// Some iOS audio-unit startup paths can change the session state; input
/// enumeration must happen only after this second activation.
#[track_caller]
pub fn activate_microphone_session() -> Result<String, String> {
    #[cfg(target_os = "ios")]
    {
        let caller = std::panic::Location::caller();
        let result = ios::activate_microphone_session();
        ios::log_session_change("activate_microphone_session", caller, result.is_ok());
        result
    }
    #[cfg(not(target_os = "ios"))]
    {
        Ok("not running on iOS".to_owned())
    }
}

/// Snapshot of the iOS recording session at the moment voice chat asks for input.
/// Authorization can be granted even when the active route has no usable input.
pub fn microphone_diagnostics() -> String {
    #[cfg(target_os = "ios")]
    { ios::microphone_diagnostics() }
    #[cfg(not(target_os = "ios"))]
    { "not running on iOS".to_owned() }
}

/// Lets other apps' sound play on while the game does. Called once, before the game opens its
/// own sound. False where there is no session to set, or the system refused.
#[track_caller]
pub fn play_beside_others() -> bool {
    #[cfg(target_os = "ios")]
    {
        let caller = std::panic::Location::caller();
        let success = ios::play_beside_others();
        ios::log_session_change("play_beside_others", caller, success);
        success
    }
    #[cfg(not(target_os = "ios"))]
    {
        false
    }
}

/// Horizon PE: with `on`, the game's sound plays with the ring switch on silent, still beside other
/// apps' ("Play sound on silent", on Options > Music & Sounds); off, as [`play_beside_others`] has
/// it, the switch silences the game. False where there is no session to set, or the system
/// refused.
#[track_caller]
pub fn play_with_silent_switch(on: bool) -> bool {
    #[cfg(target_os = "ios")]
    {
        let caller = std::panic::Location::caller();
        let success = ios::play_with_silent_switch(on);
        let operation = if on {
            "play_with_silent_switch(on=true)"
        } else {
            "play_with_silent_switch(on=false)"
        };
        ios::log_session_change(operation, caller, success);
        success
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = on;
        false
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use objc2::{class, msg_send, rc::Retained, runtime::{AnyObject, Bool}};
    use objc2_foundation::NSString;
    use std::panic::Location;
    use std::sync::OnceLock;
    use std::time::Instant;

    static AUDIO_SESSION_LOG_START: OnceLock<Instant> = OnceLock::new();

    /// Logs the operation, its Rust call site, and the resulting live AVAudioSession state.
    pub(super) fn log_session_change(
        operation: &str,
        caller: &'static Location<'static>,
        success: bool,
    ) {
        let elapsed_ms = AUDIO_SESSION_LOG_START
            .get_or_init(Instant::now)
            .elapsed()
            .as_millis();
        eprintln!(
            "Horizon audio_session +{elapsed_ms}ms: operation={operation} caller={}:{} success={success} iOS-session=[{}]",
            caller.file(),
            caller.line(),
            microphone_diagnostics(),
        );
    }

    // AVAudioSession lives in AVFAudio.
    #[link(name = "AVFAudio", kind = "framework")]
    unsafe extern "C" {}

    /// Ask TCC for microphone access and wait off the main thread for its completion.
    pub fn request_microphone_permission() -> Result<(), String> {
        use std::sync::{Arc, Condvar, Mutex};
        use std::time::Duration;

        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else {
            return Err("AVAudioSession is unavailable".into());
        };
        // CPAL's iOS backend needs a recording-capable category before it
        // enumerates RemoteIO input formats. Permission alone is not enough:
        // the default iOS category is not suitable for microphone capture.
        if !voice_chat_beside_others() {
            return Err("iOS could not configure the microphone audio session".into());
        }
        let state = Arc::new((Mutex::new(None), Condvar::new()));
        let callback_state = state.clone();
        let handler = block2::RcBlock::<dyn Fn(Bool)>::new(move |granted: Bool| {
            let (lock, ready) = &*callback_state;
            *lock.lock().unwrap() = Some(granted.as_bool());
            ready.notify_one();
        });
        // SAFETY: AVAudioSession copies the completion block; the worker waits while the
        // main run loop remains free to display and handle the system permission prompt.
        let _: () = unsafe { msg_send![&*session, requestRecordPermission: &*handler] };
        let (lock, ready) = &*state;
        let result = ready
            .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(30), |value| value.is_none())
            .map_err(|_| "waiting for microphone permission failed".to_string())?;
        match *result.0 {
            Some(true) => {
                // CPAL's iOS CoreAudio backend cannot enumerate RemoteIO input
                // formats until AVAudioSession is active. Configure the category
                // before requesting permission, then activate only after consent.
                let active: Bool = unsafe {
                    msg_send![
                        &*session,
                        setActive: Bool::YES,
                        error: std::ptr::null_mut::<*mut AnyObject>()
                    ]
                };
                if active.as_bool() {
                    Ok(())
                } else {
                    Err("iOS could not activate the microphone audio session".into())
                }
            }
            Some(false) => Err("microphone permission denied; enable it in iPhone Settings".into()),
            None => Err("timed out waiting for microphone permission".into()),
        }
    }

    /// Reassert PlayAndRecord after output AudioUnit startup and activate it
    /// immediately before CPAL enumerates the input device.
    pub fn activate_microphone_session() -> Result<String, String> {
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else {
            return Err("AVAudioSession is unavailable after output startup".into());
        };
        if !voice_chat_beside_others() {
            return Err(format!(
                "iOS could not restore PlayAndRecord after output startup; iOS-session=[{}]",
                microphone_diagnostics()
            ));
        }
        let active: Bool = unsafe {
            msg_send![
                &*session,
                setActive: Bool::YES,
                error: std::ptr::null_mut::<*mut AnyObject>()
            ]
        };
        if !active.as_bool() {
            return Err(format!(
                "iOS could not reactivate microphone session after output startup; iOS-session=[{}]",
                microphone_diagnostics()
            ));
        }
        Ok(microphone_diagnostics())
    }

    /// Read live AVAudioSession state immediately before CPAL enumerates RemoteIO.
    pub fn microphone_diagnostics() -> String {
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else {
            return "AVAudioSession unavailable".to_owned();
        };
        let category: Retained<NSString> = unsafe { msg_send![&*session, category] };
        let mode: Retained<NSString> = unsafe { msg_send![&*session, mode] };
        let permission: isize = unsafe { msg_send![&*session, recordPermission] };
        let input_available: Bool = unsafe { msg_send![&*session, isInputAvailable] };
        let channels: usize = unsafe { msg_send![&*session, inputNumberOfChannels] };
        let sample_rate: f64 = unsafe { msg_send![&*session, sampleRate] };
        let route: Retained<AnyObject> = unsafe { msg_send![&*session, currentRoute] };
        let route_description: Retained<NSString> = unsafe { msg_send![&*route, description] };
        format!(
            "category={} mode={} recordPermission={} inputAvailable={} inputChannels={} sampleRate={} currentRoute={}",
            category.to_string(), mode.to_string(), permission,
            input_available.as_bool(), channels, sample_rate, route_description.to_string(),
        )
    }

    /// The "playback" category, which the ring switch does not silence, with the option to mix
    /// with other apps' sound (`AVAudioSessionCategoryOptionMixWithOthers`, 1).
    pub fn play_with_silent_switch(on: bool) -> bool {
        if !on {
            return play_beside_others();
        }
        // SAFETY: a class method returning the shared session; any thread may call it.
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else {
            return false;
        };
        let category = NSString::from_str("AVAudioSessionCategoryPlayback");
        // SAFETY: `setCategory:withOptions:error:` with a category's name, an option set of
        // NSUInteger and no error wanted (the BOOL says enough).
        unsafe {
            msg_send![
                &*session,
                setCategory: &*category,
                withOptions: 1usize,
                error: std::ptr::null_mut::<*mut AnyObject>()
            ]
        }
    }

    /// Recording-capable category for Earshot/CPAL. Keep mixing with other apps and
    /// prefer the speakerphone route while allowing Bluetooth input.
    pub fn voice_chat_beside_others() -> bool {
        // SAFETY: a class method returning the shared session; any thread may call it.
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else {
            return false;
        };
        let category = NSString::from_str("AVAudioSessionCategoryPlayAndRecord");
        // MixWithOthers (1), AllowBluetooth (4), DefaultToSpeaker (8).
        // Avoid setting an already-correct active category again: Apple's
        // AVAudioSession applies setCategory immediately and performs a route
        // change. Reconfiguring it after CPAL has started RemoteIO can strand
        // the output AudioUnit while the microphone stream still opens.
        let current_category: Retained<NSString> =
            unsafe { msg_send![&*session, category] };
        let current_options: usize =
            unsafe { msg_send![&*session, categoryOptions] };
        if current_category.to_string() == "AVAudioSessionCategoryPlayAndRecord"
            && current_options == 13
        {
            return true;
        }
        unsafe {
            msg_send![
                &*session,
                setCategory: &*category,
                withOptions: 13usize,
                error: std::ptr::null_mut::<*mut AnyObject>()
            ]
        }
    }

    pub fn play_beside_others() -> bool {
        // SAFETY: a class method returning the shared session; any thread may call it.
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(AVAudioSession), sharedInstance] };
        let Some(session) = session else {
            return false;
        };
        let category = NSString::from_str("AVAudioSessionCategoryAmbient");
        // SAFETY: `setCategory:error:` with a category's name and no error wanted (the BOOL
        // says enough).
        unsafe {
            msg_send![
                &*session,
                setCategory: &*category,
                error: std::ptr::null_mut::<*mut AnyObject>()
            ]
        }
    }
}
