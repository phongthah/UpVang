// KS gear transaction: use the ordinary -40 BAG_BODY/BODY_BAG moves, never drop.
use std::collections::{BTreeMap, HashSet};
use crate::bot::profile::TrainProfile;
use crate::proto::{codec::Packet, tx};
use crate::state::{ItemSlot, SessionState};
use crate::world::shared::SharedWorld;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    id: i16,
    options: Vec<(i16, i32)>,
}
pub fn key(item: Option<&ItemSlot>) -> Option<Key> {
    let i = item.filter(|i| i.quantity > 0)?;
    let mut options: Vec<_> = i.options.iter().map(|o| (o.id, o.param)).collect();
    options.sort_unstable();
    Some(Key { id: i.template_id, options })
}
fn has_id(k: &Option<Key>, id: i16) -> bool { k.as_ref().map(|k| k.id == id).unwrap_or(false) }
fn unique(items: &[Option<ItemSlot>], target: &Option<Key>) -> Option<usize> {
    target.as_ref()?;
    let mut found = None;
    for (i, it) in items.iter().enumerate().take(128) {
        if key(it.as_ref()) == *target {
            if found.is_some() { return None; }
            found = Some(i);
        }
    }
    found
}
fn wearable(t: i8) -> bool { (0..=5).contains(&t) || matches!(t, 11 | 23 | 32 | 35) }

fn count_id(st:&SessionState, id:i16)->usize {
    st.bag.iter().chain(st.body.iter()).flatten().filter(|it|it.template_id==id && it.quantity>0).count()
}
fn matches_key(st:&SessionState, actual:&Option<Key>, target:&Option<Key>, single:bool)->bool {
    actual==target || (single && target.as_ref().map(|k|has_id(actual,k.id) && count_id(st,k.id)==1).unwrap_or(false))
}
struct Change { original: Option<Key>, expected: Option<Key>, original_single:bool }
struct Pending { singles:Vec<bool>, target_single:bool, before: Vec<Option<Key>>, expected: Option<Key>, slot: usize, wear: bool, sent: i64 }

