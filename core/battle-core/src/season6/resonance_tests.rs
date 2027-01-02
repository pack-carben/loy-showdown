use super::{active, setup};
use crate::resonance::{charges, magic, Magic, Resonance, MAGIC};
use crate::{
    BattleAction as A, BattleEngine, BattleSkillSpec, BattleState, ResonancePhaseResolver as Phase,
    SkillPhaseResolver,
};

fn skill(name: &str) -> BattleSkillSpec {
    BattleSkillSpec {
        name: name.into(),
        id: name.into(),
        r#type: "normal".into(),
        category: "physical".into(),
        power: 9,
        ..Default::default()
    }
}
fn state(e: &BattleEngine) -> BattleState {
    let mut s = setup(e, "共鸣拟态");
    for (i, h) in s.sides.iter_mut().enumerate() {
        let p = h.current_pet_mut();
        if i != 0 {
            p.spec.trait_name = Some("同调拟态".into());
        }
        p.spec.skills = vec![
            skill("高能脉冲"),
            skill("扫描"),
            skill("next-move"),
            skill("扫描"),
        ];
        p.skill_slot_order = vec![0, 1, 2, 3];
        let mut bench = p.clone();
        bench.instance_id += 101;
        h.pets.push(bench);
        h.resonance_uses_left = 5;
        h.resonance_cooldown = 0;
    }
    s
}

#[test]
fn keys_and_aliases_are_unambiguous() {
    let mut all = std::collections::HashSet::new();
    for def in MAGIC {
        for name in std::iter::once(def.key).chain(def.aliases.iter().copied()) {
            assert!(all.insert(name));
            assert_eq!(magic(name).unwrap().key, def.key);
        }
    }
    assert!(magic("unregistered").is_none());
}

#[test]
fn adding_a_spell_and_skill_needs_no_change_to_consumers() {
    let mut e = active();
    e.skill_effect_registry
        .register("next-move", Box::new(Resonance::FlatPower(13)));
    let mut s = state(&e);
    let mut defs = MAGIC.to_vec();
    defs.push(Magic {
        key: "test_next",
        aliases: &["testNext", "合成测试"],
        uses: |_| 7,
        cooldown: |_| 4,
        accepts: |_| true,
        apply: |s, _, i| {
            s.sides[i].current_pet_mut().energy = 3;
            false
        },
    });
    s.sides[0].team_spec.resonance_magic = Some("testNext".into());
    let both = [A::ResonanceOnly, A::ResonanceOnly];
    s.sides[1].team_spec.resonance_magic = Some("合成测试".into());
    Phase::resolve(&mut s, &e, &both);
    assert_eq!(s.sides[0].resonance_uses_left, 5);
    assert_eq!(charges(s.sides[0].current_pet(), &skill("扫描")), 0);
    Phase::phase_resonance_and_leader(&mut s, &e, &both, &defs);
    for h in &s.sides {
        assert_eq!(
            (
                h.resonance_uses_left,
                h.resonance_cooldown,
                h.current_pet().energy
            ),
            (4, 4, 3)
        );
        for p in [h.current_pet(), h.pets.last().unwrap()] {
            for name in ["扫描", "高能脉冲", "next-move"] {
                assert_eq!(e.resonance_preview(p, &skill(name)).unwrap().charges, 1);
            }
            assert_eq!(p.trait_buffs.get("共鸣拟态.剩余"), Some(&1));
        }
    }
    let next = skill("next-move");
    let effect = e.skill_effect_registry.resolve("next-move").unwrap();
    assert_eq!(effect.get_conditional_fixed_power_bonus(&s, 0, &next), 13);
    SkillPhaseResolver::resolve(
        &mut s,
        &e,
        &[
            A::UseSkill {
                skill_index: 2,
                use_resonance: false,
                skill_choice: None,
            },
            A::Wait,
        ],
    );
    assert_eq!(effect.get_conditional_fixed_power_bonus(&s, 0, &next), 0);
    assert_eq!(charges(s.sides[0].current_pet(), &skill("扫描")), 1);
    assert_eq!(charges(s.sides[1].current_pet(), &next), 1);
    assert_eq!(
        s.sides[0].current_pet().trait_buffs.get("共鸣拟态.剩余"),
        Some(&1)
    );
}

