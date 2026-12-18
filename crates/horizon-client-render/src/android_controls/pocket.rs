//! Horizon PE: the parts of the phone controls that are this port's own (a held Attack button,
//! a held Use button that builds, the finger on the hotbar, the hotbar's size), kept apart from
//! the engine's and free of the game, so each rule has a test that runs on any machine.
use std::time::{Duration, Instant};

/// What a held Attack button finds under the crosshair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldTarget {
    /// A hostile creature, or another player: a hold hits it without being asked twice.
    Monster(i32),
    /// Any other creature: hit only by the press that began on it.
    Living(i32),
    /// Something that is not alive (a boat, a frame): a press each.
    Thing,
    Block,
    Nothing,
}

impl HoldTarget {
    /// The creature `id` under the crosshair: `enemy` when it is hostile, `player` when it is
    /// another player. A hold fights a player as it fights a monster: in a fight the other
    /// player moves, and a press that had to begin on them hardly ever did, so a held Attack
    /// that swept over them hit nothing.
    pub fn creature(id: i32, enemy: bool, player: bool) -> Self {
        if enemy || player {
            Self::Monster(id)
        } else {
            Self::Living(id)
        }
    }
}

/// A press this short that found nothing to act on still swings once, as a click does.
pub const AIR_TAP: Duration = Duration::from_millis(250);
/// The least between two hits a hold makes by itself, where the rules have no recharge.
pub const HOLD_HIT_GAP: Duration = Duration::from_millis(250);

/// Horizon PE: "Hold Attack speed" (Options > Controls > Touch): on another's server a held Attack
/// hits this many times a second, steadily, instead of waiting for the weapon to recharge. It is
/// for a server whose fights don't use the recharge of newer versions: Hypixel keeps 1.8's, and
/// the bar it shows there counts for nothing. 0, "Cooldown": it waits for the recharge, as it
/// does everywhere else.
pub const HOLD_RATE_RANGE: [u32; 2] = [5, 12];
/// From this many hits a second the setting says it is risky: a server may take it for an
/// auto-clicker.
pub const HOLD_RATE_RISKY: u32 = 10;
/// The fastest speed the slider calls "Casual"; the faster ones are "Competitive" (the owner's
/// names for the two ranges).
pub const HOLD_RATE_CASUAL: u32 = 7;

/// The setting as it is used: 0 (Cooldown), or within [`HOLD_RATE_RANGE`] (a file's 3 is 5, its
/// 99 is 12).
pub fn hold_rate(rate: u32) -> u32 {
    if rate == 0 {
        0
    } else {
        rate.clamp(HOLD_RATE_RANGE[0], HOLD_RATE_RANGE[1])
    }
}

/// The time from one hit to the next at `rate` a second; None for Cooldown.
pub fn hold_rate_gap(rate: u32) -> Option<Duration> {
    match hold_rate(rate) {
        0 => None,
        rate => Some(Duration::from_secs(1) / rate),
    }
}

/// The slider's steps: Cooldown at its left end, then one step for each speed, so every whole
/// number of hits a second can be chosen.
const HOLD_RATE_STEPS: u32 = HOLD_RATE_RANGE[1] - HOLD_RATE_RANGE[0] + 1;

/// Where the slider stands for `rate`, from 0 (Cooldown) to 1 (the fastest).
pub fn hold_rate_fraction(rate: u32) -> f32 {
    match hold_rate(rate) {
        0 => 0.0,
        rate => (rate - HOLD_RATE_RANGE[0] + 1) as f32 / HOLD_RATE_STEPS as f32,
    }
}

/// The speed at a place on the slider: the nearest step.
pub fn hold_rate_at(fraction: f32) -> u32 {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    match (fraction * HOLD_RATE_STEPS as f32).round() as u32 {
        0 => 0,
        step => HOLD_RATE_RANGE[0] + step - 1,
    }
}

/// What the slider shows after its name: the range and the speed, and from
/// [`HOLD_RATE_RISKY`] that it is risky.
pub fn hold_rate_label(rate: u32) -> String {
    match hold_rate(rate) {
        0 => "Cooldown".into(),
        rate if rate <= HOLD_RATE_CASUAL => format!("Casual, {rate} a second"),
        rate if rate >= HOLD_RATE_RISKY => format!("Competitive, {rate} a second, risky"),
        rate => format!("Competitive, {rate} a second"),
    }
}

/// What the game does for a held Attack button this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HoldStep {
    /// Keep the attack key down on the block (mining).
    pub mine: bool,
    /// Hit what the crosshair is on, now.
    pub hit: bool,
}

/// One press of the Attack button, from the finger landing to its lifting.
///
/// A mouse's held button mines and hits once. A thumb that holds the button to steer with it
/// wants the hit again when the weapon has recharged, and nothing it did not mean:
/// - on a block it mines, until this hold has hit a creature (a fight breaks no blocks);
/// - on a monster, and on another player, it hits each time the weapon has recharged;
/// - on any other creature it hits only if the press began on it, so nothing that walks in
///   front (a villager, a pet) is hit by a hold that was mining;
/// - on a thing that is not alive only the press itself hits;
/// - on nothing it does nothing: a swing at air would reset the recharge. A press shorter
///   than [`AIR_TAP`] that found nothing still swings once when lifted, as a click.
#[derive(Debug, Default)]
pub struct AttackHold {
    /// When the finger landed; None while the button is up.
    since: Option<Instant>,
    /// The creature the press landed on.
    started_on: Option<i32>,
    /// This hold has hit something alive: it breaks no blocks any more.
    fought: bool,
    /// This hold has hit or mined: lifting it is not a tap in the air.
    acted: bool,
    /// The last hit this hold made.
    hit_at: Option<Instant>,
    /// Horizon PE: with a speed ("Hold Attack speed"), when the next hit is due.
    due: Option<Instant>,
}

impl AttackHold {
    pub fn held(&self) -> bool {
        self.since.is_some()
    }
    /// The button is down this frame, with `target` under the crosshair. `recharged`: the
    /// weapon's attack strength is full.
    pub fn down(&mut self, now: Instant, target: HoldTarget, recharged: bool) -> HoldStep {
        self.down_paced(now, target, recharged, None)
    }
    /// [`down`](Self::down), with `pace` the time from one hit to the next ("Hold Attack speed",
    /// [`hold_rate_gap`]): a hold then hits a creature on that beat, whether the weapon has
    /// recharged or not. Each beat falls one `pace` after the last one was due, not after the frame
    /// that hit, so the hits a second are the speed's own at any frame rate; a hold held up longer
    /// than a beat (a stalled frame, the crosshair off the target) starts its beat again, and never
    /// makes up the hits it missed. At most one hit a frame.
    pub fn down_paced(
        &mut self,
        now: Instant,
        target: HoldTarget,
        recharged: bool,
        pace: Option<Duration>,
    ) -> HoldStep {
        let pressed = self.since.is_none();
        if pressed {
            self.since = Some(now);
        }
        let mut step = HoldStep::default();
        match target {
            HoldTarget::Block if !self.fought => {
                self.acted = true;
                step.mine = true;
            }
            HoldTarget::Block | HoldTarget::Nothing => {}
            HoldTarget::Thing => {
                if pressed {
                    self.acted = true;
                    step.hit = true;
                }
            }
            HoldTarget::Monster(id) | HoldTarget::Living(id) => {
                if pressed {
                    self.started_on = Some(id);
                }
                let chosen =
                    matches!(target, HoldTarget::Monster(_)) || self.started_on == Some(id);
                let ready = match pace {
                    Some(_) => self.due.is_none_or(|due| now >= due),
                    None => {
                        recharged
                            && self
                                .hit_at
                                .is_none_or(|at| now.duration_since(at) >= HOLD_HIT_GAP)
                    }
                };
                if chosen && (pressed || ready) {
                    self.fought = true;
                    self.acted = true;
                    self.hit_at = Some(now);
                    self.due = pace.map(|gap| match self.due {
                        Some(due) if now >= due && now.duration_since(due) < gap => due + gap,
                        _ => now + gap,
                    });
                    step.hit = true;
                }
            }
        }
        step
    }
    /// The button is up this frame. True when the press that just ended was a tap that found
    /// nothing: it swings once.
    pub fn up(&mut self, now: Instant) -> bool {
        let hold = std::mem::take(self);
        hold.since
            .is_some_and(|since| !hold.acted && now.duration_since(since) < AIR_TAP)
    }
}

