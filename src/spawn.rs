//! Optional Scarlett road vehicle creation, based on gta6master's MIT research.
//! Exact-build internal worker, bounded model streaming and read-only pool observation.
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
static BUSY:AtomicBool=AtomicBool::new(false);
static BLOCKED:AtomicBool=AtomicBool::new(false);
struct Job{
    player:Player,preset:vehicle_catalog::Preset,origin:Vec3,target:Vec3,heading:f32,
    started:Instant,last_poll:Instant,attempted:bool,request:Option<u32>,before:Option<(Pool,Vec<u32>)>,
}
static JOB:Mutex<Option<Job>>=Mutex::new(None);
pub(crate) fn prepare(s:&Session<'_>){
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
    config::get().vehicle_spawn&&workers().is_ok()&&!BLOCKED.load(Ordering::Acquire)&&!experiments::capturing()
}
pub(crate) fn state_label()->&'static str{
    if busy(){"Spawn: loading / observing"}
    else if BLOCKED.load(Ordering::Acquire){"Spawn: uncertain outcome; restart required"}
    else if let Err(e)=workers(){e}
    else if experiments::capturing(){"Spawn: stop Fitness capture"}
    else{"Spawn: enabled; stop on foot on clear ground"}
}
fn check_workers(s:&Session<'_>,w:&Workers)->Result<(),&'static str>{
    if !s.internal_current(w.create)||!s.internal_current(w.guid)||s.image_data(POOL_RVA,8)!=Some(w.pool_pointer){
        Err("Spawn worker changed; restart required.")
    }else{Ok(())}
}
fn pool(s:&Session<'_>,w:&Workers)->Result<Pool,&'static str>{
    check_workers(s,w)?;
    let address=read::<usize>(w.pool_pointer).filter(|v|*v>=0x10000).ok_or("Vehicle pool unavailable.")?;
    parse_pool(read::<[u64;7]>(address).ok_or("Vehicle pool unreadable.")?).ok_or("Vehicle pool layout unsupported.")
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
        started:now,last_poll:now,attempted:false,request:None,before:None});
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
    j.attempted=true; // Never repeat even a rejected/ambiguous call.
    j.before=Some((p,states));
    let id=create(&mut request,&callbacks,&mut status);
    experiments::note(format!("Spawn worker returned id={id:08X} status={status}"));
    if status!=5||id==u32::MAX{return Err("Create request not accepted; no retry.");}
    j.request=Some(id);
    Ok(())
}
fn is_new_slot(before:u32,after:u32)->bool{before!=after&&(after&0x1FFFF)==0x1FFFF}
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
enum Step{Waiting,Submitted,Detected(Guid)}
fn step(s:&Session<'_>,j:&mut Job)->Result<Step,&'static str>{
    let w=workers()?;
    alive(s,j.player)?;
    if j.started.elapsed()>=Duration::from_secs(20){
        return Err(if j.attempted{"Spawn unconfirmed; accepted request may still complete."}else{"Vehicle model loading timed out."});
    }
    let [a,b]=j.target.slots();
    s.call(COLLISION,&[a,b],0)?;
    if !j.attempted{
        if standing(s,j.player)?.distance(j.origin)>3.0{return Err("Player moved away during model loading.");}
        if !s.flag(MODEL_LOADED,&[j.preset.model])?{return Ok(Step::Waiting);}
        submit(s,w,j)?;
        return Ok(Step::Submitted);
    }
    Ok(match observe(s,w,j)?{Some(g)=>Step::Detected(g),None=>Step::Waiting})
}
fn release(s:&Session<'_>,job:&Job)->bool{s.call(MODEL_RELEASE,&[job.preset.model],0).is_ok()}
fn finish(s:&Session<'_>,slot:&mut Option<Job>,uncertain:bool,message:String)->String{
    let released=slot.as_ref().is_some_and(|j|release(s,j));
    if uncertain||!released{BLOCKED.store(true,Ordering::Release);}
    *slot=None;
    BUSY.store(false,Ordering::Release);
    let message=if !released{format!("{message} Model release unconfirmed; restart required.")}
        else if uncertain{format!("{message} Further spawn requests blocked until restart.")}else{message};
    experiments::note(&message);
    message
}
pub(crate) fn cancel(s:&Session<'_>)->Result<&'static str,&'static str>{
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_ref() else{return Err("No active vehicle spawn.");};
    let attempted=j.attempted;
    let msg=if attempted{"Stopped observing; submitted vehicle may still appear."}else{"Vehicle model loading stopped."};
    let released=release(s,j);
    if attempted||!released{BLOCKED.store(true,Ordering::Release);}
    *slot=None;
    BUSY.store(false,Ordering::Release);
    experiments::note(msg);
    if released{Ok(msg)}else{Err("Spawn stopped; model release unconfirmed; restart required.")}
}
pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !busy(){return None;}
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_mut() else{return Some(finish(s,&mut slot,true,"Spawn job missing.".into()));};
    if j.last_poll.elapsed()<Duration::from_millis(100){return None;}
    j.last_poll=Instant::now();
    match step(s,j){
        Ok(Step::Waiting)=>None,
        Ok(Step::Submitted)=>Some("Vehicle create request accepted; waiting for a new matching entity.".into()),
        Ok(Step::Detected(g))=>{
            let msg=format!("New {} detected near target (request {:?}, GUID {:X?}); attribution not guaranteed.",j.preset.name,j.request,g.0);
            Some(finish(s,&mut slot,false,msg))
        },
        Err(e)=>{let uncertain=j.attempted;Some(finish(s,&mut slot,uncertain,format!("Spawn: {e}")))}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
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
    #[test] fn heading_is_radians(){
        let pos=Vec3::new(0.0,0.0,0.0);
        let t=destination(pos,std::f32::consts::FRAC_PI_2,10).unwrap();
        assert!((t.x+10.0).abs()<0.001&&t.y.abs()<0.001&&t.z==1.0);
        assert!(destination(pos,90.0,10).is_none());
        assert!(destination(pos,0.0,31).is_none());
    }
}
