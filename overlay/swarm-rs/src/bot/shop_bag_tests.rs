use super::*;
use crate::bot::profile::{ITEM_PORATA_1, ITEM_PORATA_3, ITEM_TDLT_2, ITEM_TDLT_3};
use crate::state::{NpcState, ShopItemEntry};
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx::handle_packet;
use crate::state::{ItemOption, ItemSlot};
use crate::world::shared::ItemTemplateMeta;
use std::path::Path;

#[test]
fn potential_upgrade_batching() {
    assert_eq!(ShopBagRunner::decide_potential("balanced", 80_000_000, 1000, 50_000, 2000, 0, 0, 0), Some((0, 100)));
    assert_eq!(ShopBagRunner::decide_potential("sd_first", 5_000_000, 50_000, 50_000, 2000, 0, 0, 0), Some((2, 10)));
    assert_eq!(ShopBagRunner::decide_potential("custom", 5_000_000, 200_000, 200_000, 10_000, 100_000, 100_000, 5000), None);
}

#[test]
fn porata_fusion_picks_highest_tier_and_guards_against_unfuse() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.char_id = 777;
    st.map_entered_ms = 1000;
    st.is_fused = false;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_PORATA_1, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: ITEM_PORATA_3, quantity: 1, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_fusion_porata = true;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
    assert!(out.is_empty());

    runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 10_000, &mut out);
    assert!(out.is_empty());

    let mut w = Writer::with_capacity(8);
    w.write_i8(4);
    w.write_i32(777);
    let replies = handle_packet(&Packet { cmd: 125, data: w.into_bytes() }, &mut st, &world, 11_000);
    assert!(st.is_fused);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].cmd, 125);
    assert_eq!(replies[0].data, vec![4]);

    runner.tick_passive(&mut st, &p, &world, 30_000, &mut out);
    assert!(out.is_empty());

    let mut w2 = Writer::with_capacity(8);
    w2.write_i8(1);
    w2.write_i32(777);
    let _ = handle_packet(&Packet { cmd: 125, data: w2.into_bytes() }, &mut st, &world, 31_000);
    assert!(!st.is_fused);
    runner.tick_passive(&mut st, &p, &world, 32_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);
}

#[test]
fn auto_drop_protects_valuables_and_completes_cmd_minus_43_confirm() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Ao".into(), str_require: 0, icon_id: 1 });
        m.items.insert(225, ItemTemplateMeta { id: 225, item_type: 27, gender: 3, name: "Manh".into(), str_require: 0, icon_id: 2 });
    }
    let mut st = SessionState::default();
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_GOLD_BAR, quantity: 5, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 0, quantity: 1, options: vec![ItemOption { id: 127, param: 0 }] }),
        Some(ItemSlot { index_ui: 2, template_id: 225, quantity: 3, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_drop_items = true;
    p.drop_item_ids = vec![ITEM_GOLD_BAR, 0, 225];
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    st.pending_drop_confirms.push_back((1, 0, 2));
    runner.tick_passive(&mut st, &p, &world, 1500, &mut out);
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 where=0");
    st.pending_drop_confirms.push_back((1, 1, 2));
    runner.tick_passive(&mut st, &p, &world, 1600, &mut out);
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 without pending_drop_slot");

    runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![1, 1, 2]);

    let mut w = Writer::with_capacity(16);
    w.write_i8(1);
    w.write_i8(1);
    w.write_i8(2);
    w.write_utf("Ban co muon vut?");
    let _ = handle_packet(&Packet { cmd: -43, data: w.into_bytes() }, &mut st, &world, 2100);
    assert_eq!(st.pending_drop_confirms.back().copied(), Some((1, 1, 2)));
    st.pending_drop_confirms.push_back((0, 0, 1)); // unrelated reply cannot overwrite the real one

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 2200, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![2, 1, 2]);
}

