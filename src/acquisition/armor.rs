//! Explicit Body Armor inventory item test, not a worn-vest regen path.
//! Pinned Scarlett 1.0.2.1 item ABI facts: VIper e05638128b3624caecafd74a8b3d2145ba6bb59a.
//! Independent request/validation implementation; no VIper code linked or copied.
use super::{alive,checked_owner,Owner,RESOLVE_PED,GET_INVENTORY,INVALID_TRANSACTION,BUSY,POLL_INTERVAL,POLL_LIMIT};
use crate::{config,experiments,native::{InternalCode,Player,Session,read}};
use std::{sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}},time::Instant};

const BODY_ARMOR:u32=0xA4D3_299C;
const MAX_STOCK:i32=5;
const MAX_READ_COUNT:i32=10_000;
const QUERY_OFFSET:usize=0x190;
const DEF_TYPE_OFFSET:usize=0x10;
const WEAPON_TYPE:u32=0xE68A_4A98;
const ITEM_REASON:u32=0xBC94_03C8;
const DEF_REGISTRY:u32=0x0ABB_75A0;
const REGISTRY_SITE:u32=0x0333_9ED9;
const DEF_FIND:u32=0x00B1_ED80;
const ITEM_COUNT:u32=0x00D1_5860;
const ITEM_ADD:u32=0x011F_C930;
const REGISTRY_BYTES:[u8;7]=[0x48,0x8B,0x05,0xC0,0xD6,0x87,0x07];
const FIND_BYTES:[u8;16]=[0x56,0x57,0x48,0x83,0xEC,0x28,0x89,0xD6,0x48,0x89,0xCF,0xE8,0x80,0xFB,0xE1,0xFF];
const COUNT_BYTES:[u8;16]=[0x56,0x57,0x48,0x81,0xEC,0xF8,0x00,0x00,0x00,0x89,0xD6,0x8B,0x51,0x30,0x48,0x89];
const ADD_BYTES:[u8;16]=[0x4D,0x85,0xC9,0x0F,0x8F,0xA7,0x7E,0xCC,0x01,0x8B,0x05,0x41,0x04,0x94,0x09,0x89];
struct Workers{resolve:InternalCode,inventory:InternalCode,find:InternalCode,count:InternalCode,
    add:InternalCode,registry:usize,sentinel:usize,registry_site:usize}
static WORKERS:OnceLock<Result<Workers,&'static str>>=OnceLock::new();
static UNCERTAIN:AtomicBool=AtomicBool::new(false);
#[derive(Clone,Copy)]
struct Job{player:Player,owner:Owner,before:i32,transaction:u32,issued:Instant,last_poll:Instant}
static JOB:Mutex<Option<Job>>=Mutex::new(None);

