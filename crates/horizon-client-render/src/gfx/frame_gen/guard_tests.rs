use super::*;

/// A phone with a `screen` Hz screen, that shows the world at `own` frames a second by itself and
/// `with` real ones with frame generation.
struct Phone {
    now: Instant,
    screen: f32,
    own: f32,
    with: f32,
    /// How long it ran, in seconds.
    ran: f32,
}
impl Phone {
    fn new(screen: f32, own: f32, with: f32) -> Self {
        Self {
            now: Instant::now(),
            screen,
            own,
            with,
            ran: 0.0,
        }
    }
    fn play(&mut self, guard: &mut Guard, seconds: f32) {
        self.ran = 0.0;
        let end = self.now + Duration::from_secs_f32(seconds);
        while self.now < end {
            let runs = guard.runs();
            let time = 1.0 / if runs { self.with } else { self.own };
            self.ran += if runs { time } else { 0.0 };
            self.now += Duration::from_secs_f32(time);
            guard.frame(self.now, || self.screen);
        }
    }
}

/// Issue 47's phone: 60 real frames a second on a 60 Hz screen, 8 to 17 with frame generation.
#[test]
fn a_game_that_keeps_up_with_the_screen_is_left_alone() {
    let (mut guard, mut phone) = (Guard::new(), Phone::new(60.0, 58.0, 12.0));
    phone.play(&mut guard, 60.0);
    assert_eq!(phone.ran, 0.0);
    assert_eq!(guard.note(), Some(Resting::KeepsUp));
    phone.play(&mut guard, 60.0);
    assert_eq!(guard.note(), None, "told once");
}

#[test]
fn it_rests_longer_each_time_it_makes_the_game_slower() {
    let (mut guard, mut phone) = (Guard::new(), Phone::new(60.0, 40.0, 15.0));
    phone.play(&mut guard, 10.0);
    assert_eq!(guard.note(), Some(Resting::Slower));
    assert!(phone.ran < 4.0, "{}", phone.ran);
    phone.play(&mut guard, 600.0);
    assert!(phone.ran < 24.0, "{} of 600 s", phone.ran);
    assert_eq!(guard.note(), None);
}

#[test]
fn it_runs_where_the_screen_gets_more_frames() {
    // 35 a second alone, 28 with it: 56 on the screen.
    let (mut guard, mut phone) = (Guard::new(), Phone::new(60.0, 35.0, 28.0));
    phone.play(&mut guard, 5.0);
    phone.play(&mut guard, 300.0);
    assert!(phone.ran > 299.0, "{}", phone.ran);
    assert_eq!(guard.note(), None);
    // A 120 Hz screen has room beside a game at 60.
    let (mut guard, mut phone) = (Guard::new(), Phone::new(120.0, 60.0, 55.0));
    phone.play(&mut guard, 5.0);
    assert!(guard.runs());
}

/// It came on in a heavy place; then the game would keep up by itself, and half its frames would
/// go to made ones.
#[test]
fn it_stops_once_the_game_keeps_up() {
    let (mut guard, mut phone) = (Guard::new(), Phone::new(60.0, 38.0, 30.0));
    phone.play(&mut guard, 15.0);
    assert!(guard.runs());
    phone.own = 60.0;
    phone.play(&mut guard, 60.0);
    phone.play(&mut guard, 60.0);
    assert_eq!(phone.ran, 0.0);
}

/// A heavier place slows both: it is measured again there, not blamed.
#[test]
fn a_heavier_place_is_measured_again() {
    let (mut guard, mut phone) = (Guard::new(), Phone::new(60.0, 40.0, 30.0));
    phone.play(&mut guard, 15.0);
    (phone.own, phone.with) = (20.0, 17.0);
    phone.play(&mut guard, 12.0);
    assert!(guard.runs());
    assert_eq!(guard.note(), None);
}

#[test]
fn menus_and_loading_are_no_frame_rate() {
    let (mut guard, mut phone) = (Guard::new(), Phone::new(60.0, 35.0, 28.0));
    phone.play(&mut guard, 10.0);
    assert!(guard.runs());
    for _ in 0..20 {
        // A menu, or a world loading, for some seconds, and a moment of the world.
        guard.no_frame();
        phone.now += Duration::from_secs(5);
        phone.play(&mut guard, 1.0);
        phone.now += Duration::from_secs(5);
        phone.play(&mut guard, 1.0);
        assert!(guard.runs());
    }
    assert_eq!(guard.note(), None);
}
