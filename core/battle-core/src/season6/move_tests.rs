//! Synthetic inputs exercise move dispatch and the boundaries between battle phases.
use super::{active, rows, rules, setup};
use crate::{
    engine::effect_context::{EffectContext, EngineContext},
    models::{status_effect::StatusType, team_mark::MarkType},
    season6::{moves, Season, F, I},
    BattleEngine, BattleSkillSpec, BattleState, SkillPhaseResolver,
};
use std::{collections::HashSet, sync::Arc};

fn configured(integers: &[(I, i32)], rates: &[(F, f64)]) -> BattleEngine {
    let (mut i, mut f) = rows();
    for &(key, n) in integers {
        i[key as usize].1 = n;
    }
    for &(key, n) in rates {
        f[key as usize].1 = n;
    }
    let cfg = Season::load(&i, &f).unwrap();
    BattleEngine::new(None, None, |_, _| 1.)
        .with_rules(Arc::new(rules().with_season6(cfg).unwrap()))
}

fn skill(name: &str) -> BattleSkillSpec {
    BattleSkillSpec {
        id: name.into(),
        name: name.into(),
        r#type: "normal".into(),
        category: "physical".into(),
        power: 37,
        energy_cost: 6,
        ..Default::default()
    }
}

fn status(e: &BattleEngine, s: &mut BattleState, name: &str) {
    let mut ctx = EngineContext::new_status(s, 0).with_rules(e.rules());
    let k = BattleSkillSpec {
        category: "status".into(),
        ..skill(name)
    };
    e.skill_effect_registry
        .resolve(name)
        .unwrap()
        .apply_status_effect(&mut ctx, 0, &k);
}

fn bonus(e: &BattleEngine, s: &BattleState, name: &str) -> i32 {
    e.skill_effect_registry
        .resolve(name)
        .unwrap()
        .get_conditional_fixed_power_bonus(s, 0, &skill(name))
}

#[test]
fn all_moves_register_once_and_detach_with_their_rules() {
    let distinct: HashSet<_> = moves::NAMES.iter().copied().collect();
    assert_eq!((moves::NAMES.len(), distinct.len()), (58, 58));
    let e = active();
    for &name in moves::NAMES {
        assert!(e.skill_effect_registry.resolve(name).is_some(), "{name}");
    }
    let e = e.with_rules(Arc::new(rules()));
    for &name in moves::NAMES {
        assert!(e.skill_effect_registry.resolve(name).is_none(), "{name}");
    }
}

#[test]
fn fixed_and_enemy_energy_costs_override_ordinary_adjustments_in_preview() {
    let e = configured(
        &[
            (I::Fixed, 4),
            (I::Wraith, 3),
            (I::Below, 5),
            (I::Unfinished, 23),
        ],
        &[],
    );
    let mut s = setup(&e, "");
    let p = s.sides[0].current_pet_mut();
    p.next_skill_cost_delta = Some(8);
    p.spec.skills[0] = skill("捕捉足");
    assert_eq!(
        SkillPhaseResolver::preview_effective_energy_cost(&s, &e, 0, 0),
        4
    );
    s.sides[0].current_pet_mut().spec.skills[0] = skill("怨灵");
    for (energy, cost, extra) in [(2, 0, 23), (3, 0, 23), (4, 1, 23), (5, 2, 0), (9, 6, 0)] {
        s.sides[1].current_pet_mut().energy = energy;
        assert_eq!(
            SkillPhaseResolver::preview_effective_energy_cost(&s, &e, 0, 0),
            cost
        );
        assert_eq!(bonus(&e, &s, "未竟之念"), extra);
    }
    assert_eq!(s.sides[0].current_pet().next_skill_cost_delta, Some(8));
}

#[test]
fn seeded_cost_and_power_previews_are_repeatable_and_obey_step() {
    let e = configured(
        &[
            (I::StarCostMin, 2),
            (I::StarCostMax, 6),
            (I::StarPowerMin, 17),
            (I::StarPowerMax, 43),
            (I::StarStep, 6),
        ],
        &[],
    );
    let mut s = setup(&e, "");
    let k = skill("占星术");
    s.sides[0].current_pet_mut().spec.skills[0] = k.clone();
    let read = |s: &BattleState| {
        (
            SkillPhaseResolver::preview_effective_energy_cost(s, &e, 0, 0),
            k.power + bonus(&e, s, &k.name),
        )
    };
    let (mut costs, mut powers) = (HashSet::new(), HashSet::new());
    for seed in 0..32 {
        s.rng_seed = seed;
        let (cost, power) = read(&s);
        assert_eq!(read(&s), (cost, power));
        assert!((2..=6).contains(&cost));
        assert!((17..=43).contains(&power));
        assert_eq!((power - 17) % 6, 0);
        costs.insert(cost);
        powers.insert(power);
    }
    assert!(costs.len() > 1 && powers.len() > 1);
}