#[test]
fn auto_use_items_respects_buff_icon_and_interval() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(381, ItemTemplateMeta { id: 381, item_type: 29, gender: 3, name: "Cuong No".into(), str_require: 0, icon_id: 2754 });
        m.items.insert(999, ItemTemplateMeta { id: 999, item_type: 27, gender: 3, name: "NoIcon".into(), str_require: 0, icon_id: -1 });
    }
    let mut st = SessionState::default();
    st.map_entered_ms = 1000;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_PORATA_1, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 381, quantity: 5, options: vec![] }),
        Some(ItemSlot { index_ui: 2, template_id: 999, quantity: 5, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_use_items = true;
    p.use_item_ids = vec![ITEM_PORATA_1, 381, 999];
    p.use_item_interval_sec = 30;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    st.item_times.insert(2754, 60_000);
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 4000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 2]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 20_000, &mut out);
    assert!(out.is_empty());

    runner.tick_passive(&mut st, &p, &world, 34_500, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 2]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 61_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    p.use_item_interval_sec = 600;
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 70_000, &mut out);
    assert!(out.is_empty());
    runner.tick_passive(&mut st, &p, &world, 76_500, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);
}

#[test]
fn drop_id_zero_and_changed_slot_is_not_confirmed() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        for id in [0, 225] {
            m.items.insert(id, ItemTemplateMeta { id, item_type: 0, gender: 0, name: "test".into(), str_require: 0, icon_id: 1 });
        }
    }
    let mut st = SessionState::default();
    st.bag = vec![Some(ItemSlot { index_ui: 0, template_id: 0, quantity: 1, options: vec![] })];
    let mut p = TrainProfile::default(); p.auto_drop_items = true; p.drop_item_ids=vec![0,225];
    let mut runner=ShopBagRunner::default(); let mut out=vec![];
    runner.tick_passive(&mut st,&p,&world,1000,&mut out);
    assert_eq!(out[0].data,vec![1,1,0]); out.clear();
    st.bag[0].as_mut().unwrap().template_id=225;
    st.pending_drop_confirms.push_back((1,1,0));
    runner.tick_passive(&mut st,&p,&world,1100,&mut out); assert!(out.is_empty());
    p.ks_gear_enabled=true; p.ks_wear_ids=vec![225];
    runner.tick_passive(&mut st,&p,&world,15000,&mut out); assert!(out.is_empty());
}

#[test]
fn santa_22_gem_offer_never_buys_wrong_price_or_currency() {
    let world = SharedWorld::load(Path::new("."));
    let offer = |id, gold, spec| crate::state::ShopItemEntry {
        tab: 0, template_id: id, buy_coin: 0, buy_gold: gold,
        is_buy_spec: spec, icon_spec: 0, buy_spec: if spec {22} else {0}, options: vec![],
    };
    let mut st = SessionState::default();
    st.shop_items = vec![offer(ITEM_TDLT,30,false), offer(999,22,false), offer(ITEM_TDLT_3,22,true)];
    assert_eq!(find_tdlt_22_offer(&st,&world,ITEM_TDLT),None);
    st.shop_items.push(offer(ITEM_TDLT_2,22,false));
    assert_eq!(find_tdlt_22_offer(&st,&world,ITEM_TDLT),Some(ITEM_TDLT_2));
}

#[test]
fn tdlt_renew_at_zero_direct_santa_shop_and_confirm_timer() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(1523, ItemTemplateMeta { id: 1523, item_type: 27, gender: 3, name: "TĐLT".into(), str_require: 0, icon_id: 4387 });
    }
    let mut st = SessionState::default();
    st.map_id = 29;
    st.luong = 50;
    st.bag = vec![None, None];
    st.item_times.insert(4387, 10_000);
    let mut p = TrainProfile::default();
    p.train_mode = "tdlt".into();
    p.auto_buy_tdlt = true;
    p.use_tdlt_if_have = false;
    p.auto_buy_charm = false;
    p.auto_store_house = false;
    p.auto_sell_trash = false;
    let mut runner = ShopBagRunner::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();
    let before_exp = crate::bot::combat::is_tdlt_active(&st, 9999);
    let at_exp = crate::bot::combat::is_tdlt_active(&st, 10000);
    assert!(before_exp && !at_exp);
    assert_eq!(runner.detect_task(&st,&p,&world,before_exp,9999,&mut out), BagShopTask::None);
    assert_eq!(runner.detect_task(&st,&p,&world,at_exp,10000,&mut out), BagShopTask::BuyTdlt);
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,10000,&mut out);
    assert!(!done && nav.target_map == Some(SANTA_MAP_ID) && nav.capsule.prefer_special);
    assert!(out.is_empty());
    // Simulated arrival; Santa responds with shop directly, no intermediate menu.
    st.map_id = SANTA_MAP_ID;
    st.npcs.push(crate::state::NpcState { template_id: SANTA_NPC_ID, status: 0, x: st.cx, y: st.cy });
    nav.cancel();
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,11000,&mut out);
    assert!(!done);
    assert_eq!(out.len(),1);
    assert_eq!(out[0].cmd,tx::open_menu(SANTA_NPC_ID as i16).cmd);
    out.clear();
    st.shop_open = true;
    st.shop_type = 0;
    st.shop_items.push(crate::state::ShopItemEntry { tab: 0, template_id: 1523, buy_coin: 0, buy_gold: 22, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] });
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,12000,&mut out);
    assert!(!done && out.len()==1);
    let expected=tx::buy_item(1,1523,0);
    assert_eq!((out[0].cmd,&out[0].data), (expected.cmd,&expected.data));
    out.clear();
    // No duplicate buy request before the server confirms.
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,13000,&mut out);
    assert!(!done && out.is_empty());
    st.luong -= 22;
    st.bag[0] = Some(ItemSlot { index_ui: 0, template_id: 1523, quantity: 1, options: vec![] });
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,14000,&mut out);
    assert!(!done && out.len()==1);
    assert_eq!(out[0].data, tx::use_item(0,1,0,-1).data);
    out.clear();
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,15000,&mut out);
    assert!(!done && out.is_empty());
    st.bag[0] = None;
    st.item_times.insert(4387,200000);
    let (done, _) = runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,16000,&mut out);
    assert!(done && out.is_empty());
    // No new purchase while the server's new timer is active.
    assert_eq!(runner.detect_task(&st,&p,&world,true,16001,&mut out),BagShopTask::None);
    assert!(out.is_empty());
}

