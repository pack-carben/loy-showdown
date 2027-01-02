use super::*;
use crate::season6::{INTEGERS, RATES};
use crate::test_helpers::test_helpers::create_test_battle_state;

// Synthetic values selected for boundary tests. Nothing depends on a species
// catalogue, a particular season table, or a host's database.
fn setup(name: &'static str) -> (BattleEngine, BattleState, Extra, BattleSkillSpec) {
    let mut ints: Vec<_> = INTEGERS.iter().map(|&(key, min, _)| (key, min)).collect();
    let mut rates: Vec<_> = RATES.iter().map(|&(key, min, _)| (key, min)).collect();
    for (id, n) in [
        (I::Cap, 7),
        (I::Cheap, 2),
        (I::Repeat, 3),
        (I::Reference, 9),
        (I::Meal, 2),
        (I::MealTurns, 4),
        (I::MealIncrease, 7),
        (I::Wing, 11),
        (I::Kite, 8),
        (I::Fin, 4),
        (I::Threshold, 4),
        (I::Reward, 3),
        (I::Steps, 2),
        (I::Skate, 9),
        (I::Delay, 2),
        (I::Restore, 4),
        (I::Drain, 3),
        (I::DeathPoison, 3),
        (I::Burn, 4),
        (I::Photo, 2),
        (I::Spirit, 3),
        (I::Puff, 3),
        (I::Powder, 4),
        (I::Flash, 3),
        (I::Wool, 2),
        (I::Knit, 3),
        (I::KnitBonus, 4),
    ] {
        ints[id as usize].1 = n;
    }
    for (id, n) in [
        (F::Rescue, 0.75),
        (F::Guard, 0.25),
        (F::GuardCap, 0.5),
        (F::Poison, 0.25),
        (F::Keel, 0.125),
        (F::KeelMax, 0.75),
        (F::Isle, 0.25),
        (F::Purge, 0.5),
        (F::Pencil, 0.25),
        (F::WoolHp, 0.25),
    ] {
        rates[id as usize].1 = n;
    }
    let cfg = Season::load(&ints, &rates).unwrap();
    let rules = crate::balance::sample("synthetic", 2, "", 0., 0)
        .with_season6(cfg)
        .unwrap();
    let e = BattleEngine::new(None, None, |_, _| 1.).with_rules(Arc::new(rules));
    let t = Extra(name, e.rules().season6.clone().unwrap());
    let mut s = create_test_battle_state();
    s.sides[0].current_pet_mut().spec.trait_name = Some(name.into());
    e.bind_state_parameters(&mut s);
    let k = s.sides[0].current_pet().spec.skills[0].clone();
    (e, s, t, k)
}

fn key(stat: BuffType) -> BuffKey {
    BuffKey::Typed {
        buff_type: stat,
        source: None,
        halved: false,
        from_trait: false,
    }
}

#[test]
fn ambush_checks_payment_and_does_not_reinitialize_after_restore() {
    let (e, mut s, t, mut k) = setup("伏击");
    assert_eq!(t.energy_cap(), 7);
    let p = s.sides[0].current_pet_mut();
    assert_eq!((p.energy, p.energy_cap), (7, 7));
    p.energy_cap = 13;
    p.clear_trait_buffs(&|_| false, false);
    e.bind_state_parameters(&mut s);
    assert_eq!(s.sides[0].current_pet().energy_cap, 13);
    k.energy_cost = 8;
    after(&mut s, 0, &k, 2, &e);
    assert_eq!(repeat(&s, 0, &k), 3);
    k.is_common = true;
    assert_eq!(repeat(&s, 0, &k), 0);
    s.turn += 1;
    k.is_common = false;
    assert_eq!(repeat(&s, 0, &k), 0);
}