fn checked_entry(s:&Session<'_>,rva:u32,bytes:[u8;16],allow_leaf:bool)->Result<InternalCode,&'static str>{
    let entry=s.internal_entry(rva,allow_leaf)?;
    if read::<[u8;16]>(entry.address)!=Some(bytes){return Err("Armor item worker signature mismatch.");}
    Ok(entry)
}
pub(super) fn prepare(s:&Session<'_>){
    let _=WORKERS.set((||{
        if !config::get().armor_items{return Err("Armor items disabled in INI.");}
        let registry=s.image_data(DEF_REGISTRY,8).ok_or("Armor item registry unavailable.")?;
        let registry_site=s.image_data(REGISTRY_SITE,7).ok_or("Armor registry reference unavailable.")?;
        if !s.image_executable(registry_site)||read::<[u8;7]>(registry_site)!=Some(REGISTRY_BYTES){
            return Err("Armor registry signature mismatch.");
        }
        let sentinel=s.image_data(INVALID_TRANSACTION,4).ok_or("Armor transaction sentinel unavailable.")?;
        read::<u32>(sentinel).ok_or("Armor transaction sentinel unreadable.")?;
        Ok(Workers{
            resolve:s.internal_entry(RESOLVE_PED,true)?,
            inventory:s.internal_entry(GET_INVENTORY,true)?,
            find:checked_entry(s,DEF_FIND,FIND_BYTES,false)?,
            count:checked_entry(s,ITEM_COUNT,COUNT_BYTES,false)?,
            // The documented checked wrapper is a leaf tail-dispatcher.
            add:checked_entry(s,ITEM_ADD,ADD_BYTES,true)?,
            registry,sentinel,registry_site,
        })
    })());
}
fn workers()->Result<&'static Workers,&'static str>{
    match WORKERS.get(){Some(Ok(w))=>Ok(w),Some(Err(e))=>Err(*e),None=>Err("Armor item workers not initialized.")}
}
impl Workers{
    fn validate(&self,s:&Session<'_>)->Result<(),&'static str>{
        if [self.resolve,self.inventory,self.find,self.count,self.add].into_iter().any(|entry|!s.internal_current(entry))
            ||s.image_data(DEF_REGISTRY,8)!=Some(self.registry)
            ||s.image_data(INVALID_TRANSACTION,4)!=Some(self.sentinel)
            ||read::<[u8;7]>(self.registry_site)!=Some(REGISTRY_BYTES){
            return Err("Armor item worker changed; restart required.");
        }
        Ok(())
    }
    fn owner(&self,s:&Session<'_>,p:Player)->Result<Owner,&'static str>{
        self.validate(s)?;
        checked_owner(s,p,self.resolve,self.inventory)
    }
    fn check_definition(&self,s:&Session<'_>)->Result<(),&'static str>{
        self.validate(s)?;
        let registry=read::<usize>(self.registry).filter(|v|*v>=0x10000)
            .ok_or("Armor item registry unavailable.")?;
        read::<usize>(registry).ok_or("Armor item registry unreadable.")?;
        let find:extern "system" fn(usize,u32)->usize=unsafe{std::mem::transmute(self.find.address)};
        let record=find(registry,BODY_ARMOR);
        let kind=record.checked_add(DEF_TYPE_OFFSET).filter(|_|record>=0x10000)
            .and_then(read::<u32>).ok_or("Body Armor item definition unavailable.")?;
        if kind==0||kind==u32::MAX||kind==WEAPON_TYPE{return Err("Body Armor item type invalid.");}
        Ok(())
    }
    fn query(&self,owner:Owner)->Result<(usize,usize),&'static str>{
        let base=owner.inventory.checked_add(QUERY_OFFSET).ok_or("Armor query address overflow.")?;
        read::<usize>(base).ok_or("Armor inventory query unreadable.")?;
        let container=base.checked_add(8).and_then(read::<usize>).filter(|v|*v>=0x10000)
            .ok_or("Armor inventory container unavailable.")?;
        read::<usize>(container).ok_or("Armor inventory container unreadable.")?;
        Ok((base,container))
    }
    fn count(&self,s:&Session<'_>,owner:Owner)->Result<i32,&'static str>{
        self.validate(s)?;
        let (query,_)=self.query(owner)?;
        let get:extern "system" fn(usize,u32)->i32=unsafe{std::mem::transmute(self.count.address)};
        let count=get(query,BODY_ARMOR);
        if !(0..=MAX_READ_COUNT).contains(&count){return Err("Body Armor count outside supported range.");}
        Ok(count)
    }
}
pub(crate) fn available()->bool{
    config::get().armor_items&&workers().is_ok()&&!super::busy()&&!UNCERTAIN.load(Ordering::Acquire)
}
pub(crate) fn grant(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if !config::get().armor_items{return Err("Armor item test disabled in INI.");}
    if super::busy(){return Err("Inventory request pending.");}
    if UNCERTAIN.load(Ordering::Acquire){return Err("Previous armor request unconfirmed; restart before another.");}
    let w=workers()?;
    let owner=w.owner(s,p)?;
    w.check_definition(s)?;
    let before=w.count(s,owner)?;
    if before>=MAX_STOCK{return Ok("Already carrying at least five Body Armor items.");}
    let (_,container)=w.query(owner)?;
    if w.owner(s,p)?!=owner||w.query(owner)?.1!=container||w.count(s,owner)?!=before{
        return Err("Armor inventory changed; confirm again.");
    }
    let invalid=read::<u32>(w.sentinel).ok_or("Armor transaction sentinel unreadable.")?;
    w.validate(s)?;
    s.check_player(p)?;
    let mut transaction=invalid;
    let flag=0u8;
    let add:extern "system" fn(usize,*mut u32,u32,i64,u32,*const u8)=unsafe{std::mem::transmute(w.add.address)};
    BUSY.store(true,Ordering::Release);
    experiments::note(format!("Armor item test: {} count={before}; requesting one item",p.name()));
    add(container,&mut transaction,BODY_ARMOR,1,ITEM_REASON,&flag);
    if transaction==invalid{
        BUSY.store(false,Ordering::Release);
        experiments::note("Armor item transaction refused by inventory.");
        return Err("Body Armor refused; consumable bag may be unavailable.");
    }
    let now=Instant::now();
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{player:p,owner,before,transaction,issued:now,last_poll:now});
    Ok("Body Armor item request accepted; waiting for inventory count.")
}
pub(super) fn pending()->bool{JOB.lock().unwrap_or_else(|e|e.into_inner()).is_some()}
fn confirmed(before:i32,after:i32)->bool{before.checked_add(1).is_some_and(|want|after>=want)}
pub(super) fn tick(s:&Session<'_>)->Option<String>{
    let job={
        let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
        let job=slot.as_mut()?;
        if job.last_poll.elapsed()<POLL_INTERVAL{return None;}
        job.last_poll=Instant::now();
        *job
    };
    let result=(||->Result<Option<i32>,&'static str>{
        let w=workers()?;
        alive(s,job.player)?;
        if w.owner(s,job.player)?!=job.owner{return Err("Armor inventory owner changed.");}
        let after=w.count(s,job.owner)?;
        s.check_player(job.player)?;
        if confirmed(job.before,after){return Ok(Some(after));}
        if job.issued.elapsed()>=POLL_LIMIT{return Err("Armor count increase not observed.");}
        Ok(None)
    })();
    let message=match result{
        Ok(None)=>return None,
        Ok(Some(after))=>format!("Body Armor inventory count {} -> {after}; equip manually. Transaction {:08X}.",job.before,job.transaction),
        Err(e)=>{
            UNCERTAIN.store(true,Ordering::Release);
            format!("{e} Request may still settle; no retry this session.")
        }
    };
    experiments::note(&message);
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=None;
    BUSY.store(false,Ordering::Release);
    Some(message)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn inventory_count_confirmation_requires_an_increase(){
        assert!(!confirmed(0,0));
        assert!(confirmed(0,1));
        assert!(!confirmed(2,1));
        assert!(confirmed(2,3));
        assert!(!confirmed(i32::MAX,i32::MAX));
        assert_eq!(BODY_ARMOR,0xA4D3299C);
        assert_eq!(MAX_STOCK,5);
    }
}