#[test]
fn only_enemy_switch_changes_both_attack_bonus_and_freeze() {
    let e = configured(&[(I::Dragon, 19), (I::Snow, 2), (I::HeavySnow, 5)], &[]);
    for (side, extra, freeze) in [(0, 0, 2), (1, 19, 5)] {
        let mut s = setup(&e, "");
        s.switched_in_this_turn.insert(side);
        assert_eq!(bonus(&e, &s, "龙之传承"), extra);
        moves::after(&mut s, 0, &skill("雪迷"), 0, &e);
        assert_eq!(
            s.sides[1].current_pet().status_stacks(StatusType::Freeze),
            freeze
        );
    }
}

#[test]
fn prison_exempts_same_type_and_common_moves_then_expires() {
    let e = configured(&[(I::Prison, 2)], &[]);
    let mut s = setup(&e, "");
    moves::after(&mut s, 0, &skill("画地为牢"), 0, &e);
    let p = s.sides[1].current_pet_mut();
    let mut k = skill("synthetic");
    k.r#type = p.spec.types[0].clone();
    assert!(!moves::blocked(p, &k));
    k.r#type = "water".into();
    k.is_common = true;
    assert!(!moves::blocked(p, &k));
    k.is_common = false;
    for turn in 1..=2 {
        assert!(moves::blocked(p, &k));
        moves::end(p, turn);
    }
    assert!(!moves::blocked(p, &k));
}

