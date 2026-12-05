//! Optional, protagonist-scoped resource maintenance using existing natives.
//! No permanent proof flags, inventory patches, or global wanted-level edits.
//! Modes stop on loss of player identity or readback failure. An opt-in
//! launch profile can restore resource and selected vehicle modes for the first stable player.
use crate::{config,equipment,native::{Guid,Player,Session},trainer::{self,Action}};
use std::{sync::Mutex,time::{Duration,Instant}};

const HEALTH_GET:u64=0x158C3F087DC97878;
const MIN_SPACING:Duration=Duration::from_millis(250);
const ALIVE_INTERVAL:Duration=Duration::from_secs(1);
const STALL_LIMIT:Duration=Duration::from_secs(5);
const PROFILE_MASK:u16=config::ASSIST_MASK;
fn profile_bits(mask:u16)->u16{mask&PROFILE_MASK}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Mode { Health,Stamina,Wanted,Ammo,Vitals,VehicleRepair,VehicleUnlock,VehicleAlarm,VehicleStart,VehicleKeys,VehicleHotwire,ArmorStock }
const MODES:[Mode;12]=[Mode::Health,Mode::Stamina,Mode::Wanted,Mode::Ammo,Mode::Vitals,Mode::VehicleRepair,Mode::VehicleUnlock,Mode::VehicleAlarm,Mode::VehicleStart,Mode::VehicleKeys,Mode::VehicleHotwire,Mode::ArmorStock];
impl Mode {
    pub(crate) fn index(self)->usize{self as usize}
    fn bit(self)->u16 {1u16<<self.index()}
    fn entry_mode(self)->bool{matches!(self,Self::VehicleUnlock|Self::VehicleAlarm|Self::VehicleStart|Self::VehicleKeys|Self::VehicleHotwire)}
    pub(crate) fn interval_label(self)->&'static str{
        match self{
            Self::Health=>"Health",Self::Stamina=>"Stamina",Self::Wanted=>"Clear wanted",
            Self::Ammo=>"Reserve ammo",Self::Vitals=>"Armor / vitals",Self::VehicleRepair=>"Auto repair",
            Self::VehicleUnlock=>"Auto unlock",Self::VehicleAlarm=>"Auto unalarm",
            Self::VehicleStart=>"Auto start engine",Self::VehicleKeys=>"Auto clone key",
            Self::VehicleHotwire=>"Auto hotwire",Self::ArmorStock=>"Body armor stock",
        }
    }
    pub(crate) fn label(self)->&'static str {
        match self {Self::Health=>"Auto refill health",Self::Stamina=>"Auto refill stamina",
            Self::Wanted=>"Auto clear wanted",Self::Ammo=>"Auto refill reserve ammo",
            Self::Vitals=>"Auto refill armor / vitals",Self::VehicleRepair=>"Auto repair current vehicle",
            Self::VehicleUnlock=>if config::get().auto_unlock_ahead{"Auto unlock ahead (test)"}else{"Auto unlock on entry (test)"},
            Self::VehicleAlarm=>"Auto unalarm (test)",Self::VehicleStart=>"Auto start engine (test)",
            Self::VehicleKeys=>"Auto clone key (test)",Self::VehicleHotwire=>"Auto hotwire (test)",Self::ArmorStock=>"Auto armor stock (test)"}
    }
    pub(crate) fn required(self)->&'static [u64] {
        match self {
            Self::Health=>Action::Health.required(),
            Self::Stamina=>Action::Stamina.required(),
            Self::Wanted=>Action::ClearWanted.required(),
            Self::Ammo=>equipment::CURRENT_REQUIRED,
            Self::Vitals=>Action::Vitals.required(),
            Self::VehicleRepair=>Action::RepairVehicle.required(),
            Self::VehicleUnlock=>trainer::AUTO_UNLOCK_REQUIRED,
            Self::VehicleAlarm=>trainer::AUTO_ALARM_REQUIRED,
            Self::VehicleStart=>trainer::AUTO_START_REQUIRED,
            Self::VehicleKeys=>trainer::AUTO_KEYS_REQUIRED,
            Self::VehicleHotwire=>trainer::AUTO_HOTWIRE_REQUIRED,
            Self::ArmorStock=>Action::GrantBodyArmor.required(),
        }
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Work{Maintain(Mode),Watchdog}
// Related enabled modes share a bounded work slot. Preserve independent
// failures/toggles; no prerequisite is called unless its switch is on.
fn entry_prerequisites(work:Work,mask:u16)->[Option<Mode>;2]{
    let modes=match work{
        Work::Maintain(Mode::VehicleUnlock)=>[Some(Mode::VehicleAlarm),Some(Mode::VehicleKeys)],
        Work::Maintain(Mode::VehicleStart)=>[Some(Mode::VehicleKeys),Some(Mode::VehicleHotwire)],
        _=>[None,None],
    };
    modes.map(|m|m.filter(|mode|mask&mode.bit()!=0))
}
// One bounded native-work slot, with independent per-mode deadlines.
// Alternate time-sensitive entry work and ordinary maintenance when both
// are due. Each lane has its own rotating cursor; idle lanes lend their
// slot to the other. No extra thread, shorter spacing or catch-up burst.
#[derive(Clone,Copy)]
struct Schedule{
    due:[Instant;MODES.len()],last_done:[Option<Instant>;MODES.len()],
    intervals:[u16;MODES.len()],cursor:usize,entry_cursor:usize,prefer_entry:bool,
    not_before:Instant,next_alive:Instant,deferred_primary:u16,
}
impl Schedule{
    fn new(now:Instant)->Self{
        Self{due:[now;MODES.len()],last_done:[None;MODES.len()],intervals:config::DEFAULT_INTERVALS,
            cursor:0,entry_cursor:0,prefer_entry:true,not_before:now,next_alive:now,deferred_primary:0}
    }
    fn sync_intervals(&mut self,intervals:[u16;MODES.len()]){
        if self.intervals==intervals{return;}
        for (i,&interval) in intervals.iter().enumerate(){
            if self.intervals[i]!=interval{
                if let Some(last)=self.last_done[i]{self.due[i]=last+Duration::from_millis(u64::from(interval));}
            }
        }
        self.intervals=intervals;
    }
    fn mark_done(&mut self,mode:Mode,now:Instant){
        let i=mode.index();
        self.last_done[i]=Some(now);
        self.due[i]=now+Duration::from_millis(u64::from(self.intervals[i]));
        self.deferred_primary&=!mode.bit();
    }
    fn paired_due(&self,work:Work,mask:u16,now:Instant)->[Option<Mode>;2]{
        // A primary deferred by a slow paired check gets its next fair
        // scheduler turn without repeating prerequisites. It stays due.
        if matches!(work,Work::Maintain(mode) if self.deferred_primary&mode.bit()!=0){
            return [None,None];
        }
        entry_prerequisites(work,mask).map(|m|m.filter(|mode|now>=self.due[mode.index()]))
    }
    fn defer_primary(&mut self,mode:Mode,now:Instant){
        self.completed(Work::Watchdog,now);
        self.deferred_primary|=mode.bit();
    }
    fn due_in_lane(&self,mask:u16,now:Instant,entry:bool)->Option<(usize,Mode)>{
        let cursor=if entry{self.entry_cursor}else{self.cursor};
        for offset in 0..MODES.len(){
            let i=(cursor+offset)%MODES.len();
            let mode=MODES[i];
            if mode.entry_mode()==entry&&mask&mode.bit()!=0&&now>=self.due[i]{
                return Some((i,mode));
            }
        }
        None
    }
    fn plan(&mut self,mask:u16,now:Instant,paused:bool)->Option<Work>{
        if paused{
            self.not_before=self.not_before.max(now+MIN_SPACING);
            return None;
        }
        if mask==0||now<self.not_before{return None;}
        let choice=self.due_in_lane(mask,now,self.prefer_entry)
            .or_else(||self.due_in_lane(mask,now,!self.prefer_entry));
        if let Some((i,mode))=choice{
            let next=(i+1)%MODES.len();
            if mode.entry_mode(){self.entry_cursor=next;}else{self.cursor=next;}
            self.prefer_entry=!mode.entry_mode();
            return Some(Work::Maintain(mode));
        }
        (now>=self.next_alive).then_some(Work::Watchdog)
    }
    fn completed(&mut self,work:Work,now:Instant){
        self.not_before=now+MIN_SPACING;
        self.next_alive=now+ALIVE_INTERVAL;
        if let Work::Maintain(mode)=work{
            self.mark_done(mode,now);
        }
    }
    fn enabled(&mut self,mask:u16,now:Instant){
        // Explicit enable already maintained these modes once. Preserve
        // deadlines and round-robin position for all other enabled modes.
        for mode in MODES{
            if mask&mode.bit()!=0{self.mark_done(mode,now);}
        }
        self.not_before=now+MIN_SPACING;
        self.next_alive=now+ALIVE_INTERVAL;
    }
}
#[derive(Clone,Copy,Default)]
struct EntryState{
    unlock:trainer::UnlockAttempt,alarm:trainer::AlarmAttempt,driver:trainer::EngineAttempt,keys:Option<Guid>,hotwire:Option<Guid>,
    ammo:equipment::AmmoAttempt,
}
#[derive(Clone,Copy)]
struct Active {
    player:Player,mask:u16,schedule:Schedule,last_tick:Instant,vehicle:Option<Guid>,
    entry:EntryState,
}
impl Active{
    fn new(player:Player,now:Instant)->Self{
        Self{player,mask:0,schedule:Schedule::new(now),last_tick:now,vehicle:None,entry:EntryState::default()}
    }
    fn disable(&mut self,mode:Mode){
        self.mask&=!mode.bit();
        self.schedule.deferred_primary&=!mode.bit();
        if mode==Mode::Ammo{self.entry.ammo=equipment::AmmoAttempt::default();}
        if mode==Mode::VehicleRepair{self.vehicle=None;}
        if mode==Mode::VehicleUnlock{self.entry.unlock=trainer::UnlockAttempt::default();}
        if mode==Mode::VehicleAlarm{self.entry.alarm=trainer::AlarmAttempt::default();}
        if mode==Mode::VehicleStart{self.entry.driver=trainer::EngineAttempt::default();}
        if mode==Mode::VehicleKeys{self.entry.keys=None;}
        if mode==Mode::VehicleHotwire{self.entry.hotwire=None;}
    }
    fn stale(&self,now:Instant,p:Option<Player>)->bool{
        now.saturating_duration_since(self.last_tick)>STALL_LIMIT||p!=Some(self.player)
    }
}
static STATE:Mutex<Option<Active>>=Mutex::new(None);

