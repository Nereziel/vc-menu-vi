//! Optional, protagonist-scoped resource maintenance using existing natives.
//! No permanent proof flags, inventory patches, or global wanted-level edits.
//! All modes start OFF and stop on loss of player identity or readback failure.
use crate::{equipment,native::{Guid,Player,Session},trainer::{self,Action}};
use std::{sync::Mutex,time::{Duration,Instant}};

const HEALTH_GET:u64=0x158C3F087DC97878;
const MIN_SPACING:Duration=Duration::from_millis(250);
const ALIVE_INTERVAL:Duration=Duration::from_secs(1);
const STALL_LIMIT:Duration=Duration::from_secs(5);

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Mode { Health,Stamina,Wanted,Ammo,Vitals,VehicleRepair }
const MODES:[Mode;6]=[Mode::Health,Mode::Stamina,Mode::Wanted,Mode::Ammo,Mode::Vitals,Mode::VehicleRepair];
impl Mode {
    fn index(self)->usize{self as usize}
    fn bit(self)->u8 {1u8<<self.index()}
    fn interval(self)->Duration{
        Duration::from_millis(match self{
            Self::Health=>500,
            Self::Stamina|Self::Ammo=>750,
            Self::Wanted=>1500,
            Self::VehicleRepair=>2000,
            Self::Vitals=>4000,
        })
    }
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

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Work{Maintain(Mode),Watchdog}
// One bounded native-work slot, with independent per-mode deadlines. The
// rotating cursor skips modes not due, and never catches up missed periods.
#[derive(Clone,Copy)]
struct Schedule{
    due:[Instant;MODES.len()],cursor:usize,not_before:Instant,next_alive:Instant,
}
impl Schedule{
    fn new(now:Instant)->Self{
        Self{due:[now;MODES.len()],cursor:0,not_before:now,next_alive:now}
    }
    fn plan(&mut self,mask:u8,now:Instant,paused:bool)->Option<Work>{
        if paused{
            self.not_before=self.not_before.max(now+MIN_SPACING);
            return None;
        }
        if mask==0||now<self.not_before{return None;}
        for offset in 0..MODES.len(){
            let i=(self.cursor+offset)%MODES.len();
            let mode=MODES[i];
            if mask&mode.bit()!=0&&now>=self.due[i]{
                self.cursor=(i+1)%MODES.len();
                return Some(Work::Maintain(mode));
            }
        }
        (now>=self.next_alive).then_some(Work::Watchdog)
    }
    fn completed(&mut self,work:Work,now:Instant){
        self.not_before=now+MIN_SPACING;
        self.next_alive=now+ALIVE_INTERVAL;
        if let Work::Maintain(mode)=work{
            self.due[mode.index()]=now+mode.interval();
        }
    }
    fn enabled(&mut self,mask:u8,now:Instant){
        // Explicit enable already maintained these modes once. Preserve
        // deadlines and round-robin position for all other enabled modes.
        for mode in MODES{
            if mask&mode.bit()!=0{self.due[mode.index()]=now+mode.interval();}
        }
        self.not_before=now+MIN_SPACING;
        self.next_alive=now+ALIVE_INTERVAL;
    }
}
#[derive(Clone,Copy)]
struct Active {
    player:Player,mask:u8,schedule:Schedule,last_tick:Instant,vehicle:Option<Guid>,
}
impl Active{
    fn new(player:Player,now:Instant)->Self{
        Self{player,mask:0,schedule:Schedule::new(now),last_tick:now,vehicle:None}
    }
    fn disable(&mut self,mode:Mode){
        self.mask&=!mode.bit();
        if mode==Mode::VehicleRepair{self.vehicle=None;}
    }
    fn stale(&self,now:Instant,p:Option<Player>)->bool{
        now.saturating_duration_since(self.last_tick)>STALL_LIMIT||p!=Some(self.player)
    }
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
            a.disable(mode);
            if a.mask==0||a.stale(Instant::now(),Some(p)){*state=None;}
            return Ok("Automatic assist disabled.");
        }
    }
    clear_stale(Instant::now(),Some(p));
    s.preflight(mode.required())?;
    alive(s,p)?;
    let vehicle=if mode==Mode::VehicleRepair{Some(trainer::vehicle(s,p)?)}else{None};
    check_stop()?;
    maintain(s,p,mode,vehicle)?;
    s.check_player(p)?;
    check_stop()?;
    let now=Instant::now();
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let a=state.get_or_insert_with(||Active::new(p,now));
    a.mask|=mode.bit();
    if mode==Mode::VehicleRepair{a.vehicle=vehicle;}
    a.last_tick=now;
    a.schedule.enabled(mode.bit(),now);
    Ok("Automatic assist enabled for this player.")
}
fn check_stop()->Result<(),&'static str>{
    if crate::native::assist_stop_pending(){Err("Automatic assist request cancelled.")}else{Ok(())}
}
fn clear_stale(now:Instant,p:Option<Player>){
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    if state.as_ref().is_some_and(|a|a.stale(now,p)){*state=None;}
}
pub(crate) fn enable_survival(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    clear_stale(Instant::now(),Some(p));
    s.preflight(Action::RefillAllVitals.required())?;
    alive(s,p)?;
    check_stop()?;
    maintain(s,p,Mode::Health,None)?;
    check_stop()?;
    maintain(s,p,Mode::Stamina,None).map_err(|_|"Health restored; survival assists not enabled.")?;
    check_stop()?;
    maintain(s,p,Mode::Vitals,None).map_err(|_|"Health/stamina restored; body vitals unavailable; no new assists enabled.")?;
    s.check_player(p)?;
    check_stop()?;
    let now=Instant::now();
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let active=state.get_or_insert_with(||Active::new(p,now));
    let mask=Mode::Health.bit()|Mode::Stamina.bit()|Mode::Vitals.bit();
    active.mask|=mask;
    active.last_tick=now;
    active.schedule.enabled(mask,now);
    Ok("Health, stamina and body vital assists enabled.")
}

