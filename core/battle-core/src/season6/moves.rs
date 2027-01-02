//! S6 moves share the registry for preview and resolution.
//! Counters use the resolver's verdict, including protocol-confirmed counters.
use crate::engine::pseudo_random::pick_index;
use crate::{
    abilities::skill_effect::SkillEffect,
    engine::effect_context::{EffectContext, EngineContext},
    models::{buff::BuffType, status_effect::StatusType, team_mark::MarkType},
    BattleEngine, BattleSkillSpec, BattleState,
};

use super::{Season, F, I};
use std::sync::Arc;
pub(crate) struct Move(pub Arc<Season>);
pub(crate) const NAMES: &[&str] = &[
    "画地为牢",
    "蜷缩",
    "全力撞击",
    "摇晃",
    "能量轮",
    "灯笼果",
    "糖酵解",
    "自体传播",
    "捕获叶",
    "火龙卷",
    "热失控",
    "复燃",
    "跳水",
    "玻璃珠",
    "高能脉冲",
    "扫描",
    "感光",
    "追踪弹",
    "力场护盾",
    "投石",
    "土壤液化",
    "冰之雾",
    "雪迷",
    "龙之传承",
    "短休",
    "龙之突进",
    "感应起电",
    "坏死",
    "绝情蛊",
    "万毒鸩羽",
    "花香瘴",
    "破溃",
    "嗅迹",
    "结网",
    "捕捉足",
    "群飞",
    "合劲",
    "下劈",
    "玫瑰斩",
    "敬礼",
    "双盘鹰",
    "御风",
    "空气弹",
    "风寒",
    "梦回童年",
    "巴掌",
    "毛线团",
    "泡泡糖",
    "跃跃欲试",
    "墓地鬼火",
    "未竟之念",
    "魂飞魄散",
    "怨灵",
    "复利",
    "追债",
    "测不准原理",
    "挠场",
    "占星术",
];
const GLASS: &str = "玻璃珠.回合";
const ORIGINAL: &str = "玻璃珠.槽位";
pub(crate) fn handler(name: &str, cfg: &Arc<Season>) -> Box<dyn SkillEffect> {
    use crate::resonance::Resonance;
    match name {
        "高能脉冲" => Box::new(Resonance::ExtraHits(cfg[I::Pulse])),
        "扫描" => Box::new(Resonance::FlatPower(cfg[I::Scan])),
        _ => Box::new(Move(cfg.clone())),
    }
}
const COUNTERS: &str = "敬礼.累计";
const PRIOR_POISON: &str = "坏死.前任中毒";
const ACTED: &str = "行动.扣费前能量";
const WEB: &str = "结网.下次";
const FIELD: &str = "力场护盾.回合";
const PRISON: &str = "画地为牢.剩余";
const SUGAR: &str = "糖酵解.威力";

fn tally(p: &crate::PetBattleState, key: &str) -> i32 {
    p.trait_buffs.get(key).copied().unwrap_or(0)
}
pub(crate) fn persists(key: &str) -> bool {
    matches!(key, SUGAR | COUNTERS | ORIGINAL)
}
pub(crate) fn can_moe(s: &BattleState, i: usize) -> bool {
    s.sides[i].current_pet().moe_cap() > 0
}