// Fixed-size, read-only-to-the-UI timing history for the most recently
// observed maintenance player. Reset a mode at successful enable; do not
// include the enabling write, watchdog, or off-time in measured cadence.
#[derive(Clone,Copy)]
struct ModeTiming{
    runs:u64,failures:u64,deferrals:u64,last_finished:Option<Instant>,
    gap:Option<Duration>,work:Duration,max_work:Duration,late:Duration,max_late:Duration,
    minimum_ms:u16,last_error:Option<&'static str>,
}
impl ModeTiming{
    const EMPTY:Self=Self{runs:0,failures:0,deferrals:0,last_finished:None,
        gap:None,work:Duration::ZERO,max_work:Duration::ZERO,late:Duration::ZERO,
        max_late:Duration::ZERO,minimum_ms:0,last_error:None};
    fn record(&mut self,minimum_ms:u16,due:Instant,started:Instant,finished:Instant,result:Result<(),&'static str>){
        self.runs=self.runs.saturating_add(1);
        self.failures=self.failures.saturating_add(u64::from(result.is_err()));
        self.gap=self.last_finished.map(|last|finished.saturating_duration_since(last));
        self.last_finished=Some(finished);
        self.minimum_ms=minimum_ms;
        self.work=finished.saturating_duration_since(started);
        self.max_work=self.max_work.max(self.work);
        self.late=started.saturating_duration_since(due);
        self.max_late=self.max_late.max(self.late);
        self.last_error=result.err();
    }
}
#[derive(Clone,Copy)]
struct TimingBook{player:Option<Player>,modes:[ModeTiming;MODES.len()]}
impl TimingBook{
    const fn new()->Self{Self{player:None,modes:[ModeTiming::EMPTY;MODES.len()]}}
    fn bind(&mut self,p:Player){
        if self.player!=Some(p){*self=Self{player:Some(p),..Self::new()};}
    }
    fn reset(&mut self,p:Player,mask:u16){
        self.bind(p);
        for mode in MODES{
            if mask&mode.bit()!=0{self.modes[mode.index()]=ModeTiming::EMPTY;}
        }
    }
    fn mode(&mut self,p:Player,mode:Mode)->&mut ModeTiming{
        self.bind(p);
        &mut self.modes[mode.index()]
    }
    fn summary(&self)->String{
        let Some(p)=self.player else{return "Timing: no loop samples".into();};
        if self.modes.iter().all(|m|m.runs==0&&m.deferrals==0){
            return "Timing: no loop samples".into();
        }
        let work=self.modes.iter().map(|m|m.max_work).max().unwrap_or_default();
        let late=self.modes.iter().map(|m|m.max_late).max().unwrap_or_default();
        format!("{} timing: max {}ms / late {}ms",p.name(),work.as_millis(),late.as_millis())
    }
    fn report(&self)->String{
        use std::fmt::Write as _;
        let mut out=String::from("Assist timing (periodic checks, not confirmed writes):\n");
        let Some(p)=self.player else{out.push_str("No samples yet.\n");return out;};
        let _=writeln!(out,"Last sampled player: {}; retained after stop; reset on mode enable / player change.",p.name());
        let _=writeln!(out,"Completion gap includes scheduling/foreground delays; lateness is relative to the planned due time. Work excludes identity checks and other modes.");
        for mode in MODES{
            let v=self.modes[mode.index()];
            if v.runs==0&&v.deferrals==0{continue;}
            let gap=v.gap.map_or_else(||"n/a".into(),|g|g.as_millis().to_string());
            let minimum=if v.runs==0{"n/a".into()}else{v.minimum_ms.to_string()};
            let _=writeln!(out,"{}: checks={} failures={} deferred={} min_ms={} gap_ms={} work_ms={} max_work_ms={} late_ms={} max_late_ms={} last_error={}",
                mode.interval_label(),v.runs,v.failures,v.deferrals,minimum,gap,
                v.work.as_millis(),v.max_work.as_millis(),v.late.as_millis(),v.max_late.as_millis(),
                v.last_error.unwrap_or("none"));
        }
        if self.modes.iter().all(|m|m.runs==0&&m.deferrals==0){out.push_str("No periodic checks completed yet.\n");}
        out
    }
}
static TIMINGS:Mutex<TimingBook>=Mutex::new(TimingBook::new());
fn reset_timing(p:Player,mask:u16){
    TIMINGS.lock().unwrap_or_else(|e|e.into_inner()).reset(p,mask);
}
pub(crate) fn timing_label()->String{
    let book=*TIMINGS.lock().unwrap_or_else(|e|e.into_inner());
    book.summary()
}
pub(crate) fn timing_report()->String{
    let book=*TIMINGS.lock().unwrap_or_else(|e|e.into_inner());
    book.report()
}
fn timed_maintain(s:&Session<'_>,p:Player,mode:Mode,vehicle:Option<Guid>,entry:&mut EntryState,schedule:&Schedule)
    ->(Result<(),&'static str>,Instant){
    let started=Instant::now();
    let result=maintain(s,p,mode,vehicle,entry);
    let finished=Instant::now();
    let i=mode.index();
    TIMINGS.lock().unwrap_or_else(|e|e.into_inner()).mode(p,mode)
        .record(schedule.intervals[i],schedule.due[i],started,finished,result);
    (result,finished)
}
fn note_deferral(p:Player,mode:Mode){
    let mut book=TIMINGS.lock().unwrap_or_else(|e|e.into_inner());
    let timing=book.mode(p,mode);
    timing.deferrals=timing.deferrals.saturating_add(1);
}
fn paired_budget_exhausted(started:Instant,now:Instant,completed_pairs:usize)->bool{
    completed_pairs!=0&&now.saturating_duration_since(started)>=MIN_SPACING
}
pub(crate) fn enabled(p:Option<Player>,mode:Mode)->bool{
    STATE.lock().unwrap_or_else(|e|e.into_inner()).is_some_and(|a|Some(a.player)==p && a.mask&mode.bit()!=0)
}
pub(crate) fn verification_pending(p:Option<Player>,mode:Mode)->bool{
    STATE.lock().unwrap_or_else(|e|e.into_inner()).is_some_and(|a|
        Some(a.player)==p&&a.mask&mode.bit()!=0&&match mode{
            Mode::Ammo=>a.entry.ammo.verification_pending(),
            Mode::VehicleUnlock=>a.entry.unlock.verification_pending(),
            Mode::VehicleAlarm=>a.entry.alarm.verification_pending(),
            Mode::VehicleStart=>a.entry.driver.verification_pending(),
            _=>false,
        })
}
// The serialized acquisition poll can disable just this mode on an
// uncertain receipt without touching resource/vehicle modes or preferences.
pub(crate) fn stop_armor_stock(player:Player){
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(active)=state.as_mut().filter(|a|a.player==player){
        active.disable(Mode::ArmorStock);
        if active.mask==0{*state=None;}
    }
}
pub(crate) fn any()->bool{
    STATE.lock().unwrap_or_else(|e|e.into_inner()).is_some_and(|a|a.mask!=0)
}
// Explicit disable clears selected toggles. A session pause or safety stop
// only cancels runtime work and launch restoration, never the INI profile.
pub(crate) fn stop_requested()->Result<&'static str,&'static str>{
    config::select_assists(config::ASSIST_MASK,false);
    stop_all()
}
pub(crate) fn stop_all()->Result<&'static str,&'static str>{
    cancel_restore(PROFILE_MASK);
    *STATE.lock().unwrap_or_else(|e|e.into_inner())=None;
    Ok("Automatic assists disabled. No persistent mode flags were changed.")
}
fn alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    health_alive(s,p)
}
fn health_alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    let v=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if (1..=1_000_000).contains(&v){Ok(())}else{Err("Player dead or health unavailable.")}
}