// did_work tells the dispatcher to defer passive menu sampling for just
// this update. A local state-only stop does not consume the native slot.
pub(crate) fn tick(s:&Session<'_>,foreground_job:bool)->(bool,Option<String>){
    // Only the serialized script dispatcher mutates STATE; the menu reads it.
    // Do not hold a Rust lock during native engine calls.
    if crate::native::assist_stop_pending(){return (false,None);}
    let now=Instant::now();
    let (p,work,vehicle)={
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        let Some(a)=state.as_mut()else{return (false,None);};
        if a.stale(now,crate::native::player_snapshot()){
            *state=None;
            return (false,Some("Automatic assists stopped: player changed or script updates paused.".into()));
        }
        a.last_tick=now;
        let Some(work)=a.schedule.plan(a.mask,now,foreground_job)else{return (false,None);};
        (a.player,work,a.vehicle)
    };
    if let Err(e)=alive(s,p){
        let _=stop_all();
        return (true,Some(format!("Automatic assists stopped: {e}")));
    }
    if crate::native::assist_stop_pending(){return (true,None);}
    let result=match work{
        Work::Maintain(mode)=>maintain(s,p,mode,vehicle),
        Work::Watchdog=>Ok(()),
    };
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let mut message=None;
    if let Some(a)=state.as_mut(){
        a.schedule.completed(work,Instant::now());
        if let (Work::Maintain(mode),Err(e))=(work,result){
            a.disable(mode);
            message=Some(format!("{} stopped: {e}",mode.label()));
            if a.mask==0{*state=None;}
        }
    }
    (true,message)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn ms(n:u64)->Duration{Duration::from_millis(n)}
    #[test] fn mode_deadlines_skip_not_due_and_disabled_modes(){
        let now=Instant::now();
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        let mut s=Schedule::new(now);
        assert_eq!(s.plan(mask,now,false),Some(Work::Maintain(Mode::Health)));
        s.completed(Work::Maintain(Mode::Health),now);
        assert_eq!(s.plan(mask,now+ms(249),false),None);
        assert_eq!(s.plan(mask,now+ms(250),false),Some(Work::Maintain(Mode::Ammo)));
        s.completed(Work::Maintain(Mode::Ammo),now+ms(250));
        assert_eq!(s.plan(mask,now+ms(500),false),Some(Work::Maintain(Mode::Health)));
        s.completed(Work::Maintain(Mode::Health),now+ms(500));
        assert_eq!(s.plan(mask,now+ms(750),false),None);
        assert_eq!(s.plan(mask,now+ms(1000),false),Some(Work::Maintain(Mode::Ammo)));
    }
    #[test] fn slow_mode_still_checks_living_player_and_does_not_catch_up(){
        let now=Instant::now();
        let mask=Mode::Vitals.bit();
        let mut s=Schedule::new(now);
        s.enabled(mask,now);
        assert_eq!(s.plan(mask,now+ms(999),false),None);
        assert_eq!(s.plan(mask,now+ms(1000),false),Some(Work::Watchdog));
        s.completed(Work::Watchdog,now+ms(1000));
        assert_eq!(s.plan(mask,now+ms(8000),true),None);
        assert_eq!(s.plan(mask,now+ms(8249),false),None);
        assert_eq!(s.plan(mask,now+ms(8250),false),Some(Work::Maintain(Mode::Vitals)));
        s.completed(Work::Maintain(Mode::Vitals),now+ms(8300));
        assert_eq!(s.plan(mask,now+ms(8550),false),None);
        assert_eq!(s.due[Mode::Vitals.index()],now+ms(12300));
    }
    #[test] fn enabling_one_mode_preserves_other_deadlines(){
        let now=Instant::now();
        let mut s=Schedule::new(now);
        s.enabled(Mode::Health.bit(),now);
        s.cursor=3;
        let old=s.due[Mode::Health.index()];
        s.enabled(Mode::Vitals.bit(),now+ms(200));
        assert_eq!(s.due[Mode::Health.index()],old);
        assert_eq!(s.due[Mode::Vitals.index()],now+ms(4200));
        assert_eq!(s.cursor,3);
        assert_eq!(s.plan(Mode::Health.bit(),now+ms(500),false),Some(Work::Maintain(Mode::Health)));
    }
    #[test] fn all_modes_get_a_turn_without_exceeding_shared_budget(){
        let now=Instant::now();
        let mut s=Schedule::new(now);
        let all=MODES.into_iter().fold(0,|mask,m|mask|m.bit());
        let mut seen=0;
        for i in 0..6{
            let at=now+ms(i*250);
            let work=s.plan(all,at,false).unwrap();
            let Work::Maintain(mode)=work else{panic!("Expected due mode");};
            seen|=mode.bit();
            s.completed(work,at);
            assert_eq!(s.plan(all,at+ms(249),false),None);
        }
        assert_eq!(seen,all);
    }
    #[test] fn active_state_is_player_bound_and_stops_after_script_stall(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let active=Active::new(p,now);
        assert!(!active.stale(now+ms(5000),Some(p)));
        assert!(active.stale(now+ms(5001),Some(p)));
        assert!(active.stale(now,Some(Player{character:2,..p})));
        assert!(active.stale(now,None));
    }
}
