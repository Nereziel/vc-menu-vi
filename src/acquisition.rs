//! Experimental single-weapon inventory transaction for the pinned Scarlett build.
//! Based on oakboat/gta6master's MIT acquisition worker research (fe12580e).
//! Explicit action only. Do not use the asynchronous VM wrapper from a synthetic context.
//! An internal worker can still crash the game: no Rust SEH recovery is claimed.
use crate::{equipment,experiments,native::{InternalCode,Player,Session,read}};
use std::{sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const RESOLVE_PED:u32=0x0526_E340;
const GET_INVENTORY:u32=0x004D_D470;
const SUBMIT:u32=0x02EE_4C60;
const INVALID_TRANSACTION:u32=0x0AB3_CD80;
const ENTITY_ID:usize=0x9C;
const INVENTORY_REQUEST_OWNER:usize=0x190;
const HEALTH_GET:u64=0x158C3F087DC97878;
const VALID:u64=0xA30CCB4C6C838EE9;
const OWNED:u64=0x770BD74372134FD0;
const GUN:u64=0x114246A28FA41D68;
pub(crate) const REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN];

#[repr(C,align(16))]
struct Request {
    reserved:[u8;0x28],inventory_slot_override:u64,context:[u8;0x34],
    weapon:u32,source_context:u32,source_inventory:u32,reason:u32,
    ammo_quantity:u32,slot_key:u32,reserved_after_slot:u32,flags:[u8;8],tail:[u8;8],
}
impl Request{
    fn new(weapon:u32)->Self{
        Self{reserved:[0;0x28],inventory_slot_override:0x100000001,context:[0;0x34],
            weapon,source_context:0,source_inventory:0,reason:0xE5191663,ammo_quantity:0,
            slot_key:0xA1212100,reserved_after_slot:0,flags:[0;8],tail:[0;8]}
    }
}
const _:()={
    assert!(std::mem::size_of::<Request>()==0x90);
    assert!(std::mem::align_of::<Request>()==16);
    assert!(std::mem::offset_of!(Request,weapon)==0x64);
    assert!(std::mem::offset_of!(Request,reason)==0x70);
    assert!(std::mem::offset_of!(Request,slot_key)==0x78);
    assert!(std::mem::offset_of!(Request,flags)==0x80);
};
#[repr(C,align(16))]
struct PedArg([u64;2]);
#[repr(C,align(16))]
struct Callback([u64;13]);
#[derive(Clone,Copy,PartialEq,Eq)]
struct Owner {entity:usize,id:u32,inventory:usize}
struct Workers {resolve:InternalCode,inventory:InternalCode,submit:InternalCode,sentinel:usize}
static WORKERS:OnceLock<Result<Workers,&'static str>>=OnceLock::new();
static BUSY:AtomicBool=AtomicBool::new(false);
static BLOCKED:AtomicBool=AtomicBool::new(false);
#[derive(Clone,Copy)]
struct Job {player:Player,index:u8,weapon:u32,transaction:Option<u32>,submitted:Instant,last_poll:Instant}
static JOB:Mutex<Option<Job>>=Mutex::new(None);
pub(crate) fn prepare(s:&Session<'_>){
    let _=WORKERS.set((||{
        if !crate::config::get().weapon_acquisition{
            return Err("Weapon acquisition disabled in vc-menu-vi.ini.");
        }
        let resolve=s.internal_entry(RESOLVE_PED,true)?;
        let inventory=s.internal_entry(GET_INVENTORY,true)?;
        let submit=s.internal_entry(SUBMIT,false)?;
        let sentinel=s.image_data(INVALID_TRANSACTION,4).ok_or("Inventory transaction sentinel unavailable.")?;
        read::<u32>(sentinel).ok_or("Inventory transaction sentinel unreadable.")?;
        Ok(Workers{resolve,inventory,submit,sentinel})
    })());
}
fn workers()->Result<&'static Workers,&'static str>{
    match WORKERS.get(){Some(Ok(w))=>Ok(w),Some(Err(e))=>Err(*e),None=>Err("Inventory workers not initialized.")}
}
pub(crate) fn busy()->bool{BUSY.load(Ordering::Acquire)}
pub(crate) fn can_acquire()->bool{
    crate::config::get().weapon_acquisition&&workers().is_ok()&&!busy()&&!BLOCKED.load(Ordering::Acquire)&&!experiments::capturing()
}
pub(crate) fn state_label()->&'static str{
    if busy(){"Inventory test: pending ownership readback"}
    else if BLOCKED.load(Ordering::Acquire){"Inventory test: unconfirmed; restart required"}
    else if let Err(e)=workers(){e}
    else if experiments::capturing(){"Inventory test: stop Fitness capture"}
    else{"Inventory test: enabled; back up save first"}
}
fn alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    let h=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if (1..=1_000_000).contains(&h){Ok(())}else{Err("Player dead or health unavailable.")}
}
fn owns(s:&Session<'_>,p:Player,weapon:u32)->Result<bool,&'static str>{
    let [a,b]=p.ped.0;
    s.flag(OWNED,&[a,b,u64::from(weapon),0,0])
}
fn validate(s:&Session<'_>,w:&Workers)->Result<(),&'static str>{
    if !s.internal_current(w.resolve)||!s.internal_current(w.inventory)||!s.internal_current(w.submit)
        || s.image_data(INVALID_TRANSACTION,4)!=Some(w.sentinel){
        return Err("Inventory worker changed; restart required.");
    }
    Ok(())
}
fn owner(s:&Session<'_>,p:Player,w:&Workers)->Result<Owner,&'static str>{
    validate(s,w)?;
    alive(s,p)?;
    if p.ped.0[0]==0{return Err("Player GUID low cell unavailable.");}
    let arg=PedArg(p.ped.0);
    let resolve:extern "system" fn(*const PedArg)->usize=unsafe{std::mem::transmute(w.resolve.address)};
    let entity=resolve(&arg);
    let id=entity.checked_add(ENTITY_ID).filter(|_|entity>=0x10000)
        .and_then(read::<u32>).filter(|v|*v!=u32::MAX).ok_or("Player entity ID unavailable.")?;
    if !s.internal_current(w.inventory){return Err("Inventory getter changed.");}
    let get:extern "system" fn(u32)->usize=unsafe{std::mem::transmute(w.inventory.address)};
    let inventory=get(id);
    let request_owner=inventory.checked_add(INVENTORY_REQUEST_OWNER).filter(|_|inventory>=0x10000)
        .ok_or("Inventory owner unavailable.")?;
    read::<u64>(inventory).ok_or("Inventory component unreadable.")?;
    read::<u64>(request_owner).ok_or("Inventory request owner unreadable.")?;
    s.check_player(p)?;
    Ok(Owner{entity,id,inventory})
}
pub(crate) fn acquire(s:&Session<'_>,p:Player,index:u8)->Result<&'static str,&'static str>{
    if !can_acquire(){return Err(state_label());}
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    let weapon=equipment::weapon_hash(index).ok_or("Unknown catalog firearm.")?;
    if !s.flag(VALID,&[u64::from(weapon)])?||!s.flag(GUN,&[u64::from(weapon)])?{
        return Err("Catalog firearm unavailable in this build.");
    }
    if owns(s,p,weapon)?{return Ok("Firearm already owned; no transaction issued.");}
    let w=workers()?;
    let before=owner(s,p,w)?;
    let invalid=read::<u32>(w.sentinel).ok_or("Inventory transaction sentinel unreadable.")?;
    let mut request=Request::new(weapon);
    let mut callback=Callback([0;13]);
    let mut transaction=invalid;
    if owner(s,p,w)?!=before{return Err("Player inventory changed.");}
    if owns(s,p,weapon)?{return Ok("Firearm already owned; no transaction issued.");}
    validate(s,w)?;
    s.check_player(p)?;
    let submit:extern "system" fn(usize,*mut u32,*mut Request,*mut Callback)=
        unsafe{std::mem::transmute(w.submit.address)};
    // Once attempted, never auto-retry, even if the worker returns an invalid ID.
    // The pinned upstream caller uses zero callback storage and a stack request.
    BUSY.store(true,Ordering::Release);
    equipment::invalidate();
    experiments::note(format!("Inventory test: {} / {} / {:08X}; submitting one request",p.name(),equipment::weapon_name(index),weapon));
    submit(before.inventory+INVENTORY_REQUEST_OWNER,&mut transaction,&mut request,&mut callback);
    let now=Instant::now();
    let transaction=(transaction!=invalid).then_some(transaction);
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{player:p,index,weapon,transaction,submitted:now,last_poll:now});
    experiments::note(format!("Inventory test returned transaction {:?}",transaction));
    Ok("Inventory request issued; awaiting ownership, never retrying automatically.")
}
fn step(s:&Session<'_>,j:&mut Job)->Result<bool,&'static str>{
    alive(s,j.player)?;
    if owns(s,j.player,j.weapon)?{
        s.check_player(j.player)?;
        return Ok(true);
    }
    if j.submitted.elapsed()>=Duration::from_secs(8){
        return Err("Ownership not confirmed; request may still settle.");
    }
    Ok(false)
}
pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !busy(){return None;}
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_mut() else{
        BLOCKED.store(true,Ordering::Release);
        BUSY.store(false,Ordering::Release);
        return Some("Inventory test missing job; restart required.".into());
    };
    if j.last_poll.elapsed()<Duration::from_millis(100){return None;}
    j.last_poll=Instant::now();
    let outcome=step(s,j);
    let message=match outcome{
        Ok(false)=>return None,
        Ok(true)=>format!("{}: ownership confirmed (transaction {:?}).",equipment::weapon_name(j.index),j.transaction),
        Err(e)=>{
            BLOCKED.store(true,Ordering::Release);
            format!("Inventory test: {e} No more requests this session.")
        }
    };
    equipment::invalidate();
    if matches!(outcome,Ok(true)){let _=equipment::inspect(s,j.player);}
    experiments::note(&message);
    *slot=None;
    BUSY.store(false,Ordering::Release);
    Some(message)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn exact_request_layout_and_defaults(){
        let r=Request::new(0x63701876);
        assert_eq!(r.weapon,0x63701876);
        assert_eq!(r.inventory_slot_override,0x100000001);
        assert_eq!(r.reason,0xE5191663);
        assert_eq!(r.slot_key,0xA1212100);
        assert_eq!(r.flags,[0;8]);
        assert_eq!(r.tail,[0;8]);
        assert_eq!(std::mem::size_of::<Request>(),0x90);
        assert_eq!(std::mem::align_of::<PedArg>(),16);
        assert_eq!(std::mem::align_of::<Callback>(),16);
    }
}