#[test]
fn one_charge_per_distinct_spell_survives_switch_snapshot_and_multihit() {
    let e = active();
    let mut s = state(&e);
    let actions = [A::Wait, A::ResonanceOnly];
    s.sides[1].team_spec.resonance_magic = Some("photosynthesisHeal".into());
    Phase::resolve(&mut s, &e, &actions);
    s.sides[0].current_pet_mut().spec.has_leader_form = true;
    e.activate_evolution_power(&mut s, 0);
    let pulse = skill("高能脉冲");
    let scan = skill("扫描");
    s.sides[0]
        .current_pet_mut()
        .clear_trait_buffs(&|_| false, false);
    let mut s: BattleState = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    e.bind_state_parameters(&mut s);
    let act = A::UseSkill {
        skill_index: 0,
        use_resonance: false,
        skill_choice: None,
    };
    for left in [2, 1] {
        let h = e.skill_effect_registry.resolve(&pulse.name).unwrap();
        for _ in 0..3 {
            assert_eq!(h.get_conditional_hit_count_delta(&s, 0, &pulse, 1), 1);
            assert_eq!(
                e.resonance_preview(s.sides[0].current_pet(), &pulse)
                    .unwrap()
                    .charges,
                left
            );
        }
        SkillPhaseResolver::resolve(&mut s, &e, &[act.clone(), A::Wait]);
        assert_eq!(charges(s.sides[0].current_pet(), &pulse), left - 1);
        assert_eq!(charges(s.sides[0].current_pet(), &scan), 2);
    }
    s.sides[1].team_spec.resonance_magic = Some("光合治愈".into());
    Phase::resolve(&mut s, &e, &actions);
    assert_eq!(charges(s.sides[0].current_pet(), &pulse), 0);
    assert_eq!(charges(s.sides[0].current_pet(), &scan), 2);
}

#[test]
fn cooldown_invalid_target_and_insufficient_uses_do_not_grant() {
    let e = active();
    for (raw, uses, cd) in [
        ("光合治愈", 1, 2),
        ("photosynthesis_heal", 0, 0),
        ("willpowerEnhance", 1, 0),
        ("进化之力", 1, 0),
    ] {
        let mut s = state(&e);
        let h = &mut s.sides[0];
        h.current_pet_mut().spec.bloodline_type = None;
        h.current_pet_mut().spec.has_leader_form = false;
        h.team_spec.resonance_magic = Some(raw.into());
        h.resonance_uses_left = uses;
        h.resonance_cooldown = cd;
        Phase::resolve(&mut s, &e, &[A::ResonanceOnly, A::Wait]);
        assert_eq!(s.sides[0].resonance_uses_left, uses);
        assert_eq!(charges(s.sides[1].current_pet(), &skill("扫描")), 0);
    }
}

#[test]
fn a_lethal_hit_spends_one_charge_but_a_stunned_user_keeps_it() {
    use crate::models::status_effect::StatusType;
    let e = active();
    let mut s = state(&e);
    s.sides[1].pets.truncate(1);
    s.sides[1].lives = 1;
    s.sides[1].current_pet_mut().spec.trait_name = None;
    s.sides[0].team_spec.resonance_magic = Some("光合治愈".into());
    Phase::resolve(&mut s, &e, &[A::ResonanceOnly, A::Wait]);
    s.sides[1].current_pet_mut().current_hp = 1;
    s.sides[0].current_pet_mut().spec.skills[0].power = 113;
    let actions = [
        A::UseSkill {
            skill_index: 0,
            use_resonance: false,
            skill_choice: None,
        },
        A::Wait,
    ];
    let mut stunned = s.clone();
    let k = skill("高能脉冲");
    stunned.sides[0]
        .current_pet_mut()
        .add_status(StatusType::Stun, 1);
    SkillPhaseResolver::resolve(&mut stunned, &e, &actions);
    assert_eq!(charges(stunned.sides[0].current_pet(), &k), 1);
    assert_eq!(stunned.sides[1].current_pet().current_hp, 1);
    SkillPhaseResolver::resolve(&mut s, &e, &actions);
    assert!(s.sides[1].current_pet().fainted);
    assert_eq!(charges(s.sides[0].current_pet(), &k), 0);
    assert_eq!(charges(s.sides[0].pets.last().unwrap(), &k), 1);
}