/// One hold of the Use button with a block in hand.
///
/// A held Use places again every fourth tick, on whatever side of whatever block the crosshair
/// is on by then: a thumb that steers while it holds gets blocks on the top and the sides of the
/// ones it just placed. A hold builds one way instead: its first block chooses the side (the top
/// of a block, or its north side, ...), and for as long as the button stays down a block goes
/// only on that same side. A pillar, a bridge, a row along the ground and a wall all keep one
/// side from their first block to their last. Lifting the finger ends it.
#[derive(Debug, Default)]
pub struct PlaceHold {
    /// The side the hold's first use was on (the direction from the block that was touched to
    /// the one that was placed).
    face: Option<[i32; 3]>,
}

impl PlaceHold {
    /// The button is up, or pressed anew: the next use may be on any side.
    pub fn reset(&mut self) {
        self.face = None;
    }
    /// May the hold's repeat use the side `face` of a block?
    pub fn allows(&self, face: [i32; 3]) -> bool {
        self.face.is_none_or(|first| first == face)
    }
    /// A use on the side `face` did something: the hold keeps to it.
    pub fn used(&mut self, face: [i32; 3]) {
        self.face.get_or_insert(face);
    }
}

/// Horizon PE: the Bridge button (`layout::Control::Bridge`; the game's side is
/// game/starling/mobile_controls: `bridge_step`). Bridging on a phone is aiming: the crosshair
/// has to stay on the side of the block the player stands on, at its edge, while a thumb walks
/// them backwards. A tap turns the player to look back along the way they faced (the nearest
/// of the four directions), an eighth of a turn to one side, and down at the angle that puts
/// the crosshair on that side as a crouched player comes to the edge. While it is on they
/// crouch, a block in hand goes on that side alone, and the stick's keys turn back by the same
/// eighth (`sprint::Keys::turned`): pulling the stick back walks straight along the bridge on
/// two keys, the game's diagonal crouch (`input::modify_input`'s square movement), 1.41 times
/// as fast as one key's. It places nothing by itself and turns nothing after the tap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BridgeView {
    /// The way the bridge grows: the side of the block stood on that each new block goes on
    /// (from it to the new one, as [`PlaceHold`] names a side).
    pub face: [i32; 3],
    /// Looking back along it, [`turn`](Self::turn) eighths of a turn to the right, in the
    /// game's degrees (0 south, 90 west).
    pub yaw: f32,
    /// And down, in the game's degrees (90 is straight down).
    pub pitch: f32,
    /// The eighths of a turn the view is to the right of straight back: 1 or -1, or 0 for a
    /// player whose crosshair an eighth to either side would leave the side (a server's scale
    /// making them wider than it allows). The stick's keys turn as many eighths to the left.
    pub turn: i32,
    /// Whether the crosshair stays on the side wherever the crouch stops them: false only for a
    /// player hanging far over a side of the block they stand on (their middle more than a
    /// stop's distance past it), where no view reaches the side straight ahead of them.
    pub on_side: bool,
    /// Whether the side is within the player's reach from wherever the crouch stops them: false
    /// for a player a server made about three times their size or more.
    pub in_reach: bool,
}

/// The steps a crouched player is held back from an edge in (`Player.maybeBackOffFromEdge`):
/// the game stops them less than one step short of where their box would leave the block.
const EDGE_STEP: f64 = 0.05;

/// How far inside the side's two ends (across the bridge) the crosshair keeps.
const ACROSS_MARGIN: f64 = 0.02;

impl BridgeView {
    /// The bridge a player looking at `yaw` faces, for a crouched player `half_width` wide each
    /// side of their middle, with eyes `eye` above their feet, their middle `from_middle` east
    /// (+X) and south (+Z) of the middle of the block they stand on, and blocks within `reach`
    /// of their eyes (`block_interaction_range`).
    pub fn facing(yaw: f32, half_width: f64, eye: f64, from_middle: [f64; 2], reach: f64) -> Self {
        // The game's yaw a quarter at a time: 0 south (+Z), 1 west (-X), 2 north (-Z), 3 east.
        let quarter = (f64::from(yaw) / 90.0).round().rem_euclid(4.0) as u8;
        let face = match quarter {
            0 => [0, 0, 1],
            1 => [-1, 0, 0],
            2 => [0, 0, -1],
            _ => [1, 0, 0],
        };
        let back = f32::from((quarter + 2) % 4) * 90.0;
        let view_yaw = |turn: i32| (back + 45.0 * turn as f32).rem_euclid(360.0);
        // Across the bridge: the player's middle from the side's middle (a block wide).
        let across = if face[0] != 0 {
            from_middle[1]
        } else {
            from_middle[0]
        };
        // An eighth to one side, the crosshair meets the side as far across from the player's
        // middle as they are past the edge, from `nearest` to `half_width` where the crouch stops
        // them, towards the side's middle or away from it. The farthest from the side's middle
        // it can be, for each view (straight back, it stays straight across from them):
        let nearest = stop_nearest(half_width);
        let worst = |turn: i32| {
            if turn == 0 {
                return across.abs();
            }
            let y = f64::from(view_yaw(turn)).to_radians();
            // Which way across the view goes (`Entity.calculateViewVector`: -sin, cos).
            let way = if face[0] != 0 { y.cos() } else { -y.sin() }.signum();
            (across + way * nearest)
                .abs()
                .max((across + way * half_width).abs())
        };
        let fits = |turn: i32| worst(turn) < 0.5 - ACROSS_MARGIN;
        let turning = |turn: i32| turn_to(yaw, view_yaw(turn)).abs();
        let turn = match (fits(1), fits(-1)) {
            // Both do: the one nearer where they look.
            (true, true) => {
                if turning(-1) < turning(1) {
                    -1
                } else {
                    1
                }
            }
            (true, false) => 1,
            (false, true) => -1,
            // Neither eighth keeps it on the side: straight back if that does, else whichever
            // view keeps it nearest (a player hanging over the side of the block).
            _ if fits(0) => 0,
            _ => [1, -1, 0]
                .into_iter()
                .min_by(|a, b| worst(*a).total_cmp(&worst(*b)))
                .unwrap_or(0),
        };
        let slant = if turn == 0 {
            1.0
        } else {
            std::f64::consts::SQRT_2
        };
        let pitch = bridge_pitch(half_width, eye, slant);
        // The ray to the side from the farthest stop: `slant` times as far over the ground as
        // the stop is past the edge, and down at the pitch. A little short of the reach.
        let ray = slant * half_width / f64::from(pitch).to_radians().cos();
        Self {
            face,
            yaw: view_yaw(turn),
            pitch,
            turn,
            on_side: fits(turn),
            in_reach: ray <= reach - 0.05,
        }
    }
    /// The way the bridge grows, in words.
    pub fn direction(&self) -> &'static str {
        match self.face {
            [0, 0, 1] => "south",
            [-1, 0, 0] => "west",
            [0, 0, -1] => "north",
            _ => "east",
        }
    }
}