#[test]
fn flashes_once_per_entry_turn_without_replacement() {
    let (e, mut s, _, mut k) = setup("灵光一闪");
    k.r#type = "light".into();
    let p = s.sides[0].current_pet_mut();
    p.spec.skills[0].has_burst = true;
    p.spec.skills.push(BattleSkillSpec {
        name: "other".into(),
        has_burst: true,
        ..k.clone()
    });
    let b = flashes(&s, 0, &k);
    assert_eq!(b.len(), 2);
    assert_ne!(b[0].name, b[1].name);
    end(&mut s, 0);
    e.bind_state_parameters(&mut s);
    assert!(flashes(&s, 0, &k).is_empty());
    entry(&mut s, 0);
    assert_eq!(flashes(&s, 0, &k).len(), 2);
}

#[test]
fn rescue_uses_host_flag_and_strict_hp_threshold() {
    let (_, mut s, t, _) = setup("救生员");
    s.sides[0].current_pet_mut().current_hp = 74;
    assert!(!t.should_switch_in_at_turn_end(&s, 0, 1));
    assert!(!s.set_wild_water(0, 3, true));
    assert!(s.set_wild_water(0, 0, true));
    assert!(t.should_switch_in_at_turn_end(&s, 0, 1));
    s.sides[0].current_pet_mut().current_hp = 75;
    assert!(!t.should_switch_in_at_turn_end(&s, 0, 1));
}

#[test]
fn guard_counts_attacks_instead_of_hits_and_resets_by_type() {
    let (_, mut s, t, mut k) = setup("定向保护");
    let incoming = |s: &BattleState| {
        t.get_incoming_damage_modifier(s, 0, "normal", DamageSource::MainSkill, 1)
    };
    assert_eq!(incoming(&s), 1.);
    for expected in [0.75, 0.5, 0.5] {
        t.on_after_taking_damage_mut(&mut s, 1, 0, &k, 9, 1., 7);
        assert_eq!(incoming(&s), expected);
    }
    k.r#type = "fire".into();
    t.on_after_taking_damage_mut(&mut s, 1, 0, &k, 9, 1., 1);
    assert_eq!(incoming(&s), 1.);
    entry(&mut s, 0);
    assert_eq!(
        t.get_incoming_damage_modifier(&s, 0, "fire", DamageSource::MainSkill, 1),
        1.
    );
}

#[test]
fn power_uses_pre_payment_and_nonnegative_deficit() {
    let (_, mut s, t, k) = setup("拖龙骨");
    crate::season6::moves::start(&mut s, 0);
    s.sides[0].current_pet_mut().energy = 1;
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 0.75);
    let t = Extra("孤岛放逐", t.1);
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 0.);
    s.sides[1].current_pet_mut().energy = 6;
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 0.75);
}

#[test]
fn sting_only_purges_positives_and_preview_does_not_consume() {
    let (e, mut s, t, k) = setup("飞身刺");
    let mut c = EngineContext::new_status(&mut s, 0).with_rules(e.rules());
    c.apply_buff(0, "attack", 3);
    c.apply_buff(0, "speed", -2);
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 1.5);
    let mut c = EngineContext::new_status(&mut s, 0).with_rules(e.rules());
    t.on_before_skill_damage(&mut c, 0, 1, &k);
    assert_eq!(c.get_positive_buff_stacks(0), 0);
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 1.5);
    assert!(s.sides[0]
        .current_pet()
        .buffs
        .contains_key(&key(BuffType::Speed)));
    after(&mut s, 0, &k, 1, &e);
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 0.);
}

