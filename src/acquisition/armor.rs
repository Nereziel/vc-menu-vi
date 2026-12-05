//! Explicit non-weapon inventory requests: Body Armor and a small allowlisted
//! consumable/tool catalog. Not a worn-vest regen or capability-bit path.
//! Pinned Scarlett 1.0.2.1 item ABI facts: VIper e05638128b3624caecafd74a8b3d2145ba6bb59a.
//! Independent request/validation implementation; no VIper code linked or copied.
use super::{alive,checked_owner,Owner,RESOLVE_PED,GET_INVENTORY,INVALID_TRANSACTION,BUSY,POLL_INTERVAL,POLL_LIMIT};
use crate::{config,experiments,native::{InternalCode,Player,Session,read}};
use std::{sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const BODY_ARMOR:u32=0xA4D3_299C;
// Default wardrobe garment identifiers observed in Save Garage game-written saves.
// This query is diagnostic only; the inventory worker is not known to equip garments.
fn default_vest_hash(character:u32)->Option<u32>{
    match character{0x2FE5AF54=>Some(0xAA9DECEF),0x257E5BAC=>Some(0x63EEBFA8),_=>None}
}
// Individual factual game item identifiers and observed pocket limits:
// Save Garage 3f5642f, engine/consumables.py and engine/itemnames.py.
// This runtime transaction implementation is independent. The Key Cloner
// limit is a conservative trainer cap, not a proven game capacity.
#[derive(Clone,Copy,Debug)]
struct CatalogItem{hash:u32,cap:i32,label:&'static str}
const CATALOG:[CatalogItem;9]=[
    CatalogItem{hash:0x11B52F05,cap:3,label:"Fill Adrenaline (3)"},
    CatalogItem{hash:0x2D06662E,cap:5,label:"Fill Zombix (5)"},
    CatalogItem{hash:0x3C9C3511,cap:40,label:"Fill Cigarettes (40)"},
    CatalogItem{hash:0x2C9435B6,cap:3,label:"Fill Macizo Cigars (3)"},
    CatalogItem{hash:0xDBECA8C0,cap:2,label:"Fill Driip Vape (2)"},
    CatalogItem{hash:0xA1DE5A95,cap:1,label:"Fill Joint (1)"},
    CatalogItem{hash:0x06210773,cap:5,label:"Fill Vitality Manifestick (5)"},
    CatalogItem{hash:0x38586BE1,cap:5,label:"Fill Pure Manifestick (5)"},
    CatalogItem{hash:0x80718941,cap:1,label:"Grant Key Cloner item (test)"},
];
fn catalog_item(index:u8)->Option<CatalogItem>{CATALOG.get(usize::from(index)).copied()}
pub(crate) fn catalog_label(index:u8)->&'static str{
    catalog_item(index).map_or("Unknown inventory item",|v|v.label)
}
fn catalog_quantity(before:i32,cap:i32)->Option<i64>{
    if !(0..=MAX_READ_COUNT).contains(&before)||!(1..=40).contains(&cap){return None;}
    Some(i64::from((cap-before).max(0)))
}
#[derive(Clone,Copy)]
struct CatalogJob{player:Player,owner:Owner,item:CatalogItem,before:i32,want:i32,transaction:u32,issued:Instant,last_poll:Instant}
static CATALOG_JOB:Mutex<Option<CatalogJob>>=Mutex::new(None);
static CATALOG_UNCERTAIN:AtomicBool=AtomicBool::new(false);
const MAX_STOCK:i32=5;
const AUTO_STOCK_TARGET:i32=1;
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
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Origin{Manual,Stock}
impl Origin{
    fn needs_item(self,count:i32)->bool{
        count>=0&&count<match self{Self::Manual=>MAX_STOCK,Self::Stock=>AUTO_STOCK_TARGET}
    }
}
#[derive(Clone,Copy)]
struct Job{player:Player,owner:Owner,before:i32,transaction:u32,issued:Instant,last_poll:Instant,origin:Origin}
// Proof is local to the last manually confirmed player/inventory in this
// process. A successful CI build is not permission to automate a new owner.
static MANUAL_PROOF:Mutex<Option<(Player,Owner)>>=Mutex::new(None);
static JOB:Mutex<Option<Job>>=Mutex::new(None);

// A display-only sample, never an authorization for a grant. The dispatcher
// is the sole publisher; rendering reads only this cached observation.
const SAMPLE_AGE:Duration=Duration::from_secs(10);
#[derive(Clone,Copy)]
struct StockSample{player:Player,count:i32,at:Instant}
static STOCK_VIEW:Mutex<Option<StockSample>>=Mutex::new(None);
fn publish_count(player:Player,count:i32){
    *STOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(StockSample{player,count,at:Instant::now()});
}
fn invalidate_count(){
    *STOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
}
fn count_label(sample:Option<StockSample>,player:Option<Player>,now:Instant)->String{
    match sample.filter(|v|Some(v.player)==player){
        Some(v) if now.saturating_duration_since(v.at)<SAMPLE_AGE=>format!("Armor stock: {} (last read)",v.count),
        Some(v)=>format!("Armor stock: {} (stale)",v.count),
        None=>"Armor stock: refresh first".into(),
    }
}
pub(crate) fn stock_count_label(player:Option<Player>)->String{
    count_label(*STOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner()),player,Instant::now())
}

