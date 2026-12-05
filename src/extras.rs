//! Opt-in Story Mode actions based on Scarlett native research, not raw PC
//! component writes. The published handler RVAs corroborate the scanned
//! native bindings; they are never used as callable addresses.
use crate::{config,experiments,native::{self,Guid,Player,Session},trainer};
use std::{sync::Mutex,time::{Duration,Instant}};

const HEALTH:u64=0x158C3F087DC97878;
const WANTED_GET:u64=0xF6740262543ACD06;
const WANTED_CLEAR:u64=0x6D738559B1B46693;
const WANTED_SCORE:u64=0xB7E09B7422A029FE;
const WITNESSES_ACTIVE:u64=0xD7790B74961E7E88;
const ABSOLVE_RECOGNITION:u64=0x765EEACC6CBCDD50;
const ABSOLVE_WITNESSES:u64=0x18C604751D80CE34;
const CLEAR_FACTION_RECORDS:u64=0xA69A47FF7FACE4E7;
const LAW:u32=0x11CA4541;
const CONTROL_ON:u64=0xBF3072E0CFFAE89E;
const CUTSCENE:u64=0x5729033625EDA6F2;
pub(crate) const CRIME_REQUIRED:&[u64]=&[HEALTH,WANTED_GET,WANTED_CLEAR,WANTED_SCORE,
    WITNESSES_ACTIVE,ABSOLVE_RECOGNITION,ABSOLVE_WITNESSES,CLEAR_FACTION_RECORDS,CONTROL_ON,CUTSCENE];
const CRIME_BINDINGS:&[(u64,u32)]=&[(WANTED_SCORE,0x03E88620),(WITNESSES_ACTIVE,0x03E82BD0),
    (ABSOLVE_RECOGNITION,0x03C041B0),(ABSOLVE_WITNESSES,0x03C04150),
    (CLEAR_FACTION_RECORDS,0x03C06570),(CONTROL_ON,0x04503000),(CUTSCENE,0x04BF56C0)];

