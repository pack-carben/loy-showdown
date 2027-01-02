//! S6 passive traits. Persistent counters share the existing pet snapshot
//! format, including while benched, and do not require a new wire field.
use super::{Season, F, I};
use crate::{
    abilities::{ability_hooks::DamageSource, r#trait::Trait},
    engine::{
        effect_context::{EffectContext, EngineContext},
        pseudo_random::pick_index,
    },
    models::{
        battle_pet_spec::{DevolutionStage, EvolutionForm},
        buff::{BuffEntry, BuffKey, BuffPolarity, BuffType},
        status_effect::StatusType,
        team_mark::MarkType,
    },
    BattleEngine, BattleSkillSpec, BattleState, PetBattleState,
};
use std::sync::Arc;

pub(crate) const NAMES: &[&str] = &[
    "救生员",
    "定向保护",
    "拖龙骨",
    "孤岛放逐",
    "飞身刺",
    "菌丝领主",
    "亡灵头纱",
    "花羽粉",
    "药毒同源",
    "血与火之诗",
    "转守为攻",
    "狐夹芙尾",
    "霸王餐",
    "灵光一闪",
    "伏击",
    "段折翼",
    "反折鳍",
    "饮鸩止渴",
    "诞生时的记忆",
    "魔法彩铅",
    "修正擦除",
    "童心",
    "弹溜溜",
    "致：未来",
    "纸鸢乘风",
    "膨化",
    "交叉步法",
    "团毛球",
    "理毛线",
    "甜味信息素",
];
pub(crate) struct Extra(pub &'static str, pub Arc<Season>);

const BOUND: &str = "S6.特性已初始化";
const WATER: &str = "救生员.野外水系";
const POISON_LOW: &str = "饮鸩止渴.余量低位";
const POISON_HIGH: &str = "饮鸩止渴.余量高位";
const EGG: &str = "诞生时的记忆.原形.";
const STEPS: &str = "交叉步法.招式.";
const RETURNS: &str = "致：未来.到期.";
const FLASH: &str = "灵光一闪.首回合";
const REFLECT: &str = "诞生时的记忆.同步";
const GUARD: &str = "定向保护.受击.";
const SPEED: &str = "S6.下次提速";
const COST: &str = "S6.实付费用";
const TURN: &str = "S6.费用回合";
const STING: &str = "飞身刺.移除层数";

pub(crate) fn persists(key: &str) -> bool {
    matches!(key, BOUND | WATER | POISON_LOW | POISON_HIGH)
        || [STEPS, RETURNS, EGG]
            .iter()
            .any(|prefix| key.starts_with(*prefix))
}

fn active(p: &PetBattleState, name: &str) -> bool {
    p.spec.trait_name.as_deref() == Some(name) || p.stolen_trait_names.iter().any(|x| x == name)
}

pub(crate) fn has(s: &BattleState, i: usize, name: &str) -> bool {
    s.rules_for_side(i).season6.is_some() && active(s.sides[i].current_pet(), name)
}

impl BattleState {
    /// Set the host's wild-water eligibility for a specific pet. This flag is
    /// independent of the pet's battle types and follows the pet when benched.
    pub fn set_wild_water(&mut self, side: usize, pet: usize, enabled: bool) -> bool {
        let Some(p) = self.sides.get_mut(side).and_then(|s| s.pets.get_mut(pet)) else {
            return false;
        };
        if enabled {
            p.trait_buffs.insert(WATER.into(), 1);
        } else {
            p.trait_buffs.remove(WATER);
        }
        true
    }
}

pub(crate) fn init(p: &mut PetBattleState) {
    if p.trait_buffs.contains_key(BOUND) {
        return;
    }
    let Some(cfg) = p.parameter_rules().season6.clone() else {
        return;
    };
    match p.spec.trait_name.as_deref() {
        Some("伏击") => {
            p.energy_cap = cfg[I::Cap];
            p.energy = p.energy.min(p.energy_cap);
        }
        Some("灵光一闪") => {
            p.trait_buffs.insert(FLASH.into(), 1);
        }
        _ => return,
    }
    p.trait_buffs.insert(BOUND.into(), 1);
}

pub(crate) fn entry(s: &mut BattleState, i: usize) {
    let p = s.sides[i].current_pet_mut();
    p.trait_buffs.retain(|key, _| !key.starts_with(GUARD));
    if active(p, "灵光一闪") {
        p.trait_buffs.insert(FLASH.into(), 1);
    }
}

pub(crate) fn leave(s: &mut BattleState, i: usize, old: usize, new: usize) {
    let p = &mut s.sides[i].pets[old];
    for key in [SPEED, COST, TURN, REFLECT, FLASH, STING] {
        p.trait_buffs.remove(key);
    }
    if active(p, "纸鸢乘风") {
        let Some(cfg) = p.parameter_rules().season6.clone() else {
            return;
        };
        s.sides[i].pets[new]
            .trait_buffs
            .insert(SPEED.into(), cfg[I::Kite]);
    }
}

pub(crate) fn speed(p: &PetBattleState) -> i32 {
    if p.parameter_rules().season6.is_none() {
        return 0;
    }
    p.trait_buffs.get(SPEED).copied().unwrap_or_default()
}

fn paid(s: &BattleState, i: usize) -> Option<i32> {
    let counters = &s.sides[i].current_pet().trait_buffs;
    counters
        .get(COST)
        .copied()
        .filter(|_| counters.get(TURN) == Some(&s.turn))
}

pub(crate) fn repeat(s: &BattleState, i: usize, k: &BattleSkillSpec) -> i32 {
    let Some(cfg) = &s.rules_for_side(i).season6 else {
        return 0;
    };
    if !k.is_common && has(s, i, "伏击") && paid(s, i) == Some(cfg[I::Cheap]) {
        cfg[I::Repeat]
    } else {
        0
    }
}

pub(crate) fn mark(s: &mut BattleState, name: &str, n: i32) {
    if n <= 0 {
        return;
    }
    let stat = match name {
        "菌丝领主" => I::Photo,
        "亡灵头纱" => I::Spirit,
        _ => return,
    };
    for i in 0..s.sides.len() {
        if !has(s, i, name) || s.sides[i].current_pet().fainted {
            continue;
        }
        let Some(rules) = s.sides[i].current_pet().parameter_source.clone() else {
            continue;
        };
        let Some(cfg) = &rules.season6 else { continue };
        EngineContext::new_status(s, i)
            .with_rules(&rules)
            .apply_buff(i, "magicAttack", n.saturating_mul(cfg[stat]));
    }
}

pub(crate) fn burn(s: &mut BattleState, i: usize, lost: i32) {
    if lost <= 0 || !has(s, i, "血与火之诗") {
        return;
    }
    let Some(rules) = s.sides[i].current_pet().parameter_source.clone() else {
        return;
    };
    let Some(cfg) = &rules.season6 else { return };
    EngineContext::new_status(s, i)
        .with_rules(&rules)
        .apply_buff(i, "vampirism", lost.saturating_mul(cfg[I::Burn]));
}

// The denominator changes with the opposing pet. Keep the exact floating
// remainder across switches and snapshots in the existing integer map.
fn poison_thresholds(p: &mut PetBattleState, fraction: f64, threshold: f64) -> i32 {
    let word = |key: &str| p.trait_buffs.get(key).copied().unwrap_or_default() as u32 as u64;
    let mut total = f64::from_bits(word(POISON_HIGH) << 32 | word(POISON_LOW));
    total += fraction;
    let count = (total / threshold + f64::EPSILON * 8.).floor() as i32;
    let bits = (total - f64::from(count) * threshold).max(0.).to_bits();
    p.trait_buffs.insert(POISON_LOW.into(), bits as i32);
    p.trait_buffs
        .insert(POISON_HIGH.into(), (bits >> 32) as i32);
    count
}

pub(crate) fn poison(s: &mut BattleState, i: usize, amount: i32) {
    let j = s.opponent_index(i);
    if amount <= 0 || s.sides[j].current_pet().fainted {
        return;
    }
    let Some(rules) = s.sides[j].current_pet().parameter_source.clone() else {
        return;
    };
    let Some(cfg) = &rules.season6 else { return };
    if has(s, j, "药毒同源") {
        let ids = s.sides[j].faint_switch_candidates();
        if !ids.is_empty() {
            let idx = ids[pick_index(s, 0x39a1, ids.len())];
            EngineContext::new_status(s, j)
                .with_rules(&rules)
                .heal_by_pet_idx(j, idx, amount);
        }
    }
    if has(s, j, "饮鸩止渴") {
        let fraction = f64::from(amount) / f64::from(s.sides[i].current_pet().max_hp.max(1));
        let n = poison_thresholds(s.sides[j].current_pet_mut(), fraction, cfg[F::Poison]);
        if n > 0 {
            s.sides[i].lives = s.sides[i]
                .lives
                .saturating_sub(n.saturating_mul(cfg[I::Loss]))
                .max(0);
            if s.sides[i].lives == 0 {
                s.winner = Some(j);
            }
        }
    }
}

pub(crate) fn redirect(s: &BattleState, i: usize, key: &str, delta: i32) -> Option<usize> {
    if key != "defense" || delta <= 0 {
        return None;
    }
    [i, s.opponent_index(i)]
        .into_iter()
        .find(|&j| has(s, j, "转守为攻") && !s.sides[j].current_pet().fainted)
}

pub(crate) fn permanent(p: &mut PetBattleState, key: &BuffKey, delta: i32) -> bool {
    if delta == 0 || p.parameter_rules().season6.is_none() || !active(p, "狐夹芙尾") {
        return false;
    }
    let (map, polarity) = if delta > 0 {
        (&mut p.permanent_buffs, BuffPolarity::Positive)
    } else {
        (&mut p.permanent_debuffs, BuffPolarity::Negative)
    };
    let entry = map.entry(key.clone()).or_insert(BuffEntry {
        stacks: 0,
        polarity,
        duration: None,
        parasite_source: None,
    });
    entry.stacks = entry.stacks.saturating_add(delta);
    true
}

pub(crate) fn spent(s: &mut BattleState, i: usize, cost: i32) {
    if cost <= 0 || !has(s, i, "甜味信息素") {
        return;
    }
    let Some(rules) = s.sides[i].current_pet().parameter_source.clone() else {
        return;
    };
    let Some(cfg) = &rules.season6 else { return };
    let total = s.sides[i].current_pet().cumulative_energy_spent;
    let count = total / cfg[I::Threshold] - (total - cost).max(0) / cfg[I::Threshold];
    if count > 0 {
        EngineContext::new_status(s, i)
            .with_rules(&rules)
            .grant_random_devotion(i, count.saturating_mul(cfg[I::Reward]));
    }
}

pub(crate) fn flashes(s: &BattleState, i: usize, k: &BattleSkillSpec) -> Vec<BattleSkillSpec> {
    let p = s.sides[i].current_pet();
    if !k.is_attack()
        || k.r#type != "light"
        || !p.trait_buffs.contains_key(FLASH)
        || !active(p, "灵光一闪")
    {
        return Vec::new();
    }
    let Some(cfg) = &p.parameter_rules().season6 else {
        return Vec::new();
    };
    let mut candidates = p
        .runtime_skills_refs()
        .into_iter()
        .filter(|b| b.has_burst)
        .collect::<Vec<_>>();
    let mut selected = Vec::new();
    for draw in 0..cfg[I::Flash] {
        if candidates.is_empty() {
            break;
        }
        let idx = pick_index(s, 0x39a2 + draw as u64, candidates.len());
        selected.push(candidates.swap_remove(idx).clone());
    }
    selected
}

pub(crate) fn start(s: &mut BattleState, i: usize, k: &BattleSkillSpec, e: &BattleEngine) {
    s.sides[i].current_pet_mut().trait_buffs.remove(SPEED);
    for b in flashes(s, i, k) {
        if let Some(effect) = e.skill_effect_registry.resolve(&b.name) {
            let mut c = EngineContext::new_status(s, i).with_rules(e.rules());
            effect.apply_burst_effect(&mut c, i, &b);
        }
    }
}

fn meal(s: &mut BattleState, j: usize, cfg: &Season) {
    let chosen = s.phase_context.selected_skill_indices_this_turn[j];
    let pet = s.sides[j].current_pet_mut();
    let names = pet
        .runtime_skills_refs()
        .into_iter()
        .enumerate()
        .filter(|(slot, k)| Some(*slot) != chosen && !k.is_common)
        .map(|(_, k)| k.name.clone())
        .collect::<Vec<_>>();
    for name in names {
        let o = pet.skill_overrides.entry(name).or_default();
        o.timed_cost_delta += cfg[I::MealIncrease];
        o.duration = Some(cfg[I::MealTurns]);
    }
}

fn step(p: &mut PetBattleState, k: &BattleSkillSpec, cfg: &Season) {
    if p.trait_buffs
        .insert(format!("{STEPS}{}", k.name), 1)
        .is_some()
    {
        return;
    }
    if p.trait_buffs
        .keys()
        .filter(|name| name.starts_with(STEPS))
        .count()
        >= cfg[I::Steps] as usize
    {
        p.spec.stats.speed = p.spec.stats.speed.saturating_add(cfg[I::Skate]);
        p.trait_buffs.retain(|name, _| !name.starts_with(STEPS));
    }
}

pub(crate) fn after(
    s: &mut BattleState,
    i: usize,
    k: &BattleSkillSpec,
    cost: i32,
    e: &BattleEngine,
) {
    let Some(cfg) = &e.rules().season6 else {
        return;
    };
    let j = s.opponent_index(i);
    let first = s.skill_first_idx_this_turn;
    let p = s.sides[i].current_pet_mut();
    let own = p.spec.types.contains(&k.r#type);
    p.trait_buffs.remove(SPEED);
    p.trait_buffs.remove(STING);
    // Both sides' actual payments are needed even when only one has 反折鳍.
    p.trait_buffs.insert(COST.into(), cost);
    p.trait_buffs.insert(TURN.into(), s.turn);
    if k.is_common {
        return;
    }
    if first == Some(j) && active(p, "段折翼") {
        p.trait_buffs.insert(SPEED.into(), cfg[I::Wing]);
    }
    if own && active(p, "交叉步法") {
        step(p, k, cfg);
    }
    if first == Some(i) && active(p, "花羽粉") {
        let n = p.trait_buffs.entry("additionalPoison".into()).or_default();
        *n = n.saturating_add(cfg[I::Powder]);
        let count = *n;
        EngineContext::new_status(s, i)
            .with_rules(e.rules())
            .set_additional_status_on_hit_for_attack_skills(i, "poison", count);
    }
    if cost <= cfg[I::Meal] && has(s, i, "霸王餐") {
        meal(s, j, cfg);
    }
    if !own && has(s, j, "膨化") {
        EngineContext::new_status(s, j)
            .with_rules(e.rules())
            .add_status(i, StatusType::Burn, cfg[I::Puff]);
    }
    if own && has(s, i, "致：未来") {
        EngineContext::new_status(s, i)
            .with_rules(e.rules())
            .lose_energy(j, cfg[I::Drain]);
        let due = s.turn.saturating_add(cfg[I::Delay] - 1);
        *s.sides[i]
            .current_pet_mut()
            .trait_buffs
            .entry(format!("{RETURNS}{due}"))
            .or_default() += 1;
    }
}

// A return belongs to the side. Consume it even if its originator has
// switched or fainted, and pay the current occupant only once.
fn settle(s: &mut BattleState, i: usize) -> i32 {
    let mut count = 0i32;
    let turn = s.turn;
    for p in &mut s.sides[i].pets {
        p.trait_buffs.retain(|key, n| {
            let due = key
                .strip_prefix(RETURNS)
                .and_then(|t| t.parse::<i32>().ok())
                .is_some_and(|t| t <= turn);
            if due {
                count = count.saturating_add(*n);
            }
            !due
        });
    }
    count
}

pub(crate) fn end(s: &mut BattleState, i: usize) {
    let Some(rules) = s.sides[i].current_pet().parameter_source.clone() else {
        return;
    };
    let Some(cfg) = &rules.season6 else { return };
    if has(s, i, "反折鳍")
        && matches!((paid(s,i),paid(s,s.opponent_index(i))),(Some(a),Some(b)) if a>b)
    {
        s.sides[i].current_pet_mut().next_skill_cost_delta = Some(-cfg[I::Fin]);
    }
    let p = s.sides[i].current_pet_mut();
    p.trait_buffs.remove(FLASH);
    if p.trait_buffs.remove(REFLECT).is_some() && !p.fainted {
        EngineContext::new_status(s, i)
            .with_rules(&rules)
            .add_moe_stacks(i, cfg[I::Memory]);
    }
    let n = settle(s, i);
    if n > 0 && !s.sides[i].current_pet().fainted {
        EngineContext::new_status(s, i)
            .with_rules(&rules)
            .gain_energy(i, n.saturating_mul(cfg[I::Restore]));
    }
}

fn egg_key(p: &PetBattleState) -> Option<&str> {
    p.trait_buffs
        .keys()
        .find(|key| key.starts_with(EGG))
        .map(String::as_str)
}

pub(crate) fn restore_egg(p: &mut PetBattleState, target: i32) {
    if target >= p.moe_stacks || p.parameter_rules().season6.is_none() {
        return;
    }
    if let Some(key) = egg_key(p).map(str::to_owned) {
        p.trait_buffs.remove(&key);
        p.spec.name = key[EGG.len()..].to_owned();
        // Consume the extra egg step before the ordinary chain is walked.
        p.moe_stacks -= 1;
    }
}

// The host supplies the other form. Keep the prior panel as the next
// evolution target so either direction can be taken repeatedly.
fn change_yarn(p: &mut PetBattleState, yarn: bool) -> bool {
    let Some(next) = p.spec.evolution_form.as_ref() else {
        return false;
    };
    let expected = if yarn { "团毛球" } else { "理毛线" };
    if next.trait_name.as_deref() != Some(expected) {
        return false;
    }
    let old = &p.spec.stats;
    let prior = EvolutionForm {
        name: p.spec.name.clone(),
        trait_name: p.spec.trait_name.clone(),
        types: p.spec.types.clone(),
        stats: DevolutionStage {
            hp: old.hp,
            attack: old.attack,
            magic_attack: old.magic_attack,
            defense: old.defense,
            magic_defense: old.magic_defense,
            speed: old.speed,
            ..Default::default()
        },
    };
    p.is_evolution_transformed = false;
    if !p.transform_to_evolution_form() {
        return false;
    }
    p.spec.base_stats = p.spec.stats;
    p.spec.evolution_form = Some(prior);
    p.moe_stacks = 0;
    true
}

pub(crate) fn can_moe(s: &BattleState, i: usize) -> bool {
    let p = s.sides[i].current_pet();
    egg_key(p).is_none()
        && (p.moe_cap() > 0
            || has(s, i, "团毛球")
            || has(s, i, "理毛线")
            || has(s, i, "诞生时的记忆")
            || has(s, s.opponent_index(i), "诞生时的记忆"))
}

pub(crate) fn moe(s: &mut BattleState, i: usize, n: i32) -> bool {
    if n <= 0 {
        return false;
    }
    let j = s.opponent_index(i);
    let remember = has(s, j, "诞生时的记忆");
    let Some(rules) = s.sides[i].current_pet().parameter_source.clone() else {
        return false;
    };
    let Some(cfg) = &rules.season6 else {
        return false;
    };
    let p = s.sides[i].current_pet_mut();
    if egg_key(p).is_some() {
        return true;
    }
    let yarn = active(p, "理毛线");
    if yarn || active(p, "团毛球") {
        p.moe_stacks = p.moe_stacks.saturating_add(n);
        let threshold = if yarn { cfg[I::Knit] } else { cfg[I::Wool] };
        if p.moe_stacks >= threshold && change_yarn(p, yarn) {
            if yarn {
                EngineContext::new_status(s, i)
                    .with_rules(&rules)
                    .add_permanent_stat(i, BuffType::Attack, cfg[I::KnitBonus]);
            } else {
                let heal = (f64::from(p.max_hp) * cfg[F::WoolHp]).round() as i32;
                EngineContext::new_status(s, i)
                    .with_rules(&rules)
                    .heal(i, heal);
            }
        }
    } else if remember || active(p, "诞生时的记忆") {
        let actual = n.min(p.moe_cap()).max(0);
        if actual > 0 {
            p.moe_stacks += actual;
            p.apply_devolution_by(actual);
        }
        if n > actual {
            p.trait_buffs.insert(format!("{EGG}{}", p.spec.name), 1);
            p.spec.name = "精灵蛋".to_string();
            p.moe_stacks += 1;
        }
    } else {
        return false;
    }
    if remember {
        s.sides[j]
            .current_pet_mut()
            .trait_buffs
            .insert(REFLECT.into(), 1);
    }
    true
}

pub(crate) fn erase(p: &PetBattleState) -> PetBattleState {
    let mut out = p.clone();
    for b in [
        &mut out.buffs,
        &mut out.permanent_buffs,
        &mut out.permanent_debuffs,
    ] {
        b.retain(|key, _| {
            !matches!(
                key,
                BuffKey::Typed {
                    buff_type: BuffType::Attack
                        | BuffType::MagicAttack
                        | BuffType::Defense
                        | BuffType::MagicDefense,
                    ..
                }
            )
        });
    }
    out
}

pub(crate) fn damage_type(
    s: &BattleState,
    a: usize,
    d: usize,
    k: &BattleSkillSpec,
) -> Option<String> {
    if has(s, d, "修正擦除") {
        return Some("normal".into());
    }
    if k.r#type == "normal" && has(s, a, "魔法彩铅") {
        let types = damage_core::ElementType::all();
        return Some(types[pick_index(s, 0x39aa, types.len())].name().into());
    }
    None
}

fn sting(p: &PetBattleState) -> i32 {
    p.trait_buffs.get(STING).copied().unwrap_or_else(|| {
        p.buffs
            .values()
            .filter(|e| e.polarity == BuffPolarity::Positive)
            .map(|e| e.stacks)
            .sum()
    })
}

impl Trait for Extra {
    fn energy_cap(&self) -> i32 {
        // The registry also queries this value without a live pet (e.g.
        // when calculating how much energy a reserve can receive).
        struct Ordinary;
        impl Trait for Ordinary {}
        if self.0 == "伏击" {
            self.1[I::Cap]
        } else {
            Ordinary.energy_cap()
        }
    }

    fn on_before_skill_damage(
        &self,
        c: &mut dyn EffectContext,
        i: usize,
        _: usize,
        _: &BattleSkillSpec,
    ) {
        if self.0 != "飞身刺" {
            return;
        }
        let n = c.get_positive_buff_stacks(i);
        c.remove_trait_buff(i, STING);
        if n > 0 {
            c.remove_positive_buffs(i, n);
            c.add_trait_buff(i, STING, n);
        }
    }

    fn get_power_percent_delta(&self, s: &BattleState, i: usize, k: &BattleSkillSpec) -> f64 {
        let p = s.sides[i].current_pet();
        match self.0 {
            "拖龙骨" => {
                (self.1[F::Keel] * f64::from(super::moves::energy(p))).min(self.1[F::KeelMax])
            }
            "孤岛放逐" => {
                self.1[F::Isle]
                    * f64::from(
                        (self.1[I::Reference] - s.sides[s.opponent_index(i)].current_pet().energy)
                            .max(0),
                    )
            }
            "飞身刺" => f64::from(sting(p)) * self.1[F::Purge],
            "魔法彩铅" if k.r#type == "normal" => self.1[F::Pencil],
            _ => 0.,
        }
    }

    fn get_incoming_damage_modifier(
        &self,
        s: &BattleState,
        i: usize,
        ty: &str,
        source: DamageSource,
        _: i32,
    ) -> f64 {
        if self.0 != "定向保护" || !matches!(source, DamageSource::MainSkill) {
            return 1.;
        }
        let hits = s.sides[i]
            .current_pet()
            .trait_buffs
            .get(&format!("{GUARD}{ty}"))
            .copied()
            .unwrap_or_default();
        1. - (f64::from(hits) * self.1[F::Guard]).min(self.1[F::GuardCap])
    }

    fn on_after_taking_damage_mut(
        &self,
        s: &mut BattleState,
        a: usize,
        i: usize,
        k: &BattleSkillSpec,
        d: i32,
        _: f64,
        _: i32,
    ) {
        if d <= 0 {
            return;
        }
        if self.0 == "弹溜溜" {
            let p = s.sides[i].current_pet_mut();
            if p.moe_stacks > 0 && !p.fainted && p.current_hp > 0 {
                p.sync_moe_stacks_from_protocol(0);
                p.pending_switch_out = true;
            }
        }
        if self.0 == "定向保护" {
            let ty = damage_type(s, a, i, k).unwrap_or_else(|| k.r#type.clone());
            let map = &mut s.sides[i].current_pet_mut().trait_buffs;
            let key = format!("{GUARD}{ty}");
            map.retain(|name, _| name == &key || !name.starts_with(GUARD));
            let n = map.entry(key).or_default();
            *n = n.saturating_add(1);
        }
    }

    fn on_faint(&self, ctx: &mut dyn EffectContext, i: usize, _: &PetBattleState) {
        if self.0 == "饮鸩止渴" {
            ctx.add_mark(i, MarkType::Poison, self.1[I::DeathPoison]);
        }
    }

    fn should_switch_in_at_turn_end(&self, s: &BattleState, i: usize, _: usize) -> bool {
        let p = s.sides[i].current_pet();
        self.0 == "救生员"
            && !p.fainted
            && p.trait_buffs.contains_key(WATER)
            && f64::from(p.current_hp) < self.1[F::Rescue] * f64::from(p.max_hp)
    }
}

#[cfg(test)]
#[path = "traits_tests.rs"]
mod tests;
