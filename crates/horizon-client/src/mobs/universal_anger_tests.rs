//! The `universal_anger` game rule on every neutral mob, through their own registered goals.
use super::super::{MobTypes, MobWorld, tame, world::with_test_world};
use super::*;
use std::sync::Arc;

/// Every `NeutralMob`, and whether its goal alerts the others of its type.
const NEUTRAL: [(&str, bool); 6] = [
    ("minecraft:zombified_piglin", true),
    ("minecraft:wolf", true),
    ("minecraft:bee", true),
    ("minecraft:enderman", false),
    ("minecraft:polar_bear", false),
    ("minecraft:iron_golem", false),
];
const AT: Vec3 = Vec3::new(0.5, 64.0, 0.5);

fn neutral(types: &MobTypes, name: &str, id: u32, at: Vec3) -> Mob {
    Mob::new(id, Arc::new(types.types[name].clone()), at, 0.0)
}
/// Whether the anger still runs, and who it names.
fn anger(m: &Mob, w: &MobWorld) -> (bool, Option<Who>) {
    match bee::get(m) {
        Some(b) => (bee::angry(m, w), b.angry_at),
        None => (m.extra.anger > 0, m.extra.angry_at),
    }
}
/// The mob's own target goals and its anger for `ticks` ticks; whom they ask to be angry too.
fn run(m: &mut Mob, w: &MobWorld, ticks: usize) -> Vec<u32> {
    let mut goals = std::mem::take(&mut m.ai.targets);
    let mut events = Vec::new();
    let mut level = crate::health::TestLevel::new(0);
    for _ in 0..ticks {
        let mut cx = Cx {
            w,
            level: &mut level.level(),
            events: &mut events,
        };
        goals.tick(m, &mut cx);
        if m.species() == Species::Bee {
            bee::update_persistent_anger(m, w);
        } else {
            tame::update_persistent_anger(m, w);
        }
    }
    m.ai.targets = goals;
    events
        .iter()
        .filter_map(|e| match e {
            MobEvent::UniversalAnger(alert) => Some(alert.mob),
            _ => None,
        })
        .collect()
}

/// Issue 47: with the rule on, hitting any neutral mob makes it go for the player, as with the
/// rule off; one that nobody hit stays calm either way.
#[test]
fn a_hit_angers_every_neutral_mob_with_the_rule_on_and_off() {
    with_test_world(&[], |w, types| {
        for (name, _) in NEUTRAL {
            for (rule, hit) in [(true, true), (false, true), (true, false), (false, false)] {
                let mut w = w.clone();
                w.player = Some(crate::mobs::world::test_player(Vec3::new(2.5, 64.0, 0.5)));
                w.universal_anger = rule;
                let mut m = neutral(types, name, 1, AT);
                m.age = 50;
                if hit {
                    m.ai.last_hurt_by = Some(Who::Player);
                    m.ai.last_hurt_by_time = 50;
                }
                run(&mut m, &w, 200);
                let target = hit.then_some(Who::Player);
                assert_eq!(m.ai.target, target, "{name}: rule {rule}, hit {hit}");
            }
        }
    });
}

/// `forgetCurrentTargetAndRefreshUniversalAnger`: whoever it was after is forgotten, and the
/// anger runs 20 to 39 seconds at nobody in particular. Once for a hit.
#[test]
fn a_hit_mob_forgets_its_target_once_and_is_angry_at_no_one_in_particular() {
    with_test_world(&[], |w, types| {
        for (name, alerts) in NEUTRAL {
            for rule in [true, false] {
                let mut w = w.clone();
                w.universal_anger = rule;
                let mut m = neutral(types, name, 1, AT);
                m.age = 50;
                m.ai.target = Some(Who::Mob(2));
                m.extra.angry_at = Some(Who::Mob(2));
                m.ai.last_hurt_by = Some(Who::Player);
                m.ai.last_hurt_by_time = 10;
                let mut goal = if alerts {
                    ResetUniversalAnger::alerting_others()
                } else {
                    ResetUniversalAnger::default()
                };
                let mut events = Vec::new();
                let mut level = crate::health::TestLevel::new(0);
                let mut cx = Cx {
                    w: &w,
                    level: &mut level.level(),
                    events: &mut events,
                };
                assert_eq!(goal.can_use(&mut m, &mut cx), rule, "{name}");
                if !rule {
                    continue;
                }
                goal.start(&mut m, &mut cx);
                assert_eq!(m.ai.target, None, "{name}");
                assert_eq!(m.ai.last_hurt_by, None, "{name}");
                assert_eq!(anger(&m, &w), (true, None), "{name}");
                if m.species() != Species::Bee {
                    assert!((400..=780).contains(&m.extra.anger), "{name}");
                }
                assert!(!goal.can_use(&mut m, &mut cx), "{name}: not again");
                // Hurt again: a newer hit by the player.
                m.ai.last_hurt_by = Some(Who::Player);
                m.ai.last_hurt_by_time = 60;
                assert!(goal.can_use(&mut m, &mut cx), "{name}");
            }
        }
    });
}

/// `alertOthersOfSameType`: the zombified piglins, wolves and bees around the one that was hit
/// are angry too; not another species, not one out of reach; endermen, polar bears and golems
/// keep it to themselves.
#[test]
fn the_ones_around_it_are_angry_too() {
    with_test_world(&[], |plain, types| {
        for (name, alerts) in NEUTRAL {
            let seen = |id, name, at| {
                neutral(types, name, id, at).seen(None, &crate::items::Items::empty())
            };
            let others = [
                seen(2, name, Vec3::new(4.5, 64.0, 0.5)),
                seen(3, "minecraft:cow", Vec3::new(4.5, 64.0, 4.5)),
                seen(4, name, Vec3::new(200.5, 64.0, 0.5)),
                seen(5, name, Vec3::new(0.5, 90.0, 0.5)),
            ];
            let mut w = plain.clone();
            w.others = &others;
            w.others_grid = None;
            w.universal_anger = true;
            let mut m = neutral(types, name, 1, AT);
            m.age = 50;
            m.ai.last_hurt_by = Some(Who::Player);
            m.ai.last_hurt_by_time = 50;
            let expected: &[u32] = if alerts { &[2] } else { &[] };
            assert_eq!(run(&mut m, &w, 40), expected, "{name}");
            // What the game does to the one that was called.
            let mut other = neutral(types, name, 2, others[0].position);
            refresh(&mut other, w.game_time);
            assert_eq!(anger(&other, &w), (true, None), "{name}");
            w.player = Some(crate::mobs::world::test_player(Vec3::new(2.5, 64.0, 0.5)));
            run(&mut other, &w, 200);
            assert_eq!(other.ai.target, Some(Who::Player), "{name}");
        }
    });
}
