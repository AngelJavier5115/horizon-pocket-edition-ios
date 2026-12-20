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

/// Prepares iOS for Earshot's voice chat: microphone input and game audio, while
/// letting other apps' audio continue. Call before the game opens its own sound.
/// PlayAndRecord follows the iPhone's Silent switch: voice chat remains audible.
pub fn voice_chat_beside_others() -> bool {
    #[cfg(target_os = "ios")]
    {
        ios::voice_chat_beside_others()
    }
    #[cfg(not(target_os = "ios"))]
    {
        false
    }
}

/// Lets other apps' sound play on while the game does. Called once, before the game opens its
/// own sound. False where there is no session to set, or the system refused.
pub fn play_beside_others() -> bool {
    #[cfg(target_os = "ios")]
    {
        ios::play_beside_others()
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
pub fn play_with_silent_switch(on: bool) -> bool {
    #[cfg(target_os = "ios")]
    {
        ios::play_with_silent_switch(on)
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = on;
        false
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::NSString;

    // AVAudioSession lives in AVFAudio.
    #[link(name = "AVFAudio", kind = "framework")]
    unsafe extern "C" {}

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
        // This is the same recording-capable session setup used by CPAL's iOS example,
        // with mixing retained so game audio does not interrupt other apps.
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
