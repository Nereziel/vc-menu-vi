//! User-tested single-weapon inventory transaction for the pinned Scarlett build.
//! Based on oakboat/gta6master's MIT acquisition worker research (fe12580e).
//! Explicit action only. Do not use the asynchronous VM wrapper from a synthetic context.
//! An internal worker can still crash the game: no Rust SEH recovery is claimed.
use crate::{equipment,experiments,native::{InternalCode,Player,Session,read}};
use std::{sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

pub(crate) mod armor;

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
const POLL_INTERVAL:Duration=Duration::from_millis(100);
const POLL_LIMIT:Duration=Duration::from_secs(8);
const REJECT_COOLDOWN:Duration=Duration::from_secs(2);
const UNCERTAIN_COOLDOWN:Duration=Duration::from_secs(10);
const BROWSER_LEASE:Duration=Duration::from_secs(1);
const BROWSER_INTERVAL:Duration=Duration::from_millis(500);
const BROWSER_SAMPLE_AGE:Duration=Duration::from_secs(2);

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Ownership{Unavailable,NotOwned,Owned,Unreadable}
type Selection=(Player,u8);
struct Browser{
    interest:Option<(Selection,Instant)>,
    sample:Option<(Selection,Ownership,Instant)>,
    last_probe:Option<Instant>,
    generation:u64,
}
impl Browser{
    const fn new()->Self{Self{interest:None,sample:None,last_probe:None,generation:0}}
    fn current(&self,now:Instant)->Option<Selection>{
        self.interest.filter(|(_,at)|now.saturating_duration_since(*at)<BROWSER_LEASE).map(|(key,_)|key)
    }
    fn publish(&mut self,selection:Option<Selection>,now:Instant){
        if self.current(now)!=selection||selection.is_none()&&self.interest.is_some(){
            self.generation=self.generation.wrapping_add(1);
            self.sample=None;
        }
        self.interest=selection.map(|key|(key,now));
    }
    fn sampled(&self,key:Selection,now:Instant)->Option<Ownership>{
        if self.current(now)!=Some(key){return None;}
        self.sample.filter(|(k,_,at)|*k==key&&now.saturating_duration_since(*at)<BROWSER_SAMPLE_AGE)
            .map(|(_,state,_)|state)
    }
    fn due(&mut self,now:Instant)->Option<(Selection,u64)>{
        let key=self.current(now)?;
        // Keep the rate limit even when Left/Right changes selection rapidly.
        if self.last_probe.is_some_and(|at|now.saturating_duration_since(at)<BROWSER_INTERVAL){return None;}
        self.last_probe=Some(now);
        Some((key,self.generation))
    }
    fn accept(&mut self,key:Selection,generation:u64,state:Ownership,now:Instant){
        if self.generation==generation&&self.current(now)==Some(key){
            self.sample=Some((key,state,now));
        }
    }
    fn mark_owned(&mut self,key:Selection,now:Instant){
        if self.current(now)==Some(key){self.sample=Some((key,Ownership::Owned,now));}
    }
    fn invalidate(&mut self,key:Selection){
        if self.sample.is_some_and(|(k,_,_)|k==key){self.sample=None;}
    }
}
static BROWSER:Mutex<Browser>=Mutex::new(Browser::new());
// The UI publishes only identity and selection. All engine reads run on the
// existing serialized script dispatcher; no additional hook/thread.
pub(crate) fn browser_interest(selection:Option<(Player,u8)>){
    let selection=selection.filter(|(_,i)|equipment::weapon_hash(*i).is_some());
    BROWSER.lock().unwrap_or_else(|e|e.into_inner()).publish(selection,Instant::now());
}
fn sampled_ownership(player:Option<Player>,index:u8)->Option<Ownership>{
    BROWSER.lock().unwrap_or_else(|e|e.into_inner()).sampled((player?,index),Instant::now())
}
pub(crate) fn sampled_acquirable(player:Option<Player>,index:u8)->bool{
    sampled_ownership(player,index)==Some(Ownership::NotOwned)
}
pub(crate) fn sampled_owned(player:Option<Player>,index:u8)->bool{
    sampled_ownership(player,index)==Some(Ownership::Owned)
}
pub(crate) fn weapon_state_label(player:Option<Player>,index:u8)->&'static str{
    if player.is_none(){return "Waiting for Story Mode player";}
    if !crate::native::has_all(REQUIRED){return "Ownership handlers unavailable";}
    match sampled_ownership(player,index){
        Some(Ownership::Owned)=>"Owned",
        Some(Ownership::NotOwned)=>"Not owned",
        Some(Ownership::Unavailable)=>"Unavailable in current build",
        Some(Ownership::Unreadable)=>"Ownership unavailable; checking again",
        None=>"Checking selected firearm...",
    }
}
fn mark_owned(player:Player,index:u8){
    BROWSER.lock().unwrap_or_else(|e|e.into_inner()).mark_owned((player,index),Instant::now());
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Uncertain{character:u32,weapon:u32,transaction:u32}
struct Recovery{pending:Vec<Uncertain>,refresh_after:Option<Instant>,broken:bool}
impl Recovery{
    const fn new()->Self{Self{pending:Vec::new(),refresh_after:None,broken:false}}
    fn unresolved(&self,character:u32,weapon:u32)->bool{
        self.pending.iter().any(|r|r.character==character&&r.weapon==weapon)
    }
    fn hold(&mut self,now:Instant,delay:Duration){
        self.refresh_after=Some(now+delay);
    }
    fn remember(&mut self,request:Uncertain,now:Instant){
        if !self.unresolved(request.character,request.weapon){self.pending.push(request);}
        self.hold(now,UNCERTAIN_COOLDOWN);
    }
    fn confirm(&mut self,character:u32,weapon:u32){
        self.pending.retain(|r|r.character!=character||r.weapon!=weapon);
    }
    fn refreshed(&mut self,now:Instant){
        if self.refresh_after.is_some_and(|at|now>=at){self.refresh_after=None;}
    }
    fn global_denial(&self,now:Instant)->Option<&'static str>{
        if self.broken{return Some("Inventory job state invalid; restart required.");}
        match self.refresh_after{
            Some(at) if now<at=>Some("Inventory cooldown; resumes automatically."),
            Some(_)=>Some("Waiting for automatic ownership check."),
            None=>None,
        }
    }
}
static RECOVERY:Mutex<Recovery>=Mutex::new(Recovery::new());
#[derive(Clone,Copy)]
struct Job {player:Player,index:u8,weapon:u32,transaction:u32,submitted:Instant,last_poll:Instant}
static JOB:Mutex<Option<Job>>=Mutex::new(None);
pub(crate) fn prepare(s:&Session<'_>){
    armor::prepare(s);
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
fn denial(player:Option<Player>,index:u8)->Option<&'static str>{
    if !crate::config::get().weapon_acquisition{return Some("Weapon acquisition disabled in INI.");}
    if busy(){return Some("Inventory test: pending ownership readback");}
    if let Err(e)=workers(){return Some(e);}
    let Some(p)=player else{return Some("Waiting for a valid Story Mode player.");};
    let Some(weapon)=equipment::weapon_hash(index) else{return Some("Unknown catalog firearm.");};
    let recovery=RECOVERY.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(reason)=recovery.global_denial(Instant::now()){return Some(reason);}
    if recovery.unresolved(p.character,weapon){return Some("This firearm request is unconfirmed; checking ownership.");}
    None
}
pub(crate) fn can_acquire(player:Option<Player>,index:u8)->bool{denial(player,index).is_none()}
pub(crate) fn unavailable_reason(player:Option<Player>,index:u8)->&'static str{
    denial(player,index).unwrap_or("Inventory acquisition available.")
}
pub(crate) fn unresolved(player:Option<Player>,index:u8)->bool{
    player.zip(equipment::weapon_hash(index)).is_some_and(|(p,weapon)|
        RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).unresolved(p.character,weapon))
}
pub(crate) fn state_label()->&'static str{
    if !crate::config::get().weapon_acquisition{"Acquisition disabled; equip owned weapons"}
    else if busy(){"Inventory: pending ownership readback"}
    else if let Err(e)=workers(){e}
    else{
        let r=RECOVERY.lock().unwrap_or_else(|e|e.into_inner());
        r.global_denial(Instant::now()).unwrap_or(if r.pending.is_empty(){
            "Inventory ready; explicit acquisition only"
        }else{"Inventory: other firearms available"})
    }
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
fn read_ownership(s:&Session<'_>,p:Player,index:u8)->Result<Ownership,&'static str>{
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    let weapon=equipment::weapon_hash(index).ok_or("Unknown catalog firearm.")?;
    let state=if !s.flag(VALID,&[u64::from(weapon)])?||!s.flag(GUN,&[u64::from(weapon)])?{
        Ownership::Unavailable
    }else if owns(s,p,weapon)?{Ownership::Owned}else{Ownership::NotOwned};
    s.check_player(p)?;
    Ok(state)
}
fn reconcile_selected(p:Player,index:u8,state:Ownership,now:Instant){
    if !matches!(state,Ownership::Owned|Ownership::NotOwned){return;}
    let Some(weapon)=equipment::weapon_hash(index) else{return;};
    let late={
        let mut r=RECOVERY.lock().unwrap_or_else(|e|e.into_inner());
        let late=state==Ownership::Owned&&r.unresolved(p.character,weapon);
        if late{r.confirm(p.character,weapon);}
        r.refreshed(now);
        late
    };
    if late{experiments::note(format!("Late ownership confirmed for {:08X}; previous request reconciled.",weapon));}
}
pub(crate) fn tick_browser(s:&Session<'_>,paused:bool){
    if paused||busy(){return;}
    let job=BROWSER.lock().unwrap_or_else(|e|e.into_inner()).due(Instant::now());
    let Some(((player,index),generation))=job else{return;};
    // Do not call natives while holding the browser mutex. Sample only the
    // selected entry; ammo reserve snapshots remain separate.
    let state=read_ownership(s,player,index).unwrap_or(Ownership::Unreadable);
    let now=Instant::now();
    reconcile_selected(player,index,state,now);
    BROWSER.lock().unwrap_or_else(|e|e.into_inner()).accept((player,index),generation,state,now);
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
    checked_owner(s,p,w.resolve,w.inventory)
}
// Reuse the same protagonist/owner resolution for the independently
// gated nonweapon item transaction; do not share the firearm request ABI.
fn checked_owner(s:&Session<'_>,p:Player,resolve_code:InternalCode,inventory_code:InternalCode)->Result<Owner,&'static str>{
    alive(s,p)?;
    if p.ped.0[0]==0||!s.internal_current(resolve_code){return Err("Player resolver or GUID unavailable.");}
    let arg=PedArg(p.ped.0);
    let resolve:extern "system" fn(*const PedArg)->usize=unsafe{std::mem::transmute(resolve_code.address)};
    let entity=resolve(&arg);
    let id=entity.checked_add(ENTITY_ID).filter(|_|entity>=0x10000)
        .and_then(read::<u32>).filter(|v|*v!=u32::MAX).ok_or("Player entity ID unavailable.")?;
    if !s.internal_current(inventory_code){return Err("Inventory getter changed.");}
    let get:extern "system" fn(u32)->usize=unsafe{std::mem::transmute(inventory_code.address)};
    let inventory=get(id);
    let request_owner=inventory.checked_add(INVENTORY_REQUEST_OWNER).filter(|_|inventory>=0x10000)
        .ok_or("Inventory owner unavailable.")?;
    read::<u64>(inventory).ok_or("Inventory component unreadable.")?;
    read::<u64>(request_owner).ok_or("Inventory request owner unreadable.")?;
    s.check_player(p)?;
    Ok(Owner{entity,id,inventory})
}
// Refresh is read-only. Ownership can settle late, including after switching
// away from and back to the original protagonist. It is not a transaction
// completion receipt, so never clear a pending item just because it is absent.
pub(crate) fn refresh(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let message=equipment::inspect(s,p)?;
    let pending:Vec<_>=RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).pending.iter()
        .copied().filter(|r|r.character==p.character).collect();
    let mut confirmed=Vec::new();
    for r in pending{
        alive(s,p)?;
        if owns(s,p,r.weapon)?{confirmed.push(r);}
    }
    s.check_player(p)?;
    let mut recovery=RECOVERY.lock().unwrap_or_else(|e|e.into_inner());
    for r in &confirmed{recovery.confirm(r.character,r.weapon);}
    recovery.refreshed(Instant::now());
    let holding=recovery.refresh_after.is_some();
    let remaining=recovery.pending.iter().any(|r|r.character==p.character);
    drop(recovery);
    for r in &confirmed{
        experiments::note(format!("Late ownership confirmed for {:08X}; previous transaction {:08X}.",r.weapon,r.transaction));
    }
    Ok(if holding{"Catalog refreshed; automatic check resumes after cooldown."}
        else if remaining{"Catalog refreshed; unconfirmed firearms blocked individually."}
        else if !confirmed.is_empty(){"Late ownership confirmed; weapon acquisition available."}
        else{message})
}
pub(crate) fn acquire(s:&Session<'_>,p:Player,index:u8)->Result<&'static str,&'static str>{
    if let Some(reason)=denial(Some(p),index){return Err(reason);}
    // The short-lived UI sample only controls the button. Execution uses
    // fresh validity/ownership and exact protagonist checks below, so a
    // sample expiring between confirmation and dispatch cannot force refresh.
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    let weapon=equipment::weapon_hash(index).ok_or("Unknown catalog firearm.")?;
    if !s.flag(VALID,&[u64::from(weapon)])?||!s.flag(GUN,&[u64::from(weapon)])?{
        return Err("Catalog firearm unavailable in this build.");
    }
    if owns(s,p,weapon)?{mark_owned(p,index);return Ok("Firearm already owned; no transaction issued.");}
    let w=workers()?;
    let before=owner(s,p,w)?;
    let invalid=read::<u32>(w.sentinel).ok_or("Inventory transaction sentinel unreadable.")?;
    let mut request=Request::new(weapon);
    let mut callback=Callback([0;13]);
    let mut transaction=invalid;
    if owner(s,p,w)?!=before{return Err("Player inventory changed.");}
    if owns(s,p,weapon)?{mark_owned(p,index);return Ok("Firearm already owned; no transaction issued.");}
    validate(s,w)?;
    s.check_player(p)?;
    let submit:extern "system" fn(usize,*mut u32,*mut Request,*mut Callback)=
        unsafe{std::mem::transmute(w.submit.address)};
    // The pinned upstream caller uses zero callback storage and a stack request.
    // The invalid sentinel denotes submission rejection in that caller;
    // a non-sentinel ID means accepted, not necessarily delivered.
    BUSY.store(true,Ordering::Release);
    BROWSER.lock().unwrap_or_else(|e|e.into_inner()).invalidate((p,index));
    equipment::invalidate();
    experiments::note(format!("Inventory test: {} / {} / {:08X}; submitting one request",p.name(),equipment::weapon_name(index),weapon));
    submit(before.inventory+INVENTORY_REQUEST_OWNER,&mut transaction,&mut request,&mut callback);
    let now=Instant::now();
    if transaction==invalid{
        RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).hold(now,REJECT_COOLDOWN);
        BUSY.store(false,Ordering::Release);
        experiments::note(format!("Inventory worker returned invalid transaction sentinel {invalid:08X}."));
        return Err("Inventory request rejected; automatic check after cooldown.");
    }
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{player:p,index,weapon,transaction,submitted:now,last_poll:now});
    experiments::note(format!("Inventory test accepted transaction {transaction:08X}."));
    Ok("Inventory request accepted; awaiting ownership, never retrying automatically.")
}
fn step(s:&Session<'_>,j:&mut Job)->Result<bool,&'static str>{
    alive(s,j.player)?;
    if owns(s,j.player,j.weapon)?{
        s.check_player(j.player)?;
        return Ok(true);
    }
    if j.submitted.elapsed()>=POLL_LIMIT{
        return Err("Ownership not confirmed; request may still settle.");
    }
    Ok(false)
}
pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !busy(){return None;}
    if armor::pending(){return armor::tick(s);}
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_mut() else{
        RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).broken=true;
        BUSY.store(false,Ordering::Release);
        return Some("Inventory test missing job; restart required.".into());
    };
    if j.last_poll.elapsed()<POLL_INTERVAL{return None;}
    j.last_poll=Instant::now();
    let outcome=step(s,j);
    let message=match outcome{
        Ok(false)=>return None,
        Ok(true)=>format!("{}: ownership confirmed (transaction {:08X}).",equipment::weapon_name(j.index),j.transaction),
        Err(e)=>{
            RECOVERY.lock().unwrap_or_else(|e|e.into_inner()).remember(
                Uncertain{character:j.player.character,weapon:j.weapon,transaction:j.transaction},Instant::now());
            format!("Inventory: {e} Other firearms available after 10s and automatic check.")
        }
    };
    equipment::invalidate();
    if matches!(outcome,Ok(true)){mark_owned(j.player,j.index);}
    // Do not scan the entire catalog after each grant. The browser checks
    // the current selection on the next eligible tick; ammo pools refresh
    // on entry to their own page.
    experiments::note(&message);
    *slot=None;
    BUSY.store(false,Ordering::Release);
    Some(message)
}
#[cfg(test)]
mod tests{
    use super::*;
    fn player(character:u32)->Player{
        Player{ped:crate::native::Guid([u64::from(character),1]),index:0,character}
    }
    #[test] fn browser_checks_selected_weapon_without_full_catalog(){
        let mut b=Browser::new();
        let now=Instant::now();
        let p=player(1);
        let a=(p,0);
        let other=(p,1);
        b.publish(Some(a),now);
        let (key,generation)=b.due(now).unwrap();
        assert_eq!(key,a);
        b.accept(key,generation,Ownership::NotOwned,now);
        assert_eq!(b.sampled(a,now),Some(Ownership::NotOwned));
        assert_eq!(b.sampled(other,now),None);
        b.publish(Some(other),now+Duration::from_millis(10));
        assert!(b.due(now+Duration::from_millis(10)).is_none());
        b.accept(a,generation,Ownership::Owned,now+Duration::from_millis(10));
        assert_eq!(b.sampled(other,now+Duration::from_millis(10)),None);
        let (key,generation)=b.due(now+BROWSER_INTERVAL).unwrap();
        assert_eq!(key,other);
        b.accept(key,generation,Ownership::NotOwned,now+BROWSER_INTERVAL);
        b.mark_owned(other,now+BROWSER_INTERVAL);
        assert_eq!(b.sampled(other,now+BROWSER_INTERVAL),Some(Ownership::Owned));
        assert_eq!(b.sampled((player(2),1),now+BROWSER_INTERVAL),None);
        b.publish(None,now+BROWSER_INTERVAL);
        assert!(b.due(now+BROWSER_INTERVAL*2).is_none());
    }
    #[test] fn browser_samples_expire_and_leases_stop_when_ui_stalls(){
        let mut b=Browser::new();
        let now=Instant::now();
        let key=(player(1),0);
        b.publish(Some(key),now);
        let (_,g)=b.due(now).unwrap();
        b.accept(key,g,Ownership::NotOwned,now);
        b.publish(Some(key),now+Duration::from_millis(750));
        b.publish(Some(key),now+Duration::from_millis(1500));
        assert_eq!(b.sampled(key,now+Duration::from_millis(1500)),Some(Ownership::NotOwned));
        assert_eq!(b.sampled(key,now+BROWSER_SAMPLE_AGE),None);
        assert!(b.due(now+Duration::from_secs(3)).is_none());
    }
    #[test] fn rejection_recovers_after_cooldown_and_refresh(){
        let mut r=Recovery::new();
        let now=Instant::now();
        r.hold(now,REJECT_COOLDOWN);
        r.refreshed(now+Duration::from_secs(1));
        assert!(r.global_denial(now+REJECT_COOLDOWN).is_some());
        r.refreshed(now+REJECT_COOLDOWN);
        assert!(r.global_denial(now+REJECT_COOLDOWN).is_none());
        assert!(r.pending.is_empty());
    }
    #[test] fn uncertain_request_only_blocks_its_protagonist_and_firearm_after_refresh(){
        let mut r=Recovery::new();
        let now=Instant::now();
        let req=Uncertain{character:1,weapon:10,transaction:100};
        r.remember(req,now);
        r.remember(req,now);
        assert_eq!(r.pending.len(),1);
        assert!(r.global_denial(now).is_some());
        r.refreshed(now+UNCERTAIN_COOLDOWN);
        assert!(r.global_denial(now+UNCERTAIN_COOLDOWN).is_none());
        assert!(r.unresolved(1,10));
        assert!(!r.unresolved(1,11));
        assert!(!r.unresolved(2,10));
        r.confirm(2,10);
        assert!(r.unresolved(1,10));
        r.confirm(1,10);
        assert!(r.pending.is_empty());
    }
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