#[test]
fn drop_recovers_after_timeout_and_growing_stacks_for_four_hours() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m=world.meta.write().unwrap();
        for id in [225,226] {
            m.items.insert(id, ItemTemplateMeta { id, item_type:27, gender:3, name:"Manh".into(), str_require:0, icon_id:1 });
        }
    }
    let mut st=SessionState::default();
    let item=|id| ItemSlot { index_ui:0, template_id:id, quantity:1, options:vec![] };
    st.bag=vec![Some(item(225))];
    let mut p=TrainProfile::default(); p.auto_drop_items=true; p.drop_item_ids=vec![225,226];
    let mut runner=ShopBagRunner::default(); let mut out=Vec::new();
    runner.tick_auto_drop(&mut st,&p,&world,1000,&mut out,true);
    assert_eq!(out[0].data,vec![1,1,0]); out.clear();
    st.bag[0].as_mut().unwrap().quantity=50;
    st.pending_drop_confirms.push_back((1,1,0));
    st.pending_drop_confirms.push_back((1,1,0));
    runner.tick_auto_drop(&mut st,&p,&world,1500,&mut out,true);
    assert_eq!(out.len(),1);
    assert_eq!(out[0].data,vec![2,1,0]); out.clear();
    runner.tick_auto_drop(&mut st,&p,&world,4000,&mut out,true);
    assert!(runner.drop_pending() && out.is_empty());
    runner.tick_auto_drop(&mut st,&p,&world,13000,&mut out,true);
    assert!(!runner.drop_pending() && out.is_empty());
    st.pending_drop_confirms.push_back((1,1,0));
    runner.tick_auto_drop(&mut st,&p,&world,14000,&mut out,true);
    assert!(out.is_empty());
    runner.tick_auto_drop(&mut st,&p,&world,17000,&mut out,true);
    assert_eq!(out.len(),1); out.clear();
    st.bag[0].as_mut().unwrap().template_id=226;
    st.pending_drop_confirms.push_back((1,1,0));
    runner.tick_auto_drop(&mut st,&p,&world,17500,&mut out,true);
    assert!(out.is_empty());
    for i in 0..240 {
        let t=30000+i*60000;
        st.bag[0]=Some(item(226));
        runner.tick_auto_drop(&mut st,&p,&world,t,&mut out,true);
        assert_eq!(out.len(),1); assert_eq!(out[0].data,vec![1,1,0]); out.clear();
        st.bag[0].as_mut().unwrap().quantity+=1;
        st.pending_drop_confirms.push_back((1,1,0));
        runner.tick_auto_drop(&mut st,&p,&world,t+300,&mut out,true);
        assert_eq!(out.len(),1); assert_eq!(out[0].data,vec![2,1,0]); out.clear();
        assert!(runner.drop_pending());
        if i % 2 == 0 { st.bag[0]=None; }
        else { st.bag[0].as_mut().unwrap().quantity-=1; }
        runner.tick_auto_drop(&mut st,&p,&world,t+400,&mut out,true);
        assert!(!runner.drop_pending() && out.is_empty());
    }
}

