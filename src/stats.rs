//! Capacity rank editor for the active story character. The 0–100 paired
//! capacity values are distinct from the actual strength/cardio/focus levels.
//! Based on gta6master and the Menyoo native fitness research (MIT).
use crate::native::{Player,Session};
use std::sync::Mutex;
use std::time::{Duration,Instant};

const RANK_GET:u64=0x5BEA2E0B99571F5A;
const RANK_SET:u64=0xC9441974E6FA0BD7;
const SAVE_GET:u64=0x37FD10C1898043D5;
const SAVE_SET:u64=0x6A19A1115B220A20;
pub(crate) const READ:&[u64]=&[RANK_GET,SAVE_GET];
pub(crate) const WRITE:&[u64]=&[RANK_GET,RANK_SET,SAVE_GET,SAVE_SET];
const ITEMS:[u32;4]=[0x9DCAFF51,0xBCE54899,0x5370CE85,0x3FCF821A];
const KINDS:[u32;2]=[0xE118B47E,0x87F41B44];
const LEVEL_KIND:u32=0x29BF0DEE;
const LEVEL_ITEMS:[u32;3]=[0xBA36579A,0x151FA137,0xE391E9E5];
pub(crate) const LEVEL_MAX:[u8;3]=[4,3,3];
pub(crate) const LEVEL_NAMES:[&str;3]=["Strength","Cardio","Focus"];
pub(crate) const FITNESS_READ:&[u64]=&[SAVE_GET];
pub(crate) const FITNESS_WRITE:&[u64]=&[SAVE_GET,SAVE_SET];
// The Menyoo gym sync is adapted to our existing, build-resolved natives.
// No PC RVAs, script physique pointer or secondary hook is used.
const GYM_HEALTH:u64=0x158C3F087DC97878;
pub(crate) const GYM_WRITE:&[u64]=&[RANK_GET,RANK_SET,SAVE_GET,SAVE_SET,GYM_HEALTH];
pub(crate) fn fitness_editor_required(sync:bool)->&'static [u64]{
    if sync{GYM_WRITE}else{FITNESS_WRITE}
}
pub(crate) fn level_max(p:Player)->[u8;3]{level_max_for(p.character)}
fn level_max_for(character:u32)->[u8;3]{
    // Save Garage's game-save research and reported Jason gym lock:
    // allow reading an old out-of-range strength 4, but never target it.
    if character==0x257E5BAC{[3,3,3]}else{LEVEL_MAX}
}
// JOAAT of the observed saved-stat kind names, not runtime physique offsets.
const FITNESS_KINDS:[u32;3]=[LEVEL_KIND,0x6A2101EE,0xBC5BFE69];
const FITNESS_KIND_NAMES:[&str;3]=["currentlevel","numlevelups","numleveldowns"];
const CHARACTER_SLOT_COUNT:usize=37;
const PROGRESS_WINDOW:Duration=Duration::from_secs(30*60);
pub(crate) const NAMES:[&str;4]=["Health capacity","Stamina capacity","Melee stamina capacity","Focus capacity"];

// Collapse matching values without hiding mismatches or missing save data.
pub(crate) fn capacity_display(live:[u8;2],saved:Option<[u8;2]>)->String{
    fn pair_label([a,b]:[u8;2])->String{
        if a==b{a.to_string()}else{format!("{a}/{b}")}
    }
    if saved==Some(live)&&live[0]==live[1]{return live[0].to_string();}
    let saved=saved.map_or_else(||"?".into(),pair_label);
    format!("L {} S {saved}",pair_label(live))
}

