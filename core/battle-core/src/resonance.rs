//! A resonance is a distinct, successfully invoked team spell, not a move use.
//! Skill charges and trait durations subscribe to the same event. They do not
//! spend one another's effects. The existing pet counters survive snapshots.
use crate::{BattleEngine, BattleSkillSpec, BattleState, PetBattleState, SkillEffect};

use crate::season6::{leaders, I};

const SEEN: &str = "共鸣.事件.";
const STORED: &str = "共鸣.储存.";
pub(crate) fn persists(key: &str) -> bool {
    key.starts_with(SEEN) || key.starts_with(STORED)
}

/// Register a skill by passing this effect to the normal skill registry.
/// A compound handler can also declare the same capability via SkillEffect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resonance {
    ExtraHits(i32),
    FlatPower(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preview {
    pub charges: i32,
    pub bonus: Resonance,
}

fn key(name: &str) -> String {
    format!("{STORED}{name}")
}

pub fn charges(pet: &PetBattleState, skill: &BattleSkillSpec) -> i32 {
    pet.trait_buffs
        .get(&key(&skill.name))
        .copied()
        .unwrap_or(0)
        .max(0)
}

impl BattleEngine {
    /// Read-only inspection, including a benched pet. None means this isn't a
    /// resonance skill in the current ruleset. Zero means currently uncharged.
    pub fn resonance_preview(
        &self,
        pet: &PetBattleState,
        skill: &BattleSkillSpec,
    ) -> Option<Preview> {
        self.rules().season6.as_ref()?;
        let bonus = self
            .skill_effect_registry
            .resolve(&skill.name)?
            .resonance_bonus()?;
        Some(Preview {
            charges: charges(pet, skill),
            bonus,
        })
    }
}

impl SkillEffect for Resonance {
    fn resonance_bonus(&self) -> Option<Resonance> {
        Some(*self)
    }
    fn get_conditional_fixed_power_bonus(
        &self,
        s: &BattleState,
        i: usize,
        k: &BattleSkillSpec,
    ) -> i32 {
        match *self {
            Self::FlatPower(n) if charges(s.sides[i].current_pet(), k) > 0 => n,
            _ => 0,
        }
    }
    fn get_conditional_hit_count_delta(
        &self,
        s: &BattleState,
        i: usize,
        k: &BattleSkillSpec,
        _: i32,
    ) -> i32 {
        match *self {
            Self::ExtraHits(n) if charges(s.sides[i].current_pet(), k) > 0 => n,
            _ => 0,
        }
    }
}

/// One stable key per spell. Aliases, use limits and cooldowns live with its
/// definition. Adding a spell never reallocates an existing bit or slot.
#[derive(Clone, Copy)]
pub(crate) struct Magic {
    pub key: &'static str,
    pub aliases: &'static [&'static str],
    pub uses: fn(&crate::balance::BattleRules) -> i32,
    pub cooldown: fn(&crate::balance::BattleRules) -> i32,
    pub accepts: fn(&PetBattleState) -> bool,
    /// Return true only when resolution must pause for another decision.
    pub apply: fn(&mut BattleState, &BattleEngine, usize) -> bool,
}
use crate::engine::resonance_phase_resolver::{apply_heal, apply_willpower};
pub(crate) const MAGIC: &[Magic] = &[
    Magic {
        key: "willpower_enhance",
        aliases: &["willpowerEnhance", "愿力强化"],
        accepts: |pet| {
            pet.spec.bloodline_type.as_deref() == Some("type")
                && pet
                    .spec
                    .bloodline_element
                    .as_deref()
                    .is_some_and(|s| !s.is_empty())
        },
        apply: apply_willpower,
        uses: |r| r.param_i32(901, 2),
        cooldown: |r| r.param_i32(904, 3),
    },
    Magic {
        key: "evolution_power",
        aliases: &["evolutionPower", "进化之力"],
        accepts: |pet| {
            !pet.is_leader_transformed
                && (pet.spec.has_leader_form || pet.spec.has_branch_evolution)
        },
        apply: |s, e, i| e.apply_evolution_power(s, i),
        uses: |r| r.param_i32(902, 1),
        cooldown: |_| 0,
    },
    Magic {
        key: "photosynthesis_heal",
        aliases: &["photosynthesisHeal", "光合治愈"],
        accepts: |_| true,
        apply: apply_heal,
        uses: |r| r.param_i32(903, 1),
        cooldown: |_| 0,
    },
];

pub(crate) fn lookup<'a>(catalog: &'a [Magic], raw: &str) -> Option<&'a Magic> {
    catalog
        .iter()
        .find(|m| m.key == raw || m.aliases.contains(&raw))
}
pub(crate) fn magic(raw: &str) -> Option<&'static Magic> {
    lookup(MAGIC, raw)
}

/// Both sides observe the same normalized event. Direct evolution, replay and
/// turn resolution feed this one path. Never credit an unregistered string.
impl Magic {
    pub fn eligible(&self, pet: &PetBattleState) -> bool {
        !pet.fainted && (self.accepts)(pet)
    }
    pub fn invoke(&self, s: &mut BattleState, e: &BattleEngine, i: usize) -> bool {
        if e.rules().season6.is_some() && self.eligible(s.sides[i].current_pet()) {
            grant(s, e, self);
        }
        (self.apply)(s, e, i)
    }
}
fn grant(s: &mut BattleState, e: &BattleEngine, spell: &Magic) {
    let Some(cfg) = &e.rules().season6 else {
        return;
    };
    let seen = format!("{SEEN}{}", spell.key);
    for pet in s.sides.iter_mut().flat_map(|h| &mut h.pets) {
        if pet.fainted {
            continue;
        }
        if pet.trait_buffs.contains_key(&seen) {
            continue;
        }
        pet.trait_buffs.insert(seen.clone(), 1);
        leaders::on_resonance(pet, cfg);
        // Resolve permanent replacements and morphs as for move selection.
        let mut names: Vec<&str> = Vec::new();
        for k in pet.runtime_skills_refs() {
            if !names.contains(&k.name.as_str())
                && e.skill_effect_registry
                    .resolve(&k.name)
                    .and_then(|h| h.resonance_bonus())
                    .is_some()
            {
                names.push(&k.name);
            }
        }
        let keys: Vec<_> = names.into_iter().map(|n| key(n)).collect();
        for stored in keys {
            let amount = pet.trait_buffs.entry(stored).or_default();
            *amount = amount.saturating_add(cfg[I::Charge]);
        }
    }
}

/// Invoked only at the successful end of a release, never during prediction,
/// selection, a rejected action, or once per damage packet.
pub(crate) fn released(p: &mut PetBattleState, e: &BattleEngine, k: &BattleSkillSpec) {
    if e.resonance_preview(p, k).is_none_or(|v| v.charges <= 0) {
        return;
    }
    let name = key(&k.name);
    if let Some(n) = p.trait_buffs.get_mut(&name) {
        *n -= 1;
        if *n == 0 {
            p.trait_buffs.remove(&name);
        }
    }
}
