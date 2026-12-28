use std::collections::HashMap;
use crate::text::fold_vi;
pub const GOLD_BAR_STOP_BALANCE:i64=37_000_000;
const TDLT_ACK_WAIT_MS:i64=20_000;
const TDLT_TRANSIENT_RETRY_MS:i64=60_000;
const TDLT_GEM_PRICE:i32=22;
use std::sync::Arc;

use crate::bot::goback::GobackState;
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR, ITEM_TDLT};
use crate::bot::shop_bag_helpers::{
    find_storable_slot_filtered, find_trash_slot_filtered, find_usable_tdlt_slot,
    is_drop_rejected_msg,
    DROP_CONFIRM_TIMEOUT_MS, DROP_POST_CONFIRM_VERIFY_MS, UNDROPPABLE_BLACKLIST_MS,
};
pub use crate::bot::shop_bag_helpers::{
    count_bag_item, find_any_tdlt_slot, find_bag_slot, find_charm_menu_idx, find_droppable_slot,
    find_menu_idx, find_storable_slot, find_trash_slot, is_porata_id, is_protected_drop_item,
    is_slot_allowed_to_drop, is_tdlt_item_id, is_tdlt_slot_usable, pick_grape_slot,
    pick_porata_slot, resolve_shop_buy_type, tdlt_remaining_minutes, total_gems,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::nav_move::teleport_to_capped;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

pub const SANTA_MAP_ID: u16 = 5;
pub const SANTA_NPC_ID: i8 = 39;
pub const BA_HAT_MIT_NPC_ID: i8 = 21;
pub const GEM_FAIL_BACKOFF_MS: i64 = 1_800_000; // 30 phút (tự mở sớm ngay khi luong/luong_khoa tăng)
const SHOP_TASK_TIMEOUT_MS: i64 = 30_000;
const STUCK_SLOT_BLACKLIST_MS: i64 = 300_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BagShopTask {
    None,
    BuyTdlt,
    BuyCharm,
    BuyGoldBar,
    StoreHomeChest,
    SellTrash,
}

#[derive(Default)]
pub struct ShopBagRunner {
    last_grape_ms: i64,
    last_clan_ask_ms: i64,
    last_harvest_ms: i64,
    last_potential_ms: i64,
    last_shop_act_ms: i64,
    last_npc_move_ms: i64,

    last_charm_bought_ms: i64,
    charm_attempt_start_ms: i64,
    charm_blocked_until_ms: i64,
    charm_cursor: usize,

    last_tdlt_use_ms: i64,
    tdlt_use_fail_slot: Option<i8>,
    tdlt_use_fail_count: u8,
    tdlt_buy_sent_ms: i64,
    tdlt_use_pending_ms: i64,
    tdlt_buy_gems_before: i32,
    santa_tdlt_interaction_requested: bool,
    tdlt_attempt_start_ms: i64,
    tdlt_retry_after_ms: i64,
    tdlt_fail_luong: Option<(i32, i32)>,
    gold_bar_batch_active: bool,
    gold_bar_santa_requested: bool,
    gold_bar_retry_after_ms: i64,
    gold_bar_shop_start_ms: i64,
    gold_bar_buy_sent_ms: i64,
    gold_bar_coins_before: i64,
    gold_bar_count_before: i32,
    sell_key: Option<crate::bot::ks_gear::Key>,
    pub notice:Option<String>,
    store_attempt_start_ms: i64,
    store_blocked_until_ms: i64,
    store_last_slot: Option<(i8, i16, i32, u8)>,
    unstorable_until_ms: HashMap<(i8, i16), i64>,

    sell_attempt_start_ms: i64,
    sell_blocked_until_ms: i64,
    sell_last_slot: Option<(i8, i16, i32, u8)>,
    unsellable_until_ms: HashMap<(i8, i16), i64>,

    last_fusion_use_ms: i64,
    last_drop_ms: i64,
    pending_drop_slot: Option<(i8, i64, crate::bot::ks_gear::Key)>,
    pending_drop_quantity: Option<i32>,
    drop_cursor: usize,
    drop_retry_after: HashMap<i8, i64>,
    pub gear: crate::bot::ks_gear::KsGear,
    undroppable_until_ms: HashMap<(i8, i16), i64>,
    last_auto_use_global_ms: i64,
    last_use_item_ms: HashMap<i16, i64>,
    known_buff_icon: HashMap<i16, bool>,
}

impl ShopBagRunner {
    pub fn ba_hat_mit_map(gender: i8) -> u16 {
        42 + (gender.clamp(0, 2) as u16)
    }

    pub fn clear_tdlt_fail_backoff(&mut self) {
        self.tdlt_retry_after_ms = 0;
        self.tdlt_fail_luong = None;
        self.tdlt_use_fail_slot = None;
        self.tdlt_use_fail_count = 0;

    }

    pub fn clear_charm_backoff(&mut self) {
        self.charm_blocked_until_ms = 0;
        self.last_charm_bought_ms = 0;
    }

    pub fn clear_undroppable_blacklist(&mut self) {
        self.undroppable_until_ms.clear();
        self.pending_drop_slot = None;
        self.pending_drop_quantity = None;
        self.drop_retry_after.clear();
    }
    pub fn drop_pending(&self)->bool { self.pending_drop_slot.is_some() }

    pub fn on_server_text(&mut self, text: &str, st: &SessionState, now_ms: i64) {
        if is_drop_rejected_msg(text) {
            if let Some((slot,_,_)) = self.pending_drop_slot.take() {
                self.pending_drop_quantity=None;
                if let Some(Some(it))=st.bag.get(slot as usize) {
                    self.undroppable_until_ms.insert((slot,it.template_id),now_ms+UNDROPPABLE_BLACKLIST_MS);
                }
                self.drop_retry_after.insert(slot,now_ms+3000);
                self.notice=Some(format!("Không thể vứt ô {}; chuyển ô khác",slot));
            }
        }
        if !crate::bot::kilis_zone::is_shop_blocked_msg(text) { return; }
        if self.tdlt_attempt_start_ms > 0 && self.tdlt_buy_sent_ms > 0 {
            self.latch_tdlt_fail(st,now_ms,GEM_FAIL_BACKOFF_MS);
        }
        if self.gold_bar_buy_sent_ms>0 {self.gold_bar_retry_after_ms=now_ms+60_000;}
        if self.charm_attempt_start_ms > 0 {
            self.charm_blocked_until_ms = now_ms + GEM_FAIL_BACKOFF_MS;
            self.last_charm_bought_ms = now_ms;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
        }
    }

    fn latch_tdlt_fail(&mut self, st: &SessionState, now_ms: i64, backoff_ms: i64) {
        self.tdlt_retry_after_ms = now_ms + backoff_ms;
        self.tdlt_fail_luong = Some((st.luong, st.luong_khoa));
    }

    fn tick_auto_drop(&mut self, st: &mut SessionState, p: &TrainProfile, world: &Arc<SharedWorld>,
        now_ms: i64, out_pkts: &mut Vec<Packet>, allow_new: bool) {
        // Wait for actual inventory change before freeing the transaction.
        let replies = std::mem::take(&mut st.pending_drop_confirms);
        let had_replies = !replies.is_empty();
        if let Some((idx, sent, expected)) = self.pending_drop_slot.as_ref() {
            let actual = st.bag.get(*idx as usize);
            let ack = self.pending_drop_quantity.map(|quantity| {
                actual.map(|slot| {
                    crate::bot::ks_gear::key(slot.as_ref()).as_ref() != Some(expected)
                        || slot.as_ref().map(|it| it.quantity < quantity).unwrap_or(true)
                }).unwrap_or(false)
            }).unwrap_or(false);
            let timeout = now_ms - *sent > if self.pending_drop_quantity.is_some() { DROP_POST_CONFIRM_VERIFY_MS } else { DROP_CONFIRM_TIMEOUT_MS };
            if ack || timeout {
                if timeout && !ack {self.notice=Some(format!("Chưa xác nhận vứt ô {}, sẽ thử lại",idx));}
                self.drop_retry_after.insert(*idx, now_ms + if ack { 750 } else { 3000 });
                self.pending_drop_slot = None;
                self.pending_drop_quantity = None;
                self.last_drop_ms = now_ms;
                return;
            }
        }
        for (act, wh, idx) in replies {
            if !matches!(act,0|1) || wh != 1 || idx < 0 || self.pending_drop_quantity.is_some() { continue; }
            if self.pending_drop_slot.as_ref().map(|q| q.0 == idx).unwrap_or(false) {
                let (_, sent, expected) = self.pending_drop_slot.take().unwrap();
                let actual = st.bag.get(idx as usize).and_then(|it| it.as_ref());
                let valid = !st.is_die && allow_new && p.auto_drop_items && now_ms - sent <= 8000
                    && actual.map(|it| crate::bot::ks_gear::key(Some(it)).as_ref() == Some(&expected)
                        && !self.gear.reserved(it.template_id,p)).unwrap_or(false)
                    && is_slot_allowed_to_drop(st, idx, p, world);
                if valid {
                    self.pending_drop_quantity = actual.map(|it| it.quantity);
                    self.pending_drop_slot = Some((idx, now_ms, expected));
                    out_pkts.push(tx::use_item(if act != 0 { 2 } else { 3 }, wh, idx, -1));
                } else {
                    self.last_drop_ms = now_ms;
                    self.drop_retry_after.insert(idx, now_ms + 3000);
                }
            }
        }
        if !had_replies && allow_new && !self.gear.busy() && p.auto_drop_items && !p.drop_item_ids.is_empty()
            && self.pending_drop_slot.is_none() && now_ms - self.last_drop_ms >= 750 {
            let count = st.bag.len().min(128);
            for n in 0..count {
                let i = (self.drop_cursor + n) % count;
                let slot = i as i8;
                if self.drop_retry_after.get(&slot).map(|&t| now_ms < t).unwrap_or(false) { continue; }
                let Some(it) = st.bag[i].as_ref() else { continue; };
                if crate::bot::shop_bag_helpers::is_slot_blacklisted(&mut self.undroppable_until_ms,slot,it.template_id,now_ms) {continue;}
                if self.gear.reserved(it.template_id,p) || !is_slot_allowed_to_drop(st,slot,p,world) { continue; }
                let Some(k) = crate::bot::ks_gear::key(Some(it)) else { continue; };
                self.pending_drop_slot = Some((slot,now_ms,k));
                self.pending_drop_quantity = None;
                self.drop_cursor = (i+1)%count;
                self.last_drop_ms = now_ms;
                out_pkts.push(tx::use_item(1,1,slot,-1));
                break;
            }
        }
    }

    pub fn detect_task(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        tdlt_active: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> BagShopTask {
        if self.gear.busy() || self.drop_pending() {return BagShopTask::None;}
        if tdlt_active {
            self.clear_tdlt_fail_backoff();
            self.last_tdlt_use_ms=0;
        }
        if p.train_mode=="tdlt" && !tdlt_active && (p.auto_buy_tdlt || p.use_tdlt_if_have) {
            if let Some((fl,flk))=self.tdlt_fail_luong {
                if st.luong>fl || st.luong_khoa>flk {self.clear_tdlt_fail_backoff();}
            }
            if now_ms>=self.tdlt_retry_after_ms && (self.last_tdlt_use_ms==0 || now_ms-self.last_tdlt_use_ms>=TDLT_ACK_WAIT_MS)
                && (st.map_entered_ms<=0 || now_ms-st.map_entered_ms>=2500) {
                if let Some(slot)=self.usable_tdlt(st,p.tdlt_item_id,world) {
                    self.mark_tdlt_use(slot,now_ms);
                    out_pkts.push(tx::use_item(0,1,slot,-1));
                    self.notice=Some("Dùng TĐLT sẵn trong túi, chờ bộ đếm mới".into());
                    return BagShopTask::None;
                } else if p.auto_buy_tdlt && st.luong>=TDLT_GEM_PRICE && (st.free_bag_slots()>0 || find_any_tdlt_slot(st,p.tdlt_item_id).is_some()) {
                    return BagShopTask::BuyTdlt;
                }
            }
        }
        if !p.auto_buy_gold_bar || st.xu<GOLD_BAR_STOP_BALANCE {self.gold_bar_batch_active=false;}
        if should_start_gold_bar_batch(p.auto_buy_gold_bar,self.gold_bar_batch_active,st.xu,p.gold_bar_threshold)
            && now_ms>=self.gold_bar_retry_after_ms && has_gold_bar_room(st) {
            self.gold_bar_batch_active=true;
            return BagShopTask::BuyGoldBar;
        }
        if p.auto_buy_charm
            && !p.charm_item_ids.is_empty()
            && now_ms >= self.charm_blocked_until_ms
            && total_gems(st) >= 2
            && (self.last_charm_bought_ms == 0 || now_ms - self.last_charm_bought_ms >= 3_500_000)
        {
            return BagShopTask::BuyCharm;
        }
        if p.auto_store_house
            && now_ms >= self.store_blocked_until_ms
            && st.free_bag_slots() <= 2
            && find_storable_slot_filtered(st, p, &self.gear, &mut self.unstorable_until_ms, now_ms).is_some()
        {
            return BagShopTask::StoreHomeChest;
        }
        if p.auto_sell_trash
            && now_ms >= self.sell_blocked_until_ms
            && st.free_bag_slots() <= 2
            && find_trash_slot_filtered(st, p, world, &self.gear, &mut self.unsellable_until_ms, now_ms).is_some()
        {
            return BagShopTask::SellTrash;
        }
        BagShopTask::None
    }

    pub fn step_task(
        &mut self,
        task: BagShopTask,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        match task {
            BagShopTask::None => (true, String::new()),
            BagShopTask::BuyTdlt => {
                if crate::bot::combat::is_tdlt_active(st, now_ms) {
                    self.clear_tdlt_fail_backoff();
                    self.reset_tdlt_transaction(st);
                    return (true, "Santa: TĐLT đã kích hoạt".into());
                }
                if !p.auto_buy_tdlt || p.train_mode != "tdlt" {
                    self.reset_tdlt_transaction(st);
                    return (true, "Đã tắt tự mua TĐLT".into());
                }
                self.step_santa_buy(st, world, nav, p.tdlt_item_id, true, now_ms, out_pkts)
            },
            BagShopTask::BuyGoldBar => self.step_gold_bar_at_santa(st,p,nav,now_ms,out_pkts),
            BagShopTask::BuyCharm => self.step_buy_charm(st, p, nav, now_ms, out_pkts),
            BagShopTask::StoreHomeChest => self.step_store_home(st, p, nav, now_ms, out_pkts),
            BagShopTask::SellTrash => self.step_sell_trash(st, p, world, nav, now_ms, out_pkts),
        }
    }

    fn approach_and_open_npc(
        &mut self,
        st: &mut SessionState,
        npc_tpl_id: i8,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        let Some(npc) = st.npcs.iter().find(|n| n.template_id == npc_tpl_id).cloned() else {
            return;
        };
        if (st.cx - npc.x).abs() > 60 || (st.cy - npc.y).abs() > 60 {
            if now_ms - self.last_npc_move_ms >= 120 {
                self.last_npc_move_ms = now_ms;
                let hop = if st.reset_point_count >= 2 { 48 } else { 96 };
                let _ = teleport_to_capped(st, npc.x, npc.y, true, hop, out_pkts);
            }
        } else if now_ms - self.last_shop_act_ms >= 650 {
            self.last_shop_act_ms = now_ms;
            st.last_opened_npc_id = npc_tpl_id as i16;
            out_pkts.push(tx::open_menu(npc_tpl_id as i16));
        }
    }

    fn finish_gold_bar(&mut self, st: &mut SessionState, now_ms: i64, reason: String, completed: bool) -> (bool,String) {
        if completed { self.gold_bar_batch_active = false; }
        else { self.gold_bar_retry_after_ms = self.gold_bar_retry_after_ms.max(now_ms + 60_000); }
        self.gold_bar_buy_sent_ms = 0;
        self.gold_bar_shop_start_ms = 0;
        self.gold_bar_santa_requested = false;
        st.shop_open = false; st.menu = None;
        (true,reason)
    }

    fn step_gold_bar_at_santa(&mut self, st: &mut SessionState, p: &TrainProfile, nav: &mut Navigator,
        now_ms: i64, out: &mut Vec<Packet>) -> (bool,String) {
        self.gold_bar_batch_active = true;
        if !p.auto_buy_gold_bar {
            return self.finish_gold_bar(st,now_ms,"Đã tắt tự mua Thỏi Vàng".into(),true);
        }
        if now_ms < self.gold_bar_retry_after_ms {
            return self.finish_gold_bar(st,now_ms,"Tạm dừng mua vàng do lỗi giao dịch".into(),false);
        }
        if self.gold_bar_buy_sent_ms > 0 {
            if st.xu < self.gold_bar_coins_before && count_bag_item(st,ITEM_GOLD_BAR) > self.gold_bar_count_before {
                self.gold_bar_buy_sent_ms = 0;
                self.gold_bar_shop_start_ms = now_ms;
            } else if now_ms - self.gold_bar_buy_sent_ms < 20_000 {
                return (false,"Đợi máy chủ xác nhận mua Thỏi Vàng".into());
            } else {
                return self.finish_gold_bar(st,now_ms,"Chưa xác nhận mua Thỏi Vàng; thử lại sau 60s".into(),false);
            }
        }
        if st.xu < GOLD_BAR_STOP_BALANCE {
            let reason = format!("Đã mua xong; còn {} vàng (<37 triệu)",st.xu);
            return self.finish_gold_bar(st,now_ms,reason,true);
        }
        if !has_gold_bar_room(st) {
            return self.finish_gold_bar(st,now_ms,"Túi đầy, tạm dừng mua Thỏi Vàng".into(),false);
        }
        if st.map_id != SANTA_MAP_ID {
            self.gold_bar_shop_start_ms = 0;
            self.gold_bar_santa_requested = false;
            st.shop_open = false; st.menu = None;
            nav.goto(SANTA_MAP_ID,st.map_id);
            return (false,"Đi Santa mua Thỏi Vàng".into());
        }
        if self.gold_bar_shop_start_ms == 0 {
            self.gold_bar_shop_start_ms = now_ms;
            self.gold_bar_santa_requested = false;
            st.shop_open = false; st.menu = None;
        }
        let valid_shop = st.shop_open && self.gold_bar_santa_requested
            && st.last_opened_npc_id == SANTA_NPC_ID as i16 && matches!(st.shop_type, 0 | 8);
        if !valid_shop && now_ms - self.gold_bar_shop_start_ms >= 25_000 {
            return self.finish_gold_bar(st,now_ms,"Santa chưa mở cửa hàng; thử lại sau 60s".into(),false);
        }
        let label = format!("Mua Thỏi Vàng - còn {} vàng",st.xu);
        if now_ms - self.last_shop_act_ms < 650 { return (false,label); }
        if valid_shop {
            let Some(price) = gold_bar_coin_price(st) else {
                return self.finish_gold_bar(st,now_ms,"Không thấy Thỏi Vàng ID 457 bán bằng vàng".into(),false);
            };
            if st.xu < price as i64 {
                return self.finish_gold_bar(st,now_ms,format!("Không đủ giá Thỏi Vàng của máy chủ ({})",price),false);
            }
            self.gold_bar_coins_before = st.xu;
            self.gold_bar_count_before = count_bag_item(st,ITEM_GOLD_BAR);
            self.gold_bar_buy_sent_ms = now_ms;
            self.last_shop_act_ms = now_ms;
            out.push(tx::buy_item(0,ITEM_GOLD_BAR,0));
            return (false,label);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            if self.gold_bar_santa_requested && menu.npc_id == SANTA_NPC_ID as i16 {
                if let Some(index) = find_santa_shop_menu(&menu.options,false) {
                    out.push(if menu.use_cmd22 {tx::menu(menu.npc_id as i8,index as i8,0)} else {tx::confirm_menu(menu.npc_id,index as i8)});
                }
            }
            return (false,label);
        }
        let sent=out.len();
        self.approach_and_open_npc(st,SANTA_NPC_ID,now_ms,out);
        if out.len()>sent && out.last().map(|q|q.cmd)==Some(tx::open_menu(SANTA_NPC_ID as i16).cmd) {self.gold_bar_santa_requested=true;}
        (false,label)
    }

    fn mark_tdlt_use(&mut self,slot:i8,now:i64) {
        self.last_tdlt_use_ms=now;
        if self.tdlt_use_fail_slot==Some(slot) { self.tdlt_use_fail_count=self.tdlt_use_fail_count.saturating_add(1); }
        else { self.tdlt_use_fail_slot=Some(slot); self.tdlt_use_fail_count=1; }
    }

    fn usable_tdlt(&self,st:&SessionState,id:i16,world:&SharedWorld)->Option<i8> {
        find_usable_tdlt_slot(st,id,self.tdlt_use_fail_slot,self.tdlt_use_fail_count).or_else(||
            st.bag.iter().flatten().find(|i|i.quantity>0 && i.index_ui>=0 && !is_tdlt_item_id(i.template_id)
            && is_tdlt_name(&world.item_name(i.template_id)) && !i.options.iter().any(|o|matches!(o.id,1|9) && o.param<=0)
            && !(self.tdlt_use_fail_slot==Some(i.index_ui) && self.tdlt_use_fail_count>=2)).map(|i|i.index_ui))
    }

    fn reset_tdlt_transaction(&mut self, st: &mut SessionState) {
        self.tdlt_use_pending_ms = 0;
        self.tdlt_buy_sent_ms = 0;
        self.tdlt_attempt_start_ms = 0;
        self.santa_tdlt_interaction_requested = false;
        st.shop_open = false;
        st.menu = None;
    }

    fn step_santa_buy(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        nav: &mut Navigator,
        item_id: i16,
        use_after: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = if use_after { "Mua TĐLT" } else { "Mua Thỏi Vàng" }.to_string();
        if use_after {
            if self.tdlt_retry_after_ms > now_ms {
                self.reset_tdlt_transaction(st);
                return (true, "Santa: chờ thử lại".into());
            }
            if self.tdlt_use_pending_ms > 0 {
                if now_ms - self.tdlt_use_pending_ms < TDLT_ACK_WAIT_MS {
                    return (false, "Đợi máy chủ kích hoạt TĐLT".into());
                }
                self.latch_tdlt_fail(st, now_ms, TDLT_TRANSIENT_RETRY_MS);
                self.reset_tdlt_transaction(st);
                return (true, "Chưa xác nhận dùng TĐLT; tạm chờ tránh dùng trùng".into());
            }
            if let Some(slot) = self.usable_tdlt(st,item_id,world) {
                self.mark_tdlt_use(slot,now_ms);
                self.tdlt_use_pending_ms = now_ms;
                st.shop_open = false;
                out_pkts.push(tx::use_item(0, 1, slot, -1));
                return (false, "Đã dùng TĐLT trong túi; đợi bộ đếm".into());
            }
            if self.tdlt_buy_sent_ms > 0 {
                if now_ms - self.tdlt_buy_sent_ms < TDLT_ACK_WAIT_MS {
                    return (false, "Đợi máy chủ xác nhận mua TĐLT".into());
                }
                let charged = total_gems(st) < self.tdlt_buy_gems_before;
                self.latch_tdlt_fail(st, now_ms, if charged { GEM_FAIL_BACKOFF_MS } else { TDLT_TRANSIENT_RETRY_MS });
                self.reset_tdlt_transaction(st);
                return (true, (if charged { "Ngọc đã giảm; chưa xác nhận TĐLT, tránh mua trùng" } else {"Santa chưa xác nhận; thử lại sau 60 giây"}).into());
            }
            if st.luong < TDLT_GEM_PRICE || (st.free_bag_slots() == 0 && find_any_tdlt_slot(st,item_id).is_none()) {
                self.latch_tdlt_fail(st, now_ms, TDLT_TRANSIENT_RETRY_MS);
                self.reset_tdlt_transaction(st);
                return (true, "Không đủ 22 ngọc hoặc túi đầy".into());
            }
        }
        if st.map_id != SANTA_MAP_ID {
            if use_after { self.reset_tdlt_transaction(st); } else { st.shop_open = false; }
            nav.goto(SANTA_MAP_ID, st.map_id);
            nav.capsule.prefer_special = use_after;
            return (false, format!("Đi Santa ({})", lbl));
        }
        if use_after {
            if self.tdlt_attempt_start_ms == 0 {
                self.tdlt_attempt_start_ms = now_ms;
                self.santa_tdlt_interaction_requested = false;
                st.shop_open = false; st.menu = None;
            } else if now_ms - self.tdlt_attempt_start_ms >= 25_000 {
                self.latch_tdlt_fail(st, now_ms, 60_000);
                self.tdlt_buy_sent_ms = 0;
                self.tdlt_attempt_start_ms = 0;
                st.shop_open = false;
                return (true, lbl);
            }
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open && (!use_after || (self.santa_tdlt_interaction_requested
            && st.last_opened_npc_id == SANTA_NPC_ID as i16 && matches!(st.shop_type, 0 | 8))) {
            if use_after {
                let Some(offer) = find_tdlt_22_offer(st, world, item_id) else {
                    self.latch_tdlt_fail(st, now_ms, TDLT_TRANSIENT_RETRY_MS);
                    self.reset_tdlt_transaction(st);
                    return (true, "Santa không có gói TĐLT 22 ngọc; thử lại sau 60 giây".into());
                };
                self.tdlt_buy_gems_before = total_gems(st);
                self.tdlt_buy_sent_ms = now_ms;
                self.last_shop_act_ms = now_ms;
                out_pkts.push(tx::buy_item(1, offer, 0));
                return (false,lbl);
            }
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::buy_item(resolve_shop_buy_type(st,item_id,0),item_id,0));
            return (false,lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let index = find_menu_idx(&menu.options, &["cua hang", "shop", "mua"]);
            if use_after {
                if self.santa_tdlt_interaction_requested && menu.npc_id == SANTA_NPC_ID as i16 {
                    if let Some(idx) = find_santa_shop_menu(&menu.options,true) {
                        self.santa_tdlt_interaction_requested = true; st.shop_open = false;
                        out_pkts.push(if menu.use_cmd22 {tx::menu(menu.npc_id as i8,idx as i8,0)} else {tx::confirm_menu(menu.npc_id,idx as i8)});
                    }
                }
            } else {
                out_pkts.push(tx::confirm_menu(menu.npc_id, index.unwrap_or(0) as i8));
            }
            return (false,lbl);
        }
        let sent=out_pkts.len();
        self.approach_and_open_npc(st,SANTA_NPC_ID,now_ms,out_pkts);
        if out_pkts.len()>sent && out_pkts.last().map(|q|q.cmd)==Some(tx::open_menu(SANTA_NPC_ID as i16).cmd) {self.santa_tdlt_interaction_requested=true;}
        (false,lbl)
    }

    fn step_buy_charm(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = format!("Mua Bùa ({})", p.charm_duration);
        if self.charm_blocked_until_ms > now_ms {
            st.shop_open = false;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            return (true, lbl);
        }
        let map = Self::ba_hat_mit_map(st.gender);
        if st.map_id != map {
            st.shop_open = false;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            nav.goto(map, st.map_id);
            return (false, lbl);
        }
        if self.charm_attempt_start_ms == 0 {
            self.charm_attempt_start_ms = now_ms;
        } else if now_ms - self.charm_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
            self.last_charm_bought_ms = now_ms;
            self.charm_blocked_until_ms = now_ms + 60_000;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            st.shop_open = false;
            return (true, lbl);
        }
        if st.shop_open {
            if now_ms - self.last_shop_act_ms < 650 {
                return (false, lbl);
            }
            if self.charm_cursor >= p.charm_item_ids.len() {
                self.charm_cursor = 0;
                self.charm_attempt_start_ms = 0;
                self.last_charm_bought_ms = now_ms;
                st.shop_open = false;
                return (true, lbl);
            }
            let cid = p.charm_item_ids[self.charm_cursor];
            self.charm_cursor += 1;
            self.last_shop_act_ms = now_ms;
            let btype = resolve_shop_buy_type(st, cid, 1);
            out_pkts.push(tx::buy_item(btype, cid, 0));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            if let Some(idx) = find_charm_menu_idx(&menu.options, &p.charm_duration) {
                out_pkts.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, idx as i8, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, idx as i8)
                });
            }
            return (false, lbl);
        }
        self.approach_and_open_npc(st, BA_HAT_MIT_NPC_ID, now_ms, out_pkts);
        (false, lbl)
    }

    fn step_store_home(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = "Cất SKH/Sao vào Rương".to_string();
        let home = GobackState::home_map_for_gender(st.gender);
        if st.map_id != home {
            self.store_attempt_start_ms = 0;
            self.store_last_slot = None;
            nav.goto(home, st.map_id);
            return (false, lbl);
        }
        if !p.auto_store_house {self.store_last_slot=None;return (true,lbl);}
        if self.store_attempt_start_ms == 0 {
            self.store_attempt_start_ms = now_ms;
        } else if now_ms - self.store_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
            self.store_attempt_start_ms = 0;
            self.store_last_slot = None;
            self.store_blocked_until_ms = now_ms + 60_000;
            return (true, lbl);
        }
        let Some((slot, tpl_id, qty)) =
            find_storable_slot_filtered(st, p, &self.gear, &mut self.unstorable_until_ms, now_ms)
        else {
            self.store_attempt_start_ms = 0;
            self.store_last_slot = None;
            return (true, lbl);
        };
        if now_ms - self.last_shop_act_ms < 550 {
            return (false, lbl);
        }
        if let Some((before,id,n,_))=self.store_last_slot {
                if (before,id,n)!=(slot,tpl_id,qty) {self.store_attempt_start_ms=now_ms;}
            }
            match self.store_last_slot {
            Some((ps, pt, pq, tries)) if ps == slot && pt == tpl_id && pq == qty => {
                if tries >= 3 {
                    self.unstorable_until_ms
                        .insert((slot, tpl_id), now_ms + STUCK_SLOT_BLACKLIST_MS);
                    self.store_last_slot = None;
                    return (false, lbl);
                }
                self.store_last_slot = Some((slot, tpl_id, qty, tries + 1));
            }
            _ => {
                self.store_last_slot = Some((slot, tpl_id, qty, 1));
            }
        }
        self.last_shop_act_ms = now_ms;
        out_pkts.push(tx::get_item(1, slot)); // BAG_BOX = 1
        (false, lbl)
    }

    fn step_sell_trash(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = "Bán rác hành trang".to_string();
        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            self.sell_attempt_start_ms = 0;
            self.sell_last_slot = None;
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, lbl);
        }
        if !p.auto_sell_trash {self.sell_last_slot=None;self.sell_key=None;st.shop_open=false;return (true,lbl);}
        if self.sell_attempt_start_ms == 0 {
            self.sell_attempt_start_ms = now_ms;
        } else if now_ms - self.sell_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
            self.sell_attempt_start_ms = 0;
            self.sell_last_slot = None;
            self.sell_blocked_until_ms = now_ms + 60_000;
            st.shop_open = false;
            return (true, lbl);
        }
        if let Some((stype, sid)) = st.pending_sale_confirm.take() {
            self.last_shop_act_ms = now_ms;
            let valid=self.sell_last_slot.map(|(slot,_,_,_)|slot as i16==sid).unwrap_or(false)
                && stype==1 && sid>=0 && sid<=127 && self.sell_key.is_some() && st.shop_open
                && st.bag.get(sid as usize).and_then(|it|it.as_ref()).map(|it|
                    !self.gear.reserved(it.template_id,p) && crate::bot::ks_gear::key(Some(it))==self.sell_key
                    && !crate::bot::combat::is_skh_slot(it) && crate::bot::combat::item_star_count(it)<p.min_keep_stars
                    && (0..=4).contains(&world.item_type(it.template_id))).unwrap_or(false);
            self.sell_key=None;
            if valid && p.auto_sell_trash {out_pkts.push(tx::sale_item(1,stype,sid));}
            return (false, lbl);
        }
        let Some((slot, tpl_id, qty)) =
            find_trash_slot_filtered(st, p, world, &self.gear, &mut self.unsellable_until_ms, now_ms)
        else {
            st.shop_open = false;
            self.sell_attempt_start_ms = 0;
            self.sell_last_slot = None;
            return (true, lbl);
        };
        if st.shop_open {
            if now_ms - self.last_shop_act_ms < 600 {
                return (false, lbl);
            }
            if let Some((before,id,n,_))=self.sell_last_slot {
                if (before,id,n)!=(slot,tpl_id,qty) {self.sell_attempt_start_ms=now_ms;}
            }
            match self.sell_last_slot {
                Some((ps, pt, pq, tries)) if ps == slot && pt == tpl_id && pq == qty => {
                    if tries >= 3 {
                        self.unsellable_until_ms
                            .insert((slot, tpl_id), now_ms + STUCK_SLOT_BLACKLIST_MS);
                        self.sell_last_slot = None;
                        return (false, lbl);
                    }
                    self.sell_last_slot = Some((slot, tpl_id, qty, tries + 1));
                }
                _ => {
                    self.sell_last_slot = Some((slot, tpl_id, qty, 1));
                }
            }
            self.last_shop_act_ms = now_ms;
            self.sell_key=crate::bot::ks_gear::key(st.bag[slot as usize].as_ref());
            out_pkts.push(tx::sale_item(0, 1, slot as i16));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop"]).unwrap_or(0);
            out_pkts.push(if menu.use_cmd22 {
                tx::menu(menu.npc_id as i8, idx as i8, 0)
            } else {
                tx::confirm_menu(menu.npc_id, idx as i8)
            });
            return (false, lbl);
        }
        self.approach_and_open_npc(st, SANTA_NPC_ID, now_ms, out_pkts);
        (false, lbl)
    }
}

