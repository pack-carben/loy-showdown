use crate::abilities::r#trait::{EntryType, Trait};
use crate::engine::effect_context::EffectContext;
use crate::models::status_effect::StatusType;
use crate::models::team_mark::MarkType;

/// 稀兽花宝 — 根据自身血脉入场触发 18 种不同效果。
///
/// 数值真源 = 官方描述文本（种子库 `traits.description`）。两条走**能力等级 buff**
/// 通道（而非 trait_buffs 标记，否则全引擎无消费方 ⇒ 效果不生效）：
/// - 普通血脉：技能威力 +40 → `Typed{Power}` 4 层（每层 +10 固定威力，
///   消费点 [crate::models::pet_battle_state::PetBattleState::buff_power_flat_delta]）
/// - 恶血脉：吸血 50% → `Typed{Vampirism}` 5 层（每层 +10%，
///   消费点 [crate::models::pet_battle_state::PetBattleState::life_steal_rate]）
/// 与参考端 `TypedBuffKey(BuffType.power/vampirism)` 同键，可与同类来源叠层。
pub struct XiShouHuaBaoTrait;

impl Trait for XiShouHuaBaoTrait {
    fn on_switch_in(&self, ctx: &mut dyn EffectContext,
        side_idx: usize,
        _pet_idx: usize,
        _entry_type: EntryType,
    ) {
        let element = match ctx.get_bloodline_element(side_idx, _pet_idx) {
            Some(e) => e,
            None => return,
        };
        if ctx.get_bloodline_type(side_idx, _pet_idx).unwrap_or_default() != "type" { return; }
        let opponent = ctx.opponent_index(side_idx);
        match element.as_str() {
            "electric" => ctx.apply_buff(side_idx, "speed", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff1.get(10)),
            "light" => ctx.apply_buff(side_idx, "magicAttack", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff2.get(8)),
            "ice" => ctx.add_status(opponent, StatusType::Freeze, damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInAddStatus1.get(2)),
            "normal" => ctx.apply_buff(side_idx, "power", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff3.get(4)),
            "bug" => ctx.apply_buff(opponent, "defense", -damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff4.get(8)),
            "flying" => ctx.add_trait_buff(side_idx, "hitCount", damage_core::balance::Integer::PvpXiShouHuaBaoTraitOnSwitchIn1.get(3)),
            "ghost" => ctx.lose_energy(opponent, damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInLoseEnergy1.get(2)),
            "grass" => { let heal = (ctx.get_max_hp(side_idx) as f64 * damage_core::balance::Ratio::XiShouHuaBaoTraitOnSwitchInFactor1.get(0.20)) as i32; ctx.heal(side_idx, heal); }
            "water" => ctx.add_trait_buff(side_idx, "costReduction", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInAmount1.get(2)),
            "cute" => { ctx.apply_buff(opponent, "attack", -damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff5.get(6)); ctx.apply_buff(opponent, "magicAttack", -damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff6.get(6)); }
            "dragon" => ctx.apply_buff(opponent, "magicDefense", -damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff7.get(8)),
            "poison" => ctx.add_status(opponent, StatusType::Poison, damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInAddStatus2.get(2)),
            "ground" => { ctx.apply_buff(opponent, "speed", -damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff8.get(6)); ctx.add_trait_buff(opponent, "hitCount", -damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff9.get(3)); }
            "phantom" => ctx.add_mark(opponent, MarkType::Meteor, damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInAddMark1.get(2)),
            "dark" => ctx.apply_buff(side_idx, "vampirism", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff10.get(5)),
            "machine" => { ctx.apply_buff(side_idx, "defense", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff11.get(6)); ctx.apply_buff(side_idx, "magicDefense", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff12.get(6)); }
            "fire" => ctx.add_status(opponent, StatusType::Burn, damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInAddStatus3.get(6)),
            "fighting" => ctx.apply_buff(side_idx, "attack", damage_core::balance::Integer::XiShouHuaBaoTraitOnSwitchInApplyBuff13.get(8)),
            _ => {}
        }
    }
}