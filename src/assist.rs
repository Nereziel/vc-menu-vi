//! Optional, protagonist-scoped resource maintenance using existing natives.
//! No permanent proof flags, inventory patches, or global wanted-level edits.
//! All modes start OFF and stop on loss of player identity or readback failure.
use crate::{equipment,native::{Guid,Player,Session},trainer::{self,Action}};
use std::{sync::Mutex,time::{Duration,Instant}};

const HEALTH_GET:u64=0x158C3F087DC97878;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Mode { Health,Stamina,Wanted,Ammo,Vitals,VehicleRepair }
const MODES:[Mode;6]=[Mode::Health,Mode::Stamina,Mode::Wanted,Mode::Ammo,Mode::Vitals,Mode::VehicleRepair];
impl Mode {
    fn bit(self)->u8 {1u8<<(self as u8)}
    pub(crate) fn label(self)->&'static str {
        match self {Self::Health=>"Auto refill health",Self::Stamina=>"Auto refill stamina",
            Self::Wanted=>"Auto clear wanted",Self::Ammo=>"Auto refill reserve ammo",
            Self::Vitals=>"Auto refill body vitals",Self::VehicleRepair=>"Auto repair current vehicle"}
    }
    pub(crate) fn required(self)->&'static [u64] {
        match self {
            Self::Health=>Action::Health.required(),
            Self::Stamina=>Action::Stamina.required(),
            Self::Wanted=>Action::ClearWanted.required(),
            Self::Ammo=>equipment::CURRENT_REQUIRED,
            Self::Vitals=>Action::Vitals.required(),
            Self::VehicleRepair=>Action::RepairVehicle.required(),
        }
    }
}

#[derive(Clone,Copy)]
struct Active {
    player:Player,mask:u8,cursor:usize,next:Instant,last_tick:Instant,vehicle:Option<Guid>,
}
static STATE:Mutex<Option<Active>>=Mutex::new(None);
pub(crate) fn enabled(p:Option<Player>,mode:Mode)->bool{
    STATE.lock().unwrap_or_else(|e|e.into_inner()).is_some_and(|a|Some(a.player)==p && a.mask&mode.bit()!=0)
}
pub(crate) fn any()->bool{
    STATE.lock().unwrap_or_else(|e|e.into_inner()).is_some_and(|a|a.mask!=0)
}
pub(crate) fn stop_all()->Result<&'static str,&'static str>{
    *STATE.lock().unwrap_or_else(|e|e.into_inner())=None;
    Ok("Automatic assists disabled. No persistent mode flags were changed.")
}
fn alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    let v=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if (1..=1_000_000).contains(&v){Ok(())}else{Err("Player dead or health unavailable.")}
}