fn checked_entry(s:&Session<'_>,rva:u32,bytes:[u8;16],allow_leaf:bool)->Result<InternalCode,&'static str>{
    let entry=s.internal_entry(rva,allow_leaf)?;
    if read::<[u8;16]>(entry.address)!=Some(bytes){return Err("Armor item worker signature mismatch.");}
    Ok(entry)
}
pub(super) fn prepare(s:&Session<'_>){
    let _=WORKERS.set((||{
        let cfg=config::get();
        if !cfg.armor_items&&!cfg.inventory_items{return Err("Item grants disabled in INI.");}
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
    fn check_definition(&self,s:&Session<'_>)->Result<(),&'static str>{self.check_item_definition(s,BODY_ARMOR)}
    fn check_item_definition(&self,s:&Session<'_>,item:u32)->Result<(),&'static str>{
        self.validate(s)?;
        let registry=read::<usize>(self.registry).filter(|v|*v>=0x10000)
            .ok_or("Armor item registry unavailable.")?;
        read::<usize>(registry).ok_or("Armor item registry unreadable.")?;
        let find:extern "system" fn(usize,u32)->usize=unsafe{std::mem::transmute(self.find.address)};
        let record=find(registry,item);
        let kind=record.checked_add(DEF_TYPE_OFFSET).filter(|_|record>=0x10000)
            .and_then(read::<u32>).ok_or("Inventory item definition unavailable.")?;
        if kind==0||kind==u32::MAX||kind==WEAPON_TYPE{return Err("Inventory item type invalid.");}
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
    fn count(&self,s:&Session<'_>,owner:Owner)->Result<i32,&'static str>{self.count_item(s,owner,BODY_ARMOR)}
    fn count_item(&self,s:&Session<'_>,owner:Owner,item:u32)->Result<i32,&'static str>{
        self.validate(s)?;
        let (query,_)=self.query(owner)?;
        let get:extern "system" fn(usize,u32)->i32=unsafe{std::mem::transmute(self.count.address)};
        let count=get(query,item);
        if !(0..=MAX_READ_COUNT).contains(&count){return Err("Inventory item count outside supported range.");}
        Ok(count)
    }
}
pub(crate) fn can_inspect()->bool{
    config::get().armor_items&&workers().is_ok()&&!super::busy()
}
pub(crate) fn available()->bool{
    can_inspect()&&!UNCERTAIN.load(Ordering::Acquire)
}
// Reading after an uncertain receipt is useful for diagnosis but must
// never clear UNCERTAIN, establish manual proof, or retry a transaction.
pub(crate) fn inspect(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    invalidate_count();
    if !config::get().armor_items{return Err("Armor item test disabled in INI.");}
    if super::busy(){return Err("Inventory request pending.");}
    let w=workers()?;
    let owner=w.owner(s,p)?;
    w.check_definition(s)?;
    let count=w.count(s,owner)?;
    // The existing carried-item query may not include a wardrobe/locker.
    // Zero for this default color therefore does not prove no vest is owned.
    let vest=if let Some(hash)=default_vest_hash(p.character){
        Some((hash,w.check_item_definition(s,hash).and_then(|_|w.count_item(s,owner,hash))))
    }else{None};
    if w.owner(s,p)?!=owner{return Err("Armor inventory owner changed.");}
    s.check_player(p)?;
    publish_count(p,count);
    experiments::note(format!("Armor stock inspection: {} consumable {:08X} count={count}; default vest query={vest:?}; wardrobe/equipped status not verified; no transaction issued",p.name(),BODY_ARMOR));
    Ok("Armor consumable count sampled; protection and wardrobe are separate.")
}
pub(crate) fn stock_available(player:Option<Player>)->bool{
    available()&&MANUAL_PROOF.lock().unwrap_or_else(|e|e.into_inner())
        .is_some_and(|(p,_)|Some(p)==player)
}
pub(crate) fn stock_status(player:Option<Player>)->&'static str{
    if UNCERTAIN.load(Ordering::Acquire){"Armor request uncertain; restart required"}
    else if pending(){"Armor transaction pending"}
    else if let Err(reason)=workers(){reason}
    else if super::busy(){"Another inventory transaction pending"}
    else if player.is_none(){"Waiting for Story Mode player"}
    else if stock_available(player){"Manual grant verified; stock target: 1"}
    else{"Confirm one manual armor grant first"}
}
fn check_ready()->Result<&'static Workers,&'static str>{
    if !config::get().armor_items{return Err("Armor item test disabled in INI.");}
    if super::busy(){return Err("Inventory request pending.");}
    if UNCERTAIN.load(Ordering::Acquire){return Err("Previous armor request unconfirmed; restart before another.");}
    workers()
}
fn require_manual_proof(p:Player,owner:Owner)->Result<(),&'static str>{
    if *MANUAL_PROOF.lock().unwrap_or_else(|e|e.into_inner())!=Some((p,owner)){
        return Err("Confirm a manual Body Armor grant for this inventory first.");
    }
    Ok(())
}
pub(crate) fn check_stock_ready(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    let w=check_ready()?;
    let owner=w.owner(s,p)?;
    require_manual_proof(p,owner)?;
    w.check_definition(s)?;
    let count=w.count(s,owner)?;
    s.check_player(p)?;
    publish_count(p,count);
    Ok(())
}
pub(crate) fn grant(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    request(s,p,Origin::Manual)
}
pub(crate) fn maintain_stock(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    request(s,p,Origin::Stock).map(|_|())
}
fn request(s:&Session<'_>,p:Player,origin:Origin)->Result<&'static str,&'static str>{
    invalidate_count();
    let w=check_ready()?;
    let owner=w.owner(s,p)?;
    if origin==Origin::Stock{require_manual_proof(p,owner)?;}
    let before=w.count(s,owner)?;
    if !origin.needs_item(before){
        s.check_player(p)?;
        publish_count(p,before);
        return Ok(if origin==Origin::Stock{"Body Armor spare already available."}
            else{"Already carrying at least five Body Armor items."});
    }
    w.check_definition(s)?;
    let (_,container)=w.query(owner)?;
    if w.owner(s,p)?!=owner||w.query(owner)?.1!=container||w.count(s,owner)?!=before{
        return Err("Armor inventory changed; confirm again.");
    }
    let invalid=read::<u32>(w.sentinel).ok_or("Armor transaction sentinel unreadable.")?;
    w.validate(s)?;
    s.check_player(p)?;
    if origin==Origin::Stock&&crate::native::assist_stop_pending(){
        return Err("Automatic armor stock cancelled.");
    }
    let mut transaction=invalid;
    let flag=0u8;
    let add:extern "system" fn(usize,*mut u32,u32,i64,u32,*const u8)=unsafe{std::mem::transmute(w.add.address)};
    BUSY.store(true,Ordering::Release);
    experiments::note(format!("Armor consumable {origin:?}: {} hash={BODY_ARMOR:08X} count={before}; requesting one item",p.name()));
    add(container,&mut transaction,BODY_ARMOR,1,ITEM_REASON,&flag);
    if transaction==invalid{
        BUSY.store(false,Ordering::Release);
        experiments::note(format!("Armor consumable transaction refused: {} hash={BODY_ARMOR:08X} count={before} receipt={transaction:08X}; no compatible container possible",p.name()));
        return Err("Body Armor refused; consumable bag may be unavailable.");
    }
    let now=Instant::now();
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{player:p,owner,before,transaction,issued:now,last_poll:now,origin});
    Ok("Body Armor item request accepted; waiting for inventory count.")
}
pub(crate) fn catalog_available(index:u8)->bool{
    config::get().inventory_items&&catalog_item(index).is_some()&&workers().is_ok()
        &&!super::busy()&&!CATALOG_UNCERTAIN.load(Ordering::Acquire)
}
pub(crate) fn grant_catalog(s:&Session<'_>,p:Player,index:u8)->Result<&'static str,&'static str>{
    if !config::get().inventory_items{return Err("Inventory catalog disabled in INI.");}
    if super::busy(){return Err("Inventory request pending.");}
    if CATALOG_UNCERTAIN.load(Ordering::Acquire){return Err("Previous catalog receipt uncertain; restart required.");}
    let item=catalog_item(index).ok_or("Item outside the allowed catalog.")?;
    alive(s,p)?;
    let w=workers()?;
    let owner=w.owner(s,p)?;
    w.check_item_definition(s,item.hash)?;
    let before=w.count_item(s,owner,item.hash)?;
    let amount=catalog_quantity(before,item.cap).ok_or("Invalid item count or catalog limit.")?;
    if amount==0{
        s.check_player(p)?;
        return Ok("Item count already at or above the observed limit; no change.");
    }
    let (_,container)=w.query(owner)?;
    if w.owner(s,p)?!=owner||w.query(owner)?.1!=container||w.count_item(s,owner,item.hash)?!=before{
        return Err("Inventory owner or item count changed; confirm again.");
    }
    let invalid=read::<u32>(w.sentinel).ok_or("Inventory transaction sentinel unreadable.")?;
    w.validate(s)?;
    alive(s,p)?;
    let mut transaction=invalid;
    let flag=0u8;
    let add:extern "system" fn(usize,*mut u32,u32,i64,u32,*const u8)=unsafe{std::mem::transmute(w.add.address)};
    BUSY.store(true,Ordering::Release);
    experiments::note(format!("Catalog item {:08X}: {} count={before}, request={amount}",item.hash,p.name()));
    add(container,&mut transaction,item.hash,amount,ITEM_REASON,&flag);
    if transaction==invalid{
        BUSY.store(false,Ordering::Release);
        return Err("Catalog transaction refused; item/container may be unsupported.");
    }
    let now=Instant::now();
    *CATALOG_JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(CatalogJob{
        player:p,owner,item,before,want:item.cap,transaction,issued:now,last_poll:now
    });
    Ok("Catalog item request accepted; waiting for count.")
}
fn catalog_pending()->bool{CATALOG_JOB.lock().unwrap_or_else(|e|e.into_inner()).is_some()}
fn tick_catalog(s:&Session<'_>)->Option<String>{
    let job={
        let mut slot=CATALOG_JOB.lock().unwrap_or_else(|e|e.into_inner());
        let job=slot.as_mut()?;
        if job.last_poll.elapsed()<POLL_INTERVAL{return None;}
        job.last_poll=Instant::now();*job
    };
    let result=(||->Result<Option<i32>,&'static str>{
        let w=workers()?;
        alive(s,job.player)?;
        if w.owner(s,job.player)?!=job.owner{return Err("Catalog inventory owner changed.");}
        let after=w.count_item(s,job.owner,job.item.hash)?;
        s.check_player(job.player)?;
        if after>=job.want{return Ok(Some(after));}
        if job.issued.elapsed()>=POLL_LIMIT{return Err("Catalog target count not confirmed.");}
        Ok(None)
    })();
    let message=match result{
        Ok(None)=>return None,
        Ok(Some(after))=>format!("{}: count {} -> {after}; transaction {:08X}. Item use not verified.",job.item.label,job.before,job.transaction),
        Err(e)=>{
            CATALOG_UNCERTAIN.store(true,Ordering::Release);
            format!("{e} Request may still settle; no catalog retry this session.")
        }
    };
    experiments::note(&message);
    *CATALOG_JOB.lock().unwrap_or_else(|e|e.into_inner())=None;
    BUSY.store(false,Ordering::Release);
    Some(message)
}
pub(super) fn pending()->bool{catalog_pending()||JOB.lock().unwrap_or_else(|e|e.into_inner()).is_some()}
fn confirmed(before:i32,after:i32)->bool{before.checked_add(1).is_some_and(|want|after>=want)}
pub(super) fn tick(s:&Session<'_>)->Option<String>{
    if catalog_pending(){return tick_catalog(s);}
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
        if job.issued.elapsed()>=POLL_LIMIT{
            experiments::note(format!("Armor consumable timeout: {} hash={BODY_ARMOR:08X} before={} last_count={after} receipt={:08X}",job.player.name(),job.before,job.transaction));
            return Err("Armor consumable count increase not observed.");
        }
        Ok(None)
    })();
    let message=match result{
        Ok(None)=>return None,
        Ok(Some(after))=>{
            publish_count(job.player,after);
            if job.origin==Origin::Manual{
                *MANUAL_PROOF.lock().unwrap_or_else(|e|e.into_inner())=Some((job.player,job.owner));
            }
            format!("Armor item {:?} count {} -> {after}; inventory only, use/equip in game. Receipt {:08X}.",job.origin,job.before,job.transaction)
        },
        Err(e)=>{
            invalidate_count();
            UNCERTAIN.store(true,Ordering::Release);
            *MANUAL_PROOF.lock().unwrap_or_else(|e|e.into_inner())=None;
            crate::assist::stop_armor_stock(job.player);
            format!("{e} Armor stock stopped; request may still settle. No retry this session.")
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
    #[test] fn catalog_is_bounded_and_never_reduces_stock(){
        assert_eq!(CATALOG.len(),9);
        for (i,item) in CATALOG.iter().enumerate(){
            assert_ne!(item.hash,0);
            assert!(!CATALOG[..i].iter().any(|old|old.hash==item.hash));
            assert_ne!(item.hash,BODY_ARMOR);
            assert_eq!(catalog_quantity(0,item.cap),Some(i64::from(item.cap)));
            assert_eq!(catalog_quantity(item.cap,item.cap),Some(0));
            assert_eq!(catalog_quantity(item.cap+1,item.cap),Some(0));
            assert_eq!(catalog_quantity(-1,item.cap),None);
        }
        assert_eq!(catalog_item(8).unwrap().hash,0x80718941);
        assert!(catalog_item(9).is_none());
        assert_eq!(catalog_quantity(0,41),None);
        assert_eq!(catalog_quantity(MAX_READ_COUNT+1,3),None);
    }
    #[test] fn cached_stock_is_player_bound_and_marked_stale(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([1,2]),index:0,character:1};
        let other=Player{character:2,..p};
        let sample=Some(StockSample{player:p,count:0,at:now});
        assert_eq!(count_label(sample,Some(p),now),"Armor stock: 0 (last read)");
        assert_eq!(count_label(sample,Some(p),now+SAMPLE_AGE),"Armor stock: 0 (stale)");
        assert_eq!(count_label(sample,Some(other),now),"Armor stock: refresh first");
        assert_eq!(count_label(sample,None,now),"Armor stock: refresh first");
        assert_eq!(count_label(None,Some(p),now),"Armor stock: refresh first");
    }
    #[test] fn automatic_stock_only_fills_a_missing_spare(){
        assert!(Origin::Stock.needs_item(0));
        for count in [-1,1,2,5,10_000]{assert!(!Origin::Stock.needs_item(count));}
        for count in 0..MAX_STOCK{assert!(Origin::Manual.needs_item(count));}
        assert!(!Origin::Manual.needs_item(MAX_STOCK));
        assert!(!Origin::Manual.needs_item(-1));
    }
    #[test] fn default_wardrobe_vest_is_not_the_consumable(){
        assert_eq!(default_vest_hash(0x2FE5AF54),Some(0xAA9DECEF));
        assert_eq!(default_vest_hash(0x257E5BAC),Some(0x63EEBFA8));
        assert_ne!(default_vest_hash(0x2FE5AF54),Some(BODY_ARMOR));
        assert_ne!(default_vest_hash(0x257E5BAC),Some(BODY_ARMOR));
        assert_eq!(default_vest_hash(0),None);
    }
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
