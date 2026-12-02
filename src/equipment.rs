//! Raise reserve ammo for the active protagonist's owned conventional firearms.
//! Hashes: gta6master weapon_catalog.inc (MIT); NativeDB Scarlett 1.0.2.1.
//! No weapon grants, inventory-memory changes, auto-equipping or reload calls.
use crate::native::{Player,Session};

const HEALTH_GET:u64=0x158C3F087DC97878;
const CURRENT_WEAPON:u64=0x465FE2ABC5781BB4;
const VALID:u64=0xA30CCB4C6C838EE9;
const OWNED:u64=0x770BD74372134FD0;
const GUN:u64=0x114246A28FA41D68;
const AMMO_TYPE:u64=0xCD94608B80152C74;
const AMMO_MAX:u64=0x85DF36CC23E9EDD3;
const AMMO_GET:u64=0xAA86B93EC62DDFCE;
const AMMO_SET:u64=0xEE189281A02E1E0F;
pub(crate) const REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET,AMMO_SET];
pub(crate) const INSPECT_REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET];
pub(crate) const CURRENT_REQUIRED:&[u64]=&[HEALTH_GET,CURRENT_WEAPON,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET,AMMO_SET];
pub(crate) const CATEGORIES:[&str;8]=["Pistols","Revolvers","SMGs","Shotguns","Rifles","Marksman rifles","Sniper rifles","Machine guns"];