#[test]
fn repeated_aliases_including_both_evolution_paths_share_the_same_history() {
    let e = active();
    let mut s = state(&e);
    s.sides[0].current_pet_mut().spec.has_leader_form = true;
    s.sides[1].current_pet_mut().spec.has_leader_form = true;
    s.sides[1].team_spec.resonance_magic = Some("evolutionPower".into());
    Phase::resolve(&mut s, &e, &[A::Wait, A::ResonanceOnly]);
    assert!(s.sides[1].current_pet().is_leader_transformed);
    e.activate_evolution_power(&mut s, 0);
    assert!(s.sides[0].current_pet().is_leader_transformed);
    let k = skill("扫描");
    assert_eq!(charges(s.sides[0].current_pet(), &k), 1);
    assert_eq!(charges(s.sides[1].current_pet(), &k), 1);
    let h = &mut s.sides[0];
    h.current_pet_mut().spec.bloodline_type = Some("type".into());
    h.current_pet_mut().spec.bloodline_element = Some("water".into());
    h.team_spec.resonance_magic = Some("愿力强化".into());
    Phase::resolve(&mut s, &e, &[A::ResonanceOnly, A::Wait]);
    assert_eq!(charges(s.sides[1].current_pet(), &k), 2);
    assert_eq!(
        s.sides[0].current_pet().action_skill_ref(0).unwrap().name,
        "愿力冲击"
    );
    let original = skill("高能脉冲");
    let before = charges(s.sides[0].current_pet(), &original);
    assert_eq!(before, 2);
    SkillPhaseResolver::resolve(
        &mut s,
        &e,
        &[
            A::UseSkill {
                skill_index: 0,
                use_resonance: false,
                skill_choice: None,
            },
            A::Wait,
        ],
    );
    assert_eq!(charges(s.sides[0].current_pet(), &original), before);
    s.sides[0].resonance_cooldown = 0;
    s.sides[0].team_spec.resonance_magic = Some("willpower_enhance".into());
    Phase::resolve(&mut s, &e, &[A::ResonanceOnly, A::Wait]);
    assert_eq!(charges(s.sides[1].current_pet(), &k), 2);
}

#[test]
fn mimic_duration_tracks_active_turns_not_end_effect_repetitions() {
    for (name, times) in [("双向光速", 2), ("陨落", 0)] {
        let e = active();
        let mut s = state(&e);
        s.sides[1].current_pet_mut().spec.trait_name = Some(name.into());
        s.sides[0].team_spec.resonance_magic = Some("光合治愈".into());
        Phase::resolve(&mut s, &e, &[A::ResonanceOnly, A::Wait]);
        s.sides[1].current_pet_mut().spec.has_leader_form = true;
        e.activate_evolution_power(&mut s, 1);
        // Keep the modifier for the end of this synthetic turn.
        s.sides[1].current_pet_mut().spec.trait_name = Some(name.into());
        let key = "共鸣拟态.剩余";
        assert_eq!(s.sides[0].current_pet().trait_buffs.get(key), Some(&2));
        crate::TurnEndPhaseResolver::resolve(&mut s, &e);
        assert_eq!(s.turn_end_trigger_count, times, "{name}");
        assert_eq!(
            s.sides[0].current_pet().trait_buffs.get(key),
            Some(&1),
            "{name}"
        );
        assert_eq!(
            s.sides[0].pets.last().unwrap().trait_buffs.get(key),
            Some(&2)
        );
        assert_eq!(charges(s.sides[0].current_pet(), &skill("扫描")), 2);
    }
}