pub(crate) fn refill_ammo(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if equipment::refill_current(s,p)?{Ok("Current owned firearm reserve verified at capacity.")}
    else{Err("Equip an owned firearm with readable ammo capacity first.")}
}
fn maintain(s:&Session<'_>,p:Player,mode:Mode,vehicle:Option<Guid>,entry:&mut EntryState)->Result<(),&'static str>{
    match mode {
        Mode::Health=>trainer::execute(s,p,Action::Health).map(|_|()),
        Mode::Stamina=>trainer::execute(s,p,Action::Stamina).map(|_|()),
        Mode::Wanted=>trainer::execute(s,p,Action::ClearWanted).map(|_|()),
        Mode::Ammo=>{
            entry.ammo=equipment::auto_refill_current(s,p,entry.ammo)?;
            Ok(())
        },
        Mode::Vitals=>trainer::maintain_vitals(s,p),
        Mode::ArmorStock=>crate::acquisition::armor::maintain_stock(s,p),
        Mode::VehicleRepair=>trainer::repair_vehicle(s,p,vehicle.ok_or("No pinned vehicle.")?,false),
        Mode::VehicleUnlock=>{
            entry.unlock=trainer::auto_unlock_attempt(s,p,entry.unlock)?;
            Ok(())
        },
        Mode::VehicleAlarm=>{
            entry.alarm=trainer::auto_unalarm_attempt(s,p,entry.alarm)?;
            Ok(())
        },
        Mode::VehicleStart=>{
            entry.driver=trainer::auto_start_attempt(s,p,entry.driver)?;
            Ok(())
        },
        Mode::VehicleKeys=>{
            entry.keys=trainer::auto_keys_attempt(s,p,entry.keys)?;
            Ok(())
        },
        Mode::VehicleHotwire=>{
            entry.hotwire=trainer::auto_hotwire_attempt(s,p,entry.hotwire)?;
            Ok(())
        },
    }
}
pub(crate) fn preferred(mode:Mode)->bool{
    config::selected_assists()&mode.bit()!=0
}
pub(crate) fn edit_preference(mode:Mode)->&'static str{
    if mode.bit()&PROFILE_MASK==0{return "This assist is session-only.";}
    // Only the preference changes. Suppress any pending restore of this
    // mode; never start/stop game maintenance from the UI thread.
    cancel_restore(mode.bit());
    match config::toggle_assist_preference(profile_bits(mode.bit())){
        Some(true)=>"Preference ON. Apply preferences to affect this session.",
        Some(false)=>"Preference OFF. Apply preferences to affect this session.",
        None=>"Invalid assist preference.",
    }
}
fn reconcile_profile(active:u16,desired:u16)->(u16,u16){
    let desired=desired&PROFILE_MASK;
    let retained=active&(!PROFILE_MASK|desired);
    (retained,desired&!retained)
}
// Capture the real current session, not stale or queued preferences.
// The explicit action is serialized with native maintenance; it never
// enables a mode or restores a session-only experiment.
pub(crate) fn save_current_preset(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    alive(s,p)?;
    check_stop()?;
    if restore_pending(){return Err("Assist restore pending; finish it or pause before saving live state.");}
    let mask={
        let state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        match state.as_ref(){
            Some(active) if active.stale(Instant::now(),Some(p))=>return Err("Assist state stale; refresh before saving."),
            Some(active)=>profile_bits(active.mask),
            None=>0,
        }
    };
    s.check_player(p)?;
    check_stop()?;
    config::save_live_toggles(mask)
}
pub(crate) fn apply_profile(s:&Session<'_>,p:Player,expected:u16)->Result<&'static str,&'static str>{
    if expected&!PROFILE_MASK!=0||config::selected_assists()!=expected{
        return Err("Assist preferences changed; select Apply again.");
    }
    alive(s,p)?;
    check_stop()?;
    let now=Instant::now();
    clear_stale(now,Some(p));
    // Keep active matching preferences and all session-only assists.
    // Turning off deselected modes changes local state only. Starting missing
    // modes is staged through the existing checked restore scheduler.
    let missing={
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        let (retained,missing)=reconcile_profile(state.as_ref().map_or(0,|a|a.mask),expected);
        if retained==0{*state=None;}
        else if let Some(active)=state.as_mut(){
            for mode in MODES{
                if active.mask&mode.bit()!=0&&retained&mode.bit()==0{active.disable(mode);}
            }
            active.last_tick=now;
        }
        missing
    };
    RESTORE.lock().unwrap_or_else(|e|e.into_inner()).arm(p,missing,now);
    if missing==0{Ok("Current assists match selected preferences.")}
    else{Ok("Applying selected assists in sequence for this player.")}
}
pub(crate) fn toggle(s:&Session<'_>,p:Player,mode:Mode)->Result<&'static str,&'static str>{
    cancel_switch_restore();
    cancel_restore(mode.bit());
    {
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(a)=state.as_mut().filter(|a|a.player==p && a.mask&mode.bit()!=0){
            a.disable(mode);
            if a.mask==0||a.stale(Instant::now(),Some(p)){*state=None;}
            drop(state);
            config::select_assists(profile_bits(mode.bit()),false);
            return Ok("Automatic assist disabled.");
        }
    }
    enable_mode(s,p,mode)?;
    config::select_assists(profile_bits(mode.bit()),true);
    Ok("Automatic assist enabled for this player.")
}
fn enable_mode(s:&Session<'_>,p:Player,mode:Mode)->Result<(),&'static str>{
    // Restore uses this same path as live toggles; a saved preference
    // must not bypass a feature disabled in the current INI.
    if !Action::ToggleAssist(mode).allowed(config::get()){
        return Err("Assist disabled by feature configuration.");
    }
    clear_stale(Instant::now(),Some(p));
    s.preflight(mode.required())?;
    if mode==Mode::VehicleUnlock&&config::get().auto_unlock_ahead&&!trainer::ahead_unlock_available(s){
        crate::experiments::note("Auto unlock ahead unavailable: missing validated probe/vehicle/control native; using entry-task fallback.".to_string());
    }
    alive(s,p)?;
    let vehicle=if mode==Mode::VehicleRepair{Some(trainer::vehicle(s,p)?)}else{None};
    check_stop()?;
    // Entry modes never write on enable. Seed the current driver seat so
    // enabling Auto start does not restart an engine deliberately stopped.
    let driver=if mode==Mode::VehicleStart{trainer::current_driver_vehicle(s,p)?}else{None};
    let mut initial=EntryState::default();
    if mode==Mode::ArmorStock{
        // A manually confirmed grant must precede automatic stock requests.
        // Enabling the loop is read-only; the first check is scheduled later.
        crate::acquisition::armor::check_stock_ready(s,p)?;
    }else if !mode.entry_mode(){
        maintain(s,p,mode,vehicle,&mut initial)?;
    }
    s.check_player(p)?;
    check_stop()?;
    let now=Instant::now();
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let a=state.get_or_insert_with(||Active::new(p,now));
    a.schedule.sync_intervals(config::assist_intervals());
    a.mask|=mode.bit();
    if mode==Mode::Ammo{a.entry.ammo=initial.ammo;}
    if mode==Mode::VehicleRepair{a.vehicle=vehicle;}
    if mode==Mode::VehicleUnlock{a.entry.unlock=trainer::UnlockAttempt::default();}
    if mode==Mode::VehicleAlarm{a.entry.alarm=trainer::AlarmAttempt::default();}
    if mode==Mode::VehicleStart{a.entry.driver=trainer::EngineAttempt::observed(driver);}
    if mode==Mode::VehicleKeys{a.entry.keys=None;}
    if mode==Mode::VehicleHotwire{a.entry.hotwire=None;}
    a.last_tick=now;
    a.schedule.enabled(mode.bit(),now);
    drop(state);
    reset_timing(p,mode.bit());
    Ok(())
}
fn check_stop()->Result<(),&'static str>{
    if crate::native::assist_stop_pending(){Err("Automatic assist request cancelled.")}else{Ok(())}
}
fn clear_stale(now:Instant,p:Option<Player>){
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    if state.as_ref().is_some_and(|a|a.stale(now,p)){*state=None;}
}
pub(crate) fn enable_survival(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let mask=Mode::Health.bit()|Mode::Stamina.bit()|Mode::Vitals.bit();
    cancel_switch_restore();
    cancel_restore(mask);
    clear_stale(Instant::now(),Some(p));
    s.preflight(Action::RefillAllVitals.required())?;
    alive(s,p)?;
    check_stop()?;
    maintain(s,p,Mode::Health,None,&mut EntryState::default())?;
    check_stop()?;
    maintain(s,p,Mode::Stamina,None,&mut EntryState::default()).map_err(|_|"Health restored; survival assists not enabled.")?;
    check_stop()?;
    maintain(s,p,Mode::Vitals,None,&mut EntryState::default()).map_err(|_|"Health/stamina restored; body vitals unavailable; no new assists enabled.")?;
    s.check_player(p)?;
    check_stop()?;
    let now=Instant::now();
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let active=state.get_or_insert_with(||Active::new(p,now));
    active.schedule.sync_intervals(config::assist_intervals());
    active.mask|=mask;
    active.last_tick=now;
    active.schedule.enabled(mask,now);
    drop(state);
    reset_timing(p,mask);
    config::select_assists(profile_bits(mask),true);
    Ok("Health, stamina and body vital assists enabled.")
}