// PS5 candidate keys cross-checked at runtime with Scarlett's weapon natives.
// Only conventional firearms (categories 0..7), not throwables or gadgets.
#[derive(Clone,Copy)]
struct Firearm {hash:u32,name:&'static str,category:u8}
const GUNS:[Firearm;50]=[
    Firearm{hash:0x63701876,name:"Duke 1922",category:0},
    Firearm{hash:0x29EB8AE0,name:"Fairview Kalinga .50",category:0},
    Firearm{hash:0xB46F4EFE,name:"Girardi ES18",category:0},
    Firearm{hash:0x362C337E,name:"Girardi ES9",category:0},
    Firearm{hash:0x5875B5DC,name:"Klose K17",category:0},
    Firearm{hash:0x58A6DAA2,name:"Klose K17 MCD",category:0},
    Firearm{hash:0x9FCAD864,name:"Schlamm DRX",category:0},
    Firearm{hash:0xA0F6D6A7,name:"Scorpio Nipper .38",category:0},
    Firearm{hash:0x63900E61,name:"Duke Mustang .357",category:1},
    Firearm{hash:0xB0942FB7,name:"Hawk & Little .38",category:1},
    Firearm{hash:0x796A1F2A,name:"Hawk & Little Morgan",category:1},
    Firearm{hash:0xA96D4140,name:"Scorpio Akulus",category:1},
    Firearm{hash:0x40C2BFB8,name:"Wortham WCR1",category:1},
    Firearm{hash:0x78F78BAD,name:"AdB PD-90",category:2},
    Firearm{hash:0x5EA6E528,name:"BZI Vatra",category:2},
    Firearm{hash:0x3B209582,name:"Deever Tech DSG",category:2},
    Firearm{hash:0x42A2194A,name:"Schlamm DW-9",category:2},
    Firearm{hash:0x9B877501,name:"Vom Feuer VF5",category:2},
    Firearm{hash:0xEDDA1BF8,name:"Vom Feuer VF5C",category:2},
    Firearm{hash:0x241C85A2,name:"Wortham W-10",category:2},
    Firearm{hash:0x817F229B,name:"Zhang Wu Type 9",category:2},
    Firearm{hash:0x73C0E6BD,name:"Fortune & Son Gorse 425",category:3},
    Firearm{hash:0xF238661C,name:"Fortune & Son Moreland 850",category:3},
    Firearm{hash:0x2E40179C,name:"Girardi AZ1200",category:3},
    Firearm{hash:0xA4C51AAE,name:"Girardi Super400",category:3},
    Firearm{hash:0x218CBD7D,name:"Girardi Verro",category:3},
    Firearm{hash:0x8A47693C,name:"Goodwin Comshot 12",category:3},
    Firearm{hash:0x62315124,name:"Kozlov KVGA-12",category:3},
    Firearm{hash:0x6EE185AC,name:"Mason & Keen Longshot",category:3},
    Firearm{hash:0xDD26FA33,name:"Mason & Keen Shortstraw",category:3},
    Firearm{hash:0x3A7F4DE1,name:"Shrewsbury Drifter",category:3},
    Firearm{hash:0xF6A49C8C,name:"Shrewsbury Hobo",category:3},
    Firearm{hash:0xD20C3144,name:"AdB FRA",category:4},
    Firearm{hash:0x298D4E30,name:"Duke 556",category:4},
    Firearm{hash:0x1CDD313E,name:"Hillinger Heathen",category:4},
    Firearm{hash:0x01B42DD9,name:"Kozlov Hind",category:4},
    Firearm{hash:0x5DD5E66D,name:"Kozlov KZ-59",category:4},
    Firearm{hash:0xB371B958,name:"Vom Feuer VF-G1",category:4},
    Firearm{hash:0xE685E32F,name:"Hawk & Little Mediator",category:5},
    Firearm{hash:0xACBF3E81,name:"Hillinger M306",category:5},
    Firearm{hash:0xCF339C0D,name:"Hillinger M306 TMR",category:5},
    Firearm{hash:0x77080F3E,name:"Wortham W-14",category:5},
    Firearm{hash:0x5694B416,name:"Wortham W-22",category:5},
    Firearm{hash:0xF6F083A9,name:"Fairview FF-50",category:6},
    Firearm{hash:0x2F824957,name:"Fairview FF-SR",category:6},
    Firearm{hash:0x13A8DC79,name:"Fortune & Son Laird 350",category:6},
    Firearm{hash:0x3DB03763,name:"Shrewsbury SM-69",category:6},
    Firearm{hash:0xC4E9D4ED,name:"Shrewsbury SMS-01",category:6},
    Firearm{hash:0xD1882243,name:"AdB M350",category:7},
    Firearm{hash:0xF2FB85F4,name:"Goodwin LMG 6",category:7},
];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Target {ammo:u32,max:i32,weapon:u32}
fn merge(targets:&mut Vec<Target>,next:Target){
    if let Some(old)=targets.iter_mut().find(|t|t.ammo==next.ammo){
        if next.max>old.max{*old=next;}
    }else{targets.push(next);}
}
fn owned(s:&Session<'_>,p:Player,w:u32)->Result<bool,&'static str>{
    let [a,b]=p.ped.0;
    s.flag(OWNED,&[a,b,u64::from(w),0,0])
}
fn target(s:&Session<'_>,p:Player,w:u32)->Result<Option<Target>,&'static str>{
    if !s.flag(VALID,&[u64::from(w)])? || !owned(s,p,w)? || !s.flag(GUN,&[u64::from(w)])?{
        return Ok(None);
    }
    let [a,b]=p.ped.0;
    let ammo=s.scalar(AMMO_TYPE,&[a,b,u64::from(w)])?;
    if ammo==0{return Ok(None);}
    let mut max=-1i32;
    if !s.flag(AMMO_MAX,&[a,b,&mut max as *mut i32 as u64,u64::from(w)])? || max==0{
        return Ok(None);
    }
    if !(1..=100_000).contains(&max){return Err("Ammo capacity out of range; no further writes.");}
    Ok(Some(Target{ammo,max,weapon:w}))
}
fn current(s:&Session<'_>,p:Player,ammo:u32)->Result<i32,&'static str>{
    let [a,b]=p.ped.0;
    let amount=s.scalar(AMMO_GET,&[a,b,u64::from(ammo)])? as i32;
    if !(0..=1_000_000).contains(&amount){return Err("Invalid reserve ammo readback.");}
    Ok(amount)
}
pub(crate) fn max_owned(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    let mut targets=Vec::new();
    for w in GUNS{
        s.check_player(p)?;
        if let Some(t)=target(s,p,w.hash)?{merge(&mut targets,t);}
    }
    if targets.is_empty(){return Err("No owned catalog firearms with readable ammo capacity.");}
    apply_targets(s,p,&targets)
}
fn current_weapon(s:&Session<'_>,p:Player)->Result<Option<u32>,&'static str>{
    let [a,b]=p.ped.0;
    let mut weapon=0u32;
    if s.flag(CURRENT_WEAPON,&[a,b,&mut weapon as *mut u32 as u64,0,1])?
        && weapon!=0 && weapon!=u32::MAX{Ok(Some(weapon))}else{Ok(None)}
}
// Shared write path for all, selected, and currently equipped owned firearms.
// The setter raises reserve ammo and caps it in the game's own inventory path.
fn raise_target(s:&Session<'_>,p:Player,t:Target,minimum:i32,require_current:bool)->Result<bool,&'static str>{
    if !(1..=t.max).contains(&minimum){return Err("Requested reserve outside current capacity.");}
    s.check_player(p)?;
    if target(s,p,t.weapon)?!=Some(t){return Err("Owned firearm or ammo capacity changed; earlier writes may have applied.");}
    let before=current(s,p,t.ammo)?;
    if require_current && current_weapon(s,p)?!=Some(t.weapon){return Ok(false);}
    if before<minimum{
        s.check_player(p)?;
        let [a,b]=p.ped.0;
        // The fourth logical argument (reason) is zero in the upstream in-game test.
        invalidate();
        s.call(AMMO_SET,&[a,b,u64::from(t.ammo),minimum as u64,0],0)?;
        s.check_player(p)?;
        if current(s,p,t.ammo)?<minimum{return Err("Requested reserve not confirmed; earlier writes may have applied.");}
    }
    Ok(true)
}
fn apply_targets(s:&Session<'_>,p:Player,targets:&[Target])->Result<&'static str,&'static str>{
    // Validate every planned reserve before writing; overlapping ammo pools are merged.
    for t in targets{current(s,p,t.ammo)?;}
    for &t in targets{raise_target(s,p,t,t.max,false)?;}
    s.check_player(p)?;
    Ok("Selected readable owned firearm reserves verified at capacity.")
}
// Unarmed, melee, invalid or unsupported weapons are skipped rather than
// repeatedly calling an ambiguous current-weapon refill handler.
pub(crate) fn refill_current(s:&Session<'_>,p:Player)->Result<bool,&'static str>{
    s.preflight(CURRENT_REQUIRED)?;
    alive(s,p)?;
    let Some(w)=current_weapon(s,p)? else{return Ok(false);};
    let Some(t)=target(s,p,w)? else{return Ok(false);};
    let result=raise_target(s,p,t,t.max,true)?;
    s.check_player(p)?;
    Ok(result)
}
#[derive(Clone,Copy,Debug)]
enum State {Unknown,Unavailable,NotOwned,Owned,Reserve(i32,i32,u32)}
#[derive(Clone,Copy)]
struct View {player:Player,states:[State;GUNS.len()],at:std::time::Instant}
static VIEW:std::sync::Mutex<Option<View>>=std::sync::Mutex::new(None);
fn alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    let health=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if (1..=1_000_000).contains(&health){Ok(())}else{Err("Player dead or health unavailable.")}
}
pub(crate) fn category_len(category:u8)->usize{GUNS.iter().filter(|w|w.category==category).count()}
pub(crate) fn catalog_index(category:u8,ordinal:usize)->Option<u8>{
    GUNS.iter().enumerate().filter(|(_,w)|w.category==category).nth(ordinal).map(|(i,_)|i as u8)
}
pub(crate) fn weapon_hash(index:u8)->Option<u32>{GUNS.get(usize::from(index)).map(|w|w.hash)}
pub(crate) fn invalidate(){*VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;}
pub(crate) fn weapon_name(index:u8)->&'static str{GUNS.get(usize::from(index)).map_or("Unknown",|w|w.name)}
pub(crate) fn inspect(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    s.preflight(INSPECT_REQUIRED)?;
    alive(s,p)?;
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    let mut states=[State::Unknown;GUNS.len()];
    for (i,w) in GUNS.iter().enumerate(){
        s.check_player(p)?;
        states[i]=if !s.flag(VALID,&[u64::from(w.hash)])? || !s.flag(GUN,&[u64::from(w.hash)])?{State::Unavailable}
        else if !owned(s,p,w.hash)?{State::NotOwned}
        else if let Some(t)=target(s,p,w.hash)?{State::Reserve(current(s,p,t.ammo)?,t.max,t.ammo)}
        else{State::Owned};
    }
    s.check_player(p)?;
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(View{player:p,states,at:std::time::Instant::now()});
    Ok("Owned firearm catalog sampled; select a firearm to refill its reserve.")
}
pub(crate) fn state_label(player:Option<Player>,index:u8)->String{
    let view=(*VIEW.lock().unwrap_or_else(|e|e.into_inner())).filter(|v|Some(v.player)==player && v.at.elapsed()<std::time::Duration::from_secs(30));
    match view.and_then(|v|v.states.get(usize::from(index)).copied()){
        Some(State::Unavailable)=>"Sample: unavailable in current build".into(),
        Some(State::NotOwned)=>"Sample: not owned".into(),
        Some(State::Owned)=>"Sample: owned; reserve unavailable".into(),
        Some(State::Reserve(n,max,_))=>format!("Sample reserve: {n} / {max}"),
        _=>"Refresh owned firearms first".into(),
    }
}
// The menu can draft a reserve floor only from a fresh owned-weapon sample.
pub(crate) fn sampled_reserve(player:Option<Player>,index:u8)->Option<(i32,i32,u32)>{
    let view=(*VIEW.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|v|Some(v.player)==player&&v.at.elapsed()<std::time::Duration::from_secs(30))?;
    match view.states.get(usize::from(index))?{
        State::Reserve(amount,max,ammo)=>Some((*amount,*max,*ammo)),
        _=>None,
    }
}
pub(crate) fn adjust_reserve(value:i32,max:i32,direction:i32)->i32{
    (i64::from(value)+50*i64::from(direction.signum())).clamp(0,i64::from(max.max(0))) as i32
}
pub(crate) fn raise_selected(s:&Session<'_>,p:Player,index:u8,minimum:i32,expected_max:i32,expected_ammo:u32)->Result<&'static str,&'static str>{
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    let w=GUNS.get(usize::from(index)).ok_or("Unknown firearm index.")?;
    let (_,max,ammo)=sampled_reserve(Some(p),index).ok_or("Firearm sample expired; refresh catalog.")?;
    if max!=expected_max||ammo!=expected_ammo||!(1..=max).contains(&minimum){
        return Err("Reserve draft invalid or changed; refresh catalog.");
    }
    let t=target(s,p,w.hash)?.ok_or("Selected firearm no longer owned or reserve unavailable.")?;
    if t.max!=expected_max||t.ammo!=expected_ammo{
        invalidate();
        return Err("Ammo pool or capacity changed; refresh catalog.");
    }
    // Never lower an existing shared reserve, even if it changed after sampling.
    raise_target(s,p,t,minimum,false)?;
    s.check_player(p)?;
    Ok("Selected firearm reserve verified at or above requested amount.")
}
pub(crate) fn max_selected(s:&Session<'_>,p:Player,index:u8)->Result<&'static str,&'static str>{
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    let w=GUNS.get(usize::from(index)).ok_or("Unknown firearm index.")?;
    let t=target(s,p,w.hash)?.ok_or("Selected firearm not owned or reserve unavailable.")?;
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    apply_targets(s,p,&[t])
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn reserve_editor_stays_within_reported_capacity(){
        assert_eq!(adjust_reserve(0,120,1),50);
        assert_eq!(adjust_reserve(100,120,1),120);
        assert_eq!(adjust_reserve(10,120,-1),0);
        assert_eq!(adjust_reserve(i32::MAX,120,1),120);
        assert_eq!(adjust_reserve(10,0,1),0);
    }
    #[test] fn shared_ammo_uses_highest_reported_capacity(){
        let mut v=Vec::new();
        merge(&mut v,Target{ammo:1,max:50,weapon:10});
        merge(&mut v,Target{ammo:1,max:100,weapon:11});
        merge(&mut v,Target{ammo:1,max:20,weapon:12});
        merge(&mut v,Target{ammo:2,max:30,weapon:13});
        assert_eq!(v,vec![Target{ammo:1,max:100,weapon:11},Target{ammo:2,max:30,weapon:13}]);
    }
    #[test] fn catalog_contains_unique_nonzero_keys(){
        assert!(GUNS.iter().all(|w|w.hash!=0));
        for (i,w) in GUNS.iter().enumerate(){assert!(!GUNS[..i].iter().any(|old|old.hash==w.hash));}
        assert_eq!((0..8).map(category_len).sum::<usize>(),GUNS.len());
        for c in 0..8{assert!(catalog_index(c,category_len(c)).is_none());}
    }
}