pub(crate) fn refill_ammo(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if equipment::refill_current(s,p)?{Ok("Current owned firearm reserve verified at capacity.")}
    else{Err("Equip an owned firearm with readable ammo capacity first.")}
}
fn maintain(s:&Session<'_>,p:Player,mode:Mode,vehicle:Option<Guid>)->Result<(),&'static str>{
    match mode {
        Mode::Health=>trainer::execute(s,p,Action::Health).map(|_|()),
        Mode::Stamina=>trainer::execute(s,p,Action::Stamina).map(|_|()),
        Mode::Wanted=>trainer::execute(s,p,Action::ClearWanted).map(|_|()),
        Mode::Ammo=>equipment::refill_current(s,p).map(|_|()),
        Mode::Vitals=>trainer::execute(s,p,Action::Vitals).map(|_|()),
        Mode::VehicleRepair=>trainer::repair_vehicle(s,p,vehicle.ok_or("No pinned vehicle.")?,false),
    }
}
pub(crate) fn toggle(s:&Session<'_>,p:Player,mode:Mode)->Result<&'static str,&'static str>{
    {
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(a)=state.as_mut().filter(|a|a.player==p && a.mask&mode.bit()!=0){
            a.mask&=!mode.bit();
            if mode==Mode::VehicleRepair{a.vehicle=None;}
            if a.mask==0{*state=None;}
            return Ok("Automatic assist disabled.");
        }
    }
    if crate::experiments::capturing(){return Err("Stop native capture before enabling automatic assists.");}
    s.preflight(mode.required())?;
    alive(s,p)?;
    let vehicle=if mode==Mode::VehicleRepair{Some(trainer::vehicle(s,p)?)}else{None};
    maintain(s,p,mode,vehicle)?;
    s.check_player(p)?;
    let now=Instant::now();
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let a=state.get_or_insert(Active{player:p,mask:0,cursor:0,next:now,last_tick:now,vehicle:None});
    if a.player!=p{*a=Active{player:p,mask:0,cursor:0,next:now,last_tick:now,vehicle:None};}
    a.mask|=mode.bit();
    if mode==Mode::VehicleRepair{a.vehicle=vehicle;}
    a.last_tick=now;
    a.next=now+Duration::from_millis(250);
    Ok("Automatic assist enabled for this player.")
}
pub(crate) fn enable_survival(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if crate::experiments::capturing(){return Err("Stop native capture before enabling automatic assists.");}
    s.preflight(Action::RefillAllVitals.required())?;
    alive(s,p)?;
    maintain(s,p,Mode::Health,None)?;
    maintain(s,p,Mode::Stamina,None).map_err(|_|"Health restored; survival assists not enabled.")?;
    maintain(s,p,Mode::Vitals,None).map_err(|_|"Health/stamina restored; body vitals unavailable; no new assists enabled.")?;
    s.check_player(p)?;
    let now=Instant::now();
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let active=state.get_or_insert(Active{player:p,mask:0,cursor:0,next:now,last_tick:now,vehicle:None});
    if active.player!=p{*active=Active{player:p,mask:0,cursor:0,next:now,last_tick:now,vehicle:None};}
    active.mask|=Mode::Health.bit()|Mode::Stamina.bit()|Mode::Vitals.bit();
    active.last_tick=now;
    active.next=now+Duration::from_millis(250);
    Ok("Health, stamina and body vital assists enabled.")
}
fn choose(mask:u8,cursor:usize)->Option<(Mode,usize)>{
    for d in 0..MODES.len(){
        let i=(cursor+d)%MODES.len();
        if mask&MODES[i].bit()!=0{return Some((MODES[i],(i+1)%MODES.len()));}
    }
    None
}

pub(crate) fn tick(s:&Session<'_>,foreground_job:bool)->Option<String>{
    // Only the serialized script dispatcher mutates STATE; the menu reads it.
    // Do not hold a Rust lock during native engine calls.
    let now=Instant::now();
    let (p,mode,vehicle)={
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        let a=state.as_mut()?;
        if a.last_tick.elapsed()>Duration::from_secs(5)
            || crate::native::player_snapshot()!=Some(a.player){
            *state=None;
            return Some("Automatic assists stopped: player changed or script updates paused.".into());
        }
        a.last_tick=now;
        if foreground_job || crate::experiments::capturing(){
            a.next=now+Duration::from_millis(250);
            return None;
        }
        if now<a.next{return None;}
        let (mode,next)=choose(a.mask,a.cursor)?;
        a.cursor=next;a.next=now+Duration::from_millis(250);
        (a.player,mode,a.vehicle)
    };
    if let Err(e)=alive(s,p){
        let _=stop_all();
        return Some(format!("Automatic assists stopped: {e}"));
    }
    if let Err(e)=maintain(s,p,mode,vehicle){
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(a)=state.as_mut(){
            a.mask&=!mode.bit();
            if mode==Mode::VehicleRepair{a.vehicle=None;}
            if a.mask==0{*state=None;}
        }
        return Some(format!("{} stopped: {e}",mode.label()));
    }
    None
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn round_robin_only_enabled_modes(){
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        assert_eq!(choose(mask,0),Some((Mode::Health,1)));
        assert_eq!(choose(mask,1),Some((Mode::Ammo,4)));
        assert_eq!(choose(mask,4),Some((Mode::Health,1)));
        assert_eq!(choose(Mode::Vitals.bit(),0),Some((Mode::Vitals,5)));
        assert_eq!(choose(Mode::VehicleRepair.bit(),0),Some((Mode::VehicleRepair,0)));
        assert_eq!(choose(Mode::Wanted.bit(),3),Some((Mode::Wanted,3)));
        assert_eq!(choose(0,0),None);
    }
}
