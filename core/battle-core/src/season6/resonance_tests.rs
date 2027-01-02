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