#[test]
fn discard_packet_removes_bag_slot_and_prevents_only_own_ground_item_pickup() {
    let world=SharedWorld::load(Path::new("."));
    world.meta.write().unwrap().items.insert(225, ItemTemplateMeta {
        id:225,item_type:0,gender:3,name:"Ao".into(),str_require:0,icon_id:1,
    });
    let mut st=SessionState::default();
    st.char_id=123;
    st.bag=vec![Some(ItemSlot {index_ui:0,template_id:225,quantity:1,options:vec![]})];
    let mut w=Writer::with_capacity(7);
    w.write_i8(0);w.write_i16(500);w.write_i16(10);w.write_i16(10);
    let _=handle_packet(&Packet {cmd:-18,data:w.into_bytes()},&mut st,&world,1000);
    assert!(st.bag[0].is_none());
    assert_eq!(st.items.len(),1);
    assert!(st.items[0].discarded_by_self);
    st.bag[0]=Some(ItemSlot{index_ui:0,template_id:682,quantity:1,options:vec![]});
    let _=handle_packet(&Packet{cmd:-18,data:vec![0,1,244,0,10,0,10]},&mut st,&world,1001);
    assert_eq!(st.bag[0].as_ref().unwrap().template_id,682);
    st.bag[0]=None;
    let mut p=TrainProfile::default();p.pick_all=true; p.auto_drop_items=true; p.drop_item_ids=vec![225];
    let mut stats=crate::bot::stats::TrainStatsTracker::default(); let mut out=Vec::new();
    let _=crate::bot::combat::try_pick_item(&st,&p,&world,&mut stats,true,false,&mut out);
    assert!(out.is_empty());
    let mut w=Writer::with_capacity(12);
    w.write_i16(501);w.write_i16(225);w.write_i16(10);w.write_i16(10);w.write_i32(-1);
    let _=handle_packet(&Packet {cmd:68,data:w.into_bytes()},&mut st,&world,1200);
    let _=crate::bot::combat::try_pick_item(&st,&p,&world,&mut stats,true,false,&mut out);
    assert_eq!(out.len(),1);
    assert_eq!(out[0].data,tx::pick_item(501).data);
}

#[test]
fn gold_bar_batch_continues_below_start_threshold_until_under_37m() {
    let world=SharedWorld::load(Path::new("."));
    let mut st=SessionState::default();
    st.map_id=SANTA_MAP_ID; st.xu=111_000_000; st.bag=vec![None,None];
    st.npcs.push(crate::state::NpcState { template_id:SANTA_NPC_ID,status:0,x:st.cx,y:st.cy });
    let mut p=TrainProfile::default();
    p.auto_buy_gold_bar=true; p.gold_bar_threshold=100_000_000;
    p.auto_store_house=false; p.auto_sell_trash=false; p.auto_buy_tdlt=false;
    let mut runner=ShopBagRunner::default(); let mut nav=Navigator::default(); let mut out=vec![];
    assert_eq!(runner.detect_task(&st,&p,&world,false,1000,&mut out),BagShopTask::BuyGoldBar);
    assert!(!runner.step_task(BagShopTask::BuyGoldBar,&mut st,&p,&world,&mut nav,1000,&mut out).0);
    assert_eq!(out[0].cmd,tx::open_menu(39).cmd); out.clear();
    st.shop_open=true; st.shop_type=0;
    st.shop_items.push(crate::state::ShopItemEntry { tab:0,template_id:ITEM_GOLD_BAR,buy_coin:37_000_000,buy_gold:0,is_buy_spec:false,icon_spec:0,buy_spec:0,options:vec![] });
    for (i, t) in [2000,4000,6000].iter().copied().enumerate() {
        let (done,_)=runner.step_task(BagShopTask::BuyGoldBar,&mut st,&p,&world,&mut nav,t,&mut out);
        assert!(!done && out.len()==1);
        assert_eq!(out[0].data,tx::buy_item(0,ITEM_GOLD_BAR,0).data); out.clear();
        st.xu-=37_000_000;
        // Currency update before the bag: must not send another order prematurely.
        assert!(!runner.step_task(BagShopTask::BuyGoldBar,&mut st,&p,&world,&mut nav,t+400,&mut out).0);
        assert!(out.is_empty());
        st.bag[0]=Some(ItemSlot { index_ui:0,template_id:ITEM_GOLD_BAR,quantity:i as i32+1,options:vec![] });
    }
    assert!(runner.step_task(BagShopTask::BuyGoldBar,&mut st,&p,&world,&mut nav,8000,&mut out).0);
    assert_eq!(st.xu,0); assert!(out.is_empty());
    assert_eq!(runner.detect_task(&st,&p,&world,false,9000,&mut out),BagShopTask::None);
    assert!(!should_start_gold_bar_batch(true,true,36_999_999,100_000_000));
    assert!(should_start_gold_bar_batch(true,true,37_000_000,100_000_000));
    assert!(!should_start_gold_bar_batch(false,true,111_000_000,100_000_000));
}

