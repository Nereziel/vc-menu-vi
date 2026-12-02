//! Raise reserve ammo for the active protagonist's owned conventional firearms.
//! Hashes: gta6master weapon_catalog.inc (MIT); NativeDB Scarlett 1.0.2.1.
//! No weapon grants, inventory-memory changes, auto-equipping or reload calls.
use crate::native::{Player,Session};

const HEALTH_GET:u64=0x158C3F087DC97878;
const VALID:u64=0xA30CCB4C6C838EE9;
const OWNED:u64=0x770BD74372134FD0;
const GUN:u64=0x114246A28FA41D68;
const AMMO_TYPE:u64=0xCD94608B80152C74;
const AMMO_MAX:u64=0x85DF36CC23E9EDD3;
const AMMO_GET:u64=0xAA86B93EC62DDFCE;
const AMMO_SET:u64=0xEE189281A02E1E0F;
pub(crate) const REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET,AMMO_SET];

// PS5 candidate keys cross-checked at runtime with Scarlett's weapon natives.
// Only conventional firearms (categories 0..7), not throwables or gadgets.
const GUNS:[u32;50]=[
    0x63701876, // Duke 1922
    0x29EB8AE0, // Fairview Kalinga .50
    0xB46F4EFE, // Girardi ES18
    0x362C337E, // Girardi ES9
    0x5875B5DC, // Klose K17
    0x58A6DAA2, // Klose K17 MCD
    0x9FCAD864, // Schlamm DRX
    0xA0F6D6A7, // Scorpio Nipper .38
    0x63900E61, // Duke Mustang .357
    0xB0942FB7, // Hawk & Little .38
    0x796A1F2A, // Hawk & Little Morgan
    0xA96D4140, // Scorpio Akulus
    0x40C2BFB8, // Wortham WCR1
    0x78F78BAD, // AdB PD-90
    0x5EA6E528, // BZI Vatra
    0x3B209582, // Deever Tech DSG
    0x42A2194A, // Schlamm DW-9
    0x9B877501, // Vom Feuer VF5
    0xEDDA1BF8, // Vom Feuer VF5C
    0x241C85A2, // Wortham W-10
    0x817F229B, // Zhang Wu Type 9
    0x73C0E6BD, // Fortune & Son Gorse 425
    0xF238661C, // Fortune & Son Moreland 850
    0x2E40179C, // Girardi AZ1200
    0xA4C51AAE, // Girardi Super400
    0x218CBD7D, // Girardi Verro
    0x8A47693C, // Goodwin Comshot 12
    0x62315124, // Kozlov KVGA-12
    0x6EE185AC, // Mason & Keen Longshot
    0xDD26FA33, // Mason & Keen Shortstraw
    0x3A7F4DE1, // Shrewsbury Drifter
    0xF6A49C8C, // Shrewsbury Hobo
    0xD20C3144, // AdB FRA
    0x298D4E30, // Duke 556
    0x1CDD313E, // Hillinger Heathen
    0x01B42DD9, // Kozlov Hind
    0x5DD5E66D, // Kozlov KZ-59
    0xB371B958, // Vom Feuer VF-G1
    0xE685E32F, // Hawk & Little Mediator
    0xACBF3E81, // Hillinger M306
    0xCF339C0D, // Hillinger M306 TMR
    0x77080F3E, // Wortham W-14
    0x5694B416, // Wortham W-22
    0xF6F083A9, // Fairview FF-50
    0x2F824957, // Fairview FF-SR
    0x13A8DC79, // Fortune & Son Laird 350
    0x3DB03763, // Shrewsbury SM-69
    0xC4E9D4ED, // Shrewsbury SMS-01
    0xD1882243, // AdB M350
    0xF2FB85F4, // Goodwin LMG 6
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
    s.check_player(p)?;
    let health=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
    let mut targets=Vec::new();
    for w in GUNS{
        s.check_player(p)?;
        if let Some(t)=target(s,p,w)?{merge(&mut targets,t);}
    }
    if targets.is_empty(){return Err("No owned catalog firearms with readable ammo capacity.");}
    // Validate every planned reserve before writing; overlapping ammo pools are merged.
    for t in &targets{current(s,p,t.ammo)?;}
    let [a,b]=p.ped.0;
    for t in &targets{
        s.check_player(p)?;
        if target(s,p,t.weapon)?!=Some(*t){return Err("Owned weapon or ammo capacity changed; earlier writes may have applied.");}
        let before=current(s,p,t.ammo)?;
        if before<t.max{
            // The fourth logical argument (reason) is zero in the upstream in-game test.
            s.call(AMMO_SET,&[a,b,u64::from(t.ammo),t.max as u64,0],0)?;
            if current(s,p,t.ammo)?<t.max{return Err("Ammo maximum not confirmed; earlier types may have refilled.");}
        }
    }
    s.check_player(p)?;
    Ok("All readable owned catalog firearm reserves verified at capacity.")
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn shared_ammo_uses_highest_reported_capacity(){
        let mut v=Vec::new();
        merge(&mut v,Target{ammo:1,max:50,weapon:10});
        merge(&mut v,Target{ammo:1,max:100,weapon:11});
        merge(&mut v,Target{ammo:1,max:20,weapon:12});
        merge(&mut v,Target{ammo:2,max:30,weapon:13});
        assert_eq!(v,vec![Target{ammo:1,max:100,weapon:11},Target{ammo:2,max:30,weapon:13}]);
    }
    #[test] fn catalog_contains_unique_nonzero_keys(){
        assert!(GUNS.iter().all(|w|*w!=0));
        for (i,w) in GUNS.iter().enumerate(){assert!(!GUNS[..i].contains(w));}
    }
}