// Consume the launch profile once, after normal native initialization.
// The first player must remain stable for 600 ms. Manual changes suppress
// the corresponding pending mode; a stop or a changed bound player cancels
// the remainder. Optional handoff is a separate bounded restore plan, only
// for previously active, selected modes on an actual protagonist change.
const RESTORE_STABLE:Duration=Duration::from_millis(600);
const SWITCH_STABLE:Duration=Duration::from_millis(1500);
const SWITCH_WINDOW:Duration=Duration::from_secs(15);
fn story_character(p:Player)->bool{matches!(p.character,0x2FE5AF54|0x257E5BAC)}
fn different_protagonist(from:Player,to:Player)->bool{
    story_character(from)&&story_character(to)&&from.character!=to.character
        &&from.ped!=to.ped
}
#[derive(Clone,Copy)]
struct SwitchWindow{from:Player,deadline:Instant}
fn handoff_mask(old:Active,p:Option<Player>,now:Instant,selected:u16,opt_in:bool)->u16{
    if !opt_in||!story_character(old.player)||now.saturating_duration_since(old.last_tick)>STALL_LIMIT
        ||p.is_some_and(|p|!different_protagonist(old.player,p)){
        0
    }else{old.mask&selected&PROFILE_MASK}
}
#[derive(Default)]
struct Restore{
    initialized:bool,remaining:u16,candidate:Option<(Player,Instant)>,
    bound:Option<Player>,last_tick:Option<Instant>,next:Option<Instant>,switch:Option<SwitchWindow>,
}
impl Restore{
    const fn new()->Self{
        Self{initialized:false,remaining:0,candidate:None,bound:None,last_tick:None,next:None,switch:None}
    }
    fn waiting_mask(&self,launch:u16,selected:u16)->u16{
        (if self.initialized{self.remaining}else{launch})&selected&PROFILE_MASK
    }
    fn waiting_for(&self,launch:u16,selected:u16,p:Option<Player>)->u16{
        if self.bound.is_some()&&self.bound!=p{0}else{self.waiting_mask(launch,selected)}
    }
    fn initialize(&mut self,mask:u16){
        if !self.initialized{self.initialized=true;self.remaining=mask&PROFILE_MASK;}
    }
    fn arm(&mut self,p:Player,mask:u16,now:Instant){
        *self=Self{initialized:true,remaining:mask&PROFILE_MASK,
            candidate:Some((p,now)),bound:Some(p),last_tick:Some(now),next:Some(now+MIN_SPACING),switch:None};
    }
    fn arm_switch(&mut self,from:Player,mask:u16,now:Instant){
        *self=Self{initialized:true,remaining:mask&PROFILE_MASK,
            candidate:None,bound:None,last_tick:Some(now),next:Some(now+MIN_SPACING),
            switch:Some(SwitchWindow{from,deadline:now+SWITCH_WINDOW})};
    }
    fn switch_pending(&self)->bool{self.switch.is_some()&&self.remaining!=0}
    fn cancel_switch(&mut self){
        if self.switch.is_some(){self.remaining=0;self.switch=None;}
    }
    fn suppress(&mut self,launch:u16,mask:u16){
        self.initialize(launch);
        self.remaining&=!mask;
    }
    fn plan(&mut self,launch:u16,p:Option<Player>,now:Instant,paused:bool)->Option<(Player,Mode)>{
        self.initialize(launch);
        if self.remaining==0{return None;}
        let stalled=self.last_tick.is_some_and(|at|now.saturating_duration_since(at)>STALL_LIMIT);
        if let Some(window)=self.switch{
            if stalled||now>=window.deadline||p.is_some_and(|p|!different_protagonist(window.from,p)){
                self.cancel_switch();
                return None;
            }
        }
        if let Some(bound)=self.bound{
            if p!=Some(bound)||stalled{self.remaining=0;return None;}
        }else if stalled{
            self.candidate=None;
        }
        self.last_tick=Some(now);
        let Some(p)=p else{self.candidate=None;return None;};
        if self.candidate.is_none_or(|(old,_)|old!=p){
            self.candidate=Some((p,now));
            return None;
        }
        let stable=if self.switch.is_some(){SWITCH_STABLE}else{RESTORE_STABLE};
        if self.candidate.is_some_and(|(_,at)|now.saturating_duration_since(at)<stable){return None;}
        if paused{self.defer_until(now+MIN_SPACING);return None;}
        if self.next.is_some_and(|at|now<at){return None;}
        let mode=MODES.into_iter().find(|mode|self.remaining&mode.bit()!=0)?;
        self.bound=Some(p);
        self.remaining&=!mode.bit();
        Some((p,mode))
    }
    fn defer_until(&mut self,at:Instant){
        self.next=Some(self.next.map_or(at,|previous|previous.max(at)));
    }
    fn completed(&mut self,now:Instant){self.defer_until(now+MIN_SPACING);}
}
static RESTORE:Mutex<Restore>=Mutex::new(Restore::new());
fn cancel_switch_restore(){
    RESTORE.lock().unwrap_or_else(|e|e.into_inner()).cancel_switch();
}
pub(crate) fn toggle_switch_resume()->&'static str{
    if config::toggle_resume_on_switch(){
        "Resume on character switch enabled for future transitions."
    }else{
        cancel_switch_restore();
        "Resume on character switch disabled; pending handoff cancelled."
    }
}
// Clear the old entity-bound state before even considering a handoff.
// The old active mask is the ceiling: a failed or paused mode cannot
// become eligible just because its saved preference is still ON.
fn handle_departure(old:Active,p:Option<Player>,now:Instant)->String{
    let mut restore=RESTORE.lock().unwrap_or_else(|e|e.into_inner());
    let interrupted=restore.switch_pending();
    restore.suppress(config::get().assists.mask,PROFILE_MASK);
    restore.cancel_switch();
    let mask=if interrupted{0}else{
        handoff_mask(old,p,now,config::selected_assists(),config::resume_on_switch())
    };
    let message=if mask!=0{
        restore.arm_switch(old.player,mask,now);
        format!("{} assists stopped; waiting for other protagonist ({} eligible modes).",old.player.name(),mask.count_ones())
    }else{"Automatic assists stopped: player changed or script updates paused.".into()};
    drop(restore);
    crate::experiments::note(message.clone());
    message
}
fn take_stale(now:Instant,p:Option<Player>)->Option<Active>{
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    if state.as_ref().is_some_and(|a|a.stale(now,p)){state.take()}else{None}
}
pub(crate) fn restore_pending()->bool{
    let launch=config::get().assists.mask;
    let selected=config::selected_assists();
    RESTORE.lock().unwrap_or_else(|e|e.into_inner()).waiting_mask(launch,selected)!=0
}
fn queued_mask(player:Option<Player>)->u16{
    let launch=config::get().assists.mask;
    let selected=config::selected_assists();
    RESTORE.lock().unwrap_or_else(|e|e.into_inner()).waiting_for(launch,selected,player)
}
pub(crate) fn queued(player:Option<Player>,mode:Mode)->bool{
    !crate::native::assist_stop_pending()&&queued_mask(player)&mode.bit()!=0
}
pub(crate) fn session_label(player:Option<Player>)->String{
    if crate::native::assist_stop_pending(){return "Assists: stopping".into();}
    let active=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref()
        .filter(|a|Some(a.player)==player&&!a.stale(Instant::now(),player)).map_or(0,|a|a.mask);
    let queued=queued_mask(player)&!active;
    let selected=config::selected_assists();
    format!("Live: {} | queued: {} | pref: {}",active.count_ones(),queued.count_ones(),selected.count_ones())
}
fn cancel_restore(mask:u16){
    RESTORE.lock().unwrap_or_else(|e|e.into_inner()).suppress(config::get().assists.mask,mask);
}
fn restore_step(s:&Session<'_>,p:Option<Player>,now:Instant,paused:bool)->Option<String>{
    // Restoration and ordinary maintenance share the same native-work
    // budget, including when a manually enabled mode is already active.
    let earliest=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(|a|a.schedule.not_before);
    let (job,cancelled)={
        let mut restore=RESTORE.lock().unwrap_or_else(|e|e.into_inner());
        let switch_pending=restore.switch_pending();
        if switch_pending&&!config::resume_on_switch(){restore.cancel_switch();}
        // A preference cleared after Apply was queued must not start a
        // new mode. Edits never add modes to an in-progress restore plan.
        restore.suppress(config::get().assists.mask,!config::selected_assists());
        if let Some(at)=earliest{restore.defer_until(at);}
        let job=restore.plan(config::get().assists.mask,p,now,paused);
        (job,switch_pending&&job.is_none()&&!restore.switch_pending())
    };
    if cancelled{
        let message="Character handoff cancelled; use Apply preferences to resume.";
        crate::experiments::note(message);
        return Some(message.into());
    }
    let (p,mode)=job?;
    // Validate life/identity before each restoration, even if an earlier
    // mode succeeded. Failure here cancels all remaining restoration.
    if let Err(e)=alive(s,p){
        let _=stop_all();
        return Some(format!("Saved assists stopped: {e}"));
    }
    let result=enable_mode(s,p,mode);
    let completed=Instant::now();
    RESTORE.lock().unwrap_or_else(|e|e.into_inner()).completed(completed);
    if let Some(active)=STATE.lock().unwrap_or_else(|e|e.into_inner()).as_mut(){
        active.schedule.not_before=active.schedule.not_before.max(completed+MIN_SPACING);
        active.last_tick=completed;
    }
    let message=match result{
        Ok(())=>format!("Restored selected assist: {}",mode.label()),
        Err(e)=>format!("Selected {} not enabled: {e}",mode.label()),
    };
    crate::experiments::note(message.clone());
    Some(message)
}