/// The view down, in degrees, that puts the crosshair on the side of the block a crouched
/// player stands on as they come to its edge. The game stops them with their middle from one
/// [`EDGE_STEP`] short of `half_width` past the edge up to `half_width` past it (their box still
/// over the block). From there a ray `eye` above the block's top, looking back along the bridge
/// and going `slant` times as far over the ground as along the bridge (1 straight back, the
/// square root of 2 an eighth to one side), crosses the side's plane below the top while its
/// pitch's tangent is more than `eye / (slant * (half_width - step))`, and above the bottom
/// (1 lower) while it is less than `(eye + 1) / (slant * half_width)`. The middle of the two is
/// on the side from every place they can stop at.
pub fn bridge_pitch(half_width: f64, eye: f64, slant: f64) -> f32 {
    let steepest = (eye / (slant * stop_nearest(half_width))).atan();
    let flattest = ((eye + 1.0) / (slant * half_width)).atan();
    ((steepest + flattest) / 2.0).to_degrees() as f32
}

/// The nearest past an edge a crouched player `half_width` wide each side of their middle
/// stops: one [`EDGE_STEP`] short of `half_width`, or for a player so small that a step is half
/// of them (a server's scale), half of their half width.
fn stop_nearest(half_width: f64) -> f64 {
    (half_width - EDGE_STEP).max(half_width / 2.0)
}

/// The turn from `from` to `to` (degrees of yaw) the short way round, in -180..180.
pub fn turn_to(from: f32, to: f32) -> f32 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// The finger that landed on the hotbar and slides along it.
#[derive(Debug, Default)]
pub struct HotbarSlide {
    finger: Option<u64>,
}

impl HotbarSlide {
    pub fn active(&self) -> bool {
        self.finger.is_some()
    }
    pub fn cancel(&mut self) {
        self.finger = None;
    }
    /// One touch event of finger `id`. `landed`: the slot under it if it is on the hotbar (asked
    /// of a finger that starts); `column`: the slot in its column, wherever it is. The slot to
    /// select when the event is the hotbar's, None when it is some other touch.
    ///
    /// iOS names a finger by an address it hands to a later finger once the first has lifted, so
    /// a start is always a new finger whatever its id: it never goes on with an old slide.
    pub fn touch(
        &mut self,
        id: u64,
        started: bool,
        ended: bool,
        landed: Option<usize>,
        column: usize,
    ) -> Option<usize> {
        if started {
            if self.finger == Some(id) {
                self.finger = None;
            }
            let slot = landed?;
            if !ended {
                self.finger = Some(id);
            }
            return Some(slot);
        }
        if self.finger != Some(id) {
            return None;
        }
        if ended {
            self.finger = None;
        }
        Some(column)
    }
}

/// The hotbar slot a finger at `point` means, in the HUD's own area of `w` x `h` (its bottom
/// edge is the hotbar's), the hotbar drawn `zoom` times its size.
///
/// A finger landing: the hotbar's strip, a little above it and past its two ends, and all of
/// what is under it down to the screen's edge. `sliding`: the finger landed on the hotbar and
/// slides; wherever it is now, the slot is the one in its column, so the thumb need not stay
/// on the strip.
pub fn hotbar_slot_at(w: f32, h: f32, zoom: f32, point: [f32; 2], sliding: bool) -> Option<usize> {
    let zoom = zoom.max(1.0);
    let x = (point[0] - w / 2.0) / zoom + 90.0;
    // A strip of the usual size gets more room above it than one already made bigger.
    let above = (34.0 - 22.0 * zoom).max(3.0);
    let landed = point[1] >= h - 22.0 * zoom - above && (-4.0..184.0).contains(&x);
    (sliding || landed).then(|| (x / 20.0).floor().clamp(0.0, 8.0) as usize)
}

/// The HUD's margins `zone` (left, top, right, bottom, in GUI pixels) with the bottom one no
/// less than the home bar's `strip`, in a view `height` high: the hotbar stands above the strip
/// iOS keeps for the home bar. The strip is taken whole, and never as more than a quarter of the
/// view whatever it is said to be.
pub fn above_home_bar(mut zone: [f32; 4], strip: f32, height: f32) -> [f32; 4] {
    if strip.is_finite() && strip > 0.0 {
        zone[3] = zone[3].max(strip.ceil().min((height / 4.0).floor()));
    }
    zone
}

/// The most the hotbar may be raised, as a fraction of the screen's height ("Raise hotbar").
pub const RAISE_MOST: f32 = 0.25;

/// The HUD's margins `zone` with the bottom one `raise` (a fraction of the view's `height`, no
/// more than [`RAISE_MOST`], nothing when it is not a number) higher: the hotbar, and the hearts,
/// the experience bar, the held item's name and chat on it, stand that much higher up the screen.
/// What lays itself out by the HUD's margins follows, the touches on the hotbar too.
pub fn raise_hud(mut zone: [f32; 4], raise: f32, height: f32) -> [f32; 4] {
    if raise.is_finite() && raise > 0.0 && height.is_finite() && height > 0.0 {
        zone[3] += raise.min(RAISE_MOST) * height;
    }
    zone
}

/// A slot's width a thumb finds without looking, in millimetres. Apple's least for anything
/// tapped is 44 points, 6.9 mm.
pub const SLOT_MM: f32 = 6.6;
/// The slot widths that may be asked for (the "Hotbar size" slider's ends). One no wider than
/// the hotbar already is leaves it as it is.
pub const SLOT_MM_RANGE: [f32; 2] = [3.0, 10.0];
/// How much of the HUD's width the hotbar may take.
const WIDEST: f32 = 0.62;
/// Two buttons may overlap by this much of each one's size before they count as in each
/// other's way: their art does not reach its rectangle's corners.
const INSET: f32 = 0.06;

/// Where a bigger hotbar goes.
pub struct HotbarRoom<'a> {
    /// The surface, in pixels.
    pub surface: [f32; 2],
    /// The HUD's area in it (x, y, width, height, in pixels): the hotbar is at its bottom middle.
    pub area: [f32; 4],
    /// Pixels to a GUI pixel: the hotbar's size as it is.
    pub gui: f32,
    /// Pixels to a millimetre; 0 where it is not known (the hotbar stays as it is).
    pub px_per_mm: f32,
    /// The slot width asked for, in millimetres ([`SLOT_MM`] unless the player chose another).
    pub slot_mm: f32,
    /// The buttons on screen (x, y, width, height as fractions of the surface), the Inventory
    /// button left out when it is the factory's.
    pub obstacles: &'a [[f32; 4]],
    /// The Inventory button where the factory put it, with what stands beside it: it moves to
    /// the hotbar's end when the hotbar grows over it, as Bedrock has it.
    pub inventory: Option<[f32; 4]>,
    /// How much of `inventory`'s width is the Inventory button itself (the rest is its neighbour).
    pub inventory_own: f32,
    pub left_handed: bool,
}