pub fn should_start_gold_bar_batch(enabled: bool, active: bool, coins: i64, threshold: i64) -> bool {
    enabled && coins >= GOLD_BAR_STOP_BALANCE && (active || coins >= threshold)
}
fn has_gold_bar_room(st: &SessionState) -> bool {
    st.free_bag_slots() > 0 || st.bag.iter().flatten().any(|it| it.template_id == ITEM_GOLD_BAR && it.quantity > 0)
}
fn gold_bar_coin_price(st: &SessionState) -> Option<i32> {
    st.shop_items.iter().find(|it| it.template_id == ITEM_GOLD_BAR && it.buy_coin > 0 && !it.is_buy_spec && it.buy_spec <= 0).map(|it| it.buy_coin)
}

pub fn is_tdlt_name(name: &str) -> bool {
    let folded = fold_vi(name);
    folded.starts_with("tdlt") || folded.contains("tudongluyentap")
}
pub fn find_tdlt_22_offer(st: &SessionState, world: &SharedWorld, preferred: i16) -> Option<i16> {
    let valid = |it: &&crate::state::ShopItemEntry| it.buy_coin<=0 && it.buy_gold == TDLT_GEM_PRICE
        && !it.is_buy_spec && it.buy_spec <= 0
        && { let name = world.item_name(it.template_id);
            is_tdlt_name(&name) || (name.trim().is_empty() && is_tdlt_item_id(it.template_id)) };
    st.shop_items.iter().filter(valid).min_by_key(|it| (it.template_id != preferred, it.tab)).map(|it| it.template_id)
}
fn find_santa_shop_menu(options: &[String],tdlt:bool) -> Option<usize> {
    let mut generic = None;
    for (i, name) in options.iter().enumerate() {
        let c = fold_vi(name);
        if tdlt && (c.contains("muatdlt") || c.contains("muatudongluyentap") || c == "tdlt" || c == "tudongluyentap") { return Some(i); }
        if generic.is_none() && (c.contains("cuahang") || matches!(c.as_str(), "shop" | "mua" | "muado" | "muavatpham")) {
            generic = Some(i);
        }
    }
    generic
}


#[path = "shop_bag_passive.rs"]
mod passive;

#[cfg(test)]
#[path = "shop_bag_tests.rs"]
mod tests;