// did_work tells the dispatcher to defer passive menu sampling for just
// this update. A local state-only stop does not consume the native slot.
pub(crate) fn tick(s:&Session<'_>,foreground_job:bool)->(bool,Option<String>){
    // Only the serialized script dispatcher mutates STATE; the menu reads it.
    // Do not hold a Rust lock during native engine calls.
    if crate::native::assist_stop_pending(){return (false,None);}
    let now=Instant::now();
    let player=crate::native::player_snapshot();
    // Invalidate stale active state before attempting another saved mode.
    if let Some(old)=take_stale(now,player){
        return (false,Some(handle_departure(old,player,now)));
    }
    if let Some(message)=restore_step(s,player,now,foreground_job){return (true,Some(message));}
    let intervals=config::assist_intervals();
    let (p,work,vehicle,paired,mut entry,schedule)={
        let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
        let Some(a)=state.as_mut()else{return (false,None);};
        a.last_tick=now;
        a.schedule.sync_intervals(intervals);
        let Some(work)=a.schedule.plan(a.mask,now,foreground_job)else{return (false,None);};
        (a.player,work,a.vehicle,a.schedule.paired_due(work,a.mask,now),a.entry,a.schedule)
    };
    // The periodic snapshot can lag a switch by 300 ms. Reuse the
    // existing identity check (no extra native calls) so a transition
    // during this interval can enter the same bounded handoff path.
    let actual=s.player();
    if actual!=Ok(p){
        let actual=actual.ok();
        let observed_at=Instant::now();
        crate::native::publish_player_observation(actual,observed_at);
        if let Some(old)=take_stale(observed_at,actual){
            return (true,Some(handle_departure(old,actual,observed_at)));
        }
        let _=stop_all();
        return (true,Some("Automatic assists stopped: player identity unavailable.".into()));
    }
    if let Err(e)=health_alive(s,p){
        let _=stop_all();
        return (true,Some(format!("Automatic assists stopped: {e}")));
    }
    if crate::native::assist_stop_pending(){return (true,None);}
    // Try enabled alarm/key steps before unlocking and key/hotwire steps
    // before starting. The same validated entry/driver path is used by
    // standalone steps, with their own per-target write limits.
    let paired_started=Instant::now();
    let mut paired_results=[None;2];
    let mut completed_pairs=0;
    for (i,mode) in paired.into_iter().enumerate(){
        if crate::native::assist_stop_pending()
            ||paired_budget_exhausted(paired_started,Instant::now(),completed_pairs){break;}
        if let Some(mode)=mode{
            let (result,finished)=timed_maintain(s,p,mode,vehicle,&mut entry,&schedule);
            paired_results[i]=Some((mode,result,finished));
            completed_pairs+=1;
        }
    }
    // A running native cannot be interrupted. After it returns, do not
    // begin more paired/primary work if the shared slot budget is spent.
    // The primary keeps its original deadline and next fair turn.
    if crate::native::assist_stop_pending(){return (true,None);}
    let defer=paired_budget_exhausted(paired_started,Instant::now(),completed_pairs);
    let result=match work{
        Work::Maintain(mode) if defer=>{note_deferral(p,mode);None},
        Work::Maintain(mode)=>Some(timed_maintain(s,p,mode,vehicle,&mut entry,&schedule).0),
        Work::Watchdog=>Some(Ok(())),
    };
    let mut state=STATE.lock().unwrap_or_else(|e|e.into_inner());
    let mut message=None;
    if let Some(a)=state.as_mut(){
        let completed=Instant::now();
        if let (Work::Maintain(mode),None)=(work,result){
            a.schedule.defer_primary(mode,completed);
        }else{
            a.schedule.completed(work,completed);
        }
        a.entry=entry;
        for (mode,result,finished) in paired_results.into_iter().flatten(){
            a.schedule.mark_done(mode,finished);
            if let Err(e)=result{
                a.disable(mode);
                let error=format!("{} stopped: {e}",mode.label());
                crate::experiments::note(error.clone());
                message=Some(error);
            }
        }
        if let (Work::Maintain(mode),Some(Err(e)))=(work,result){
            a.disable(mode);
            let error=format!("{} stopped: {e}",mode.label());
            crate::experiments::note(error.clone());
            message=Some(error);
        }
        if a.mask==0{*state=None;}
    }
    (true,message)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn ms(n:u64)->Duration{Duration::from_millis(n)}
    #[test] fn persisted_mode_mapping_keeps_legacy_bits_and_selected_vehicle_modes(){
        for (mode,bit) in [Mode::Health,Mode::Stamina,Mode::Wanted,Mode::Ammo,Mode::Vitals,
            Mode::VehicleUnlock,Mode::VehicleAlarm,Mode::VehicleStart].into_iter().zip(config::ASSIST_BITS){
            assert_eq!(mode.bit(),bit);
            assert_ne!(mode.bit()&PROFILE_MASK,0);
        }
        assert_eq!(config::ASSIST_BITS.into_iter().fold(0,|mask,bit|mask|bit),PROFILE_MASK);
        assert_eq!(Mode::VehicleRepair.bit()&PROFILE_MASK,0);
        assert_ne!(Mode::VehicleStart.bit(),0);
        assert_eq!(Mode::VehicleKeys.bit()&PROFILE_MASK,0);
        assert_eq!(Mode::VehicleHotwire.bit()&PROFILE_MASK,0);
        assert_eq!(Mode::ArmorStock.bit()&PROFILE_MASK,0);
        assert_eq!(Mode::ArmorStock.index(),config::ARMOR_INTERVAL_INDEX);
        assert!(!Action::ToggleAssist(Mode::ArmorStock).allowed(config::Settings::experiments_off()));
        assert!(Action::ToggleAssist(Mode::ArmorStock).allowed(config::Settings{armor_items:true,..config::Settings::default()}));
        assert_eq!(Mode::VehicleKeys.required(),trainer::AUTO_KEYS_REQUIRED);
        assert_eq!(Mode::VehicleHotwire.required(),trainer::AUTO_HOTWIRE_REQUIRED);
        let all=MODES.into_iter().fold(0,|mask,m|mask|m.bit());
        assert_eq!(all.count_ones() as usize,MODES.len());
        assert_eq!(profile_bits(Mode::VehicleAlarm.bit()|Mode::VehicleStart.bit()|Mode::Health.bit()),385);
        assert_eq!(Duration::from_millis(u64::from(config::DEFAULT_INTERVALS[Mode::VehicleUnlock.index()])),MIN_SPACING);
        assert_eq!(MODES.len(),config::INTERVAL_KEYS.len());
        assert_eq!(config::INTERVAL_KEYS[Mode::Health.index()],"health_interval_ms");
        assert_eq!(config::INTERVAL_KEYS[Mode::VehicleHotwire.index()],"vehicle_hotwire_interval_ms");
        assert_eq!(Mode::VehicleUnlock.required(),trainer::AUTO_UNLOCK_REQUIRED);
    }
    #[test] fn applying_profile_preserves_session_modes_and_skips_active_modes(){
        let vehicle=MODES.into_iter().fold(0,|mask,m|mask|m.bit())&!PROFILE_MASK;
        for active in 0u16..=(1u16<<MODES.len())-1{
            for raw in 0u16..=PROFILE_MASK{
                let desired=raw&PROFILE_MASK;
                let (retained,missing)=reconcile_profile(active,raw);
                assert_eq!(retained&vehicle,active&vehicle);
                assert_eq!(retained&PROFILE_MASK,active&desired);
                assert_eq!(missing,desired&!active);
                assert_eq!(retained&missing,0);
                assert_eq!((retained|missing)&PROFILE_MASK,desired);
            }
        }
        assert_eq!(reconcile_profile(0,vehicle),(0,0));
    }
    #[test] fn explicit_profile_rearm_is_bound_to_confirmed_player(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let other=Player{character:2,..p};
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        let mut restore=Restore::new();
        // Cancelled launch profile cannot silently rearm.
        restore.suppress(mask,PROFILE_MASK);
        assert_eq!(restore.plan(mask,Some(other),now,false),None);
        // An explicit apply is bound immediately, even before first work.
        restore.arm(p,mask,now);
        assert_eq!(restore.plan(mask,Some(other),now+ms(300),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(900),false),None);
        // Explicit rearm for the other protagonist is allowed.
        restore.arm(other,mask|Mode::VehicleRepair.bit(),now+ms(1000));
        assert_eq!(restore.plan(mask,Some(other),now+ms(1599),false),None);
        assert_eq!(restore.plan(mask,Some(other),now+ms(1600),false),Some((other,Mode::Health)));
        restore.completed(now+ms(1600));
        restore.suppress(mask,Mode::Ammo.bit());
        assert_eq!(restore.plan(mask,Some(other),now+ms(1900),false),None);
    }
    #[test] fn pause_consumes_launch_restore_without_changing_selected_mask(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let other=Player{character:2,..p};
        let selected=Mode::Health.bit()|Mode::VehicleUnlock.bit();
        let session_only=Mode::ArmorStock.bit();
        let mut restore=Restore::new();
        assert_eq!(restore.waiting_mask(selected,selected),selected);
        restore.suppress(selected,PROFILE_MASK);
        assert_eq!(restore.waiting_mask(selected,selected),0);
        assert_eq!(restore.plan(selected,Some(p),now+ms(1000),false),None);
        // Explicit Apply after a pause uses the original preferences, but
        // does not restore session-only modes or another player's plan.
        restore.arm(p,selected|session_only,now);
        assert_eq!(restore.waiting_for(selected,selected,Some(p)),selected);
        assert_eq!(restore.waiting_for(selected,selected,Some(other)),0);
        assert_eq!(restore.waiting_for(selected,Mode::Health.bit(),Some(p)),Mode::Health.bit());
        assert_eq!(restore.plan(selected,Some(p),now+ms(600),false),Some((p,Mode::Health)));
        assert_eq!(restore.waiting_for(selected,selected,Some(p)),Mode::VehicleUnlock.bit());
    }
    #[test] fn handoff_only_includes_active_selected_modes_of_the_other_protagonist(){
        let now=Instant::now();
        let lucia=Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54};
        let jason=Player{ped:Guid([3,4]),character:0x257E5BAC,..lucia};
        let mut old=Active::new(lucia,now);
        old.mask=Mode::Health.bit()|Mode::Stamina.bit()|Mode::VehicleRepair.bit()|Mode::ArmorStock.bit();
        let selected=Mode::Health.bit()|Mode::Ammo.bit();
        assert_eq!(handoff_mask(old,Some(jason),now,selected,true),Mode::Health.bit());
        assert_eq!(handoff_mask(old,None,now,selected,true),Mode::Health.bit());
        assert_eq!(handoff_mask(old,Some(jason),now,selected,false),0);
        let respawn=Player{ped:Guid([5,6]),..lucia};
        assert_eq!(handoff_mask(old,Some(respawn),now,selected,true),0);
        assert_eq!(handoff_mask(old,Some(jason),now+STALL_LIMIT+ms(1),selected,true),0);
        assert_eq!(handoff_mask(old,Some(jason),now,Mode::Ammo.bit(),true),0);
    }
    #[test] fn handoff_waits_for_stable_new_player_and_respects_foreground_jobs(){
        let now=Instant::now();
        let lucia=Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54};
        let jason=Player{ped:Guid([3,4]),character:0x257E5BAC,..lucia};
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        let mut restore=Restore::new();
        restore.arm_switch(lucia,mask|Mode::VehicleRepair.bit(),now);
        assert!(restore.switch_pending());
        assert_eq!(restore.plan(mask,None,now+ms(300),false),None);
        assert_eq!(restore.plan(mask,Some(jason),now+ms(600),false),None);
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2099),false),None);
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2100),true),None);
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2349),false),None);
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2350),false),Some((jason,Mode::Health)));
        restore.completed(now+ms(2350));
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2600),false),Some((jason,Mode::Ammo)));
        assert!(!restore.switch_pending());
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2850),false),None);
    }
    #[test] fn handoff_does_not_retry_after_pause_same_character_timeout_or_stall(){
        let now=Instant::now();
        let lucia=Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54};
        let jason=Player{ped:Guid([3,4]),character:0x257E5BAC,..lucia};
        let respawn=Player{ped:Guid([5,6]),..lucia};
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        let mut restore=Restore::new();
        restore.arm_switch(lucia,mask,now);
        assert_eq!(restore.plan(mask,Some(respawn),now+ms(300),false),None);
        assert!(!restore.switch_pending());
        restore.arm_switch(lucia,mask,now);
        for i in 1..=15{
            assert_eq!(restore.plan(mask,None,now+ms(i*1000),false),None);
        }
        assert!(!restore.switch_pending());
        restore.arm_switch(lucia,mask,now);
        assert_eq!(restore.plan(mask,Some(jason),now+STALL_LIMIT+ms(1),false),None);
        assert!(!restore.switch_pending());
        restore.arm_switch(lucia,mask,now);
        restore.suppress(mask,PROFILE_MASK);
        assert!(!restore.switch_pending());
        assert_eq!(restore.plan(mask,Some(jason),now+ms(2000),false),None);
        restore.arm_switch(lucia,mask,now);
        restore.cancel_switch();
        assert_eq!(restore.waiting_mask(mask,mask),0);
        // A normal explicit Apply is not a switch restore and is unaffected
        // when the user turns off the optional switch policy.
        restore.arm(jason,mask,now);
        restore.cancel_switch();
        assert_eq!(restore.plan(mask,Some(jason),now+ms(600),false),Some((jason,Mode::Health)));
    }
    #[test] fn launch_restore_waits_and_consumes_each_mode_once(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        let mut restore=Restore::new();
        assert_eq!(restore.plan(mask,None,now,false),None);
        assert_eq!(restore.plan(mask,Some(p),now,false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(599),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(600),true),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(849),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(850),false),Some((p,Mode::Health)));
        restore.completed(now+ms(850));
        assert_eq!(restore.plan(mask,Some(p),now+ms(1099),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(1100),false),Some((p,Mode::Ammo)));
        restore.completed(now+ms(1100));
        assert_eq!(restore.plan(mask,Some(p),now+ms(2000),false),None);
    }
    #[test] fn launch_restore_only_accepts_supported_vehicle_preferences(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let all=MODES.into_iter().filter(|m|m.index()>=Mode::VehicleRepair.index()).fold(0,|mask,m|mask|m.bit());
        let mut restore=Restore::new();
        assert_eq!(restore.plan(all,Some(p),now,false),None);
        for (i,mode) in [Mode::VehicleUnlock,Mode::VehicleAlarm,Mode::VehicleStart].into_iter().enumerate(){
            let at=now+ms(600+i as u64*250);
            assert_eq!(restore.plan(all,Some(p),at,false),Some((p,mode)));
            restore.completed(at);
        }
        assert_eq!(restore.plan(all,Some(p),now+ms(2000),false),None);
    }
    #[test] fn restoration_respects_shared_native_slot_and_stall(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let mask=Mode::Health.bit()|Mode::Ammo.bit();
        let mut restore=Restore::new();
        assert_eq!(restore.plan(mask,Some(p),now,false),None);
        restore.defer_until(now+ms(800));
        assert_eq!(restore.plan(mask,Some(p),now+ms(600),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(799),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(800),false),Some((p,Mode::Health)));
        restore.completed(now+ms(800));
        assert_eq!(restore.plan(mask,Some(p),now+ms(5801),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(7000),false),None);
    }
    #[test] fn launch_restore_respects_manual_stop_and_player_change(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let other=Player{character:2,..p};
        let mask=Mode::Health.bit()|Mode::Ammo.bit()|Mode::Vitals.bit();
        let mut restore=Restore::new();
        restore.suppress(mask,Mode::Health.bit());
        assert_eq!(restore.plan(mask,Some(p),now,false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(600),false),Some((p,Mode::Ammo)));
        restore.completed(now+ms(600));
        assert_eq!(restore.plan(mask,Some(other),now+ms(900),false),None);
        assert_eq!(restore.plan(mask,Some(p),now+ms(1800),false),None);
        let mut stopped=Restore::new();
        stopped.suppress(mask,PROFILE_MASK);
        assert_eq!(stopped.plan(mask,Some(p),now,false),None);
        assert_eq!(stopped.plan(mask,Some(p),now+ms(900),false),None);
    }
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
    #[test] fn entry_lane_gets_next_slot_even_with_all_resource_modes_due(){
        let now=Instant::now();
        let resources=[Mode::Health,Mode::Stamina,Mode::Wanted,Mode::Ammo,
            Mode::Vitals,Mode::VehicleRepair].into_iter().fold(0,|mask,m|mask|m.bit());
        let unlock=Mode::VehicleUnlock;
        let mask=resources|unlock.bit();
        let mut s=Schedule::new(now);
        assert_eq!(s.plan(mask,now,false),Some(Work::Maintain(unlock)));
        s.completed(Work::Maintain(unlock),now);
        assert_eq!(s.plan(mask,now+ms(249),false),None);
        let work=s.plan(mask,now+ms(250),false).unwrap();
        assert_eq!(work,Work::Maintain(Mode::Health));
        s.completed(work,now+ms(250));
        assert_eq!(s.plan(mask,now+ms(500),false),Some(Work::Maintain(unlock)));
        s.completed(Work::Maintain(unlock),now+ms(500));
        assert_eq!(s.plan(mask,now+ms(750),false),Some(Work::Maintain(Mode::Stamina)));
    }
    #[test] fn unused_lane_lends_slot_and_paused_work_does_not_change_turn(){
        let now=Instant::now();
        let mut s=Schedule::new(now);
        let unlock=Mode::VehicleUnlock;
        let mask=unlock.bit()|Mode::Vitals.bit();
        s.enabled(Mode::Vitals.bit(),now);
        assert_eq!(s.plan(mask,now+ms(250),false),Some(Work::Maintain(unlock)));
        s.completed(Work::Maintain(unlock),now+ms(250));
        assert!(!s.prefer_entry);
        assert_eq!(s.plan(mask,now+ms(500),true),None);
        assert!(!s.prefer_entry);
        assert_eq!(s.plan(mask,now+ms(749),false),None);
        assert_eq!(s.plan(mask,now+ms(750),false),Some(Work::Maintain(unlock)));
    }
    #[test] fn live_interval_change_reschedules_from_last_completed_without_burst(){
        let now=Instant::now();
        let mut schedule=Schedule::new(now);
        let health=Mode::Health;
        let mask=health.bit();
        schedule.enabled(mask,now);
        let mut intervals=config::DEFAULT_INTERVALS;
        intervals[health.index()]=2000;
        schedule.sync_intervals(intervals);
        assert_eq!(schedule.due[health.index()],now+ms(2000));
        assert_eq!(schedule.plan(mask,now+ms(500),false),None);
        intervals[health.index()]=250;
        schedule.sync_intervals(intervals);
        let work=schedule.plan(mask,now+ms(500),false).unwrap();
        assert_eq!(work,Work::Maintain(health));
        schedule.completed(work,now+ms(500));
        assert_eq!(schedule.plan(mask,now+ms(749),false),None);
        assert_eq!(schedule.due[health.index()],now+ms(750));
    }
    #[test] fn slow_pair_defers_primary_once_without_consuming_its_deadline(){
        let now=Instant::now();
        let unlock=Mode::VehicleUnlock;
        let alarm=Mode::VehicleAlarm;
        let health=Mode::Health;
        let mask=unlock.bit()|alarm.bit()|health.bit();
        let mut schedule=Schedule::new(now);
        let work=Work::Maintain(unlock);
        assert_eq!(schedule.plan(mask,now,false),Some(work));
        assert_eq!(schedule.paired_due(work,mask,now),[Some(alarm),None]);
        assert!(!paired_budget_exhausted(now,now+ms(249),1));
        assert!(!paired_budget_exhausted(now,now+ms(500),0));
        assert!(paired_budget_exhausted(now,now+ms(250),1));
        schedule.mark_done(alarm,now+ms(300));
        schedule.defer_primary(unlock,now+ms(300));
        assert_eq!(schedule.due[unlock.index()],now);
        assert_eq!(schedule.plan(mask,now+ms(549),false),None);
        assert_eq!(schedule.plan(mask,now+ms(550),false),Some(Work::Maintain(health)));
        schedule.completed(Work::Maintain(health),now+ms(550));
        // Round-robin can service alarm again before unlock. When unlock
        // is selected, it must run without another paired deferral.
        assert_eq!(schedule.plan(mask,now+ms(800),false),Some(Work::Maintain(alarm)));
        schedule.completed(Work::Maintain(alarm),now+ms(800));
        assert_eq!(schedule.plan(mask,now+ms(1050),false),Some(Work::Maintain(health)));
        schedule.completed(Work::Maintain(health),now+ms(1050));
        assert_eq!(schedule.plan(mask,now+ms(1300),false),Some(work));
        assert_eq!(schedule.paired_due(work,mask,now+ms(1300)),[None,None]);
        schedule.completed(work,now+ms(1300));
        assert_eq!(schedule.deferred_primary&unlock.bit(),0);
        assert_eq!(schedule.paired_due(work,mask,now+ms(1550)),[Some(alarm),None]);
    }
    #[test] fn timing_records_real_checks_and_keeps_failures_visible(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54};
        let other=Player{ped:Guid([3,4]),character:0x257E5BAC,..p};
        let mut book=TimingBook::new();
        let mode=Mode::VehicleUnlock;
        book.mode(p,mode).record(250,now,now+ms(100),now+ms(120),Ok(()));
        assert_eq!(book.modes[mode.index()].gap,None);
        book.mode(p,mode).record(250,now+ms(370),now+ms(500),now+ms(600),Err("test failure"));
        let v=book.modes[mode.index()];
        assert_eq!((v.runs,v.failures,v.gap),(2,1,Some(ms(480))));
        assert_eq!((v.work,v.max_work,v.late,v.max_late),(ms(100),ms(100),ms(130),ms(130)));
        assert_eq!(v.last_error,Some("test failure"));
        assert!(book.report().contains("gap_ms=480"));
        assert!(book.report().contains("last_error=test failure"));
        book.mode(p,Mode::Health).record(500,now,now,now+ms(1),Ok(()));
        book.reset(p,mode.bit());
        assert_eq!(book.modes[mode.index()].runs,0);
        assert_eq!(book.modes[Mode::Health.index()].runs,1);
        book.reset(other,mode.bit());
        assert_eq!(book.player,Some(other));
        assert!(book.modes.iter().all(|v|v.runs==0));
    }
    #[test] fn paired_entry_steps_respect_their_own_interval(){
        let now=Instant::now();
        let mut schedule=Schedule::new(now);
        let alarm=Mode::VehicleAlarm;
        let unlock=Mode::VehicleUnlock;
        let mask=alarm.bit()|unlock.bit();
        let work=Work::Maintain(unlock);
        let mut intervals=config::DEFAULT_INTERVALS;
        intervals[alarm.index()]=2000;
        schedule.sync_intervals(intervals);
        assert_eq!(schedule.paired_due(work,mask,now),[Some(alarm),None]);
        schedule.mark_done(alarm,now);
        assert_eq!(schedule.paired_due(work,mask,now+ms(250)),[None,None]);
        assert_eq!(schedule.paired_due(work,mask,now+ms(1999)),[None,None]);
        assert_eq!(schedule.paired_due(work,mask,now+ms(2000)),[Some(alarm),None]);
    }
    #[test] fn all_modes_get_a_turn_without_exceeding_shared_budget(){
        let now=Instant::now();
        let mut s=Schedule::new(now);
        let all=MODES.into_iter().fold(0,|mask,m|mask|m.bit());
        let mut seen=0;
        let resource_slots=MODES.into_iter().filter(|m|!m.entry_mode()).count() as u64;
        for i in 0..(resource_slots*2){
            let at=now+ms(i*250);
            let work=s.plan(all,at,false).unwrap();
            let Work::Maintain(mode)=work else{panic!("Expected due mode");};
            assert_eq!(mode.entry_mode(),i%2==0);
            seen|=mode.bit();
            s.completed(work,at);
            assert_eq!(s.plan(all,at+ms(249),false),None);
        }
        assert_eq!(seen,all);
    }
    #[test] fn armor_stock_is_ordinary_session_only_work(){
        let now=Instant::now();
        let mode=Mode::ArmorStock;
        let mut s=Schedule::new(now);
        s.enabled(mode.bit(),now);
        assert_eq!(s.due[mode.index()],now+ms(5000));
        assert_eq!(s.plan(mode.bit(),now+ms(1000),false),Some(Work::Watchdog));
        assert!(!mode.entry_mode());
        assert_eq!(entry_prerequisites(Work::Maintain(mode),u16::MAX),[None,None]);
        assert_eq!(reconcile_profile(mode.bit(),0),(mode.bit(),0));
    }
    #[test] fn disabling_auto_unlock_clears_attempt_without_touching_other_modes(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let mut active=Active::new(p,now);
        active.mask=Mode::VehicleUnlock.bit()|Mode::VehicleRepair.bit();
        active.entry.unlock=trainer::UnlockAttempt::confirmed(Guid([3,4]));
        let alarm=trainer::AlarmAttempt::default().for_vehicle(Guid([7,8]));
        active.entry.alarm=alarm;
        active.entry.driver=trainer::EngineAttempt::observed(Some(Guid([9,10])));
        active.vehicle=Some(Guid([5,6]));
        active.disable(Mode::VehicleUnlock);
        assert_eq!(active.entry.unlock,trainer::UnlockAttempt::default());
        assert_eq!(active.entry.alarm,alarm);
        assert_eq!(active.entry.driver,trainer::EngineAttempt::observed(Some(Guid([9,10]))));
        assert_eq!(active.mask,Mode::VehicleRepair.bit());
        assert_eq!(active.vehicle,Some(Guid([5,6])));
        assert_eq!(reconcile_profile(Mode::VehicleUnlock.bit(),0),(0,0));
        active.disable(Mode::VehicleAlarm);
        assert_eq!(active.entry.alarm,trainer::AlarmAttempt::default());
        assert_eq!(active.entry.driver,trainer::EngineAttempt::observed(Some(Guid([9,10]))));
        active.disable(Mode::VehicleStart);
        assert_eq!(active.entry.driver,trainer::EngineAttempt::default());
    }
    #[test] fn access_assists_are_independent_and_ordered_before_unlock_or_start(){
        let keys=Mode::VehicleKeys.bit();let hotwire=Mode::VehicleHotwire.bit();
        let alarm=Mode::VehicleAlarm.bit();let start=Mode::VehicleStart.bit();
        let unlock=Mode::VehicleUnlock.bit();
        assert_eq!(entry_prerequisites(Work::Maintain(Mode::VehicleUnlock),unlock|alarm|keys),
            [Some(Mode::VehicleAlarm),Some(Mode::VehicleKeys)]);
        assert_eq!(entry_prerequisites(Work::Maintain(Mode::VehicleStart),start|keys|hotwire),
            [Some(Mode::VehicleKeys),Some(Mode::VehicleHotwire)]);
        assert_eq!(entry_prerequisites(Work::Maintain(Mode::VehicleStart),start|hotwire),
            [None,Some(Mode::VehicleHotwire)]);
        assert_eq!(entry_prerequisites(Work::Maintain(Mode::VehicleStart),start),[None,None]);
        assert_eq!(entry_prerequisites(Work::Maintain(Mode::VehicleKeys),keys|hotwire),[None,None]);
        assert_eq!(entry_prerequisites(Work::Watchdog,keys|hotwire),[None,None]);
        assert_eq!(profile_bits(keys|hotwire|start),start);
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let mut active=Active::new(p,Instant::now());
        active.mask=keys|hotwire|start;
        active.entry.keys=Some(Guid([3,4]));
        active.entry.hotwire=Some(Guid([3,4]));
        active.entry.driver=trainer::EngineAttempt::observed(Some(Guid([3,4])));
        active.disable(Mode::VehicleKeys);
        assert_eq!(active.mask,hotwire|start);
        assert_eq!(active.entry.keys,None);
        assert_eq!(active.entry.hotwire,Some(Guid([3,4])));
        active.disable(Mode::VehicleHotwire);
        assert_eq!(active.mask,start);
        assert_eq!(active.entry.hotwire,None);
        assert_eq!(active.entry.driver,trainer::EngineAttempt::observed(Some(Guid([3,4]))));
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