#[test]
fn parasite_uses_pre_payment_energy_and_preserves_the_healing_source() {
    let e = configured(&[(I::Spread, 3)], &[(F::Leaf, 0.125)]);
    for (energy, stacks) in [(6, 6), (8, 0), (9, 0)] {
        let mut s = setup(&e, "");
        s.sides[0].current_pet_mut().energy = 8;
        s.sides[1].current_pet_mut().energy = energy;
        moves::start(&mut s, 0);
        s.sides[0].current_pet_mut().energy -= 6;
        moves::after(&mut s, 0, &skill("自体传播"), 6, &e);
        let q = s.sides[1].current_pet();
        assert_eq!(q.status_stacks(StatusType::Parasite), stacks);
        if stacks > 0 {
            let parasite = q
                .status_effects
                .iter()
                .find(|x| x.r#type == StatusType::Parasite)
                .unwrap();
            assert_eq!(
                parasite.parasited_by.as_deref(),
                Some(s.sides[0].current_pet().spec.id.as_str())
            );
        }
        let leaf = e.skill_effect_registry.resolve("捕获叶").unwrap();
        assert_eq!(
            leaf.get_conditional_power_percent_delta(&s, 0, &skill("捕获叶")),
            f64::from(stacks) * 0.125
        );
    }
}

#[test]
fn sugar_uses_actual_energy_gain_and_ignores_overflow() {
    let e = configured(&[(I::Sugar, 13)], &[]);
    let mut s = setup(&e, "");
    let p = s.sides[0].current_pet_mut();
    p.spec.skills[0] = skill("糖酵解");
    p.energy = p.energy_cap - 2;
    p.gain_energy(9);
    p.gain_energy(9);
    assert_eq!(bonus(&e, &s, "糖酵解"), 26);
}

#[test]
fn burn_enables_the_configured_extra_hits() {
    let e = configured(&[(I::Hot, 3), (I::Tornado, 4)], &[]);
    let mut s = setup(&e, "");
    let tornado = e.skill_effect_registry.resolve("火龙卷").unwrap();
    let hits = |s: &BattleState| tornado.get_conditional_hit_count_delta(s, 0, &skill("火龙卷"), 1);
    assert_eq!(hits(&s), 0);
    status(&e, &mut s, "热失控");
    assert_eq!(s.sides[1].current_pet().status_stacks(StatusType::Burn), 3);
    assert_eq!(hits(&s), 4);
}

#[test]
fn counter_selects_marks_instead_of_status_for_both_poison_paths() {
    let e = configured(
        &[
            (I::Mist, 2),
            (I::MistMark, 3),
            (I::Venom, 4),
            (I::VenomMark, 5),
        ],
        &[],
    );
    for (counter, poison, marks) in [(None, 6, 0), (Some(1), 6, 0), (Some(0), 0, 8)] {
        let mut s = setup(&e, "");
        s.phase_context.counter_success_side = counter;
        status(&e, &mut s, "花香瘴");
        moves::post_hit(&mut s, &e, 0, 1, &skill("绝情蛊"), 37, 1.);
        assert_eq!(
            s.sides[1].current_pet().status_stacks(StatusType::Poison),
            poison
        );
        assert_eq!(s.sides[1].stacks_of(MarkType::Poison), marks);
    }
}

#[test]
fn poison_divisors_apply_independently_after_reduction() {
    let e = configured(&[(I::PerPoison, 7), (I::PerMark, 19)], &[]);
    for (power, factor, poison, marks) in [
        (80, 0., 0, 0),
        (13, 0.5, 0, 0),
        (14, 0.5, 1, 0),
        (38, 0.5, 2, 1),
        (79, 0.5, 5, 2),
    ] {
        let mut s = setup(&e, "");
        moves::post_hit(&mut s, &e, 0, 1, &skill("万毒鸩羽"), power, factor);
        assert_eq!(
            s.sides[1].current_pet().status_stacks(StatusType::Poison),
            poison
        );
        assert_eq!(s.sides[1].stacks_of(MarkType::Poison), marks);
    }
}

#[test]
fn counter_adds_thorns_without_changing_the_base_shield() {
    let e = configured(&[(I::Thorn, 3)], &[(F::Curl, 0.375)]);
    for (counter, marks) in [(None, 0), (Some(1), 0), (Some(0), 3)] {
        let mut s = setup(&e, "");
        s.phase_context.counter_success_side = counter;
        status(&e, &mut s, "蜷缩");
        assert_eq!(
            s.sides[0]
                .current_pet()
                .incoming_damage_multiplier_this_turn,
            Some(0.625)
        );
        assert_eq!(s.sides[1].stacks_of(MarkType::Thorn), marks);
    }
}

#[test]
fn grating_spends_whole_marks_and_allows_uncovered_debuffs() {
    let e = configured(&[(I::Grating, 3), (I::Cancel, 2)], &[]);
    let mut s = setup(&e, "");
    status(&e, &mut s, "感光");
    for (marks, has_debuff) in [(1, false), (0, true)] {
        EngineContext::new_status(&mut s, 1)
            .with_rules(e.rules())
            .apply_buff(0, "speed", -3);
        assert_eq!(s.sides[0].stacks_of(MarkType::Grating), marks);
        assert_eq!(s.sides[0].current_pet().debuff_layers() > 0, has_debuff);
    }
}

#[test]
fn glass_replaces_only_the_attacking_slot_until_refraction_is_used() {
    let e = active();
    let mut s = setup(&e, "");
    let original = s.sides[0].current_pet().spec.skills[0].clone();
    s.phase_context.counter_success_side = Some(1);
    s.phase_context.selected_skill_indices_this_turn[0] = Some(0);
    s.global_skill_pool.insert("透射".into(), skill("透射"));
    moves::after(&mut s, 1, &skill("玻璃珠"), 0, &e);
    moves::post_hit(&mut s, &e, 0, 1, &original, 37, 1.);
    let p = s.sides[0].current_pet();
    assert_eq!(p.action_skill_ref(0).unwrap().name, "透射");
    assert_eq!(p.spec.skills[0].name, original.name);
    moves::after(&mut s, 0, &skill("透射"), 0, &e);
    assert_eq!(
        s.sides[0].current_pet().action_skill_ref(0).unwrap().name,
        original.name
    );
}

#[test]
fn chop_scales_positive_power_in_both_move_channels_only() {
    let e = configured(&[(I::Chop, 3)], &[]);
    let mut s = setup(&e, "");
    let p = s.sides[0].current_pet_mut();
    p.persistent_power_bonuses.insert("下劈".into(), 7);
    p.skill_overrides
        .entry("下劈".into())
        .or_default()
        .power_delta = 4;
    assert_eq!(bonus(&e, &s, "下劈"), 22);
    s.sides[0]
        .current_pet_mut()
        .skill_overrides
        .get_mut("下劈")
        .unwrap()
        .power_delta = -4;
    assert_eq!(bonus(&e, &s, "下劈"), 14);
}