/// A hotbar's size and what moves for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HotbarFit {
    /// How many times its usual size the hotbar is drawn; 1 leaves everything as it was.
    pub zoom: f32,
    /// The Inventory button's centre (a fraction of the surface's width) when it moves.
    pub inventory_x: Option<f32>,
    /// A slot's width as it is drawn, in millimetres; 0 when the hotbar is left as it is.
    pub slot_mm: f32,
}

impl Default for HotbarFit {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            inventory_x: None,
            slot_mm: 0.0,
        }
    }
}

fn inset([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let keep = 1.0 - 2.0 * INSET;
    [x + w * INSET, y + h * INSET, w * keep, h * keep]
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// The biggest hotbar, up to slots of the width asked for, that is in no button's way. Its size
/// is a
/// whole number of pixels to a GUI pixel, so its art and its numbers stay sharp.
pub fn fit_hotbar(room: &HotbarRoom) -> HotbarFit {
    let [sw, sh] = room.surface;
    let [ax, ay, aw, ah] = room.area;
    let none = HotbarFit::default();
    if room.px_per_mm <= 0.0 || room.gui < 1.0 || sw < 1.0 || sh < 1.0 {
        return none;
    }
    let px = |[x, y, w, h]: [f32; 4]| [x * sw, y * sh, w * sw, h * sh];
    let obstacles: Vec<[f32; 4]> = room.obstacles.iter().map(|r| inset(px(*r))).collect();
    let [least, most] = SLOT_MM_RANGE;
    let slot_mm = if room.slot_mm.is_finite() {
        room.slot_mm.clamp(least, most)
    } else {
        SLOT_MM
    };
    let wanted = (slot_mm * room.px_per_mm / 20.0).ceil();
    let mut size = wanted.min((aw * WIDEST / 182.0).floor());
    while size > room.gui {
        let hot = [
            ax + aw / 2.0 - 91.0 * size,
            ay + ah - 22.0 * size,
            182.0 * size,
            22.0 * size,
        ];
        let fit = HotbarFit {
            zoom: size / room.gui,
            inventory_x: None,
            slot_mm: 20.0 * size / room.px_per_mm,
        };
        size -= 1.0;
        if obstacles.iter().any(|o| overlap(hot, *o)) {
            continue;
        }
        let Some(inventory) = room.inventory.map(px) else {
            return fit;
        };
        if !overlap(hot, inset(inventory)) {
            return fit;
        }
        // Beside the hotbar's end, on the side it was on.
        let gap = 0.015 * sh;
        let x = if room.left_handed {
            hot[0] - gap - inventory[2]
        } else {
            hot[0] + hot[2] + gap
        };
        let moved = [x, inventory[1], inventory[2], inventory[3]];
        if x < 0.0 || x + inventory[2] > sw || obstacles.iter().any(|o| overlap(inset(moved), *o)) {
            continue;
        }
        let own = inventory[2] * room.inventory_own;
        let centre = if room.left_handed {
            x + inventory[2] - own / 2.0
        } else {
            x + own / 2.0
        };
        return HotbarFit {
            inventory_x: Some(centre / sw),
            ..fit
        };
    }
    none
}

/// What a player set for the phone and the hand, not for one layout: where the virtual mouse's
/// LMB and RMB stand, the hotbar's size and magnifier, how holding Attack and Use act (and the hold's speed), the hitboxes' size and the Bridge button. A preset, the other
/// control system and "Default" bring layouts of their own, and upstream carries a list of such
/// settings over each of them by hand; these are ours on that list. Without it the pair of
/// buttons was back at its factory place after any of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own {
    mouse_buttons_pos: Option<[f32; 2]>,
    hotbar_mm: f32,
    big_hotbar: bool,
    hotbar_magnifier: bool,
    hotbar_raise: f32,
    sound_on_silent: bool,
    hold_attack: bool,
    place_one_way: bool,
    hitbox_scale: f32,
    hitbox_on_servers: bool,
    hold_attack_rate: u32,
    bridge_button: bool,
}

impl super::layout::Settings {
    pub fn own(&self) -> Own {
        Own {
            mouse_buttons_pos: self.mouse_buttons_pos,
            hotbar_mm: self.hotbar_mm,
            big_hotbar: self.big_hotbar,
            hotbar_magnifier: self.hotbar_magnifier,
            hotbar_raise: self.hotbar_raise,
            sound_on_silent: self.sound_on_silent,
            hold_attack: self.hold_attack,
            place_one_way: self.place_one_way,
            hitbox_scale: self.hitbox_scale,
            hitbox_on_servers: self.hitbox_on_servers,
            hold_attack_rate: self.hold_attack_rate,
            bridge_button: self.bridge_button,
        }
    }

    pub fn keep_own(&mut self, own: Own) {
        self.mouse_buttons_pos = own.mouse_buttons_pos;
        self.hotbar_mm = own.hotbar_mm;
        self.big_hotbar = own.big_hotbar;
        self.hotbar_magnifier = own.hotbar_magnifier;
        self.hotbar_raise = own.hotbar_raise;
        self.sound_on_silent = own.sound_on_silent;
        self.hold_attack = own.hold_attack;
        self.place_one_way = own.place_one_way;
        self.hitbox_scale = own.hitbox_scale;
        self.hitbox_on_servers = own.hitbox_on_servers;
        self.hold_attack_rate = own.hold_attack_rate;
        self.bridge_button = own.bridge_button;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_keeps_what_the_player_set_for_the_phone() {
        use super::super::layout::{ControlStyle, Settings};
        let tmp = std::env::temp_dir().join(format!("horizon-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut s = Settings {
            mouse_buttons_pos: Some([0.25, 0.4]),
            hotbar_mm: 5.0,
            big_hotbar: false,
            hotbar_magnifier: false,
            hotbar_raise: 0.1,
            sound_on_silent: true,
            hold_attack: false,
            place_one_way: false,
            hitbox_scale: 1.5,
            hitbox_on_servers: true,
            hold_attack_rate: 9,
            bridge_button: true,
            ..Settings::default()
        };
        let own = s.own();
        // A preset of the player's, saved before the pair was moved again.
        s.save_profile(&tmp, "Mine").unwrap();
        s.mouse_buttons_pos = Some([0.6, 0.3]);
        let own_now = s.own();
        assert_ne!(own, own_now);
        s.select_preset(&tmp, ControlStyle::Mcpe, "mine");
        assert_eq!(s.own(), own_now, "a preset of the player's");
        s.select_preset(&tmp, ControlStyle::Mcpe, "default");
        assert_eq!(s.own(), own_now, "the Default preset");
        s.switch_control_system(&tmp, ControlStyle::GoyControl);
        assert_eq!(s.own(), own_now, "the other control system");
        s.switch_control_system(&tmp, ControlStyle::Mcpe);
        assert_eq!(s.own(), own_now, "and back");
        s.apply_preset("default");
        assert_eq!(s.own(), own_now, "Default applied");
        let loaded = Settings::load_profile(&tmp, "mine");
        assert_eq!(loaded.own(), own_now, "a saved profile");
        // And the file a later start reads has it.
        let read = Settings::load_from(&tmp.join("horizon-touch.json"));
        assert_eq!(read.own(), own_now, "the saved file");
        let _ = std::fs::remove_dir_all(&tmp);
    }
    use HoldTarget::{Block, Living, Monster, Nothing, Thing};

    const HIT: HoldStep = HoldStep {
        mine: false,
        hit: true,
    };
    const MINE: HoldStep = HoldStep {
        mine: true,
        hit: false,
    };
    const IDLE: HoldStep = HoldStep {
        mine: false,
        hit: false,
    };

    /// A hold and its clock: `down` and `up` at so many milliseconds from the start.
    struct Press {
        hold: AttackHold,
        start: Instant,
    }
    impl Press {
        fn new() -> Self {
            Self {
                hold: AttackHold::default(),
                start: Instant::now(),
            }
        }
        fn down(&mut self, ms: u64, target: HoldTarget, recharged: bool) -> HoldStep {
            let now = self.start + Duration::from_millis(ms);
            self.hold.down(now, target, recharged)
        }
        fn up(&mut self, ms: u64) -> bool {
            self.hold.up(self.start + Duration::from_millis(ms))
        }
    }

    #[test]
    fn a_hold_on_a_monster_hits_each_time_the_weapon_has_recharged() {
        let mut p = Press::new();
        assert_eq!(p.down(0, Monster(7), false), HIT, "the press");
        assert_eq!(p.down(16, Monster(7), false), IDLE);
        assert_eq!(p.down(400, Monster(7), false), IDLE);
        assert_eq!(p.down(625, Monster(7), true), HIT, "recharged");
        assert_eq!(p.down(641, Monster(7), false), IDLE);
        assert_eq!(p.down(1250, Monster(7), true), HIT);
        assert!(!p.up(1300), "a hold that hit is no tap in the air");
        assert!(!p.hold.held());
    }

    #[test]
    fn a_hold_never_swings_at_air_and_a_short_tap_swings_once() {
        let mut p = Press::new();
        assert_eq!(p.down(0, Nothing, true), IDLE);
        assert_eq!(p.down(100, Nothing, true), IDLE);
        assert!(p.up(120), "a tap at nothing is a click");
        assert_eq!(p.down(1000, Nothing, true), IDLE);
        assert!(!p.up(1400), "a long press at nothing is not");
        assert!(!p.up(1500), "nothing swings while the button is up");
    }

    #[test]
    fn a_monster_that_comes_into_a_hold_is_hit_and_ends_the_mining() {
        let mut p = Press::new();
        assert_eq!(p.down(0, Block, true), MINE);
        assert_eq!(p.down(500, Block, true), MINE);
        assert_eq!(p.down(516, Monster(3), true), HIT);
        assert_eq!(p.down(532, Block, true), IDLE, "a fight breaks none");
        assert_eq!(p.down(600, Monster(3), true), IDLE, "too soon");
        assert_eq!(p.down(800, Monster(3), true), HIT);
        p.up(900);
        assert_eq!(p.down(1000, Block, true), MINE, "the next press mines");
    }

    #[test]
    fn a_hold_fights_another_player_as_it_fights_a_monster() {
        assert_eq!(HoldTarget::creature(7, true, false), Monster(7));
        assert_eq!(HoldTarget::creature(7, false, true), Monster(7));
        assert_eq!(HoldTarget::creature(7, false, false), Living(7));
        // The crosshair comes onto a player while Attack is held: hit, and again once the
        // weapon has recharged, without lifting the finger.
        let player = HoldTarget::creature(7, false, true);
        let mut p = Press::new();
        assert_eq!(p.down(0, Nothing, true), IDLE);
        assert_eq!(p.down(300, player, true), HIT);
        assert_eq!(p.down(400, player, false), IDLE, "not recharged");
        assert_eq!(p.down(900, player, true), HIT);
    }

    #[test]
    fn another_creature_is_hit_only_by_the_press_that_began_on_it() {
        let mut p = Press::new();
        assert_eq!(p.down(0, Block, true), MINE);
        assert_eq!(p.down(300, Living(9), true), IDLE, "it walked in front");
        p.up(310);
        assert_eq!(p.down(400, Living(9), false), HIT, "the press is on it");
        assert_eq!(p.down(1100, Living(9), true), HIT, "the hold goes on");
        assert_eq!(p.down(1800, Living(4), true), IDLE, "not on another");
    }

    /// `Press::down` with a speed: `rate` hits a second.
    fn paced(p: &mut Press, ms: u64, target: HoldTarget, recharged: bool, rate: u32) -> HoldStep {
        let now = p.start + Duration::from_millis(ms);
        p.hold
            .down_paced(now, target, recharged, hold_rate_gap(rate))
    }

    #[test]
    fn a_hold_with_a_speed_hits_on_its_beat_whether_or_not_the_weapon_recharged() {
        let mut p = Press::new();
        // 10 a second: a hit every 100 ms, the bar never full.
        assert_eq!(paced(&mut p, 0, Monster(7), false, 10), HIT, "the press");
        assert_eq!(paced(&mut p, 16, Monster(7), false, 10), IDLE);
        assert_eq!(paced(&mut p, 99, Monster(7), false, 10), IDLE, "not yet");
        assert_eq!(
            paced(&mut p, 100, Monster(7), false, 10),
            HIT,
            "on the beat"
        );
        assert_eq!(
            paced(&mut p, 116, Monster(7), true, 10),
            IDLE,
            "a full bar is no hit"
        );
        // A frame late: the next beat is still at 300, not 315.
        assert_eq!(paced(&mut p, 215, Monster(7), false, 10), HIT);
        assert_eq!(paced(&mut p, 299, Monster(7), false, 10), IDLE);
        assert_eq!(paced(&mut p, 300, Monster(7), false, 10), HIT);
        // A player as a monster.
        let player = HoldTarget::creature(3, false, true);
        assert_eq!(paced(&mut p, 400, player, false, 10), HIT);
        assert!(!p.up(450));
        // Cooldown (0) is the hold as it always was.
        let mut q = Press::new();
        assert_eq!(paced(&mut q, 0, Monster(7), false, 0), HIT);
        assert_eq!(
            paced(&mut q, 400, Monster(7), false, 0),
            IDLE,
            "not recharged"
        );
        assert_eq!(paced(&mut q, 625, Monster(7), true, 0), HIT);
    }

    #[test]
    fn a_hold_with_a_speed_keeps_it_at_any_frame_rate() {
        for rate in HOLD_RATE_RANGE[0]..=HOLD_RATE_RANGE[1] {
            let gap = hold_rate_gap(rate).unwrap();
            // 120, 60, 30 and 24 frames a second, for ten seconds.
            for frame in [8u64, 16, 33, 41] {
                let mut p = Press::new();
                let mut hits = Vec::new();
                let mut ms = 0;
                while ms < 10_000 {
                    if paced(&mut p, ms, Monster(1), false, rate) == HIT {
                        hits.push(ms);
                    }
                    ms += frame;
                }
                let n = hits.len() as u32;
                assert!(
                    (10 * rate..=10 * rate + 1).contains(&n),
                    "{rate} a second at a frame of {frame} ms: {n} hits in 10 s"
                );
                // Never two hits closer than a beat less one frame.
                let least = gap.as_millis() as u64 - frame;
                assert!(
                    hits.windows(2).all(|w| w[1] - w[0] >= least),
                    "{rate} a second at a frame of {frame} ms: {hits:?}"
                );
            }
        }
    }

    #[test]
    fn a_hold_with_a_speed_makes_up_no_missed_hits() {
        let mut p = Press::new();
        assert_eq!(paced(&mut p, 0, Monster(7), false, 12), HIT);
        // A stall of a second: one hit, not twelve, and the beat starts again from it.
        assert_eq!(paced(&mut p, 1000, Monster(7), false, 12), HIT);
        assert_eq!(paced(&mut p, 1016, Monster(7), false, 12), IDLE);
        assert_eq!(paced(&mut p, 1050, Monster(7), false, 12), IDLE);
        assert_eq!(paced(&mut p, 1084, Monster(7), false, 12), HIT);
        // The crosshair off the target for a while: the first frame back on it hits once.
        assert_eq!(paced(&mut p, 1100, Nothing, false, 12), IDLE);
        assert_eq!(paced(&mut p, 1600, Monster(7), false, 12), HIT);
        assert_eq!(paced(&mut p, 1616, Monster(7), false, 12), IDLE);
    }

    #[test]
    fn a_hold_with_a_speed_spares_what_a_hold_always_spared() {
        let mut p = Press::new();
        assert_eq!(paced(&mut p, 0, Block, false, 12), MINE, "mines");
        assert_eq!(
            paced(&mut p, 100, Living(9), false, 12),
            IDLE,
            "it walked in front"
        );
        assert_eq!(
            paced(&mut p, 200, Thing, false, 12),
            IDLE,
            "a thing takes a press"
        );
        assert_eq!(
            paced(&mut p, 300, Nothing, false, 12),
            IDLE,
            "no swing at air"
        );
        assert!(!p.up(400));
        assert_eq!(
            paced(&mut p, 500, Thing, false, 12),
            HIT,
            "the press on a thing"
        );
        assert_eq!(paced(&mut p, 700, Thing, false, 12), IDLE);
    }

    #[test]
    fn the_hold_speed_setting_is_cooldown_or_a_whole_number_from_5_to_12() {
        assert_eq!(hold_rate(0), 0);
        assert_eq!(hold_rate(3), 5);
        assert_eq!(hold_rate(9), 9);
        assert_eq!(hold_rate(99), 12);
        assert_eq!(hold_rate_gap(0), None);
        assert_eq!(hold_rate_gap(10), Some(Duration::from_millis(100)));
        assert_eq!(hold_rate_gap(5), Some(Duration::from_millis(200)));
        // The slider: Cooldown at the left end, every speed one step, each its own place.
        assert_eq!(hold_rate_at(0.0), 0);
        assert_eq!(hold_rate_at(1.0), 12);
        assert_eq!(hold_rate_at(f32::NAN), 0);
        for rate in [0, 5, 6, 7, 8, 9, 10, 11, 12] {
            assert_eq!(hold_rate_at(hold_rate_fraction(rate)), rate, "{rate}");
        }
        // What it says: Casual from 5 to 7, Competitive from 8 to 12, and from 10 risky.
        assert_eq!(hold_rate_label(0), "Cooldown");
        assert_eq!(hold_rate_label(5), "Casual, 5 a second");
        assert_eq!(hold_rate_label(7), "Casual, 7 a second");
        assert_eq!(hold_rate_label(8), "Competitive, 8 a second");
        assert_eq!(hold_rate_label(9), "Competitive, 9 a second");
        assert_eq!(hold_rate_label(10), "Competitive, 10 a second, risky");
        assert_eq!(hold_rate_label(12), "Competitive, 12 a second, risky");
    }

    /// The game's view vector for a yaw and pitch (`Entity.calculateViewVector`).
    fn view(yaw: f32, pitch: f32) -> [f64; 3] {
        let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
        [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
    }

    #[test]
    fn the_bridge_grows_the_way_the_player_faces_and_they_look_back_an_eighth_to_a_side() {
        use std::f64::consts::FRAC_1_SQRT_2;
        let cases: [(f32, [i32; 3], &str); 14] = [
            (0.0, [0, 0, 1], "south"),
            (44.0, [0, 0, 1], "south"),
            (46.0, [-1, 0, 0], "west"),
            (90.0, [-1, 0, 0], "west"),
            (134.9, [-1, 0, 0], "west"),
            (180.0, [0, 0, -1], "north"),
            (269.0, [1, 0, 0], "east"),
            (316.0, [0, 0, 1], "south"),
            (-1.0, [0, 0, 1], "south"),
            (-90.0, [1, 0, 0], "east"),
            (-179.0, [0, 0, -1], "north"),
            (810.0, [-1, 0, 0], "west"),
            (-450.0, [1, 0, 0], "east"),
            (3600.0, [0, 0, 1], "south"),
        ];
        for (yaw, face, name) in cases {
            // A player standing in the middle of a block, at scale 1.
            let bridge = BridgeView::facing(yaw, 0.3, 1.27, [0.0, 0.0], 4.5);
            assert_eq!(bridge.face, face, "{yaw}");
            assert_eq!(bridge.direction(), name, "{yaw}");
            // Where they looked: more along the bridge than any other way.
            let before = view(yaw, 0.0);
            let along = before[0] * f64::from(face[0]) + before[2] * f64::from(face[2]);
            assert!(along >= FRAC_1_SQRT_2 - 1e-6, "{yaw}");
            // Where they look now: back along it, an eighth of a turn to one side.
            assert!(bridge.turn == 1 || bridge.turn == -1, "{yaw}");
            let after = view(bridge.yaw, 0.0);
            let back = -(after[0] * f64::from(face[0]) + after[2] * f64::from(face[2]));
            assert!((back - FRAC_1_SQRT_2).abs() < 1e-6, "{yaw}: {back}");
            let straight = view(bridge.yaw - 45.0 * bridge.turn as f32, 0.0);
            assert!((straight[0] + f64::from(face[0])).abs() < 1e-6, "{yaw}");
            assert!((straight[2] + f64::from(face[2])).abs() < 1e-6, "{yaw}");
            assert!((0.0..360.0).contains(&bridge.yaw), "{yaw}");
            // Of the two eighths, the one nearer where they looked.
            let other = bridge.yaw - 90.0 * bridge.turn as f32;
            assert!(
                turn_to(yaw, bridge.yaw).abs() <= turn_to(yaw, other).abs() + 1e-3,
                "{yaw}"
            );
        }
    }

    #[test]
    fn the_bridge_view_puts_the_crosshair_on_the_side_wherever_the_edge_stops_a_crouch() {
        // The game's crouching player at scale 1 (0.6 wide, eyes 1.27 up): an eighth to a side,
        // and straight back as for a player too wide for that.
        let pitch = bridge_pitch(0.3, 1.27, std::f64::consts::SQRT_2);
        assert!((76.85..77.0).contains(&pitch), "{pitch}");
        let pitch = bridge_pitch(0.3, 1.27, 1.0);
        assert!((80.6..80.75).contains(&pitch), "{pitch}");
        // The scales a server may give a player (a quarter to twice), each of the four ways and
        // from between them, standing anywhere across the block, from its middle to hanging
        // over its ends as far as the crouch lets them.
        for scale in [0.25, 0.5, 0.75, 1.0, 1.5, 2.0] {
            let (half, eye) = (0.3 * scale, 1.27 * scale);
            let nearest = stop_nearest(half);
            for yaw in [0.0, 90.0, 180.0, 270.0, 30.0, -100.0, 222.0] {
                for k in -40..=40 {
                    let across = f64::from(k) / 40.0 * (0.5 + half - 0.01);
                    let face = BridgeView::facing(yaw, half, eye, [0.0, 0.0], 4.5).face;
                    // Along the bridge, anywhere: it does not count.
                    let from_middle = if face[0] != 0 {
                        [0.37, across]
                    } else {
                        [across, -0.21]
                    };
                    let bridge = BridgeView::facing(yaw, half, eye, from_middle, 4.5);
                    assert_eq!(bridge.face, face);
                    assert!(bridge.in_reach, "scale {scale}");
                    let dir = view(bridge.yaw, bridge.pitch);
                    let face = face.map(f64::from);
                    let side = [face[2].abs(), 0.0, face[0].abs()];
                    // Anywhere but the last of hanging over an end, the crosshair stays on the
                    // side wherever the crouch stops them; the fast way at scale 1 and below,
                    // and for a bigger player wherever their middle is far enough from the
                    // side's (else an eighth would take it past the side's far end).
                    let what = format!("scale {scale}, yaw {yaw}, {across} across");
                    let reach = 0.5 - ACROSS_MARGIN + nearest;
                    if (across.abs() - reach).abs() > 1e-9 {
                        assert_eq!(bridge.on_side, across.abs() < reach, "{what}");
                    }
                    if across.abs() >= reach - 1e-9 {
                        continue;
                    }
                    if scale <= 1.0 || across.abs() > half - 0.5 + ACROSS_MARGIN + 1e-9 {
                        assert_ne!(bridge.turn, 0, "{what}");
                    }
                    for step in 0..=20 {
                        let past = nearest + (half - nearest) * f64::from(step) / 20.0;
                        // The eye: `past` beyond the side's plane, `eye` above the block's top
                        // (at 0), `across` from its middle; the side's plane is 0.5 out.
                        let out = 0.5 + past;
                        let start = [0, 1, 2].map(|i| face[i] * out + side[i] * across);
                        let start = [start[0], eye, start[2]];
                        let speed = dir[0] * face[0] + dir[2] * face[2];
                        assert!(speed < 0.0, "it looks back towards the block");
                        let t = -past / speed;
                        let at = [0, 1, 2].map(|i| start[i] + dir[i] * t);
                        assert!(t > 0.0 && t < 4.5, "within reach: {t}");
                        // Below the top and above the bottom, and between the side's two ends,
                        // with room to spare.
                        assert!(
                            (-0.98..-0.02).contains(&at[1]),
                            "{what}, {past} past: crosses at {at:?}"
                        );
                        let on = at[0] * side[0] + at[2] * side[2];
                        assert!(
                            on.abs() < 0.5 - ACROSS_MARGIN + 1e-9,
                            "{what}, {past} past: crosses at {at:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_player_too_big_to_reach_the_side_is_told_so() {
        // Three times the size and more, the side is farther than the 4.5 blocks a player
        // reaches; a server's longer reach brings it back.
        for scale in [3.0, 4.0, 8.0] {
            let bridge = BridgeView::facing(0.0, 0.3 * scale, 1.27 * scale, [0.0, 0.0], 4.5);
            assert!(!bridge.in_reach, "scale {scale}");
            let far = BridgeView::facing(0.0, 0.3 * scale, 1.27 * scale, [0.0, 0.0], 64.0);
            assert!(far.in_reach, "scale {scale}");
        }
    }

    #[test]
    fn a_turn_to_the_bridge_view_goes_the_short_way() {
        assert_eq!(turn_to(350.0, 10.0), 20.0);
        assert_eq!(turn_to(10.0, 350.0), -20.0);
        assert_eq!(turn_to(720.0, 90.0), 90.0);
        assert_eq!(turn_to(-450.0, 0.0), 90.0);
        assert_eq!(turn_to(90.0, 90.0), 0.0);
        for from in [-725.5f32, -90.0, 0.0, 33.3, 179.0, 181.0, 1000.0] {
            for to in [0.0f32, 90.0, 180.0, 270.0] {
                let turn = turn_to(from, to);
                assert!((-180.0..180.0).contains(&turn), "{from} {to}");
                let missed = turn_to(from + turn, to);
                assert!(missed.abs() < 1e-3, "{from} {to}: {missed}");
            }
        }
    }

    #[test]
    fn a_thing_takes_a_press_each() {
        let mut p = Press::new();
        assert_eq!(p.down(0, Thing, true), HIT);
        assert_eq!(p.down(900, Thing, true), IDLE);
        assert!(!p.up(950));
    }

    #[test]
    fn the_hud_stands_above_the_home_bar() {
        // A phone with a home bar, 63 pixels at 4 to a GUI pixel: 16 GUI pixels, rounded up.
        assert_eq!(
            above_home_bar([0.0; 4], 15.75, 292.0),
            [0.0, 0.0, 0.0, 16.0]
        );
        // A margin the player set is kept when it is the bigger one, and the sides are theirs.
        let set = [10.0, 8.0, 10.0, 20.0];
        assert_eq!(above_home_bar(set, 15.75, 292.0), set);
        assert_eq!(
            above_home_bar([10.0, 8.0, 10.0, 8.0], 15.75, 292.0)[3],
            16.0
        );
        // A phone with a home button has no strip.
        assert_eq!(above_home_bar(set, 0.0, 292.0), set);
        assert_eq!(above_home_bar([0.0; 4], f32::NAN, 292.0), [0.0; 4]);
        assert_eq!(above_home_bar([0.0; 4], 900.0, 292.0)[3], 73.0, "a quarter");
    }

    #[test]
    fn the_hud_is_raised_from_the_bottom_by_a_share_of_the_screen() {
        // 10% of a 292 pixel view: 29.2 up, the other margins as they were.
        let zone = [10.0, 8.0, 10.0, 16.0];
        let up = raise_hud(zone, 0.1, 292.0);
        assert_eq!(up[..3], zone[..3]);
        assert!((up[3] - 45.2).abs() < 1e-4, "{up:?}");
        // No raise, or one that is not a number, leaves the margins alone.
        for raise in [0.0, -0.3, f32::NAN, f32::INFINITY] {
            assert_eq!(raise_hud(zone, raise, 292.0), zone, "{raise}");
        }
        assert_eq!(raise_hud(zone, 0.1, 0.0), zone);
        // More than the most is the most.
        let most = raise_hud([0.0; 4], 5.0, 200.0);
        assert!((most[3] - 200.0 * RAISE_MOST).abs() < 1e-4, "{most:?}");
    }

    #[test]
    fn a_hold_of_use_builds_on_the_side_of_its_first_block() {
        const UP: [i32; 3] = [0, 1, 0];
        const NORTH: [i32; 3] = [0, 0, -1];
        let mut hold = PlaceHold::default();
        assert!(hold.allows(UP) && hold.allows(NORTH), "none chosen yet");
        hold.used(UP);
        assert!(hold.allows(UP), "the next block of a pillar or a row");
        assert!(!hold.allows(NORTH), "not the new block's side");
        // The first side stays the hold's, whatever is used after it.
        hold.used(NORTH);
        assert!(hold.allows(UP) && !hold.allows(NORTH));
        // Lifting the finger ends it: the next press chooses again.
        hold.reset();
        assert!(hold.allows(NORTH));
        hold.used(NORTH);
        assert!(!hold.allows(UP));
    }

    #[test]
    fn a_finger_on_the_hotbar_slides_and_its_id_is_free_once_it_lifts() {
        let mut slide = HotbarSlide::default();
        assert_eq!(slide.touch(5, true, false, Some(2), 2), Some(2));
        assert!(slide.active());
        assert_eq!(slide.touch(5, false, false, None, 6), Some(6), "slid");
        assert_eq!(slide.touch(8, false, false, None, 0), None, "another");
        assert_eq!(slide.touch(5, false, true, None, 6), Some(6), "lifted");
        assert!(!slide.active());
        // iOS gives the lifted finger's id to the next one, which is on the Attack button.
        assert_eq!(slide.touch(5, true, false, None, 8), None);
        assert_eq!(slide.touch(5, false, false, None, 8), None, "no slot");
        assert_eq!(slide.touch(5, false, true, None, 8), None);
    }

    #[test]
    fn a_slide_whose_end_was_never_seen_does_not_take_the_next_finger() {
        let mut slide = HotbarSlide::default();
        assert_eq!(slide.touch(5, true, false, Some(0), 0), Some(0));
        // A screen opened under the finger: its lift went to the screen. A start is a new finger.
        assert_eq!(slide.touch(5, true, false, None, 8), None);
        assert_eq!(slide.touch(5, false, false, None, 8), None);
        assert!(!slide.active());
    }

    #[test]
    fn hotbar_touch_is_generous_and_slides() {
        let at = |x: f32, y: f32, sliding| hotbar_slot_at(427.0, 240.0, 1.0, [x, y], sliding);
        for i in 0..9 {
            assert_eq!(at(133.5 + i as f32 * 20.0, 230.0, false), Some(i));
        }
        assert_eq!(at(133.5, 210.0, false), Some(0), "a band above");
        assert_eq!(at(133.5, 200.0, false), None, "no higher");
        assert_eq!(at(133.5, 250.0, false), Some(0), "under it");
        assert_eq!(at(121.0, 230.0, false), Some(0), "left of the first");
        assert_eq!(at(306.0, 230.0, false), Some(8), "right of the last");
        assert_eq!(at(320.0, 230.0, false), None);
        assert_eq!(at(213.5, 100.0, true), Some(4), "the column decides");
        assert_eq!(at(0.0, 100.0, true), Some(0));
        assert_eq!(at(427.0, 100.0, true), Some(8));
    }

    #[test]
    fn a_bigger_hotbar_is_touched_where_it_is_drawn() {
        // Twice the size: 364 wide and 44 high, in the middle of 600 x 300.
        let at = |x: f32, y: f32| hotbar_slot_at(600.0, 300.0, 2.0, [x, y], false);
        assert_eq!(at(125.0, 280.0), Some(0));
        assert_eq!(at(300.0, 280.0), Some(4));
        assert_eq!(at(475.0, 280.0), Some(8));
        assert_eq!(at(300.0, 254.0), Some(4), "just above");
        assert_eq!(at(300.0, 240.0), None);
        assert_eq!(at(100.0, 280.0), None, "left of it");
    }

    fn room(surface: [f32; 2], gui: f32, obstacles: &[[f32; 4]]) -> HotbarRoom<'_> {
        HotbarRoom {
            surface,
            area: [0.0, 0.0, surface[0], surface[1]],
            gui,
            px_per_mm: 12.84,
            slot_mm: SLOT_MM,
            obstacles,
            inventory: None,
            inventory_own: 1.0,
            left_handed: false,
        }
    }
    const WIDE: [f32; 2] = [2000.0, 900.0];
    const SMALL: [f32; 2] = [1334.0, 750.0];

    #[test]
    fn the_hotbar_grows_to_a_thumbs_width_where_nothing_is_in_the_way() {
        // 12.84 pixels a millimetre: 6.6 mm is 84.7 pixels, so 5 pixels to a GUI pixel (100).
        let fit = fit_hotbar(&room(WIDE, 3.0, &[]));
        assert_eq!(fit.zoom, 5.0 / 3.0);
        assert_eq!(fit.inventory_x, None);
        assert!((fit.slot_mm - 100.0 / 12.84).abs() < 0.001, "as drawn");
        // Never smaller than it is, and never touched where the size is unknown.
        assert_eq!(fit_hotbar(&room(WIDE, 6.0, &[])).zoom, 1.0);
        let mut unknown = room(WIDE, 3.0, &[]);
        unknown.px_per_mm = 0.0;
        assert_eq!(fit_hotbar(&unknown).zoom, 1.0);
    }

    #[test]
    fn the_hotbar_is_the_size_that_is_asked_for() {
        let asked = |mm: f32| {
            let mut r = room(WIDE, 3.0, &[]);
            r.slot_mm = mm;
            fit_hotbar(&r)
        };
        // 12.84 pixels a millimetre and 3 pixels to a GUI pixel: a slot is 4.67 mm as it is.
        assert_eq!(asked(3.0), HotbarFit::default(), "no smaller than it is");
        assert_eq!(asked(4.6), HotbarFit::default());
        // A slot is never narrower than was asked for: the next whole size up.
        assert_eq!(asked(4.7).zoom, 4.0 / 3.0);
        assert_eq!(asked(5.0).zoom, 4.0 / 3.0);
        assert_eq!(asked(6.6).zoom, 5.0 / 3.0);
        // 62% of 2000 pixels is 1240: 6 pixels to a GUI pixel (1092), and no more.
        assert_eq!(asked(9.0).zoom, 2.0);
        assert_eq!(asked(10.0).zoom, 2.0);
        assert_eq!(asked(400.0).zoom, 2.0, "the slider's end is the most");
        assert_eq!(asked(f32::NAN).zoom, 5.0 / 3.0, "the usual size");
    }

    #[test]
    fn the_hotbar_stops_at_a_button_and_at_its_share_of_the_width() {
        // A button at the bottom, from 1400 on: 5 would reach 1455, 4 reaches 1364.
        let button = [[0.7, 800.0 / 900.0, 0.05, 0.1]];
        assert_eq!(fit_hotbar(&room(WIDE, 3.0, &button)).zoom, 4.0 / 3.0);
        // A button on the hotbar's own place leaves it as it is.
        let middle = [[0.49, 0.95, 0.02, 0.05]];
        assert_eq!(fit_hotbar(&room(WIDE, 3.0, &middle)).zoom, 1.0);
        // 62% of 1334 is 827 pixels: 4 (728), not 5 (910).
        assert_eq!(fit_hotbar(&room(SMALL, 3.0, &[])).zoom, 4.0 / 3.0);
    }

    #[test]
    fn the_factory_inventory_button_moves_to_the_hotbars_end() {
        // The factory's Inventory button on a 1334 x 750 screen: 56.25 pixels, at 0.73, 0.95.
        let size = [56.25 / 1334.0, 0.075];
        let at = |x: f32| Some([x - size[0] / 2.0, 0.9125, size[0], size[1]]);
        let mut r = room(SMALL, 3.0, &[]);
        r.inventory = at(0.73);
        let fit = fit_hotbar(&r);
        assert_eq!(fit.zoom, 4.0 / 3.0);
        // The hotbar ends at 667 + 364 = 1031; a gap of 11.25, then half the button.
        let x = fit.inventory_x.expect("it moves") * 1334.0;
        assert!((x - (1031.0 + 11.25 + 28.125)).abs() < 0.01, "{x}");
        // Left-handed, it goes to the other end.
        r.inventory = at(0.27);
        r.left_handed = true;
        let x = fit_hotbar(&r).inventory_x.expect("it moves") * 1334.0;
        assert!((x - (303.0 - 11.25 - 28.125)).abs() < 0.01, "{x}");
        // With no room beside the hotbar for it, the hotbar stays as it is.
        r.left_handed = false;
        r.inventory = at(0.73);
        let wall = [[1040.0 / 1334.0, 0.85, 0.2, 0.15]];
        r.obstacles = &wall;
        assert_eq!(fit_hotbar(&r), HotbarFit::default());
    }
}