#[derive(Default)]
pub struct KsGear {
    changes: BTreeMap<usize, Change>,
    pending: Option<Pending>,
    next_at: i64,
    last_blocked: Option<i64>,
    pub notice: Option<String>,
}
impl KsGear {
    fn blocked(&mut self, now:i64, message:&str) {
        if self.last_blocked.map_or(true, |t| now-t>=15000) {
            self.notice=Some(message.into());
            self.last_blocked=Some(now);
        }
    }
    pub fn busy(&self) -> bool { self.pending.is_some() }
    pub fn reserved(&self, id: i16, p: &TrainProfile) -> bool {
        (p.ks_gear_enabled && (p.ks_wear_ids.contains(&id) || p.ks_remove_ids.contains(&id)))
            || self.changes.values().any(|c| has_id(&c.original,id) || has_id(&c.expected,id))
            || self.pending.as_ref().map(|q| has_id(&q.expected,id) || q.before.iter().any(|k| has_id(k,id))).unwrap_or(false)
    }
    fn send(&mut self, st: &SessionState, slot: usize, wear: bool, expected: Option<Key>, now: i64, out: &mut Vec<Packet>) {
        self.notice = Some(format!("KS: gửi lệnh {} từ ô {}",if wear {"mặc"} else {"cởi"},slot));
        self.pending = Some(Pending {
            singles:st.body.iter().map(|it|it.as_ref().map(|i|count_id(st,i.template_id)==1).unwrap_or(false)).collect(),
            target_single:expected.as_ref().map(|k|count_id(st,k.id)==1).unwrap_or(false), before: st.body.iter().map(|i| key(i.as_ref())).collect(), expected, slot, wear, sent: now });
        out.push(tx::get_item(if wear { 4 } else { 5 }, slot as i8));
    }
    pub fn tick(&mut self, st: &SessionState, p: &TrainProfile, world: &SharedWorld, active: bool, now: i64, allow: bool, out: &mut Vec<Packet>) {
        if st.body.is_empty() || st.bag.is_empty() {
            if self.pending.as_ref().map(|q| now - q.sent >= 8000).unwrap_or(false) {
                self.pending = None;
                self.next_at = now + 2500;
            }
            return;
        }
        if let Some(q) = self.pending.take() {
            let idx = if q.wear { unique(&st.body, &q.expected).or_else(|| if q.target_single {
                st.body.iter().position(|it|matches_key(st,&key(it.as_ref()),&q.expected,true))
            } else {None}) } else { Some(q.slot) };
            let ack = idx.filter(|&i| i < st.body.len() && i < q.before.len() && matches_key(st,&key(st.body[i].as_ref()),&q.expected,q.target_single) && q.before[i] != key(st.body[i].as_ref()));
            if let Some(i) = ack {
                let c = self.changes.entry(i).or_insert(Change { original: q.before[i].clone(), expected: None, original_single:q.singles[i] });
                self.notice=Some(format!("KS: máy chủ xác nhận {} ở ô {}", if q.wear {"mặc"} else {"cởi"},i));
                c.expected = key(st.body[i].as_ref());
                if matches_key(st,&c.expected,&c.original,c.original_single) { self.changes.remove(&i); }
                self.next_at = now + 750;
            } else if now - q.sent >= 8000 {
                self.notice=Some("KS: chưa có xác nhận, kiểm tra lại trang bị".into());
                self.next_at = now + 2500;
            } else { self.pending = Some(q); }
            return;
        }
        if !allow || now < self.next_at { return; }
        if !active || !p.ks_gear_enabled {
            // Clone the small action plan to allow sending while iterating.
            let plan: Vec<_> = self.changes.iter().map(|(&i,c)| (i,c.original.clone(),c.expected.clone(),c.original_single)).collect();
            for (i, original, expected, single) in plan {
                if i >= st.body.len() || i > 127 { continue; }
                let current = key(st.body[i].as_ref());
                if matches_key(st,&current,&original,single) { self.changes.remove(&i); continue; }
                if current != expected { continue; } // User changed this slot manually.
                let old = unique(&st.bag,&original).or_else(|| if single && original.is_some() {
                    st.bag.iter().take(128).position(|it|matches_key(st,&key(it.as_ref()),&original,true))
                } else {None});
                if original.is_some() && old.is_none() { continue; }
                if current.is_some() {
                    if st.free_bag_slots() > 0 { self.send(st,i,false,None,now,out); return; }
                } else if let Some(slot) = old {
                    self.send(st,slot,true,key(st.bag[slot].as_ref()),now,out); return;
                }
            }
            return;
        }
        for (i, item) in st.body.iter().enumerate().take(128) {
            let Some(it) = item.as_ref() else { continue; };
            if !p.ks_remove_ids.contains(&it.template_id) || p.ks_wear_ids.contains(&it.template_id) { continue; }
            if self.changes.get(&i).map(|c| c.expected != key(Some(it))).unwrap_or(false) { continue; }
            if st.bag.iter().any(|b| key(b.as_ref()) == key(Some(it))) {
                self.blocked(now,"KS: trùng trang bị cùng chỉ số, tạm bỏ qua"); continue;
            }
            if st.free_bag_slots()==0 { self.blocked(now,"KS: cần chừa ô trống để cởi đồ"); return; }
            if st.free_bag_slots() > 0 { self.send(st,i,false,None,now,out); return; }
        }
        let mut seen = HashSet::new();
        for &id in &p.ks_wear_ids {
            let Some(it) = st.body.iter().chain(st.bag.iter()).flatten().find(|i| i.template_id == id && i.quantity > 0) else { continue; };
            let t = world.item_type(id);
            if !wearable(t) || !seen.insert(t) { continue; }
            if st.body.iter().flatten().any(|i| i.template_id == id && i.quantity > 0) { continue; }
            let target = key(Some(it));
            let Some(slot) = unique(&st.bag, &target) else { continue; };
            if let Some((i, equipped)) = st.body.iter().enumerate().find(|(_,i)| i.as_ref().map(|i| world.item_type(i.template_id) == t).unwrap_or(false)) {
                if i > 127 || self.changes.get(&i).map(|c| c.expected != key(equipped.as_ref())).unwrap_or(false) { continue; }
                if st.bag.iter().any(|b| key(b.as_ref()) == key(equipped.as_ref())) { continue; }
                if st.free_bag_slots() > 0 { self.send(st,i,false,None,now,out); return; }
                continue;
            }
            self.send(st,slot,true,target,now,out); return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ItemOption;
    use crate::world::shared::ItemTemplateMeta;
    use std::path::Path;

    fn item(id: i16, slot: i8, param: i32) -> ItemSlot {
        ItemSlot { template_id: id, index_ui: slot, quantity: 1, options: vec![ItemOption { id: 0, param }] }
    }
    #[test]
    fn replaces_and_restores_original_after_ack() {
        let world = SharedWorld::load(Path::new("."));
        {
            let mut meta = world.meta.write().unwrap();
            for id in [100, 101] {
                meta.items.insert(id, ItemTemplateMeta { id, item_type: 5, gender: 3, name: "test".into(), str_require: 0, icon_id: 0 });
            }
        }
        let mut p = TrainProfile::default();
        p.ks_gear_enabled = true;
        p.ks_wear_ids = vec![101];
        let mut st = SessionState::default();
        st.body = vec![Some(item(100,0,25))];
        st.bag = vec![Some(item(101,0,1)), None, Some(item(100,2,10))];
        let mut g = KsGear::default();
        let mut out = Vec::new();
        g.tick(&st,&p,&world,true,1000,true,&mut out);
        assert_eq!(out[0].data, vec![5,0]); assert!(g.reserved(100,&p));
        out.clear();
        g.tick(&st,&p,&world,true,1100,true,&mut out); assert!(out.is_empty());
        st.body[0] = None; st.bag[1] = Some(item(100,1,25));
        g.tick(&st,&p,&world,true,1200,true,&mut out);
        g.tick(&st,&p,&world,true,2000,true,&mut out); assert_eq!(out[0].data,vec![4,0]); out.clear();
        st.body[0] = Some(item(101,0,1)); st.bag[0] = None;
        g.tick(&st,&p,&world,true,2100,true,&mut out);
        g.tick(&st,&p,&world,false,3000,true,&mut out); assert_eq!(out[0].data,vec![5,0]); out.clear();
        st.body[0] = None; st.bag[0] = Some(item(101,0,1));
        g.tick(&st,&p,&world,false,3100,true,&mut out);
        g.tick(&st,&p,&world,false,4000,true,&mut out);
        assert_eq!(out[0].data,vec![4,1]); out.clear(); // correct original, not same ID with different options
        st.body[0] = Some(item(100,0,25)); st.bag[1] = None;
        g.tick(&st,&p,&world,false,4100,true,&mut out);
        g.tick(&st,&p,&world,false,5000,true,&mut out); assert!(out.is_empty()); assert!(!g.reserved(100,&p));
    }
    #[test]
    fn avatar_682_restores_when_server_rewrites_options() {
        let world=SharedWorld::load(Path::new("."));
        let mut p=TrainProfile::default(); p.ks_gear_enabled=true; p.ks_remove_ids=vec![682];
        let mut st=SessionState::default();st.body=vec![Some(item(682,0,1))];st.bag=vec![None];
        let mut g=KsGear::default();let mut out=vec![];
        g.tick(&st,&p,&world,true,1000,true,&mut out);
        assert_eq!(out.pop().unwrap().data,vec![5,0]);
        st.body[0]=None;st.bag[0]=Some(item(682,0,2));
        g.tick(&st,&p,&world,true,1200,true,&mut out);
        g.tick(&st,&p,&world,false,2200,true,&mut out);
        assert_eq!(out.pop().unwrap().data,vec![4,0]);
        st.body[0]=Some(item(682,0,3));st.bag[0]=None;
        g.tick(&st,&p,&world,false,2500,true,&mut out);
        assert!(g.changes.is_empty() && !g.busy());
    }
    #[test]
    fn full_bag_and_off_do_not_remove_gear() {
        let world = SharedWorld::load(Path::new("."));
        let mut st = SessionState::default();
        st.body = vec![Some(item(0,0,1))];
        st.bag = vec![Some(item(12,0,1))];
        let mut p = TrainProfile::default(); p.ks_gear_enabled = true; p.ks_remove_ids = vec![0];
        let mut g=KsGear::default(); let mut out=Vec::new();
        g.tick(&st,&p,&world,true,1000,true,&mut out); assert!(out.is_empty());
        st.bag.push(None);
        g.tick(&st,&p,&world,false,2000,true,&mut out); assert!(out.is_empty());
        g.tick(&st,&p,&world,true,3000,true,&mut out); assert_eq!(out[0].data,vec![5,0]);
    }
}