pub(crate) fn start(s: &mut BattleState, i: usize) {
    let p = s.sides[i].current_pet_mut();
    p.trait_buffs.insert(ACTED.into(), p.energy);
}
pub(crate) fn energy(p: &crate::PetBattleState) -> i32 {
    p.trait_buffs.get(ACTED).copied().unwrap_or(p.energy)
}
pub(crate) fn counter(p: &mut crate::PetBattleState) {
    if p.spec.skills.iter().any(|k| k.name == "敬礼") {
        *p.trait_buffs.entry(COUNTERS.into()).or_default() += 1;
    }
}
pub(crate) fn on_switch(s: &mut BattleState, i: usize, from: usize, to: usize) {
    let old = s.sides[i].pets[from].status_stacks(StatusType::Poison);
    s.sides[i].pets[to]
        .trait_buffs
        .insert(PRIOR_POISON.into(), old);
}
pub(crate) fn on_gain(p: &mut crate::PetBattleState, amount: i32) {
    if amount <= 0 || !p.spec.skills.iter().any(|k| k.name == "糖酵解") {
        return;
    }
    if let Some(cfg) = &p.parameter_rules().season6 {
        let n = amount.saturating_mul(cfg[I::Sugar]);
        let power = p.trait_buffs.entry(SUGAR.into()).or_default();
        *power = power.saturating_add(n);
    }
}
pub(crate) fn blocked(p: &crate::PetBattleState, k: &BattleSkillSpec) -> bool {
    !k.is_common && tally(p, PRISON) > 0 && !p.spec.types.contains(&k.r#type)
}
pub(crate) fn end(p: &mut crate::PetBattleState, turn: i32) {
    p.trait_buffs.remove(GLASS);
    p.trait_buffs.remove(PRIOR_POISON);
    p.trait_buffs.remove(ACTED);
    if p.trait_buffs.get(FIELD) == Some(&turn) {
        p.trait_buffs.remove(FIELD);
    }
    consume(p, PRISON);
}
fn consume(p: &mut crate::PetBattleState, key: &str) {
    if let Some(n) = p.trait_buffs.get_mut(key) {
        *n -= 1;
        if *n <= 0 {
            p.trait_buffs.remove(key);
        }
    }
}
pub(crate) fn repeat(s: &BattleState, i: usize, k: &BattleSkillSpec, cfg: &Season) -> i32 {
    if k.name == "玫瑰斩" && s.phase_context.counter_success_side == Some(i) {
        cfg[I::Rose]
    } else {
        0
    }
}
pub(crate) fn ignores_resistance(p: &crate::PetBattleState) -> bool {
    p.trait_buffs.contains_key(WEB)
}
pub(crate) fn incoming(p: &crate::PetBattleState, turn: i32, cfg: &Season) -> f64 {
    if p.trait_buffs.get(FIELD) == Some(&turn) {
        1. - cfg[F::FieldNext]
    } else {
        1.
    }
}
fn scatter(cfg: &Season, name: &str, targets: usize) -> i32 {
    if !matches!(name, "投石" | "魂飞魄散") || targets <= cfg[I::Single] as usize {
        return 0;
    }
    if name == "投石" {
        -cfg[I::Stone]
    } else {
        -cfg[I::Ghost]
    }
}
fn rolled(cfg: &Season, s: &BattleState, i: usize, power: bool) -> i32 {
    let (lo, hi, step, site) = if power {
        (
            cfg[I::StarPowerMin],
            cfg[I::StarPowerMax],
            cfg[I::StarStep],
            0x6ab20,
        )
    } else {
        (cfg[I::StarCostMin], cfg[I::StarCostMax], 1, 0x6ab10)
    };
    let choices = ((hi - lo) / step + 1).max(1);
    lo + step * pick_index(s, site + i as u64, choices as usize) as i32
}
fn swapped(s: &BattleState, j: usize) -> bool {
    s.switched_in_this_turn.contains(&j)
}
pub(crate) fn cost(cfg: &Season, s: &BattleState, i: usize, k: &BattleSkillSpec) -> Option<i32> {
    match k.name.as_str() {
        "捕捉足" => Some(cfg[I::Fixed]),
        "怨灵" => {
            Some((s.sides[s.opponent_index(i)].current_pet().energy - cfg[I::Wraith]).max(0))
        }
        "占星术" => Some(rolled(cfg, s, i, false)),
        _ => None,
    }
}
impl SkillEffect for Move {
    fn get_conditional_fixed_power_bonus(
        &self,
        s: &BattleState,
        i: usize,
        k: &BattleSkillSpec,
    ) -> i32 {
        let p = s.sides[i].current_pet();
        let j = s.opponent_index(i);
        let q = s.sides[j].current_pet();
        match k.name.as_str() {
            "糖酵解" => tally(p, SUGAR),
            "龙之传承" if swapped(s, j) => self.0[I::Dragon],
            "下劈" => {
                (p.buff_power_flat_delta().max(0)
                    + p.power_flat_delta(k).max(0)
                    + p.skill_power_delta(k).max(0))
                    * (self.0[I::Chop] - 1)
            }
            "未竟之念" if q.energy < self.0[I::Below] => self.0[I::Unfinished],
            "复利" if q.debuff_layers() > 0 => self.0[I::Compound],
            "占星术" => rolled(&self.0, s, i, true) - k.power,
            "投石" | "魂飞魄散" => scatter(
                &self.0,
                &k.name,
                s.sides
                    .iter()
                    .enumerate()
                    .filter(|(idx, h)| *idx != i && !h.current_pet().fainted)
                    .count(),
            ),
            _ => 0,
        }
    }
    fn get_conditional_power_percent_delta(
        &self,
        s: &BattleState,
        i: usize,
        k: &BattleSkillSpec,
    ) -> f64 {
        let p = s.sides[i].current_pet();
        let q = s.sides[s.opponent_index(i)].current_pet();
        match k.name.as_str() {
            "捕获叶" => f64::from(q.status_stacks(StatusType::Parasite)) * self.0[F::Leaf],
            "下劈" => p.buff_power_percent_delta(k).max(0.) * f64::from(self.0[I::Chop] - 1),
            _ => 0.,
        }
    }
    fn get_conditional_hit_count_delta(
        &self,
        s: &BattleState,
        i: usize,
        k: &BattleSkillSpec,
        _: i32,
    ) -> i32 {
        match k.name.as_str() {
            "火龙卷"
                if s.sides[s.opponent_index(i)]
                    .current_pet()
                    .status_stacks(StatusType::Burn)
                    > 0 =>
            {
                self.0[I::Tornado]
            }
            _ => 0,
        }
    }
    fn get_conditional_cost_delta(&self, s: &BattleState, i: usize, k: &BattleSkillSpec) -> i32 {
        if k.name == "巴掌" && can_moe(s, i) {
            -self.0[I::Slap]
        } else {
            0
        }
    }
    fn lifesteal_rate(&self) -> f64 {
        0.0
    }
    fn apply_burst_effect(&self, c: &mut dyn EffectContext, i: usize, k: &BattleSkillSpec) {
        if k.name == "感应起电" {
            c.add_mark(
                c.opponent_index(i),
                MarkType::ElectricInduction,
                self.0[I::Induce],
            )
        }
    }
    fn apply_status_effect(&self, c: &mut dyn EffectContext, i: usize, k: &BattleSkillSpec) {
        let j = c.opponent_index(i);
        let counter = c.is_counter_success_side(i);
        match k.name.as_str() {
            "蜷缩" => {
                c.set_damage_multiplier(i, 1. - self.0[F::Curl]);
                if counter {
                    c.add_mark(j, MarkType::Thorn, self.0[I::Thorn])
                }
            }
            "摇晃" => c.apply_buff(i, "power", self.0[I::Shake]),
            "热失控" => c.add_status(j, StatusType::Burn, self.0[I::Hot]),
            "玻璃珠" => c.set_damage_multiplier(i, 1. - self.0[F::Glass]),
            "感光" => c.add_mark(i, MarkType::Grating, self.0[I::Grating]),
            "力场护盾" => c.set_damage_multiplier(i, 1. - self.0[F::Field]),
            "花香瘴" => {
                if counter {
                    c.add_mark(j, MarkType::Poison, self.0[I::MistMark])
                } else {
                    c.add_status(j, StatusType::Poison, self.0[I::Mist])
                }
            }
            "结网" => c.set_damage_multiplier(i, 1. - self.0[F::Web]),
            "合劲" => c.apply_buff(i, "attack", self.0[I::Unite]),
            "御风" => c.add_trait_buff(
                i,
                "hitCount",
                c.get_trait_buff_stacks(i, "hitCount")
                    + if counter {
                        self.0[I::WindCounter]
                    } else {
                        self.0[I::Wind]
                    },
            ),
            "风寒" => c.apply_buff(j, "speed", -self.0[I::Cold]),
            "梦回童年" => c.add_moe_stacks(j, self.0[I::Child]),
            "毛线团" => {
                c.set_damage_multiplier(i, 1. - self.0[F::YarnShield]);
                if counter && c.can_receive_moe(i) {
                    c.add_moe_stacks(i, self.0[I::YarnMoe]);
                    c.add_permanent_stat(i, BuffType::Attack, self.0[I::Yarn]);
                    c.add_permanent_stat(i, BuffType::MagicAttack, self.0[I::Yarn])
                }
            }
            "跃跃欲试" if c.can_receive_moe(i) => {
                c.add_moe_stacks(i, self.0[I::EagerMoe]);
                c.add_permanent_stat(
                    i,
                    BuffType::Power,
                    if counter {
                        self.0[I::EagerCounter]
                    } else {
                        self.0[I::Eager]
                    },
                )
            }
            "墓地鬼火" => c.apply_buff(
                i,
                "magicAttack",
                (self.0[I::Flame] - c.get_energy(j) * self.0[I::FlameLoss]).max(0),
            ),
            _ => {}
        }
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
    let p = s.sides[i].current_pet_mut();
    let initial = p.trait_buffs.remove(ACTED).unwrap_or(p.energy);
    if k.is_attack() {
        p.trait_buffs.remove(WEB);
    }
    if k.name == "透射" {
        if let Some(slot) = p.trait_buffs.remove(ORIGINAL) {
            if let Some(k) = p.spec.skills.get(slot as usize) {
                p.permanent_skill_name_replacements.remove(&k.name);
            }
        }
    }
    if k.is_common {
        return;
    }
    let counter = s.phase_context.counter_success_side == Some(i);
    let swapped = swapped(s, j);
    let pet = s.sides[i].current_pet();
    let water =
        k.r#type == "water" && k.name != "跳水" && pet.spec.skills.iter().any(|x| x.name == "跳水");
    let sniff = k.name != "嗅迹"
        && cost <= cfg[I::SniffLimit]
        && pet.spec.skills.iter().any(|x| x.name == "嗅迹");
    let prev = s.last_turn_counter_success_side == Some(i);
    let mut c = EngineContext::new_status(s, i).with_rules(e.rules());
    if water {
        c.add_skill_cost_delta(i, "跳水", -cfg[I::Dive])
    }
    if sniff {
        c.add_skill_power_delta(i, "嗅迹", cfg[I::Sniff])
    }
    match k.name.as_str() {
        "自体传播" => {
            let n = (initial - s.sides[j].current_pet().energy).max(0);
            if n > 0 {
                EngineContext::new_status(s, i)
                    .with_rules(e.rules())
                    .add_status_with_source(j, StatusType::Parasite, n * cfg[I::Spread], i)
            }
        }
        "全力撞击" => c.add_skill_cost_delta(i, &k.name, cfg[I::Crash]),
        "复燃" if counter => c.add_skill_power_delta(i, &k.name, cfg[I::Reignite]),
        "巴掌" => c.add_moe_stacks(i, cfg[I::SlapMoe]),
        "画地为牢" => {
            s.sides[j]
                .current_pet_mut()
                .trait_buffs
                .insert(PRISON.into(), cfg[I::Prison]);
        }
        "灯笼果" => {
            let h = &s.sides[i];
            if let Some(n) = h
                .faint_switch_candidates()
                .into_iter()
                .min_by_key(|&n| h.pets[n].energy)
            {
                EngineContext::new_status(s, i)
                    .with_rules(e.rules())
                    .gain_energy_by_pet_idx(i, n, cfg[I::Lantern])
            }
        }
        "玻璃珠" if counter => {
            s.sides[i]
                .current_pet_mut()
                .trait_buffs
                .insert(GLASS.into(), s.turn);
        }
        "力场护盾" if counter => {
            let p = s.sides[i].current_pet_mut();
            p.trait_buffs.insert(FIELD.into(), s.turn + 1);
            let names: Vec<_> = p
                .runtime_skills()
                .into_iter()
                .filter(|k| k.is_defense())
                .map(|k| k.name.clone())
                .collect();
            let mut ctx = EngineContext::new_status(s, i).with_rules(e.rules());
            for name in names {
                ctx.add_skill_cooldown(i, &name, cfg[I::FieldCd]);
            }
        }
        "雪迷" => c.add_status(
            j,
            StatusType::Freeze,
            if swapped {
                cfg[I::HeavySnow]
            } else {
                cfg[I::Snow]
            },
        ),
        "短休" => {
            let hp = s.sides[i].current_pet().max_hp;
            EngineContext::new_status(s, i)
                .with_rules(e.rules())
                .heal(i, (hp as f64 * cfg[F::Sleep]).round() as i32)
        }
        "坏死" => {
            let n = if swapped {
                tally(s.sides[j].current_pet(), PRIOR_POISON)
            } else {
                0
            };
            EngineContext::new_status(s, i)
                .with_rules(e.rules())
                .add_status(j, StatusType::Poison, cfg[I::Necrosis] + n)
        }
        "结网" if counter => {
            s.sides[i]
                .current_pet_mut()
                .trait_buffs
                .insert(WEB.into(), 1);
        }
        "合劲" if prev => EngineContext::new_status(s, i)
            .with_rules(e.rules())
            .gain_energy(i, cfg[I::UniteEnergy]),
        "敬礼" => {
            let n = tally(s.sides[i].current_pet(), COUNTERS);
            EngineContext::new_status(s, i)
                .with_rules(e.rules())
                .apply_buff(i, "attack", cfg[I::Salute] + n * cfg[I::Success])
        }
        "群飞" => {
            for _ in 0..cfg[I::Rerolls] {
                let count = s.sides[i].devotions.values().sum::<i32>();
                s.sides[i].devotions.clear();
                if count > 0 {
                    EngineContext::new_status(s, i)
                        .with_rules(e.rules())
                        .grant_random_devotion(i, count)
                }
            }
        }
        "测不准原理" => {
            for draw in 0..cfg[I::Uncertain] {
                let choices = ["power", "hitCount", "costReduction"];
                let key = choices[pick_index(s, 0x6ac20 + draw as u64, choices.len())];
                let mut c = EngineContext::new_status(s, i).with_rules(e.rules());
                if key == "power" {
                    c.apply_buff(i, key, 1)
                } else {
                    c.add_trait_buff(i, key, c.get_trait_buff_stacks(i, key) + 1)
                }
            }
        }
        _ => {}
    }
}
pub(crate) fn post_hit(
    s: &mut BattleState,
    e: &BattleEngine,
    i: usize,
    j: usize,
    k: &BattleSkillSpec,
    power: i32,
    reduction: f64,
) {
    let counter = s.phase_context.counter_success_side == Some(i);
    let Some(cfg) = &e.rules().season6 else {
        return;
    };
    if s.sides[j].current_pet().fainted {
        return;
    }
    let mut c = EngineContext::new_status(s, i).with_rules(e.rules());
    match k.name.as_str() {
        "土壤液化" if counter => c.set_switch_lock(j, cfg[I::Mud]),
        "绝情蛊" => {
            if counter {
                c.add_mark(j, MarkType::Poison, cfg[I::VenomMark])
            } else {
                c.add_status(j, StatusType::Poison, cfg[I::Venom])
            }
        }
        "万毒鸩羽" => {
            let n = (power as f64 * reduction.clamp(0., 1.)).floor() as i32;
            if n >= cfg[I::PerPoison] {
                c.add_status(j, StatusType::Poison, n / cfg[I::PerPoison])
            }
            if n >= cfg[I::PerMark] {
                c.add_mark(j, MarkType::Poison, n / cfg[I::PerMark])
            }
        }
        "破溃" => {
            for _ in 0..cfg[I::Erode] {
                if crate::engine::turn_end_phase_resolver::TurnEndPhaseResolver::poison_once(
                    s, e, j,
                ) || s.sides[j].current_pet().fainted
                {
                    break;
                }
            }
        }
        _ => {}
    }

    if k.is_attack() && s.sides[j].current_pet().trait_buffs.get(GLASS) == Some(&s.turn) {
        s.sides[j].current_pet_mut().trait_buffs.remove(GLASS);
        let Some(slot) = s.phase_context.selected_skill_indices_this_turn[i] else {
            return;
        };
        let refr = s
            .global_skill_pool
            .get("透射")
            .filter(|v| v.name == "透射")
            .or_else(|| s.global_skill_pool.values().find(|v| v.name == "透射"))
            .or_else(|| {
                s.sides[j]
                    .current_pet()
                    .spec
                    .skill_pool
                    .iter()
                    .find(|v| v.name == "透射")
            })
            .cloned();
        let p = s.sides[i].current_pet_mut();
        if let Some(refr) = refr {
            if !p.trait_buffs.contains_key(ORIGINAL)
                && p.spec.skills.get(slot).is_some_and(|v| v.name == k.name)
            {
                let m = &mut p.permanent_skill_name_replacements;
                if let std::collections::hash_map::Entry::Vacant(entry) = m.entry(k.name.clone()) {
                    entry.insert(refr);
                    p.trait_buffs.insert(ORIGINAL.into(), slot as i32);
                }
            }
        }
    }
}