#[test]
fn defense_redirect_and_permanent_layers_respect_sign_and_child_ignores_only_combat_stats() {
    let (e, mut s, _, _) = setup("转守为攻");
    let mut c = EngineContext::new_status(&mut s, 1).with_rules(e.rules());
    c.apply_buff(1, "defense", 3);
    assert_eq!(
        s.sides[0].current_pet().buffs[&key(BuffType::Attack)].stacks,
        3
    );
    let p = s.sides[1].current_pet_mut();
    p.spec.trait_name = Some("狐夹芙尾".into());
    let mut c = EngineContext::new_status(&mut s, 1).with_rules(e.rules());
    c.apply_buff(1, "attack", 5);
    c.apply_buff(1, "attack", -3);
    c.apply_buff(1, "speed", 4);
    let p = s.sides[1].current_pet();
    assert!(p.buffs.is_empty());
    assert_eq!(p.permanent_buffs[&key(BuffType::Attack)].stacks, 5);
    assert_eq!(p.permanent_debuffs[&key(BuffType::Attack)].stacks, -3);
    let view = erase(p);
    assert!(view.permanent_debuffs.is_empty());
    assert_eq!(view.permanent_buffs.len(), 1);
    assert_eq!(view.permanent_buffs[&key(BuffType::Speed)].stacks, 4);
    assert_eq!(p.permanent_buffs.len(), 2);
}

#[test]
fn real_mark_and_burn_deltas_drive_stacks_on_the_right_owner() {
    let (_, mut s, _, _) = setup("菌丝领主");
    s.sides[1].current_pet_mut().spec.trait_name = Some("亡灵头纱".into());
    mark(&mut s, "菌丝领主", 2);
    mark(&mut s, "亡灵头纱", 3);
    mark(&mut s, "亡灵头纱", 0);
    assert_eq!(
        s.sides[0].current_pet().buffs[&key(BuffType::MagicAttack)].stacks,
        4
    );
    assert_eq!(
        s.sides[1].current_pet().buffs[&key(BuffType::MagicAttack)].stacks,
        9
    );
    s.sides[0].current_pet_mut().spec.trait_name = Some("血与火之诗".into());
    burn(&mut s, 0, 2);
    assert_eq!(
        s.sides[0].current_pet().buffs[&key(BuffType::Vampirism)].stacks,
        8
    );
}

#[test]
fn powder_and_puff_check_order_and_original_types() {
    let (e, mut s, _, mut k) = setup("花羽粉");
    s.sides[1].current_pet_mut().spec.trait_name = Some("膨化".into());
    s.skill_first_idx_this_turn = Some(0);
    after(&mut s, 0, &k, 1, &e);
    assert_eq!(s.sides[0].current_pet().status_stacks(StatusType::Burn), 0);
    k.r#type = "water".into();
    after(&mut s, 0, &k, 1, &e);
    let p = s.sides[0].current_pet();
    assert_eq!(p.status_stacks(StatusType::Burn), 3);
    assert_eq!(
        p.skill_overrides[&k.name].additional_status_on_hit,
        Some(("poison".into(), 8))
    );
}

#[test]
fn poison_heals_eligible_reserves_only_and_preserves_fraction_across_targets() {
    let (e, mut s, t, _) = setup("药毒同源");
    let mut bench = s.sides[0].current_pet().clone();
    bench.current_hp = 17;
    s.sides[0].pets.push(bench);
    poison(&mut s, 1, 8);
    assert_eq!(s.sides[0].pets[1].current_hp, 25);
    let p = s.sides[0].current_pet_mut();
    p.spec.trait_name = Some("饮鸩止渴".into());
    poison(&mut s, 1, 10);
    s.sides[0]
        .current_pet_mut()
        .clear_trait_buffs(&|_| false, false);
    s.sides[1].current_pet_mut().max_hp = 200;
    poison(&mut s, 1, 80);
    assert_eq!(s.sides[1].lives, 2);
    let t = Extra("饮鸩止渴", t.1);
    let pet = s.sides[0].current_pet().clone();
    let mut c = EngineContext::new_status(&mut s, 0).with_rules(e.rules());
    t.on_faint(&mut c, 0, &pet);
    assert_eq!(s.sides[0].stacks_of(MarkType::Poison), 3);
}