#[test]
fn tdlt_zero_minutes_triggers_buy_even_when_bag_full_with_correct_currency() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.luong = 0;
    st.luong_khoa = 15; // Hồng Ngọc only
    // Full bag containing #521 with 0 minutes left
    st.bag = vec![Some(ItemSlot {
        index_ui: 0,
        template_id: ITEM_TDLT,
        quantity: 1,
        options: vec![ItemOption { id: 9, param: 0 }],
    })];
    st.shop_items = vec![
        ShopItemEntry { tab: 0, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 1, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
        ShopItemEntry { tab: 1, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 0, is_buy_spec: true, icon_spec: 7743, buy_spec: 1, options: vec![] },
    ];
    let mut p = TrainProfile::default();
    p.train_mode = "tdlt".into();
    p.use_tdlt_if_have = true;
    p.auto_buy_tdlt = true;


    st.can_auto_play=true;
    assert!(!st.is_tdlt_active(5000));
    let mut runner=ShopBagRunner::default();
    let mut out=vec![];
    assert_eq!(runner.detect_task(&st,&p,&world,false,5000,&mut out),BagShopTask::None);
    st.luong=22;
    assert_eq!(runner.detect_task(&st,&p,&world,false,6000,&mut out),BagShopTask::BuyTdlt);
    assert!(out.is_empty());
    assert!(find_tdlt_22_offer(&st,&world,ITEM_TDLT).is_none());
}

#[test]
fn tdlt_buy_approaches_santa_bounded() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.cx = 80;
    st.cy = 336;
    st.luong = 22;
    st.luong_khoa = 20;
    st.bag = vec![None, None];
    st.npcs.push(NpcState { template_id: SANTA_NPC_ID, status: 1, x: 520, y: 336 });
    let mut p = TrainProfile::default();
    p.train_mode = "tdlt".into();
    p.auto_buy_tdlt = true;

    let mut runner = ShopBagRunner::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();
    // Approach Santa must step <= 96px (no raw 440px teleport causing RESET_POINT)
    let (done0, _) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 1000, &mut out);
    assert!(!done0);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -7);
    assert!((st.cx - 80).abs() <= 96, "Santa approach must be bounded <= 96px, got cx={}", st.cx);

}

#[test]
fn stuck_trash_and_full_chest_timeout_releases_goback() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(10, ItemTemplateMeta { id: 10, item_type: 0, gender: 0, name: "Ao Vai".into(), str_require: 0, icon_id: 1 });
    }
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.shop_open = true;
    st.bag = vec![Some(ItemSlot { index_ui: 0, template_id: 10, quantity: 1, options: vec![] })];
    let mut p = TrainProfile::default();
    p.auto_sell_trash = true;
    let mut runner = ShopBagRunner::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();

    // 3 failed sell attempts on unchanged slot 0 -> blacklists slot 0 -> releases SellTrash cleanly
    for i in 0..4 {
        let _ = runner.step_task(BagShopTask::SellTrash, &mut st, &p, &world, &mut nav, 1000 + i * 700, &mut out);
    }
    let (done, _) = runner.step_task(BagShopTask::SellTrash, &mut st, &p, &world, &mut nav, 5000, &mut out);
    assert!(done, "unsellable trash slot must blacklist and release task so acc can goback");
}