#[repr(C,align(16))]
struct StatId { kind:u32,item:u32,scope:u32,index:i32 }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct CapacityBaseline {
    pub live:[u8;2],
    pub saved:[u8;2],
}
impl CapacityBaseline {
    pub(crate) fn highest(self)->u8{
        self.live.into_iter().chain(self.saved).max().unwrap_or(0)
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct RankEdit {pub value:u8,pub expected:CapacityBaseline}
pub(crate) type RankEdits=[Option<RankEdit>;4];
#[derive(Clone,Copy,Debug)]
pub(crate) struct Snapshot {
    pub player:Player,
    pub ranks:[[u8;2];4],
    pub saved_ranks:[Option<[u8;2]>;4],
    pub observed:Instant,
}
impl Snapshot {
    pub(crate) fn baseline(self,i:usize)->Option<CapacityBaseline>{
        Some(CapacityBaseline{live:*self.ranks.get(i)?,saved:self.saved_ranks.get(i).copied().flatten()?})
    }
}
static SNAPSHOT:Mutex<Option<Snapshot>>=Mutex::new(None);

// Read-only menu sampling. Exactly one player/page can hold the lease.
// The UI supplies interest; only the serialized script thread calls natives.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ReadScope{Capacity,Health,VehicleStatus,Seats,Clock,Weather,Cash,Position,Waypoint,Tracker}
impl ReadScope{
    fn interval(self)->Duration{
        match self{
            Self::Capacity|Self::Seats|Self::Weather=>Duration::from_secs(2),
            Self::Cash=>Duration::from_secs(3),
            Self::Health=>Duration::from_millis(500),
            Self::VehicleStatus|Self::Clock|Self::Position|Self::Waypoint|Self::Tracker=>Duration::from_secs(1),
        }
    }
    fn action(self)->crate::trainer::Action{
        use crate::trainer::Action;
        match self{
            Self::Capacity=>Action::InspectStats,Self::Health=>Action::InspectHealth,
            Self::VehicleStatus=>Action::InspectVehicleStatus,Self::Seats=>Action::InspectSeats,
            Self::Clock=>Action::InspectClock,Self::Weather=>Action::InspectWeather,
            Self::Cash=>Action::InspectCash,Self::Position=>Action::InspectPosition,
            Self::Waypoint=>Action::InspectWaypoint,Self::Tracker=>Action::InspectTracker,
        }
    }
}
const READ_LEASE:Duration=Duration::from_secs(1);
#[derive(Default)]
struct ReadInterest{
    interest:Option<((Player,ReadScope),Instant)>,generation:u64,next:Option<Instant>,
}
impl ReadInterest{
    fn current(&self,now:Instant)->Option<(Player,ReadScope)>{
        self.interest.filter(|(_,at)|now.saturating_duration_since(*at)<READ_LEASE).map(|(target,_)|target)
    }
    fn publish(&mut self,target:Option<(Player,ReadScope)>,now:Instant){
        if self.current(now)!=target||target.is_none()&&self.interest.is_some(){
            self.generation=self.generation.wrapping_add(1);self.next=None;
        }
        self.interest=target.map(|target|(target,now));
    }
    fn due(&mut self,now:Instant)->Option<(Player,ReadScope,u64)>{
        let (p,scope)=self.current(now)?;
        if self.next.is_some_and(|at|now<at){return None;}
        self.next=Some(now+scope.interval());
        Some((p,scope,self.generation))
    }
    fn matches(&self,p:Player,scope:ReadScope,generation:u64,now:Instant)->bool{
        self.generation==generation&&self.current(now)==Some((p,scope))
    }
}
static READ_INTEREST:Mutex<ReadInterest>=Mutex::new(ReadInterest{interest:None,generation:0,next:None});
pub(crate) fn read_interest(target:Option<(Player,ReadScope)>){
    READ_INTEREST.lock().unwrap_or_else(|e|e.into_inner()).publish(target,Instant::now());
}
pub(crate) fn tick_read(s:&Session<'_>,paused:bool){
    if paused{return;}
    let now=Instant::now();
    let job=READ_INTEREST.lock().unwrap_or_else(|e|e.into_inner()).due(now);
    let Some((p,scope,generation))=job else{return;};
    if crate::native::player_snapshot()!=Some(p){return;}
    use crate::trainer;
    enum Sample{
        Capacity(Option<Snapshot>),Health(Option<trainer::HealthSample>),
        VehicleStatus(Option<trainer::VehicleStatus>),Seats(Option<trainer::SeatSample>),
        Clock(Option<trainer::Clock>),Weather(Option<trainer::WeatherSample>),
        Cash(Option<i64>),Position(Option<crate::teleport::Vec3>),
        Waypoint(Option<crate::teleport::WaypointSample>),Tracker(Option<crate::extras::TrackerSample>),
    }
    let ready=s.preflight(scope.action().required());
    let sample=match scope{
        ReadScope::Capacity=>Sample::Capacity(ready.and_then(|_|collect(s,p)).ok()),
        ReadScope::Health=>Sample::Health(ready.and_then(|_|trainer::health_values(s,p)).ok()),
        ReadScope::VehicleStatus=>Sample::VehicleStatus(ready.and_then(|_|trainer::vehicle_status_values(s,p)).ok()),
        ReadScope::Seats=>Sample::Seats(ready.and_then(|_|trainer::seat_values(s,p)).ok()),
        ReadScope::Clock=>Sample::Clock(ready.and_then(|_|trainer::clock_values(s,p)).ok()),
        ReadScope::Weather=>Sample::Weather(ready.and_then(|_|trainer::weather_values(s,p)).ok()),
        ReadScope::Cash=>Sample::Cash(ready.and_then(|_|crate::cash::balance_values(s,p)).ok()),
        ReadScope::Position=>Sample::Position(ready.and_then(|_|crate::teleport::position_values(s,p)).ok()),
        ReadScope::Waypoint=>Sample::Waypoint(ready.and_then(|_|crate::teleport::waypoint_values(s,p)).ok()),
        ReadScope::Tracker=>Sample::Tracker(ready.and_then(|_|crate::extras::tracker_values(s,p)).ok()),
    };
    let interest=READ_INTEREST.lock().unwrap_or_else(|e|e.into_inner());
    if !interest.matches(p,scope,generation,Instant::now()){return;}
    // Publish only the completed read. An unchanged draft baseline survives
    // the refresh; an unavailable/changed baseline is rejected by the menu.
    match sample{
        Sample::Capacity(data)=>{
            let mut view=SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner());
            if data.is_some()||view.as_ref().is_some_and(|v|v.player==p){*view=data;}
        },
        Sample::Health(data)=>trainer::publish_health(p,data),
        Sample::VehicleStatus(data)=>trainer::publish_vehicle_status(p,data),
        Sample::Seats(data)=>trainer::publish_seats(p,data),
        Sample::Clock(data)=>trainer::publish_clock(p,data),
        Sample::Weather(data)=>trainer::publish_weather(p,data),
        Sample::Cash(data)=>crate::cash::publish_balance(p,data),
        Sample::Position(data)=>crate::teleport::publish_position(p,data),
        Sample::Waypoint(data)=>crate::teleport::publish_waypoint(p,data),
        Sample::Tracker(data)=>crate::extras::publish_tracker(p,data),
    }
}

pub(crate) fn snapshot(player:Player)->Option<Snapshot> {
    (*SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|s|s.player==player && s.observed.elapsed()<Duration::from_secs(30))
}

fn scope(p:Player)->Result<u32,&'static str>{
    match p.character { 0x2FE5AF54=>Ok(0xB3634B85),0x257E5BAC=>Ok(0x25350E5C),
        _=>Err("Unknown protagonist stat scope.") }
}
fn rank(s:&Session<'_>,p:Player,slot:u32)->Result<u8,&'static str> {
    let v=s.scalar(RANK_GET,&[p.character as u64,slot as u64])?;
    if v<=100 { Ok(v as u8) } else { Err("Capacity rank outside 0-100.") }
}
fn pair(s:&Session<'_>,p:Player,i:usize)->Result<[u8;2],&'static str> {
    Ok([rank(s,p,i as u32)?,rank(s,p,i as u32+30)?])
}
fn saved(s:&Session<'_>,id:&StatId)->Result<i32,&'static str> {
    let mut value=i32::MIN;
    if s.flag(SAVE_GET,&[id as *const StatId as u64,&mut value as *mut i32 as u64])?
        && value!=i32::MIN { Ok(value) }
    else { Err("Save-stat value unavailable.") }
}
fn saved_pair(s:&Session<'_>,owner:u32,i:usize)->Result<[u8;2],&'static str>{
    let mut values=[0;2];
    for (j,kind) in KINDS.into_iter().enumerate(){
        let id=StatId{kind,item:ITEMS[i],scope:owner,index:-1};
        let v=saved(s,&id)?;
        if !(0..=100).contains(&v){return Err("Saved capacity outside 0-100.");}
        values[j]=v as u8;
    }
    Ok(values)
}
fn baseline(s:&Session<'_>,p:Player,owner:u32,i:usize)->Result<CapacityBaseline,&'static str>{
    s.check_player(p)?;
    let result=CapacityBaseline{live:pair(s,p,i)?,saved:saved_pair(s,owner,i)?};
    s.check_player(p)?;
    Ok(result)
}
fn collect(s:&Session<'_>,p:Player)->Result<Snapshot,&'static str> {
    s.preflight(READ)?;
    let owner=scope(p)?;
    let mut ranks=[[0;2];4];
    let mut saved_ranks=[None;4];
    for (i,pair_out) in ranks.iter_mut().enumerate(){
        s.check_player(p)?;
        *pair_out=pair(s,p,i)?;
        // An unavailable saved pair must never become an editable zero.
        saved_ranks[i]=saved_pair(s,owner,i).ok();
    }
    s.check_player(p)?;
    Ok(Snapshot {player:p,ranks,saved_ranks,observed:Instant::now()})
}
fn invalidate(){
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=None;
}
pub(crate) fn refresh(s:&Session<'_>,p:Player)->Result<&'static str,&'static str> {
    invalidate();
    let data=collect(s,p)?;
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=Some(data);
    if data.saved_ranks.iter().any(Option::is_none){
        Ok("Live ranks read; unreadable saved pairs cannot be edited.")
    }else{
        Ok("Live and saved capacity pairs sampled.")
    }
}
pub(crate) const RANK_STEPS:[u8;3]=[1,5,10];
pub(crate) fn adjust_rank(value:u8,step:u8,direction:i32)->u8{
    (i32::from(value)+i32::from(step)*direction.signum()).clamp(0,100) as u8
}
fn boosted(base:CapacityBaseline,max:bool)->u8 {
    if max{100}else{base.highest().saturating_add(10).min(100)}
}
pub(crate) fn boost_all(s:&Session<'_>,p:Player,max:bool)->Result<&'static str,&'static str>{
    s.preflight(WRITE)?;
    invalidate();
    let data=collect(s,p)?;
    let mut edits=[None;4];
    for (i,edit) in edits.iter_mut().enumerate(){
        let expected=data.baseline(i).ok_or("Bulk boost needs all four readable saved capacity pairs.")?;
        *edit=Some(RankEdit{value:boosted(expected,max),expected});
    }
    apply_ranks(s,p,edits)
}
pub(crate) fn apply_drafts(s:&Session<'_>,p:Player,edits:RankEdits)->Result<&'static str,&'static str>{
    let data=snapshot(p).ok_or("Capacity sample expired; refresh statistics.")?;
    if edits.iter().all(Option::is_none){return Err("No capacity drafts selected.");}
    for (i,edit) in edits.iter().copied().enumerate(){
        if let Some(edit)=edit{
            if data.baseline(i)!=Some(edit.expected){return Err("Capacity sample changed; refresh statistics.");}
        }
    }
    apply_ranks(s,p,edits)
}
fn apply_ranks(s:&Session<'_>,p:Player,edits:RankEdits)
    ->Result<&'static str,&'static str>
{
    s.preflight(WRITE)?;
    s.check_player(p)?;
    let owner=scope(p)?;
    if edits.iter().all(Option::is_none){return Err("No capacity selected.");}
    invalidate();
    // Check ALL selected live and saved pairs before the first write.
    for (i,e) in edits.iter().copied().enumerate(){
        let Some(RankEdit{value,expected})=e else{continue;};
        if value>100||expected.highest()>100{return Err("Invalid capacity value.");}
        if baseline(s,p,owner,i)?!=expected{return Err("Live or saved capacity changed; refresh statistics.");}
    }
    for (i,e) in edits.iter().copied().enumerate(){
        let Some(RankEdit{value,expected})=e else{continue;};
        if baseline(s,p,owner,i)?!=expected{return Err("Capacity changed; earlier writes may have applied.");}
        for (j,slot) in [i as u32,i as u32+30].into_iter().enumerate(){
            s.check_player(p)?;
            let before=rank(s,p,slot)?;
            // A preceding native may synchronize both members of the pair.
            // Accept an already-applied desired value; reject a third value.
            if before!=expected.live[j]&&before!=value{return Err("Live rank changed; earlier writes may have applied.");}
            if before!=value{
                s.call(RANK_SET,&[p.character as u64,slot as u64,u64::from(value)],0)?;
                if rank(s,p,slot)?!=value{return Err("Rank readback mismatch; earlier writes may have applied.");}
            }
        }
        for (j,kind) in KINDS.into_iter().enumerate(){
            s.check_player(p)?;
            let id=StatId{kind,item:ITEMS[i],scope:owner,index:-1};
            let before=saved(s,&id)?;
            if before!=i32::from(expected.saved[j])&&before!=i32::from(value){
                return Err("Saved capacity changed; earlier writes may have applied.");
            }
            if before!=i32::from(value)&&(!s.flag(SAVE_SET,&[&id as *const StatId as u64,u64::from(value)])?
                ||saved(s,&id)?!=i32::from(value)){
                return Err("Save-stat write/readback failed; earlier writes may have applied.");
            }
        }
    }
    let data=collect(s,p)?;
    for (i,e) in edits.iter().copied().enumerate(){
        if let Some(RankEdit{value,..})=e{
            if data.baseline(i)!=Some(CapacityBaseline{live:[value;2],saved:[value;2]}){
                return Err("Final live/saved capacity readback mismatch.");
            }
        }
    }
    s.check_player(p)?;
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=Some(data);
    Ok("Selected capacities and paired save values verified.")
}

// Save Garage's independently documented save research confirms currentlevel
// and a separate ScriptCharacterPhysique record with level/points fields.
// That record is NOT addressed by the generic StatId setter. Do not infer a
// runtime pointer from save-file field hashes. The ordinary editor writes
// currentlevel only; optional gym sync adds established capacity pairs.
// Neither mode claims live physique/progression or persistence.
#[derive(Clone,Copy,Debug)]
pub(crate) struct FitnessSnapshot {
    pub player:Player,
    pub levels:[Option<u8>;3],
    pub observed:Instant,
}
static FITNESS:Mutex<Option<FitnessSnapshot>>=Mutex::new(None);

pub(crate) fn fitness_snapshot(player:Player)->Option<FitnessSnapshot>{
    (*FITNESS.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|s|s.player==player && s.observed.elapsed()<Duration::from_secs(30))
}
fn level_id(scope:u32,i:usize)->StatId {
    StatId{kind:LEVEL_KIND,item:LEVEL_ITEMS[i],scope,index:-1}
}
fn read_level(s:&Session<'_>,scope:u32,i:usize)->Result<u8,&'static str>{
    if i>=LEVEL_ITEMS.len(){return Err("Invalid fitness attribute.");}
    let v=saved(s,&level_id(scope,i))?;
    if (0..=i32::from(LEVEL_MAX[i])).contains(&v) {Ok(v as u8)}
    else {Err("Saved fitness level outside its documented range.")}
}
// Sample only the known Focus capacity pair and saved Focus level for
// explicit ability diagnostics. Optional unavailable fields stay missing;
// no stat write, unidentified character index or cache mutation.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct FocusContext{
    pub live_capacity:Option<[u8;2]>,
    pub saved_capacity:Option<[u8;2]>,
    pub saved_level:Option<u8>,
    // Save research: 17/23 vary like running meters, 24 is a candidate
    // special-ability attribute. Read only; none is a verified HUD meter.
    pub candidate_attributes:[Option<i32>;3],
}
pub(crate) fn focus_context(s:&Session<'_>,p:Player)->Result<FocusContext,&'static str>{
    s.check_player(p)?;
    let owner=scope(p)?;
    let (live_capacity,candidate_attributes)=if s.preflight(&[RANK_GET]).is_ok(){
        let capacity=pair(s,p,3).ok();
        let mut attributes=[None;3];
        for (i,slot) in [17u64,23,24].into_iter().enumerate(){
            s.check_player(p)?;
            attributes[i]=s.scalar(RANK_GET,&[u64::from(p.character),slot]).ok().map(|x|x as i32);
        }
        (capacity,attributes)
    }else{(None,[None;3])};
    s.check_player(p)?;
    let (saved_capacity,saved_level)=if s.preflight(FITNESS_READ).is_ok(){
        let capacity=saved_pair(s,owner,3).ok();
        s.check_player(p)?;
        (capacity,read_level(s,owner,2).ok())
    }else{(None,None)};
    s.check_player(p)?;
    Ok(FocusContext{live_capacity,saved_capacity,saved_level,candidate_attributes})
}
pub(crate) fn collect_fitness(s:&Session<'_>,p:Player)->Result<FitnessSnapshot,&'static str>{
    s.preflight(FITNESS_READ)?;
    s.check_player(p)?;
    let owner=scope(p)?;
    let levels=std::array::from_fn(|i|read_level(s,owner,i).ok());
    s.check_player(p)?;
    if levels.iter().all(Option::is_none) {return Err("Saved fitness levels unavailable.");}
    Ok(FitnessSnapshot {player:p,levels,observed:Instant::now()})
}
pub(crate) fn refresh_fitness(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    *FITNESS.lock().unwrap_or_else(|e|e.into_inner())=None;
    let data=collect_fitness(s,p)?;
    *FITNESS.lock().unwrap_or_else(|e|e.into_inner())=Some(data);
    Ok("Saved fitness levels read; live physique is separate.")
}

// Manual read-only comparison across a real workout. RAGE.Tools identifies
// RANK_GET as an indexed 37-int character record, not a physique accessor.
// Keep raw signed values and explicit gaps: the 0..100 capacity guard does
// not apply to unidentified indices. Do not assign names to changed slots.
#[derive(Clone,Copy,Debug)]
struct ProgressSample{
    player:Player,at:Instant,
    slots:[Option<i32>;CHARACTER_SLOT_COUNT],
    stats:[[Option<i32>;3];3],
}
impl ProgressSample{
    fn matches(self,player:Player,now:Instant)->bool{
        self.player==player&&now.saturating_duration_since(self.at)<PROGRESS_WINDOW
    }
}
static PROGRESS_BASELINE:Mutex<Option<ProgressSample>>=Mutex::new(None);
fn progress_baseline(player:Player,now:Instant)->Option<ProgressSample>{
    (*PROGRESS_BASELINE.lock().unwrap_or_else(|e|e.into_inner())).filter(|sample|sample.matches(player,now))
}
pub(crate) fn progress_ready(player:Option<Player>)->bool{
    player.is_some_and(|p|progress_baseline(p,Instant::now()).is_some())
}
fn sample_progress(s:&Session<'_>,p:Player)->Result<ProgressSample,&'static str>{
    s.preflight(READ)?;
    s.check_player(p)?;
    let owner=scope(p)?;
    let mut slots=[None;CHARACTER_SLOT_COUNT];
    for (i,v) in slots.iter_mut().enumerate(){
        if i%8==0{s.check_player(p)?;}
        *v=s.scalar(RANK_GET,&[u64::from(p.character),i as u64]).ok().map(|x|x as i32);
    }
    let mut stats=[[None;3];3];
    for (k,&kind) in FITNESS_KINDS.iter().enumerate(){
        s.check_player(p)?;
        for (i,&item) in LEVEL_ITEMS.iter().enumerate(){
            stats[k][i]=saved(s,&StatId{kind,item,scope:owner,index:-1}).ok();
        }
    }
    s.check_player(p)?;
    if slots.iter().all(Option::is_none)&&stats.iter().flatten().all(Option::is_none){
        return Err("No readable progression candidates.");
    }
    Ok(ProgressSample{player:p,at:Instant::now(),slots,stats})
}
fn deltas<const N:usize>(before:[Option<i32>;N],after:[Option<i32>;N])->(Vec<(usize,i32,i32)>,usize){
    let mut changes=Vec::new();
    let mut comparable=0;
    for (i,(a,b)) in before.into_iter().zip(after).enumerate(){
        if let (Some(a),Some(b))=(a,b){
            comparable+=1;
            if a!=b{changes.push((i,a,b));}
        }
    }
    (changes,comparable)
}
fn progress_detail(sample:ProgressSample)->String{
    format!("{} character={:08X}; slots[0..36]={:?}; currentlevel={:?}; numlevelups={:?}; numleveldowns={:?}",
        sample.player.name(),sample.player.character,sample.slots,sample.stats[0],sample.stats[1],sample.stats[2])
}
pub(crate) fn capture_progress(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    *PROGRESS_BASELINE.lock().unwrap_or_else(|e|e.into_inner())=None;
    let sample=sample_progress(s,p)?;
    crate::experiments::note(format!("Fitness baseline (read-only): {}",progress_detail(sample)));
    *PROGRESS_BASELINE.lock().unwrap_or_else(|e|e.into_inner())=Some(sample);
    Ok("Baseline captured; complete one activity, then compare.")
}
pub(crate) fn compare_progress(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let baseline=progress_baseline(p,Instant::now()).ok_or("Capture a baseline for this player first.")?;
    let after=sample_progress(s,p)?;
    let (slot_changes,slot_count)=deltas(baseline.slots,after.slots);
    let mut changes=slot_changes.len();
    let mut comparable=slot_count;
    let mut report=format!("Fitness compare (read-only, elapsed {} s)\nBEFORE: {}\nAFTER: {}\nSlots compared {slot_count}/{CHARACTER_SLOT_COUNT}; changes (index, old, new): {slot_changes:?}",
        after.at.saturating_duration_since(baseline.at).as_secs(),progress_detail(baseline),progress_detail(after));
    for (i,name) in FITNESS_KIND_NAMES.iter().enumerate(){
        let (items,count)=deltas(baseline.stats[i],after.stats[i]);
        changes+=items.len();comparable+=count;
        report.push_str(&format!("\n{name}: {count}/3 compared; changes (Strength/Cardio/Focus index, old, new): {items:?}"));
    }
    report.push_str("\nCorrelation only; ScriptCharacterPhysique itself is not sampled.");
    crate::experiments::note(report);
    if comparable==0{return Err("No shared readable values; export diagnostics.");}
    Ok(if changes==0{"No changes in comparable values; export diagnostics."}
        else{"Candidate changes recorded; export diagnostics."})
}

fn valid_level_edit(character:u32,i:usize,value:u8,expected:u8)->bool{
    LEVEL_MAX.get(i).is_some_and(|&read_max|expected<=read_max
        &&value<=level_max_for(character)[i])
}
type LevelEdits=[Option<(u8,u8)>;3];
// The upstream uses level * 20 for a five-level scale. The Scarlett
// observed ranges are protagonist-dependent. Map each safe maximum to
// 100 instead; this is a trainer policy, not a measured game formula.
// Never lower an existing capacity just to satisfy this mapping.
fn gym_capacity_target(character:u32,i:usize,value:u8,highest:u8)->Option<(usize,u8)>{
    let max=*level_max_for(character).get(i)?;
    if value>max||highest>100{return None;}
    let floor=(u16::from(value+1)*100/u16::from(max+1)) as u8;
    let slot=[0usize,1,3][i]; // health, stamina, specialabilitymax
    Some((slot,floor.max(highest)))
}
fn max_level_edits(p:Player,expected:[u8;3])->LevelEdits{
    let max=level_max(p);
    std::array::from_fn(|i|Some((max[i],expected[i])))
}
fn gym_alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(GYM_HEALTH,&p.ped.0)?){
        return Err("Player dead or health unavailable.");
    }
    Ok(())
}
pub(crate) fn set_level(s:&Session<'_>,p:Player,i:u8,value:u8,expected:u8)
    ->Result<&'static str,&'static str>
{
    let i=i as usize;
    if !valid_level_edit(p.character,i,value,expected){return Err("Invalid fitness level edit.");}
    let mut edits=[None;3];
    edits[i]=Some((value,expected));
    apply_fitness(s,p,edits)
}
pub(crate) fn max_fitness(s:&Session<'_>,p:Player,expected:[u8;3])
    ->Result<&'static str,&'static str>
{
    apply_fitness(s,p,max_level_edits(p,expected))
}
pub(crate) fn set_gym_level(s:&Session<'_>,p:Player,i:u8,value:u8,expected:u8)
    ->Result<&'static str,&'static str>
{
    let i=usize::from(i);
    if !valid_level_edit(p.character,i,value,expected){return Err("Invalid gym level edit.");}
    let mut edits=[None;3];
    edits[i]=Some((value,expected));
    apply_gym_sync(s,p,edits)
}
pub(crate) fn max_gym_levels(s:&Session<'_>,p:Player,expected:[u8;3])
    ->Result<&'static str,&'static str>
{
    apply_gym_sync(s,p,max_level_edits(p,expected))
}
fn apply_gym_sync(s:&Session<'_>,p:Player,edits:LevelEdits)
    ->Result<&'static str,&'static str>
{
    if !crate::config::get().fitness_sync||!crate::config::get().fitness_saved{
        return Err("Gym sync disabled in INI.");
    }
    s.preflight(GYM_WRITE)?;
    gym_alive(s,p)?;
    let owner=scope(p)?;
    if edits.iter().all(Option::is_none){return Err("No gym level selected.");}
    let before=collect(s,p)?;
    let mut targets=[None;3];
    // Preflight every selected level and linked capacity before any write.
    for (i,edit) in edits.iter().copied().enumerate(){
        let Some((value,expected))=edit else{continue;};
        if !valid_level_edit(p.character,i,value,expected)||read_level(s,owner,i)?!=expected{
            return Err("Gym level invalid or changed; refresh Fitness first.");
        }
        let (slot,_)=gym_capacity_target(p.character,i,value,0).ok_or("Unknown gym capacity target.")?;
        let cap=before.baseline(slot).ok_or("Linked capacity save pair unavailable; nothing written.")?;
        let (_,target)=gym_capacity_target(p.character,i,value,cap.highest()).ok_or("Invalid gym target.")?;
        targets[i]=Some((slot,target));
    }
    crate::experiments::note(format!("{} gym sync before: edits={edits:?}; live={:?}; saved={:?}; targets={targets:?}",
        p.name(),before.ranks,before.saved_ranks));
    gym_alive(s,p)?;
    invalidate();
    apply_fitness(s,p,edits)?;
    // Level notifications may themselves update an attribute. Re-sample
    // after the level stage, preserve higher live/saved values, and pass
    // exact current baselines to the existing checked rank writer.
    gym_alive(s,p).map_err(|_|"Saved levels written; player changed before capacity sync.")?;
    let mid=collect(s,p).map_err(|_|"Saved levels written; capacity readback unavailable.")?;
    let mut ranks=[None;4];
    for (slot,target) in targets.into_iter().flatten(){
        let expected=mid.baseline(slot).ok_or("Saved levels written; linked capacity missing.")?;
        ranks[slot]=Some(RankEdit{value:target.max(expected.highest()),expected});
    }
    if let Err(why)=apply_ranks(s,p,ranks){
        crate::experiments::note(format!("{} gym sync partial: {why}",p.name()));
        return Err("Saved levels written; capacity sync incomplete. Refresh and export diagnostics.");
    }
    let final_levels=collect_fitness(s,p).map_err(|_|"Capacity sync applied; final level readback unavailable.")?;
    for (i,edit) in edits.iter().copied().enumerate(){
        if let Some((value,_))=edit{
            if final_levels.levels[i]!=Some(value){
                return Err("Capacity sync applied; saved level changed again.");
            }
        }
    }
    let final_caps=collect(s,p).map_err(|_|"Gym writes applied; final capacity readback unavailable.")?;
    for (i,edit) in ranks.into_iter().enumerate(){
        if let Some(RankEdit{value,..})=edit{
            if final_caps.baseline(i)!=Some(CapacityBaseline{live:[value;2],saved:[value;2]}){
                return Err("Gym writes applied; final capacity changed again.");
            }
        }
    }
    s.check_player(p)?;
    *FITNESS.lock().unwrap_or_else(|e|e.into_inner())=Some(final_levels);
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=Some(final_caps);
    crate::experiments::note(format!("{} gym sync after: saved levels={:?}; live={:?}; saved caps={:?}; script physique NOT verified",
        p.name(),final_levels.levels,final_caps.ranks,final_caps.saved_ranks));
    Ok("Gym saved levels + linked capacities verified. Check Fitness app; progression unverified.")
}
fn apply_fitness(s:&Session<'_>,p:Player,edits:LevelEdits)
    ->Result<&'static str,&'static str>
{
    s.preflight(FITNESS_WRITE)?;
    s.check_player(p)?;
    let owner=scope(p)?;
    if edits.iter().all(Option::is_none){return Err("No fitness level selected.");}
    // Preflight every selected stat BEFORE issuing a multi-stat edit. A
    // missing/unknown stat or stale UI baseline must not create a new entry.
    for (i,edit) in edits.iter().copied().enumerate() {
        if let Some((value,expected))=edit {
            if !valid_level_edit(p.character,i,value,expected){return Err("Invalid fitness level.");}
            if read_level(s,owner,i)?!=expected {
                return Err("Saved fitness level changed; refresh Fitness first.");
            }
        }
    }
    *FITNESS.lock().unwrap_or_else(|e|e.into_inner())=None;
    for (i,edit) in edits.iter().copied().enumerate() {
        let Some((value,expected))=edit else {continue;};
        s.check_player(p)?;
        if read_level(s,owner,i)?!=expected {
            return Err("Fitness level changed; previous selected writes may have applied.");
        }
        if value==expected{continue;}
        let id=level_id(owner,i);
        if !s.flag(SAVE_SET,&[&id as *const StatId as u64,u64::from(value)])? {
            return Err("Saved level setter rejected; earlier writes may have applied.");
        }
        if read_level(s,owner,i)?!=value{
            return Err("Saved level readback mismatch; earlier writes may have applied.");
        }
    }
    let data=collect_fitness(s,p)?;
    for (i,edit) in edits.iter().copied().enumerate() {
        if let Some((value,_))=edit {
            if data.levels[i]!=Some(value) {return Err("Final saved level readback mismatch.");}
        }
    }
    *FITNESS.lock().unwrap_or_else(|e|e.into_inner())=Some(data);
    Ok("Saved level verified. Live Fitness may overwrite it.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn capacity_display_collapses_only_matching_values(){
        assert_eq!(capacity_display([100,100],Some([100,100])),"100");
        assert_eq!(capacity_display([0,0],Some([0,0])),"0");
        assert_eq!(capacity_display([40,40],Some([50,50])),"L 40 S 50");
        assert_eq!(capacity_display([20,30],Some([20,30])),"L 20/30 S 20/30");
        assert_eq!(capacity_display([20,30],Some([40,50])),"L 20/30 S 40/50");
        assert_eq!(capacity_display([20,20],None),"L 20 S ?");
    }
    #[test] fn live_read_lease_limits_frequency_and_rejects_old_targets(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let other=Player{character:2,..p};
        let mut lease=ReadInterest::default();
        lease.publish(Some((p,ReadScope::Health)),now);
        let (_,_,g)=lease.due(now).unwrap();
        assert!(lease.due(now+Duration::from_millis(499)).is_none());
        assert_eq!(lease.due(now+Duration::from_millis(500)),Some((p,ReadScope::Health,g)));
        lease.publish(Some((p,ReadScope::Capacity)),now+Duration::from_millis(600));
        assert!(!lease.matches(p,ReadScope::Health,g,now+Duration::from_millis(600)));
        let (_,_,g)=lease.due(now+Duration::from_millis(600)).unwrap();
        lease.publish(Some((p,ReadScope::Capacity)),now+Duration::from_millis(1400));
        lease.publish(Some((p,ReadScope::Capacity)),now+Duration::from_millis(2200));
        assert!(lease.due(now+Duration::from_millis(2599)).is_none());
        assert_eq!(lease.due(now+Duration::from_millis(2600)),Some((p,ReadScope::Capacity,g)));
        lease.publish(Some((other,ReadScope::Capacity)),now+Duration::from_millis(2700));
        assert!(!lease.matches(p,ReadScope::Capacity,g,now+Duration::from_millis(2700)));
        assert_eq!(lease.due(now+Duration::from_millis(2700)).unwrap().0,other);
        assert!(lease.due(now+Duration::from_millis(3700)).is_none());
        lease.publish(Some((other,ReadScope::Capacity)),now+Duration::from_millis(3800));
        assert!(lease.due(now+Duration::from_millis(3800)).is_some());
        lease.publish(None,now+Duration::from_millis(3900));
        assert!(lease.due(now+Duration::from_millis(3900)).is_none());
    }
    #[test] fn vehicle_and_world_read_intervals_and_actions_are_bounded(){
        use crate::trainer::Action;
        for (scope,secs,action) in [
            (ReadScope::VehicleStatus,1,Action::InspectVehicleStatus),
            (ReadScope::Seats,2,Action::InspectSeats),
            (ReadScope::Clock,1,Action::InspectClock),
            (ReadScope::Weather,2,Action::InspectWeather),
            (ReadScope::Cash,3,Action::InspectCash),
            (ReadScope::Position,1,Action::InspectPosition),
            (ReadScope::Waypoint,1,Action::InspectWaypoint),
            (ReadScope::Tracker,1,Action::InspectTracker),
        ]{
            assert_eq!(scope.interval(),Duration::from_secs(secs));
            assert_eq!(scope.action(),action);
        }
    }
    #[test] fn capacity_boost_never_reduces_live_or_saved_values(){
        let base=|live,saved|CapacityBaseline{live,saved};
        assert_eq!(boosted(base([15,40],[5,30]),false),50);
        assert_eq!(boosted(base([15,40],[70,60]),false),80);
        assert_eq!(boosted(base([98,90],[20,10]),false),100);
        assert_eq!(boosted(base([100,0],[0,0]),false),100);
        assert_eq!(boosted(base([0,5],[0,0]),true),100);
    }
    #[test] fn capacity_editor_steps_and_bounds(){
        assert_eq!(adjust_rank(40,1,1),41);
        assert_eq!(adjust_rank(40,5,-1),35);
        assert_eq!(adjust_rank(95,10,1),100);
        assert_eq!(adjust_rank(2,5,-1),0);
    }
    #[test] fn unreadable_saved_pair_has_no_edit_baseline(){
        let data=Snapshot{
            player:Player{ped:crate::native::Guid([1,2]),index:0,character:0x2FE5AF54},
            ranks:[[20,30];4],saved_ranks:[Some([40,50]),None,Some([0,0]),Some([100,100])],
            observed:Instant::now(),
        };
        assert_eq!(data.baseline(0),Some(CapacityBaseline{live:[20,30],saved:[40,50]}));
        assert_eq!(data.baseline(1),None);
        assert_eq!(data.baseline(4),None);
    }
    #[test] fn progress_deltas_keep_raw_values_and_ignore_unreadable_pairs(){
        let (changes,count)=deltas([Some(5),None,Some(-7),Some(100),Some(2)],
            [Some(8),Some(0),Some(-7),None,Some(300)]);
        assert_eq!(changes,vec![(0,5,8),(4,2,300)]);
        assert_eq!(count,3);
        assert_eq!(deltas([None],[Some(0)]),(vec![],0));
        assert_eq!(CHARACTER_SLOT_COUNT,37);
        assert_eq!(FITNESS_KINDS,[0x29BF0DEE,0x6A2101EE,0xBC5BFE69]);
    }
    #[test] fn progress_baseline_is_exact_player_bound_and_expires(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([1,2]),index:0,character:0x2FE5AF54};
        let sample=ProgressSample{player:p,at:now,slots:[None;37],stats:[[None;3];3]};
        assert!(sample.matches(p,now+Duration::from_secs(120)));
        assert!(!sample.matches(p,now+PROGRESS_WINDOW));
        assert!(!sample.matches(Player{character:0x257E5BAC,..p},now));
        assert!(!sample.matches(Player{ped:crate::native::Guid([3,4]),..p},now));
    }
    #[test] fn fitness_ranges_are_independent(){
        assert_eq!(LEVEL_MAX,[4,3,3]);
        let lucia=0x2FE5AF54;
        let jason=0x257E5BAC;
        assert!(valid_level_edit(lucia,0,4,0));
        assert!(valid_level_edit(lucia,1,3,2));
        assert!(valid_level_edit(lucia,2,0,3));
        assert!(!valid_level_edit(lucia,0,5,0));
        assert!(!valid_level_edit(lucia,1,4,0));
        assert!(!valid_level_edit(lucia,2,0,4));
        assert!(!valid_level_edit(lucia,3,0,0));
        assert_eq!(level_max_for(jason),[3,3,3]);
        assert!(!valid_level_edit(jason,0,4,3));
        assert!(valid_level_edit(jason,0,3,4)); // repair older unsafe edit
    }
    #[test] fn gym_sync_maps_safe_maxima_and_never_lowers_capacity(){
        let lucia=0x2FE5AF54;
        let jason=0x257E5BAC;
        assert_eq!(gym_capacity_target(lucia,0,4,10),Some((0,100)));
        assert_eq!(gym_capacity_target(jason,0,3,10),Some((0,100)));
        assert_eq!(gym_capacity_target(jason,0,4,10),None);
        assert_eq!(gym_capacity_target(lucia,1,3,0),Some((1,100)));
        assert_eq!(gym_capacity_target(jason,2,3,0),Some((3,100)));
        assert_eq!(gym_capacity_target(lucia,0,0,65),Some((0,65)));
        assert_eq!(gym_capacity_target(jason,1,1,80),Some((1,80)));
        assert_eq!(gym_capacity_target(jason,2,1,0),Some((3,50)));
        assert_eq!(gym_capacity_target(lucia,3,0,0),None);
        assert_eq!(gym_capacity_target(lucia,0,0,101),None);
        assert_eq!(fitness_editor_required(false),FITNESS_WRITE);
        assert_eq!(fitness_editor_required(true),GYM_WRITE);
        let p=Player{ped:crate::native::Guid([1,2]),index:0,character:jason};
        assert_eq!(max_level_edits(p,[4,1,2]),[Some((3,4)),Some((3,1)),Some((3,2))]);
        assert_eq!(max_level_edits(Player{character:lucia,..p},[2,1,0]),[Some((4,2)),Some((3,1)),Some((3,0))]);
    }
    #[test] fn fitness_stats_use_distinct_items_and_character_scope(){
        let lucia=level_id(0xB3634B85,0);
        let jason=level_id(0x25350E5C,0);
        assert_eq!(std::mem::size_of::<StatId>(),16);
        assert_eq!(lucia.kind,0x29BF0DEE);
        assert_eq!(lucia.item,0xBA36579A);
        assert_ne!(lucia.scope,jason.scope);
        assert_eq!(lucia.index,-1);
        assert_ne!(level_id(lucia.scope,0).item,level_id(lucia.scope,1).item);
        assert_ne!(level_id(lucia.scope,1).item,level_id(lucia.scope,2).item);
    }
}
