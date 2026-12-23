//! The `universal_anger` game rule (`ResetUniversalAngerTargetGoal`): a neutral mob hit by a
//! player is angry at every player, not at the one who hit it. With the rule on
//! `HurtByTargetGoal` leaves a player's hit alone, so a neutral mob without this goal is never
//! angered by one (issue 47: only the iron golem had it).
use super::{
    Mob, MobEvent, Species, Who, bee,
    goals::{Cx, Goal, goal_clone},
};
use horizon_core::{
    geometry::{Aabb, Vec3},
    random::RandomSource,
};

/// `MobEvent::UniversalAnger`: this mob, beside the one a player hit, forgets its target and is
/// angry at every player too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alert {
    pub mob: u32,
}
/// `ResetUniversalAngerTargetGoal`: with the rule on, a mob whose latest attacker is a player,
/// hit after the one it last handled, forgets its target and starts its anger timer over; its
/// "angry at" goal then picks any player.
#[derive(Clone, Debug, Default)]
pub struct ResetUniversalAnger {
    /// `alertOthersOfSameType`: the mobs of its type around it do the same.
    alert_others: bool,
    /// `lastHurtByPlayerTimestamp`.
    timestamp: i32,
}
impl ResetUniversalAnger {
    /// The zombified piglin's, the wolf's and the bee's: the ones around it are angry too.
    pub fn alerting_others() -> Self {
        Self {
            alert_others: true,
            ..Self::default()
        }
    }
}
impl Goal for ResetUniversalAnger {
    goal_clone!();
    fn name(&self) -> &'static str {
        "ResetUniversalAngerTargetGoal"
    }
    fn flags(&self) -> u8 {
        0
    }
    /// The rule and `wasHurtByPlayer`.
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.w.universal_anger
            && m.ai.last_hurt_by == Some(Who::Player)
            && m.ai.last_hurt_by_time > self.timestamp
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.timestamp = m.ai.last_hurt_by_time;
        m.set_ai_target(cx.w, None);
        refresh(m, cx.w.game_time);
        if !self.alert_others {
            return;
        }
        // getNearbyMobsOfSameType: the follow range around it, 10 blocks up and down.
        let range = m.attrs.follow_range;
        let area = Aabb::unit_cube(m.position).inflate(Vec3::new(range, 10.0, range));
        let (id, species) = (m.id, m.species());
        for other in cx.w.others_near(area) {
            if other.id != id && other.species == species && other.bounds.intersects(area) {
                cx.events
                    .push(MobEvent::UniversalAnger(Alert { mob: other.id }));
            }
        }
    }
}
/// `NeutralMob.forgetCurrentTargetAndRefreshUniversalAnger` but for the target, which the caller
/// drops (its change can be listened to): `stopBeingAngry`, then `startPersistentAngerTimer`.
pub fn refresh(m: &mut Mob, game_time: i64) {
    // setLastHurtByMob(null) also stamps the time.
    m.ai.forget_hurt_by(m.age as i32);
    if m.species() == Species::Bee {
        bee::refresh_anger(m, game_time);
        return;
    }
    m.extra.angry_at = None;
    // `TimeUtil.rangeOfSeconds(20, 39)`.
    m.extra.anger = 400 + m.random.next_int_bound(381).unwrap_or(0);
}

#[cfg(test)]
#[path = "universal_anger_tests.rs"]
mod tests;