#[test]
fn meal_skips_chosen_and_common_skills_and_uses_both_host_parameters() {
    let (e, mut s, _, k) = setup("霸王餐");
    let p = s.sides[1].current_pet_mut();
    p.spec.skills.push(BattleSkillSpec {
        name: "other".into(),
        ..k.clone()
    });
    p.spec.skills.push(BattleSkillSpec {
        name: "common".into(),
        is_common: true,
        ..k.clone()
    });
    s.phase_context.selected_skill_indices_this_turn[1] = Some(0);
    after(&mut s, 0, &k, 3, &e);
    assert!(s.sides[1].current_pet().skill_overrides.is_empty());
    after(&mut s, 0, &k, 2, &e);
    let map = &s.sides[1].current_pet().skill_overrides;
    assert_eq!(map.len(), 1);
    assert_eq!(map["other"].duration, Some(4));
    assert_eq!(map["other"].timed_cost_delta, 7);
}

#[test]
fn wing_fin_and_kite_consume_only_current_turn_or_next_action() {
    let (e, mut s, _, k) = setup("段折翼");
    s.sides[1].current_pet_mut().spec.trait_name = Some("反折鳍".into());
    s.skill_first_idx_this_turn = Some(1);
    after(&mut s, 1, &k, 7, &e);
    after(&mut s, 0, &k, 3, &e);
    assert_eq!(speed(s.sides[0].current_pet()), 11);
    end(&mut s, 0);
    end(&mut s, 1);
    assert_eq!(s.sides[1].current_pet().next_skill_cost_delta, Some(-4));
    s.turn += 1;
    s.sides[1].current_pet_mut().next_skill_cost_delta = None;
    end(&mut s, 1);
    assert_eq!(s.sides[1].current_pet().next_skill_cost_delta, None);
    start(&mut s, 0, &k, &e);
    assert_eq!(speed(s.sides[0].current_pet()), 0);
    let replacement = s.sides[0].current_pet().clone();
    s.sides[0].pets.push(replacement);
    s.sides[0].current_pet_mut().spec.trait_name = Some("纸鸢乘风".into());
    leave(&mut s, 0, 0, 1);
    assert_eq!(speed(&s.sides[0].pets[1]), 8);
}

#[test]
fn delayed_energy_follows_side_and_cannot_be_claimed_twice() {
    let (e, mut s, _, k) = setup("致：未来");
    let mut reserve = s.sides[0].current_pet().clone();
    reserve.energy = 1;
    s.sides[0].pets.push(reserve);
    after(&mut s, 0, &k, 5, &e);
    assert_eq!(s.sides[1].current_pet().energy, 7);
    end(&mut s, 0);
    s.sides[0]
        .current_pet_mut()
        .clear_trait_buffs(&|_| false, false);
    s.sides[0].current_idx = 1;
    s.turn += 1;
    end(&mut s, 0);
    end(&mut s, 0);
    assert_eq!(s.sides[0].current_pet().energy, 5);
}

#[test]
fn distinct_same_type_moves_and_energy_crossings_are_cumulative() {
    let (e, mut s, _, mut k) = setup("交叉步法");
    let speed = s.sides[0].current_pet().spec.stats.speed;
    after(&mut s, 0, &k, 1, &e);
    after(&mut s, 0, &k, 1, &e);
    s.sides[0]
        .current_pet_mut()
        .clear_trait_buffs(&|_| false, false);
    assert_eq!(s.sides[0].current_pet().spec.stats.speed, speed);
    k.name = "other".into();
    after(&mut s, 0, &k, 1, &e);
    let p = s.sides[0].current_pet_mut();
    assert_eq!(p.spec.stats.speed, speed + 9);
    p.spec.trait_name = Some("甜味信息素".into());
    p.cumulative_energy_spent = 13;
    spent(&mut s, 0, 8);
    assert_eq!(s.sides[0].devotions.values().sum::<i32>(), 6);
}