#[test]
fn partial_shop_packet_never_publishes_a_price() {
    use crate::proto::{codec::Reader, rx_shop::handle_shop_open};
    let mut st=SessionState::default();
    let data=[0,1,0,0,1,2,9,0,0,0,0,0,0,0,22,0,0,0];
    handle_shop_open(&mut Reader::new(&data),&mut st).unwrap();
    assert!(st.shop_open && st.shop_items.len()==1);
    let mut bad=data;
    bad[4]=2;
    assert!(handle_shop_open(&mut Reader::new(&bad),&mut st).is_err());
    assert!(!st.shop_open && st.shop_items.is_empty());
}

#[test]
fn profile_keeps_start_threshold_and_ks_settings() {
    let p=TrainProfile::from_wrapper_value(&serde_json::json!({"settings":{
        "ks_gear_enabled":true,"ks_remove_ids":[682],"drop_item_ids":[0,225],
        "auto_buy_gold_bar":true,"gold_bar_threshold":100_000_000
    }}));
    assert_eq!(p.gold_bar_threshold,100_000_000);
    assert!(p.auto_buy_gold_bar && p.ks_gear_enabled);
    assert_eq!(p.ks_remove_ids,vec![682]);
    assert_eq!(p.drop_item_ids,vec![0,225]);
    assert!(!should_start_gold_bar_batch(true,false,99_999_999,p.gold_bar_threshold));
    assert!(should_start_gold_bar_batch(true,true,37_000_000,p.gold_bar_threshold));
    assert!(!should_start_gold_bar_batch(true,true,36_999_999,p.gold_bar_threshold));
}

#[test]
fn tdlt_intermediate_menu_and_stale_auto_flag() {
    let world=SharedWorld::load(Path::new("."));
    let mut st=SessionState::default();
    st.can_auto_play=true;
    st.map_id=SANTA_MAP_ID; st.luong=22; st.bag=vec![None];
    let mut w=Writer::with_capacity(4);
    w.write_i16(4387); w.write_i16(0);
    let _=handle_packet(&Packet{cmd:-106,data:w.into_bytes()},&mut st,&world,1000);
    assert!(!st.is_tdlt_active(1001));
    let mut p=TrainProfile::default(); p.auto_buy_tdlt=true;p.train_mode="tdlt".into();
    st.npcs.push(NpcState{template_id:39,status:1,x:st.cx,y:st.cy});
    let mut runner=ShopBagRunner::default(); let mut nav=Navigator::default(); let mut out=vec![];
    runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,2000,&mut out);
    assert_eq!(out.pop().unwrap().cmd,tx::open_menu(39).cmd);
    st.menu=Some(crate::state::MenuState{npc_id:39,chat:String::new(),options:vec!["Đóng".into(),"Cửa hàng".into()],is_magic_tree:false,use_cmd22:false});
    runner.step_task(BagShopTask::BuyTdlt,&mut st,&p,&world,&mut nav,3000,&mut out);
    assert_eq!(out.pop().unwrap().data,tx::confirm_menu(39,1).data);
    assert!(out.is_empty());
}

#[test]
fn ks_duplicate_and_sale_slot_replacement_do_not_send() {
    let world=SharedWorld::load(Path::new("."));
    let item=|id|ItemSlot{template_id:id,index_ui:0,quantity:1,options:vec![]};
    let mut st=SessionState::default();
    st.body=vec![Some(item(682))]; st.bag=vec![Some(item(682)),None];
    let mut p=TrainProfile::default(); p.ks_gear_enabled=true; p.ks_remove_ids=vec![682];p.auto_sell_trash=true;
    let mut runner=ShopBagRunner::default();let mut nav=Navigator::default();let mut out=vec![];
    runner.gear.tick(&st,&p,&world,true,1000,true,&mut out);
    assert!(out.is_empty());
    world.meta.write().unwrap().items.insert(10,ItemTemplateMeta{id:10,item_type:0,gender:0,name:"Ao".into(),str_require:0,icon_id:1});
    st.map_id=SANTA_MAP_ID; st.shop_open=true; st.bag[0]=Some(item(10));
    runner.step_task(BagShopTask::SellTrash,&mut st,&p,&world,&mut nav,2000,&mut out);
    assert_eq!(out.len(),1); out.clear();
    st.bag[0]=Some(item(682)); st.pending_sale_confirm=Some((1,0));
    runner.step_task(BagShopTask::SellTrash,&mut st,&p,&world,&mut nav,3000,&mut out);
    assert!(out.is_empty());
}
