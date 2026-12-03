//! Optional Scarlett road vehicle creation, based on gta6master's MIT research.
//! Exact-build internal worker, bounded model streaming and read-only pool observation.
//! Also provides a bounded exact-build vehicle-pool fallback for on-foot selection.
//! No callbacks into this module, automatic seating, deletion, or repeated submission.
//! No SEH recovery: engine faults can still terminate the host.
use crate::{config,experiments,native::{self,Guid,InternalCode,Player,Session,read},teleport::{self,Vec3},vehicle_catalog};
use std::{sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const CREATE_RVA:u32=0x04AB_E250;
const GUID_RVA:u32=0x002A_6520;
const POOL_RVA:u32=0x0ABB_E8C8;
const MODEL_VALID:u64=0xF848F103C6D37271;
const MODEL_VEHICLE:u64=0xD21824F5CAB09D98;
const MODEL_REQUEST:u64=0x9DB903CF05D701C5;
const MODEL_LOADED:u64=0x622A2E49ED7C4747;
const MODEL_RELEASE:u64=0xD742B065B5269106;
const COLLISION:u64=0xAF2E76B07C5728E9;
const COORDS:u64=0x6C660BB25792A0F9;
const HEADING:u64=0x91D0AAF83DCF226A;
const SPEED:u64=0x5ACC207E04945AEF;
const CURRENT_VEHICLE:u64=0xE5D157829F6B52FE;
const HEALTH:u64=0x158C3F087DC97878;
const MODEL_BOAT:u64=0xA48BC4EA86630383;
const MODEL_TRAIN:u64=0x3E120E8B03F73707;
pub(crate) const REQUIRED:&[u64]=&[MODEL_VALID,MODEL_VEHICLE,MODEL_REQUEST,MODEL_LOADED,
    MODEL_RELEASE,COLLISION,COORDS,HEADING,SPEED,CURRENT_VEHICLE,HEALTH,MODEL_BOAT,MODEL_TRAIN];
pub(crate) const DISTANCES:[u8;6]=[5,10,15,20,25,30];
pub(crate) const RECHECK_REQUIRED:&[u64]=&[HEALTH,COORDS,native::EXISTS];
const STAGE_TIMEOUT:Duration=Duration::from_secs(20);
const REJECTION_COOLDOWN:Duration=Duration::from_secs(2);
const RECHECK_WINDOW:Duration=Duration::from_secs(60);
const RECHECK_RANGE:f32=50.0;

#[repr(C,align(16))]
struct Request{
    model:u64,random_type:u32,reserved0:u32,variation:usize,variation_hash:u32,region:i32,
    position:Vec3,heading:f32,ground_offset:f32,flags:[u8;0x18],tuning:f32,placement_radius:f32,
    reserved1:u64,mod_capacity:u32,mod_count:u32,mods:*mut u32,inline_mods:[u32;9],
    reserved2:[u32;3],rotation:Vec3,script_hash:u32,source_index:i32,extra_tuning:f32,reserved3:u32,
}
impl Request{
    fn new(model:u64,position:Vec3,heading:f32)->Self{
        let mut flags=[0;0x18];flags[2]=1;flags[0x0D]=1;
        Self{model,random_type:0,reserved0:0,variation:0,variation_hash:0,region:-1,position,
            heading,ground_offset:0.0,flags,tuning:0.0,placement_radius:3.0,reserved1:0,
            mod_capacity:9,mod_count:0,mods:std::ptr::null_mut(),inline_mods:[0;9],
            reserved2:[0;3],rotation:Vec3::new(0.0,0.0,0.0),script_hash:0,source_index:-1,
            extra_tuning:0.0,reserved3:0}
    }
}
const _:()={
    assert!(std::mem::size_of::<Request>()==0xC0);
    assert!(std::mem::align_of::<Request>()==16);
    assert!(std::mem::offset_of!(Request,position)==0x20);
    assert!(std::mem::offset_of!(Request,heading)==0x30);
    assert!(std::mem::offset_of!(Request,flags)==0x38);
    assert!(std::mem::offset_of!(Request,mods)==0x68);
    assert!(std::mem::offset_of!(Request,inline_mods)==0x70);
    assert!(std::mem::offset_of!(Request,rotation)==0xA0);
    assert!(std::mem::offset_of!(Request,extra_tuning)==0xB8);
};
#[repr(C,align(16))]
struct Callbacks([u64;12]);
#[repr(C,align(16))]
struct EntityGuid([u64;2]);

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Pool {storage:usize,slots:usize,capacity:usize}
fn parse_pool(raw:[u64;7])->Option<Pool>{
    let storage=raw[0] as usize;
    let stride=raw[1] as u32;
    let capacity=(raw[1]>>32) as usize;
    let slots=raw[5] as usize;
    let mask=raw[6] as u32;
    if storage<0x10000||slots<0x10000||stride!=0x100||!(1..=16_384).contains(&capacity)||mask!=0x1FFFF{return None;}
    storage.checked_add(capacity.checked_mul(0x100)?)?;
    slots.checked_add(capacity.checked_mul(4)?)?;
    Some(Pool{storage,slots,capacity})
}
impl Pool{
    fn slot(self,i:usize)->Option<u32>{(i<self.capacity).then_some(i).and_then(|i|self.slots.checked_add(i*4)).and_then(read::<u32>)}
    fn entity(self,i:usize)->Option<usize>{(i<self.capacity).then_some(i).and_then(|i|self.storage.checked_add(i*0x100))}
    fn snapshot(self)->Result<Vec<u32>,&'static str>{
        let bytes=native::read_vec(self.slots,self.capacity*4).ok_or("Vehicle pool state unreadable.")?;
        Ok(bytes.chunks_exact(4).map(|b|u32::from_le_bytes(b.try_into().unwrap())).collect())
    }
}
struct Workers{create:InternalCode,guid:InternalCode,pool_pointer:usize}
static WORKERS:OnceLock<Result<Workers,&'static str>>=OnceLock::new();
#[derive(Clone,Copy)]
struct NearbyWorkers{guid:InternalCode,pool_pointer:usize}
static NEARBY_WORKERS:OnceLock<Result<NearbyWorkers,&'static str>>=OnceLock::new();
// Convert only the closest few live, spatially plausible entries, not the
// entire pool. The exact-build converter is already used by spawn observation.
const NEARBY_CANDIDATE_LIMIT:usize=8;
const VEHICLE_ENTITY_TYPE:u8=2;
const LIVE_SLOT_MASK:u32=0x1FFFF;
fn live_slot(state:u32)->bool{state&LIVE_SLOT_MASK==LIVE_SLOT_MASK}
// Sector-packed position format from the MIT Menyoo pool research.
fn unpack_position(raw:[u32;4])->Vec3{
    let sx=raw[3] as u16 as i16;
    let sy=(raw[3]>>16) as u16 as i16;
    Vec3::new(f32::from_bits(raw[0])+f32::from(sx)*32.0,
        f32::from_bits(raw[1])+f32::from(sy)*32.0,f32::from_bits(raw[2]))
}
static BUSY:AtomicBool=AtomicBool::new(false);
// Only the documented return/status pairs establish rejection or acceptance.
// A mismatched or unknown response remains fail-closed.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Submission{NotAttempted,Rejected(i32),Accepted(u32),Unknown}
fn classify_submission(status:i32,id:u32)->Submission{
    match (status,id){
        (1..=4,u32::MAX)=>Submission::Rejected(status),
        (5,id) if id!=u32::MAX=>Submission::Accepted(id),
        _=>Submission::Unknown,
    }
}
#[derive(Clone)]
struct Job{
    player:Player,preset:vehicle_catalog::Preset,origin:Vec3,target:Vec3,heading:f32,
    started:Instant,last_poll:Instant,submission:Submission,before:Option<(Pool,Vec<u32>)>,
}
static JOB:Mutex<Option<Job>>=Mutex::new(None);
enum Recovery{Ready,Cooldown(Instant),Uncertain(Job),Broken}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Finish{Detected,Timeout,Cancelled,Failed}
impl Recovery{
    fn after_job(job:Job,released:bool,finish:Finish,now:Instant)->Self{
        if !released{return Self::Broken;}
        match (job.submission,finish){
            (Submission::NotAttempted,_)=>Self::Ready,
            (Submission::Rejected(_),_)=>Self::Cooldown(now+REJECTION_COOLDOWN),
            (Submission::Accepted(_),Finish::Detected)=>Self::Ready,
            (Submission::Accepted(_),Finish::Timeout|Finish::Cancelled)=>Self::Uncertain(job),
            _=>Self::Broken,
        }
    }
    fn can_begin(&self,now:Instant)->bool{
        matches!(self,Self::Ready)||matches!(self,Self::Cooldown(until) if now>=*until)
    }
    fn can_recheck(&self,p:Option<Player>,now:Instant)->bool{
        matches!(self,Self::Uncertain(j) if Some(j.player)==p
            && now.saturating_duration_since(j.started)<RECHECK_WINDOW)
    }
    fn label(&self,now:Instant)->&'static str{
        match self{
            Self::Ready=>"Spawn: ready; stand on clear ground",
            Self::Cooldown(until) if now<*until=>"Spawn: rejected; short cooldown",
            Self::Cooldown(_)=>"Spawn: ready for explicit retry",
            Self::Uncertain(j) if now.saturating_duration_since(j.started)<RECHECK_WINDOW=>
                "Spawn: pending; check last spawn",
            Self::Uncertain(_)=>"Spawn: unresolved; restart required",
            Self::Broken=>"Spawn: invalid state; restart required",
        }
    }
}
static RECOVERY:Mutex<Recovery>=Mutex::new(Recovery::Ready);
pub(crate) fn prepare(s:&Session<'_>){
    let _=NEARBY_WORKERS.set((||{
        let cfg=config::get();
        if !cfg.nearby_vehicle_lock&&!cfg.nearby_vehicle_entry{return Err("Nearby lookup disabled in INI.");}
        let guid=s.internal_entry(GUID_RVA,true)?;
        let pool_pointer=s.image_data(POOL_RVA,8).ok_or("Vehicle pool pointer unavailable.")?;
        Ok(NearbyWorkers{guid,pool_pointer})
    })());
    let _=WORKERS.set((||{
        if !config::get().vehicle_spawn{return Err("Vehicle spawn disabled in INI.");}
        let create=s.internal_entry(CREATE_RVA,false)?;
        let guid=s.internal_entry(GUID_RVA,true)?;
        let pool_pointer=s.image_data(POOL_RVA,8).ok_or("Vehicle pool pointer unavailable.")?;
        Ok(Workers{create,guid,pool_pointer})
    })());
}
fn workers()->Result<&'static Workers,&'static str>{
    match WORKERS.get(){Some(Ok(w))=>Ok(w),Some(Err(e))=>Err(*e),None=>Err("Spawn workers not initialized.")}
}
pub(crate) fn busy()->bool{BUSY.load(Ordering::Acquire)}
pub(crate) fn available()->bool{
    config::get().vehicle_spawn&&workers().is_ok()&&!busy()
        &&RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).can_begin(Instant::now())
}
pub(crate) fn can_recheck(player:Option<Player>)->bool{
    config::get().vehicle_spawn&&workers().is_ok()&&!busy()
        &&RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).can_recheck(player,Instant::now())
}
pub(crate) fn state_label()->&'static str{
    if busy(){"Spawn: loading / observing"}
    else if let Err(e)=workers(){e}
    else{RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).label(Instant::now())}
}
fn check_workers(s:&Session<'_>,w:&Workers)->Result<(),&'static str>{
    if !s.internal_current(w.create)||!s.internal_current(w.guid)||s.image_data(POOL_RVA,8)!=Some(w.pool_pointer){
        Err("Spawn worker changed; restart required.")
    }else{Ok(())}
}
fn pool_at(pointer:usize)->Result<Pool,&'static str>{
    let address=read::<usize>(pointer).filter(|v|*v>=0x10000).ok_or("Vehicle pool unavailable.")?;
    parse_pool(read::<[u64;7]>(address).ok_or("Vehicle pool unreadable.")?).ok_or("Vehicle pool layout unsupported.")
}
fn pool(s:&Session<'_>,w:&Workers)->Result<Pool,&'static str>{
    check_workers(s,w)?;
    pool_at(w.pool_pointer)
}
pub(crate) fn nearby_pool_available()->bool{
    matches!(NEARBY_WORKERS.get(),Some(Ok(_)))
}
fn nearby_pool(s:&Session<'_>,w:NearbyWorkers)->Result<Pool,&'static str>{
    if !s.internal_current(w.guid)||s.image_data(POOL_RVA,8)!=Some(w.pool_pointer){
        return Err("Nearby pool worker changed; restart required.");
    }
    pool_at(w.pool_pointer)
}
// Fallback used only if native closest-vehicle queries do not yield a
// validated in-range target. Read active slots, type and packed positions;
// confirm each selected slot/GUID using native existence, type and coords.
pub(crate) fn nearby_vehicle(s:&Session<'_>,player:Player,origin:Vec3,radius:u8)->Result<Guid,&'static str>{
    let w=match NEARBY_WORKERS.get(){
        Some(Ok(w))=>*w,Some(Err(e))=>return Err(*e),None=>return Err("Nearby pool not initialized."),
    };
    s.check_player(player)?;
    if !origin.valid()||!(2..=12).contains(&radius){return Err("Invalid nearby search range.");}
    let p=nearby_pool(s,w)?;
    let states=p.snapshot()?;
    let mut candidates=Vec::new();
    for (i,&state) in states.iter().enumerate(){
        if !live_slot(state){continue;}
        let Some(entity)=p.entity(i)else{continue;};
        // One checked memory read for vtable, type byte at +0x30 and
        // packed coordinates at +0x70. No direct entity memory writes.
        let Some(header)=read::<[u32;32]>(entity)else{continue;};
        let vtable=u64::from(header[0])|(u64::from(header[1])<<32);
        if vtable<0x10000||header[12] as u8!=VEHICLE_ENTITY_TYPE{continue;}
        let pos=unpack_position([header[28],header[29],header[30],header[31]]);
        if crate::trainer::nearby_position_ok(origin,pos,radius){
            candidates.push((origin.distance(pos),i,state,entity));
        }
    }
    if nearby_pool(s,w)?!=p{return Err("Vehicle pool changed during lookup.");}
    if candidates.is_empty(){return Err("No active vehicle in nearby pool range.");}
    candidates.sort_unstable_by(|a,b|a.0.total_cmp(&b.0));
    let convert:extern "system" fn(usize,*mut EntityGuid,i32)=unsafe{std::mem::transmute(w.guid.address)};
    for (_,i,state,entity) in candidates.into_iter().take(NEARBY_CANDIDATE_LIMIT){
        s.check_player(player)?;
        if nearby_pool(s,w)?!=p{return Err("Vehicle pool changed during lookup.");}
        if p.slot(i)!=Some(state)||read::<u8>(entity+0x30)!=Some(VEHICLE_ENTITY_TYPE){continue;}
        let mut out=EntityGuid([0;2]);
        convert(entity,&mut out,2);
        let g=Guid(out.0);
        if g.0==[0,0]||g.0.contains(&u64::MAX)||p.slot(i)!=Some(state){continue;}
        if s.flag(native::EXISTS,&g.0)!=Ok(true)
            ||s.flag(crate::trainer::IS_ENTITY_VEHICLE,&g.0)!=Ok(true){continue;}
        let Ok(pos)=teleport::coords_with_alive(s,g,false)else{continue;};
        if !crate::trainer::nearby_position_ok(origin,pos,radius)||p.slot(i)!=Some(state){continue;}
        if nearby_pool(s,w)?!=p{return Err("Vehicle pool changed during lookup.");}
        s.check_player(player)?;
        return Ok(g);
    }
    Err("Nearby pool vehicle found; GUID not confirmed.")
}
fn alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&(s.scalar(HEALTH,&p.ped.0)? as i32)){return Err("Player dead or health unavailable.");}
    Ok(())
}
fn standing(s:&Session<'_>,p:Player)->Result<Vec3,&'static str>{
    alive(s,p)?;
    let [a,b]=p.ped.0;
    if s.optional_guid(CURRENT_VEHICLE,&[a,b,0])?.is_some(){return Err("Exit the vehicle before spawning.");}
    if !(0.0..=0.5).contains(&s.float(SPEED,&p.ped.0)?){return Err("Stand still on clear ground before spawning.");}
    teleport::coords(s,p.ped)
}
fn model_ok(s:&Session<'_>,model:u64)->Result<(),&'static str>{
    if !s.flag(MODEL_VALID,&[model])?||!s.flag(MODEL_VEHICLE,&[model])?
        ||s.flag(MODEL_BOAT,&[model])?||s.flag(MODEL_TRAIN,&[model])?{
        return Err("Road catalog model unavailable in this build.");
    }
    Ok(())
}
fn destination(pos:Vec3,heading:f32,distance:u8)->Option<Vec3>{
    if !DISTANCES.contains(&distance)||!pos.valid()||!teleport::valid_heading(heading){return None;}
    let distance=f32::from(distance);
    let target=Vec3::new(pos.x-heading.sin()*distance,pos.y+heading.cos()*distance,pos.z+1.0);
    target.valid().then_some(target)
}
pub(crate) fn begin(s:&Session<'_>,p:Player,index:u16,distance:u8)->Result<&'static str,&'static str>{
    if !available()||busy(){return Err(state_label());}
    s.preflight(REQUIRED)?;
    let w=workers()?;
    check_workers(s,w)?;
    let preset=vehicle_catalog::get(index).ok_or("Unknown road vehicle preset.")?;
    model_ok(s,preset.model)?;
    let origin=standing(s,p)?;
    let heading=teleport::heading(s,p.ped)?;
    let target=destination(origin,heading,distance).ok_or("Invalid spawn position or distance.")?;
    pool(s,w)?;
    s.check_player(p)?;
    // NativeDB describes a second, unused bool argument. Keep the 64-bit key.
    s.call(MODEL_REQUEST,&[preset.model,0],0)?;
    let now=Instant::now();
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{player:p,preset,origin,target,heading,
        started:now,last_poll:now,submission:Submission::NotAttempted,before:None});
    BUSY.store(true,Ordering::Release);
    experiments::note(format!("Spawn requested model {:016X} ({}) at {:?}",preset.model,preset.name,target));
    Ok("Vehicle model loading; stay on foot near the original position.")
}
fn submit(s:&Session<'_>,w:&Workers,j:&mut Job)->Result<(),&'static str>{
    if standing(s,j.player)?.distance(j.origin)>3.0{return Err("Player moved away before submission.");}
    model_ok(s,j.preset.model)?;
    let p=pool(s,w)?;
    let states=p.snapshot()?;
    if pool(s,w)?!=p{return Err("Vehicle pool changed before submission.");}
    let mut request=Request::new(j.preset.model,j.target,j.heading);
    request.mods=request.inline_mods.as_mut_ptr();
    let callbacks=Callbacks([0;12]);
    let mut status=0i32;
    check_workers(s,w)?;
    s.check_player(j.player)?;
    let create:extern "system" fn(*mut Request,*const Callbacks,*mut i32)->u32=
        unsafe{std::mem::transmute(w.create.address)};
    j.submission=Submission::Unknown; // Fail closed until the return is classified.
    j.before=Some((p,states));
    let id=create(&mut request,&callbacks,&mut status);
    j.submission=classify_submission(status,id);
    experiments::note(format!("Spawn worker returned id={id:08X} status={status}"));
    match j.submission{
        Submission::Accepted(_)=>{
            // Give an accepted request its own observation window even when
            // model streaming consumed nearly the entire loading timeout.
            j.started=Instant::now();
            Ok(())
        },
        Submission::Rejected(1)=>Err("Vehicle queue not ready."),
        Submission::Rejected(2)=>Err("Vehicle model or position rejected."),
        Submission::Rejected(3)=>Err("Vehicle model cannot be resolved."),
        Submission::Rejected(4)=>Err("Vehicle job submission failed."),
        _=>Err("Unknown spawn worker response; do not retry."),
    }
}
fn is_new_slot(before:u32,after:u32)->bool{before!=after&&live_slot(after)}
fn observe(s:&Session<'_>,w:&Workers,j:&Job)->Result<Option<Guid>,&'static str>{
    let (old,before)=j.before.as_ref().ok_or("No pre-submit pool snapshot.")?;
    let p=pool(s,w)?;
    if p!=*old{return Err("Vehicle pool changed during observation.");}
    let after=p.snapshot()?;
    if pool(s,w)?!=p{return Err("Vehicle pool changed during read.");}
    let mut found=None;
    for (i,(&was,&now)) in before.iter().zip(&after).enumerate(){
        if !is_new_slot(was,now){continue;}
        let entity=p.entity(i).ok_or("Vehicle slot address invalid.")?;
        if p.slot(i)!=Some(now)||read::<u8>(entity+0x30)!=Some(2){continue;}
        let Some(archetype)=read::<usize>(entity+0x20).filter(|a|*a>=0x10000) else{continue;};
        if archetype.checked_add(0x60).and_then(read::<u64>)!=Some(j.preset.model){continue;}
        if p.slot(i)!=Some(now){continue;}
        check_workers(s,w)?;
        let convert:extern "system" fn(usize,*mut EntityGuid,i32)=unsafe{std::mem::transmute(w.guid.address)};
        let mut out=EntityGuid([0;2]);
        convert(entity,&mut out,2);
        let g=Guid(out.0);
        if g.0==[0,0]||g.0.contains(&u64::MAX)||!s.flag(native::EXISTS,&g.0)?{continue;}
        if teleport::coords(s,g)?.distance(j.target)>20.0||p.slot(i)!=Some(now){continue;}
        if found.is_some(){return Err("Multiple new matching vehicles; attribution ambiguous.");}
        found=Some(g);
    }
    if pool(s,w)?!=p{return Err("Vehicle pool changed during observation.");}
    s.check_player(j.player)?;
    Ok(found)
}
enum Step{Waiting,Submitted,Detected(Guid),Unconfirmed}
fn step(s:&Session<'_>,j:&mut Job)->Result<Step,&'static str>{
    let w=workers()?;
    alive(s,j.player)?;
    if j.started.elapsed()>=STAGE_TIMEOUT{
        return if matches!(j.submission,Submission::Accepted(_)){Ok(Step::Unconfirmed)}
            else{Err("Vehicle model loading timed out.")};
    }
    let [a,b]=j.target.slots();
    s.call(COLLISION,&[a,b],0)?;
    if j.submission==Submission::NotAttempted{
        if standing(s,j.player)?.distance(j.origin)>3.0{return Err("Player moved away during model loading.");}
        if !s.flag(MODEL_LOADED,&[j.preset.model])?{return Ok(Step::Waiting);}
        submit(s,w,j)?;
        return Ok(Step::Submitted);
    }
    if !matches!(j.submission,Submission::Accepted(_)){return Err("Invalid spawn job state.");}
    Ok(match observe(s,w,j)?{Some(g)=>Step::Detected(g),None=>Step::Waiting})
}
fn release(s:&Session<'_>,job:&Job)->bool{s.call(MODEL_RELEASE,&[job.preset.model],0).is_ok()}
fn finish(s:&Session<'_>,slot:&mut Option<Job>,reason:Finish,message:String)->String{
    let recovery=if let Some(job)=slot.take(){
        let released=release(s,&job);
        Recovery::after_job(job,released,reason,Instant::now())
    }else{Recovery::Broken};
    let suffix=match &recovery{
        Recovery::Ready=>"",
        Recovery::Cooldown(_)=>" Retry manually after 2 seconds.",
        Recovery::Uncertain(_)=>" Use Check last spawn near the original target; no new request issued.",
        Recovery::Broken=>" Unsafe or unconfirmed state; restart required.",
    };
    let message=format!("{message}{suffix}");
    *RECOVERY.lock().unwrap_or_else(|e|e.into_inner())=recovery;
    BUSY.store(false,Ordering::Release);
    experiments::note(&message);
    message
}
pub(crate) fn cancel(s:&Session<'_>)->Result<&'static str,&'static str>{
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_ref() else{return Err("No active vehicle spawn.");};
    let accepted=matches!(j.submission,Submission::Accepted(_));
    let message=if accepted{"Stopped local observation; submitted vehicle may still appear."}
        else{"Vehicle model loading stopped."};
    let _=finish(s,&mut slot,Finish::Cancelled,message.into());
    let recovery=RECOVERY.lock().unwrap_or_else(|e|e.into_inner());
    match &*recovery{
        Recovery::Broken=>Err("Spawn stopped; unsafe state, restart required."),
        Recovery::Uncertain(_)=>Ok("Observation stopped; use Check last spawn near original target."),
        _=>Ok(message),
    }
}
// Read-only follow-up on the retained pre-submit snapshot. The game's task
// may have completed after local timeout/cancellation. A unique match is
// observational evidence, NOT an exact request-to-entity receipt.
pub(crate) fn recheck(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if !can_recheck(Some(p)){return Err("No recoverable spawn for this player, or recheck window expired.");}
    s.preflight(RECHECK_REQUIRED)?;
    alive(s,p)?;
    let j={
        let recovery=RECOVERY.lock().unwrap_or_else(|e|e.into_inner());
        match &*recovery{
            Recovery::Uncertain(j) if recovery.can_recheck(Some(p),Instant::now())=>j.clone(),
            _=>return Err("No recoverable spawn."),
        }
    };
    if teleport::coords(s,p.ped)?.distance(j.target)>RECHECK_RANGE{
        return Err("Return near the original spawn target before checking.");
    }
    let w=workers()?;
    match observe(s,w,&j){
        Ok(None)=>Err("No unique matching vehicle yet; previous request remains unresolved."),
        Ok(Some(g))=>{
            *RECOVERY.lock().unwrap_or_else(|e|e.into_inner())=Recovery::Ready;
            experiments::note(format!("Late spawn match: {} / {:?} / GUID {:X?}; attribution not guaranteed.",j.preset.name,j.submission,g.0));
            Ok("Late matching vehicle detected; further spawns available.")
        },
        Err(e)=>{
            *RECOVERY.lock().unwrap_or_else(|e|e.into_inner())=Recovery::Broken;
            experiments::note(format!("Late spawn check failed: {e}; restart required."));
            Err("Late observation unsafe or ambiguous; restart required.")
        }
    }
}
pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !busy(){return None;}
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_mut() else{return Some(finish(s,&mut slot,Finish::Failed,"Spawn job missing.".into()));};
    if j.last_poll.elapsed()<Duration::from_millis(100){return None;}
    j.last_poll=Instant::now();
    match step(s,j){
        Ok(Step::Waiting)=>None,
        Ok(Step::Submitted)=>Some("Vehicle create request accepted; waiting for a new matching entity.".into()),
        Ok(Step::Detected(g))=>{
            let msg=format!("New {} detected near target ({:?}, GUID {:X?}); attribution not guaranteed.",j.preset.name,j.submission,g.0);
            Some(finish(s,&mut slot,Finish::Detected,msg))
        },
        Ok(Step::Unconfirmed)=>Some(finish(s,&mut slot,Finish::Timeout,"Spawn unconfirmed; accepted request may still complete.".into())),
        Err(e)=>Some(finish(s,&mut slot,Finish::Failed,format!("Spawn: {e}"))),
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn only_documented_worker_pairs_allow_recovery(){
        for status in 1..=4{
            assert_eq!(classify_submission(status,u32::MAX),Submission::Rejected(status));
            assert_eq!(classify_submission(status,123),Submission::Unknown);
        }
        assert_eq!(classify_submission(5,123),Submission::Accepted(123));
        assert_eq!(classify_submission(5,u32::MAX),Submission::Unknown);
        assert_eq!(classify_submission(0,u32::MAX),Submission::Unknown);
        assert_eq!(classify_submission(-1,u32::MAX),Submission::Unknown);
    }
    fn test_job(submission:Submission,started:Instant)->Job{
        Job{player:Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54},
            preset:vehicle_catalog::get(0).unwrap(),origin:Vec3::new(1.0,2.0,3.0),
            target:Vec3::new(1.0,7.0,4.0),heading:0.0,started,last_poll:started,
            submission,before:None}
    }
    #[test] fn rejected_jobs_allow_manual_retry_but_not_automatic_duplicate(){
        let now=Instant::now();
        let recovered=Recovery::after_job(test_job(Submission::Rejected(1),now),true,Finish::Failed,now);
        assert!(!recovered.can_begin(now));
        assert!(recovered.can_begin(now+REJECTION_COOLDOWN));
        assert!(!recovered.can_recheck(Some(test_job(Submission::Rejected(1),now).player),now));
        assert!(Recovery::after_job(test_job(Submission::NotAttempted,now),true,Finish::Cancelled,now).can_begin(now));
        assert!(!Recovery::after_job(test_job(Submission::Rejected(1),now),false,Finish::Failed,now)
            .can_begin(now+REJECTION_COOLDOWN));
    }
    #[test] fn accepted_timeout_preserves_only_bounded_read_only_observation(){
        let now=Instant::now();
        let job=test_job(Submission::Accepted(123),now);
        let player=job.player;
        let other=Player{character:0x257E5BAC,..player};
        for reason in [Finish::Timeout,Finish::Cancelled]{
            let recovered=Recovery::after_job(job.clone(),true,reason,now);
            assert!(!recovered.can_begin(now+RECHECK_WINDOW));
            assert!(recovered.can_recheck(Some(player),now+STAGE_TIMEOUT));
            assert!(!recovered.can_recheck(Some(other),now));
            assert!(!recovered.can_recheck(Some(player),now+RECHECK_WINDOW));
        }
        assert!(Recovery::after_job(job.clone(),true,Finish::Detected,now).can_begin(now));
        let broken=Recovery::after_job(job,true,Finish::Failed,now);
        assert!(!broken.can_begin(now)&&!broken.can_recheck(Some(player),now));
        assert!(!Recovery::after_job(test_job(Submission::Unknown,now),true,Finish::Failed,now).can_begin(now));
    }
    #[test] fn request_layout_defaults(){
        let r=Request::new(0x72439F02BA1A9AC3,Vec3::new(1.0,2.0,3.0),0.25);
        assert_eq!(r.region,-1);assert_eq!(r.source_index,-1);
        assert_eq!(r.flags[2],1);assert_eq!(r.flags[13],1);
        assert_eq!(r.flags.iter().filter(|&&b|b!=0).count(),2);
        assert_eq!(r.mod_capacity,9);assert_eq!(r.mod_count,0);
        assert_eq!(std::mem::size_of::<Callbacks>(),0x60);
    }
    #[test] fn pool_and_generation_bounds(){
        let mut raw=[0;7];
        raw[0]=0x10000;raw[1]=0x100|(12u64<<32);raw[5]=0x20000;raw[6]=0x1FFFF;
        assert_eq!(parse_pool(raw).unwrap().capacity,12);
        raw[1]=0x100|(16385u64<<32);assert!(parse_pool(raw).is_none());
        assert!(is_new_slot(0,0x1FFFF));assert!(!is_new_slot(0x1FFFF,0x1FFFF));
        assert!(is_new_slot(0x1FFFF,0x3FFFF));assert!(!is_new_slot(0x1FFFF,0x20000));
    }
    #[test] fn nearby_pool_position_decodes_signed_sectors_and_checks_range(){
        let raw=[2.5f32.to_bits(),7.0f32.to_bits(),3.0f32.to_bits(),
            u32::from((-2i16) as u16)|(u32::from(3u16)<<16)];
        let pos=unpack_position(raw);
        assert_eq!((pos.x,pos.y,pos.z),(-61.5,103.0,3.0));
        assert!(crate::trainer::nearby_position_ok(Vec3::new(-63.0,103.0,3.0),pos,6));
        assert!(!crate::trainer::nearby_position_ok(Vec3::new(-63.0,103.0,6.0),pos,6));
        assert!(!crate::trainer::nearby_position_ok(Vec3::new(-70.0,103.0,3.0),pos,6));
        assert!(!unpack_position([f32::NAN.to_bits(),0,0,0]).valid());
        assert!(live_slot(0x1FFFF)&&live_slot(0x3FFFF));
        assert!(!live_slot(0)&&!live_slot(0x20000));
        assert_eq!(NEARBY_CANDIDATE_LIMIT,8);
    }
    #[test] fn heading_is_radians(){
        let pos=Vec3::new(0.0,0.0,0.0);
        let t=destination(pos,std::f32::consts::FRAC_PI_2,10).unwrap();
        assert!((t.x+10.0).abs()<0.001&&t.y.abs()<0.001&&t.z==1.0);
        assert!(destination(pos,90.0,10).is_none());
        assert!(destination(pos,0.0,31).is_none());
    }
}