#[test]
fn memory_egg_caps_and_reverses_before_the_normal_devolution_chain() {
    let (_, mut s, _, _) = setup("诞生时的记忆");
    let p = s.sides[1].current_pet_mut();
    p.spec.devolution_chain = Some(vec![
        DevolutionStage {
            name: Some("base".into()),
            ..Default::default()
        },
        DevolutionStage {
            name: Some("top".into()),
            ..Default::default()
        },
    ]);
    assert!(can_moe(&s, 1));
    assert!(moe(&mut s, 1, 4));
    assert_eq!(s.sides[1].current_pet().moe_stacks, 2);
    assert_eq!(s.sides[1].current_pet().spec.name, "精灵蛋");
    assert!(!can_moe(&s, 1));
    end(&mut s, 0);
    assert_eq!(s.sides[0].current_pet().spec.name, "精灵蛋");
    let p = s.sides[1].current_pet_mut();
    p.sync_moe_stacks_from_protocol(1);
    assert_eq!(p.spec.name, "base");
    p.sync_moe_stacks_from_protocol(0);
    assert_eq!(p.spec.name, "top");
    s.sides[0]
        .current_pet_mut()
        .keep_only_positive_buffs_and_clear_statuses();
    assert_ne!(s.sides[0].current_pet().spec.name, "精灵蛋");
}

#[test]
fn yarn_forms_round_trip_with_distinct_rewards_and_host_panels() {
    let (_, mut s, _, _) = setup("团毛球");
    let p = s.sides[0].current_pet_mut();
    p.current_hp = 10;
    p.spec.name = "before".into();
    p.spec.stats.speed = 19;
    p.spec.evolution_form = Some(EvolutionForm {
        name: "after".into(),
        trait_name: Some("理毛线".into()),
        types: vec!["light".into()],
        stats: DevolutionStage {
            speed: 27,
            ..Default::default()
        },
    });
    assert!(moe(&mut s, 0, 1));
    assert_eq!(s.sides[0].current_pet().moe_stacks, 1);
    assert!(moe(&mut s, 0, 1));
    let p = s.sides[0].current_pet();
    assert_eq!(p.spec.stats.speed, 27);
    assert_eq!(p.spec.name, "after");
    assert_eq!((p.moe_stacks, p.current_hp), (0, 35));
    assert!(moe(&mut s, 0, 3));
    let p = s.sides[0].current_pet();
    assert_eq!(p.spec.stats.speed, 19);
    assert_eq!(p.spec.name, "before");
    assert_eq!(p.permanent_buffs[&key(BuffType::Attack)].stacks, 4);
}

#[test]
fn bounce_requires_damage_and_survival() {
    let (_, mut s, t, k) = setup("弹溜溜");
    s.sides[0].current_pet_mut().moe_stacks = 1;
    t.on_after_taking_damage_mut(&mut s, 1, 0, &k, 0, 1., 1);
    assert!(!s.sides[0].current_pet().pending_switch_out);
    t.on_after_taking_damage_mut(&mut s, 1, 0, &k, 3, 1., 1);
    let p = s.sides[0].current_pet();
    assert_eq!(p.moe_stacks, 0);
    assert!(p.pending_switch_out);
}

#[test]
fn pencil_and_eraser_use_deterministic_damage_types() {
    let (_, mut s, t, mut k) = setup("魔法彩铅");
    let preview = damage_type(&s, 0, 1, &k).unwrap();
    assert!(damage_core::ElementType::from_name(&preview).is_some());
    assert_eq!(damage_type(&s, 0, 1, &k).unwrap(), preview);
    assert_eq!(t.get_power_percent_delta(&s, 0, &k), 0.25);
    k.r#type = "water".into();
    assert!(damage_type(&s, 0, 1, &k).is_none());
    s.sides[1].current_pet_mut().spec.trait_name = Some("修正擦除".into());
    assert_eq!(damage_type(&s, 0, 1, &k).as_deref(), Some("normal"));
}
