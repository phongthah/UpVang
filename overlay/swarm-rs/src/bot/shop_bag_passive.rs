use std::sync::Arc;

use super::ShopBagRunner;
use crate::bot::goback::GobackState;
use crate::bot::profile::TrainProfile;
use crate::bot::shop_bag_helpers::{
    find_bag_slot, is_porata_id,
    pick_grape_slot, pick_porata_slot,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

impl ShopBagRunner {
    pub fn decide_potential(
        mode: &str,
        potential: i64,
        hp_goc: i32,
        mp_goc: i32,
        dam_goc: i32,
        t_hp: i64,
        t_ki: i64,
        t_sd: i64,
    ) -> Option<(i8, i16)> {
        if potential < 50_000 {
            return None;
        }
        let stat = match mode {
            "sd_first" => 2i8,
            "hp_ki_first" => {
                if hp_goc <= mp_goc { 0 } else { 1 }
            }
            "custom" => {
                if t_sd > 0 && (dam_goc as i64) < t_sd {
                    2
                } else if t_hp > 0 && (hp_goc as i64) < t_hp {
                    0
                } else if t_ki > 0 && (mp_goc as i64) < t_ki {
                    1
                } else {
                    return None;
                }
            }
            _ => {
                if (hp_goc as i64) < (dam_goc as i64) * 20 {
                    0
                } else if (mp_goc as i64) < (dam_goc as i64) * 20 {
                    1
                } else {
                    2
                }
            }
        };
        let batch = if potential >= 50_000_000 {
            100
        } else if potential >= 2_000_000 {
            10
        } else {
            1
        };
        Some((stat, batch))
    }

    pub fn tick_passive(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        self.tick_passive_with_drop(st,p,world,now_ms,out_pkts,true);
    }

    pub fn tick_passive_with_drop(&mut self, st:&mut SessionState, p:&TrainProfile, world:&Arc<SharedWorld>,
        now_ms:i64, out_pkts:&mut Vec<Packet>, allow_new:bool) {
        if st.is_die {
            return;
        }
        self.tick_auto_drop(st,p,world,now_ms,out_pkts,allow_new);
        // 1. Ăn Nho khi thể lực thấp
        if p.auto_eat_grape && st.max_stamina > 0 && now_ms - self.last_grape_ms >= 3000 {
            if st.stamina_percent() <= p.eat_grape_stamina_pct {
                if let Some(slot) = pick_grape_slot(st, &p.grape_preference) {
                    self.last_grape_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
            }
        }
        // 2. Xin đậu bang khi cạn đậu
        if p.auto_ask_clan_bean
            && st.has_clan()
            && !st.has_bean_in_bag()
            && (self.last_clan_ask_ms == 0 || now_ms - self.last_clan_ask_ms >= 305_000)
        {
            self.last_clan_ask_ms = now_ms;
            out_pkts.push(tx::clan_ask_bean());
        }
        // 3. Thu hoạch cây đậu ở nhà
        if p.auto_harvest_pea
            && st.map_id == GobackState::home_map_for_gender(st.gender)
            && st.magic_tree.present
            && st.magic_tree.curr_peas > 0
            && now_ms - self.last_harvest_ms >= 2500
        {
            self.last_harvest_ms = now_ms;
            out_pkts.push(tx::magic_tree(1));
        }
        // 4. Tự cộng Tiềm Năng
        if p.auto_up_potential && now_ms - self.last_potential_ms >= 1600 {
            if let Some((stat, batch)) = Self::decide_potential(
                &p.potential_mode,
                st.potential,
                st.hp_goc,
                st.mp_goc,
                st.dam_goc,
                p.target_hp,
                p.target_ki,
                p.target_sd,
            ) {
                self.last_potential_ms = now_ms;
                out_pkts.push(tx::up_potential(stat, batch));
            }
        }
        // 5. Auto Hợp Thể Bông Tai Porata (1884 -> 921 -> 454)
        if p.auto_fusion_porata
            && !st.is_fused
            && st.map_entered_ms > 0
            && now_ms - st.map_entered_ms >= 1500
            && (self.last_fusion_use_ms == 0 || now_ms - self.last_fusion_use_ms >= 13_000)
        {
            if let Some(slot) = pick_porata_slot(st) {
                self.last_fusion_use_ms = now_ms;
                out_pkts.push(tx::use_item(0, 1, slot, -1));
            }
        }
        // 7. Auto Sử Dụng Item theo ID (nhận biết icon buff trong item_times + chu kỳ dự phòng)
        if p.auto_use_items
            && !p.use_item_ids.is_empty()
            && st.map_entered_ms > 0
            && now_ms - st.map_entered_ms >= 1500
            && (self.last_auto_use_global_ms == 0 || now_ms - self.last_auto_use_global_ms >= 850)
        {
            let interval_ms = (p.use_item_interval_sec.clamp(5, 7200) as i64) * 1000;
            for &tpl_id in &p.use_item_ids {
                if is_porata_id(tpl_id) || self.gear.reserved(tpl_id,p) || (p.auto_drop_items && p.drop_item_ids.contains(&tpl_id))
                    || (p.train_mode=="tdlt" && (p.auto_buy_tdlt || p.use_tdlt_if_have)
                        && (super::is_tdlt_item_id(tpl_id) || super::is_tdlt_name(&world.item_name(tpl_id)))) {
                    continue;
                }
                let Some(slot) = find_bag_slot(st, tpl_id) else {
                    continue;
                };
                let icon_id = world.item_icon_id(tpl_id);
                let buff_active = icon_id > 0
                    && st
                        .item_times
                        .get(&icon_id)
                        .map(|&exp| exp > now_ms)
                        .unwrap_or(false);
                if buff_active {
                    self.known_buff_icon.insert(tpl_id, true);
                    continue;
                }
                let last_used = self.last_use_item_ms.get(&tpl_id).copied().unwrap_or(0);
                let known_buff = self.known_buff_icon.get(&tpl_id).copied().unwrap_or(false);
                let due = if last_used == 0 {
                    true
                } else if known_buff {
                    now_ms - last_used >= 15_000
                } else {
                    now_ms - last_used >= interval_ms
                };
                if due {
                    self.last_use_item_ms.insert(tpl_id, now_ms);
                    self.last_auto_use_global_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                    break;
                }
            }
        }
    }
}