fn corroborate(s:&Session<'_>,bindings:&[(u64,u32)])->Result<(),&'static str>{
    if bindings.iter().all(|&(hash,rva)|s.native_at_rva(hash,rva)){Ok(())}
    else{Err("New native binding differs from the researched Scarlett build.")}
}
fn living(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH,&p.ped.0)?){return Err("Player dead or health unavailable.");}
    Ok(())
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct GameplayContext{control:bool,cutscene:bool}
fn read_gameplay_context(s:&Session<'_>,p:Player)->Result<GameplayContext,&'static str>{
    living(s,p)?;
    let v=GameplayContext{control:s.flag(CONTROL_ON,&[u64::from(p.index)])?,
        cutscene:s.flag(CUTSCENE,&[])?};
    s.check_player(p)?;
    Ok(v)
}
fn context_gate(v:GameplayContext,strict:bool)->Result<(),&'static str>{
    if !strict{return Ok(());}
    if v.cutscene{return Err("Cutscene reported active; return to free roam.");}
    if !v.control{return Err("Player control reported OFF; return to free roam.");}
    Ok(())
}
fn free_control(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    let v=read_gameplay_context(s,p)?;
    let result=context_gate(v,true);
    if result.is_err(){
        experiments::note(format!("{} strict gameplay context: index={} control={} cutscene={}",p.name(),p.index,v.control,v.cutscene));
    }
    result
}
// Only the explicitly enabled manual law wipe may relax the two
// inferred gameplay predicates. Native errors, missing handlers, death
// and player identity checks remain hard failures in either mode.
fn crime_context(s:&Session<'_>,p:Player,strict:bool,stage:&str)->Result<(),&'static str>{
    let v=read_gameplay_context(s,p)?;
    let result=context_gate(v,strict);
    if stage=="start"||!v.control||v.cutscene{
        experiments::note(format!("{} law wipe context: stage={stage} index={} control={} cutscene={} strict={strict} result={result:?}",p.name(),p.index,v.control,v.cutscene));
    }
    result
}
fn recognition_args(p:Player)->[u64;5]{
    let [a,b]=p.ped.0;
    [a,b,u64::from(LAW),a,b]
}
fn witness_args(p:Player)->[u64;4]{
    let [a,b]=p.ped.0;
    [a,b,u64::from(LAW),1]
}
fn faction_args(p:Player)->[u64;5]{
    let [a,b]=p.ped.0;
    // The last two BOOL arguments are unused by the researched handler.
    [a,b,u64::from(LAW),0,0]
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct CrimeRead{stars:u32,score:u32,witnesses:bool}
fn crime_read(s:&Session<'_>,p:Player)->Result<CrimeRead,&'static str>{
    s.check_player(p)?;
    let v=CrimeRead{stars:s.scalar(WANTED_GET,&p.ped.0)?,score:s.scalar(WANTED_SCORE,&p.ped.0)?,
        witnesses:s.flag(WITNESSES_ACTIVE,&p.ped.0)?};
    if v.stars>6||v.score>1_000_000{return Err("Invalid law state readback.");}
    s.check_player(p)?;
    Ok(v)
}
pub(crate) fn wipe_criminal_id(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let cfg=config::get();
    if !cfg.crime_wipe{return Err("Crime wipe disabled in INI.");}
    s.preflight(CRIME_REQUIRED)?;
    corroborate(s,CRIME_BINDINGS)?;
    let strict=cfg.crime_wipe_strict_context;
    crime_context(s,p,strict,"start")?;
    let before=crime_read(s,p)?;
    experiments::note(format!("{} law wipe before: {before:?}",p.name()));
    // Explicit, one-shot operation. No automatic writes or permanent NPC
    // flags. At zero stars do not call the general wanted-clear native.
    if before.stars!=0{
        crime_context(s,p,strict,"wanted")?;
        s.call(WANTED_CLEAR,&p.ped.0,0)?;
    }
    crime_context(s,p,strict,"recognition")?;
    s.call(ABSOLVE_RECOGNITION,&recognition_args(p),0)?;
    crime_context(s,p,strict,"witnesses")?;
    s.call(ABSOLVE_WITNESSES,&witness_args(p),0)?;
    crime_context(s,p,strict,"faction")?;
    s.call(CLEAR_FACTION_RECORDS,&faction_args(p),0)?;
    let after=crime_read(s,p).map_err(|_|"Law wipe requests issued; readback unavailable.")?;
    experiments::note(format!("{} law wipe after: {after:?}; recognition/global bounty not independently verified",p.name()));
    if after.stars!=0||after.score!=0||after.witnesses{
        return Err("Law wipe requested; remaining stars, score or active witnesses. No retry.");
    }
    Ok("Law records requested clear; stars/score/witnesses cleared. ID not independently verified.")
}

const FOCUS_ENABLED:u64=0xA062B76B21937A68;
const FOCUS_ACTIVE:u64=0x82569A0F4E9DDC34;
const FOCUS_GET:u64=0xCB46515410D66217;
const FOCUS_SET:u64=0x74C5D2DAF356C98E;
pub(crate) const FOCUS_REQUIRED:&[u64]=&[HEALTH,CONTROL_ON,CUTSCENE,FOCUS_ENABLED,FOCUS_ACTIVE,FOCUS_GET,FOCUS_SET];
fn focus_args(p:Player,slot:u8)->[u64;3]{let [a,b]=p.ped.0;[a,b,u64::from(slot)]}
fn focus_set_args(p:Player,slot:u8,amount:f32)->[u64;4]{let [a,b,slot]=focus_args(p,slot);[a,b,slot,u64::from(amount.to_bits())]}
// Tool bounds only. The game's real maximum and the setter's units are not
// yet established. Replay a user-observed full value, never guess a maximum.
pub(crate) fn focus_target_valid(slot:u8,amount:f32)->bool{
    slot<=1&&(0.01..=100.0).contains(&amount)
}
fn focus_meter_near(a:f32,b:f32)->bool{(a-b).abs()<=0.01}
pub(crate) fn refill_focus(s:&Session<'_>,p:Player,slot:u8,target:f32,expected:f32)->Result<&'static str,&'static str>{
    if !config::get().focus{return Err("Focus test disabled in INI.");}
    if !focus_target_valid(slot,target)||!(0.0..=target).contains(&expected){
        return Err("Invalid sampled Focus target.");
    }
    s.preflight(FOCUS_REQUIRED)?;
    corroborate(s,&[(FOCUS_GET,0x04501440),(FOCUS_SET,0x04508320),(FOCUS_ENABLED,0x04503960),(FOCUS_ACTIVE,0x045038E0)])?;
    free_control(s,p)?;
    let args=focus_args(p,slot);
    if !s.flag(FOCUS_ENABLED,&args)?||s.flag(FOCUS_ACTIVE,&args)?{
        return Err("Sampled ability is disabled or active; wait until inactive.");
    }
    let before=s.float(FOCUS_GET,&args)?;
    if !focus_meter_near(before,expected)||!(0.0..=target+0.01).contains(&before){
        return Err("Ability amount changed during validation; capture again.");
    }
    if focus_meter_near(before,target){return Ok("Sampled ability already at captured amount; check HUD.");}
    free_control(s,p)?;
    if !s.flag(FOCUS_ENABLED,&args)?||s.flag(FOCUS_ACTIVE,&args)?{
        return Err("Ability state changed.");
    }
    if !focus_meter_near(s.float(FOCUS_GET,&args)?,before){return Err("Ability amount changed; capture again.");}
    s.call(FOCUS_SET,&focus_set_args(p,slot,target),0)?;
    s.check_player(p)?;
    let after=s.float(FOCUS_GET,&args)?;
    experiments::note(format!("{} calibrated Focus slot {slot}: {before:.3} -> {after:.3}; captured full={target:.3}; setter units/HUD correlation unverified",p.name()));
    if !focus_meter_near(after,target){return Err("Captured Focus amount not restored; no retry.");}
    Ok("Captured ability amount restored by readback. Verify Focus HUD.")
}

// Tracker layer 1: the fitted mod item, not the raw tracker component.
const VEHICLE_GET:u64=0xE5D157829F6B52FE;
const IN_VEHICLE:u64=0xD86446245C11B5F8;
const IS_ENTITY_VEHICLE:u64=0xA03313B33C26950B;
const SEAT_PED:u64=0x8F49AC9944BF22DD;
const TRACKER_GET:u64=0x5F92584040AFFA8B;
const MOD_SLOT:u64=0xAC7E989CA0303B7A;
const MOD_REMOVE:u64=0xBAF45734DD937C4E;
const TRACKER_SLOT:u32=0x8C570222;
pub(crate) const TRACKER_READ:&[u64]=&[HEALTH,VEHICLE_GET,IN_VEHICLE,native::EXISTS,
    IS_ENTITY_VEHICLE,SEAT_PED,TRACKER_GET];
pub(crate) const TRACKER_WRITE:&[u64]=&[HEALTH,VEHICLE_GET,IN_VEHICLE,native::EXISTS,
    IS_ENTITY_VEHICLE,SEAT_PED,TRACKER_GET,MOD_SLOT,MOD_REMOVE];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct TrackerBinding{pub player:Player,pub vehicle:Guid,pub item:u32}
#[derive(Clone,Copy,Debug)]
pub(crate) struct TrackerSample{pub binding:TrackerBinding,at:Instant}
#[derive(Default)]
struct TrackerState{sample:Option<TrackerSample>,pending:Option<TrackerBinding>}
impl TrackerState{
    fn observe(&mut self,p:Player,sample:Option<TrackerSample>){
        if let Some(v)=sample{
            if self.pending.is_some_and(|old|old.player==v.binding.player&&old.vehicle==v.binding.vehicle&&v.binding.item==0){
                self.pending=None;
            }
        }
        if sample.is_some()||self.sample.is_some_and(|old|old.binding.player==p){self.sample=sample;}
    }
    fn readable(&self,player:Option<Player>,now:Instant)->Option<TrackerSample>{
        self.sample.filter(|v|Some(v.binding.player)==player&&now.saturating_duration_since(v.at)<Duration::from_secs(3))
    }
}
static TRACKER:Mutex<TrackerState>=Mutex::new(TrackerState{sample:None,pending:None});
fn tracker_args(v:Guid)->[u64;3]{let [a,b]=v.0;[a,b,u64::from(TRACKER_SLOT)]}
fn remove_args(b:TrackerBinding)->[u64;3]{let [a,c]=b.vehicle.0;[a,c,u64::from(b.item)]}
pub(crate) fn tracker_values(s:&Session<'_>,p:Player)->Result<TrackerSample,&'static str>{
    if !config::get().vehicle_tracker{return Err("Tracker tools disabled in INI.");}
    s.preflight(TRACKER_READ)?;
    corroborate(s,&[(TRACKER_GET,0x04A82780)])?;
    living(s,p)?;
    let v=trainer::current_driver_vehicle(s,p)?.ok_or("Sit in the driver seat first.")?;
    let item=s.scalar(TRACKER_GET,&tracker_args(v))?;
    if trainer::current_driver_vehicle(s,p)?!=Some(v){return Err("Driver vehicle changed.");}
    Ok(TrackerSample{binding:TrackerBinding{player:p,vehicle:v,item},at:Instant::now()})
}
pub(crate) fn publish_tracker(p:Player,sample:Option<TrackerSample>){
    TRACKER.lock().unwrap_or_else(|e|e.into_inner()).observe(p,sample);
}
pub(crate) fn sampled_tracker(p:Option<Player>)->Option<TrackerSample>{
    TRACKER.lock().unwrap_or_else(|e|e.into_inner()).readable(p,Instant::now())
}
pub(crate) fn tracker_label(shown:Option<TrackerSample>)->String{
    let pending=TRACKER.lock().unwrap_or_else(|e|e.into_inner()).pending;
    if pending.is_some(){return "Tracker removal unconfirmed; refresh same vehicle".into();}
    match shown{
        None=>"Tracker: sit in driver seat / refresh".into(),
        Some(v) if v.binding.item==0=>"Tracker mod: none observed".into(),
        Some(v)=>format!("Tracker mod: {:08X}",v.binding.item),
    }
}
pub(crate) fn tracker_can_remove(shown:Option<TrackerSample>,p:Option<Player>)->bool{
    let state=TRACKER.lock().unwrap_or_else(|e|e.into_inner());
    state.pending.is_none()&&shown.is_some_and(|v|v.binding.item!=0&&
        state.readable(p,Instant::now()).is_some_and(|live|live.binding==v.binding))
}
pub(crate) fn inspect_tracker(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let sample=tracker_values(s,p);
    publish_tracker(p,sample.as_ref().ok().copied());
    sample?;
    Ok("Fitted tracker item sampled; active tracker component not inspected.")
}
pub(crate) fn remove_tracker(s:&Session<'_>,p:Player,expected:Option<TrackerBinding>)->Result<&'static str,&'static str>{
    s.preflight(TRACKER_WRITE)?;
    corroborate(s,&[(MOD_SLOT,0x04A86C40),(MOD_REMOVE,0x04A8CF40)])?;
    let expected=expected.ok_or("Wait for a tracker preview.")?;
    if expected.player!=p||expected.item==0||expected.item==u32::MAX{return Err("No valid fitted tracker selected.");}
    {
        let state=TRACKER.lock().unwrap_or_else(|e|e.into_inner());
        if state.pending.is_some(){return Err("Previous tracker removal unconfirmed. Refresh the same vehicle or restart.");}
        if !state.readable(Some(p),Instant::now()).is_some_and(|v|v.binding==expected){
            return Err("Tracker sample changed; confirm again.");
        }
    }
    if tracker_values(s,p)?.binding!=expected{return Err("Driver vehicle or tracker changed.");}
    if s.scalar(MOD_SLOT,&[u64::from(expected.item)])?!=TRACKER_SLOT{return Err("Mod item not confirmed in the tracker slot.");}
    if tracker_values(s,p)?.binding!=expected{return Err("Tracker target changed before removal.");}
    {
        let mut state=TRACKER.lock().unwrap_or_else(|e|e.into_inner());
        state.pending=Some(expected);
        state.sample=None;
    }
    s.call(MOD_REMOVE,&remove_args(expected),0)?;
    let after=tracker_values(s,p);
    publish_tracker(p,after.as_ref().ok().copied());
    experiments::note(format!("{} tracker removal requested: {expected:?}; observed {:?}",p.name(),after.as_ref().ok().map(|v|v.binding)));
    match after{
        Ok(v) if v.binding.vehicle==expected.vehicle&&v.binding.item==0=>Ok("Tracker mod absent by readback; component and sale not verified."),
        _=>Ok("Tracker removal requested; refresh same vehicle to verify. No automatic retry."),
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn player()->Player{Player{ped:Guid([12,34]),index:0,character:0x2FE5AF54}}
    #[test] fn context_gate_distinguishes_control_and_cutscene(){
        for control in [false,true]{
            for cutscene in [false,true]{
                let v=GameplayContext{control,cutscene};
                assert_eq!(context_gate(v,true).is_ok(),control&&!cutscene);
                assert!(context_gate(v,false).is_ok());
            }
        }
        assert_eq!(context_gate(GameplayContext{control:false,cutscene:false},true),
            Err("Player control reported OFF; return to free roam."));
        assert_eq!(context_gate(GameplayContext{control:true,cutscene:true},true),
            Err("Cutscene reported active; return to free roam."));
    }
    #[test] fn law_and_focus_frames_use_exact_guid_cells(){
        let p=player();
        assert_eq!(recognition_args(p),[12,34,u64::from(LAW),12,34]);
        assert_eq!(witness_args(p),[12,34,u64::from(LAW),1]);
        assert_eq!(faction_args(p),[12,34,u64::from(LAW),0,0]);
        assert_eq!(focus_args(p,0),[12,34,0]);
        assert_eq!(focus_args(p,1),[12,34,1]);
        assert_eq!(focus_set_args(p,1,10.0),[12,34,1,u64::from(10.0f32.to_bits())]);
        assert!(focus_target_valid(0,1.0)&&focus_target_valid(1,10.0));
        assert!(!focus_target_valid(2,1.0)&&!focus_target_valid(0,0.0)&&!focus_target_valid(0,101.0)&&!focus_target_valid(0,f32::NAN));
        assert!(focus_meter_near(10.0,9.999)&&!focus_meter_near(1.0,10.0));
    }
    #[test] fn tracker_receipt_requires_same_player_vehicle_and_absence(){
        let p=player();
        let b=TrackerBinding{player:p,vehicle:Guid([56,78]),item:0x1234};
        let now=Instant::now();
        let sample=|binding|Some(TrackerSample{binding,at:now});
        let mut state=TrackerState{sample:None,pending:Some(b)};
        state.observe(p,sample(TrackerBinding{vehicle:Guid([99,88]),item:0,..b}));
        assert_eq!(state.pending,Some(b));
        state.observe(p,sample(TrackerBinding{item:0x4567,..b}));
        assert_eq!(state.pending,Some(b));
        let other=Player{character:0x257E5BAC,..p};
        state.observe(other,sample(TrackerBinding{player:other,item:0,..b}));
        assert_eq!(state.pending,Some(b));
        state.observe(p,sample(TrackerBinding{item:0,..b}));
        assert_eq!(state.pending,None);
        assert!(state.readable(Some(p),now).is_some());
        assert!(state.readable(Some(p),now+Duration::from_secs(3)).is_none());
        assert_eq!(tracker_args(b.vehicle),[56,78,u64::from(TRACKER_SLOT)]);
        assert_eq!(remove_args(b),[56,78,0x1234]);
    }
}
