//! Raise shared ammunition reserves for the active protagonist's owned conventional firearms.
//! Hashes: gta6master weapon_catalog.inc (MIT); NativeDB Scarlett 1.0.2.1.
//! Separate explicit equip action; no weapon grants, inventory-memory changes or auto-equip.
use crate::native::{Player,Session};
use std::{sync::Mutex,time::{Duration,Instant}};

const HEALTH_GET:u64=0x158C3F087DC97878;
const CURRENT_WEAPON:u64=0x465FE2ABC5781BB4;
const SET_CURRENT_WEAPON:u64=0xAB6883F352096D4D;
const VALID:u64=0xA30CCB4C6C838EE9;
const OWNED:u64=0x770BD74372134FD0;
const GUN:u64=0x114246A28FA41D68;
const AMMO_TYPE:u64=0xCD94608B80152C74;
const AMMO_MAX:u64=0x85DF36CC23E9EDD3;
const AMMO_GET:u64=0xAA86B93EC62DDFCE;
const AMMO_SET:u64=0xEE189281A02E1E0F;
pub(crate) const REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET,AMMO_SET];
pub(crate) const INSPECT_REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET];
pub(crate) const EQUIP_REQUIRED:&[u64]=&[HEALTH_GET,VALID,OWNED,GUN,CURRENT_WEAPON,SET_CURRENT_WEAPON];
pub(crate) const CURRENT_REQUIRED:&[u64]=&[HEALTH_GET,CURRENT_WEAPON,VALID,OWNED,GUN,AMMO_TYPE,AMMO_MAX,AMMO_GET,AMMO_SET];
pub(crate) const CATEGORIES:[&str;8]=["Pistols","Revolvers","SMGs","Shotguns","Rifles","Marksman rifles","Sniper rifles","Machine guns"];

// PS5 candidate keys cross-checked at runtime with Scarlett's weapon natives.
// Only conventional firearms (categories 0..7), not throwables or gadgets.
#[derive(Clone,Copy)]
struct Firearm {hash:u32,name:&'static str,category:u8}
const GUNS:[Firearm;50]=[
    Firearm{hash:0x63701876,name:"Duke 1922",category:0},
    Firearm{hash:0x29EB8AE0,name:"Fairview Kalinga .50",category:0},
    Firearm{hash:0xB46F4EFE,name:"Girardi ES18",category:0},
    Firearm{hash:0x362C337E,name:"Girardi ES9",category:0},
    Firearm{hash:0x5875B5DC,name:"Klose K17",category:0},
    Firearm{hash:0x58A6DAA2,name:"Klose K17 MCD",category:0},
    Firearm{hash:0x9FCAD864,name:"Schlamm DRX",category:0},
    Firearm{hash:0xA0F6D6A7,name:"Scorpio Nipper .38",category:0},
    Firearm{hash:0x63900E61,name:"Duke Mustang .357",category:1},
    Firearm{hash:0xB0942FB7,name:"Hawk & Little .38",category:1},
    Firearm{hash:0x796A1F2A,name:"Hawk & Little Morgan",category:1},
    Firearm{hash:0xA96D4140,name:"Scorpio Akulus",category:1},
    Firearm{hash:0x40C2BFB8,name:"Wortham WCR1",category:1},
    Firearm{hash:0x78F78BAD,name:"AdB PD-90",category:2},
    Firearm{hash:0x5EA6E528,name:"BZI Vatra",category:2},
    Firearm{hash:0x3B209582,name:"Deever Tech DSG",category:2},
    Firearm{hash:0x42A2194A,name:"Schlamm DW-9",category:2},
    Firearm{hash:0x9B877501,name:"Vom Feuer VF5",category:2},
    Firearm{hash:0xEDDA1BF8,name:"Vom Feuer VF5C",category:2},
    Firearm{hash:0x241C85A2,name:"Wortham W-10",category:2},
    Firearm{hash:0x817F229B,name:"Zhang Wu Type 9",category:2},
    Firearm{hash:0x73C0E6BD,name:"Fortune & Son Gorse 425",category:3},
    Firearm{hash:0xF238661C,name:"Fortune & Son Moreland 850",category:3},
    Firearm{hash:0x2E40179C,name:"Girardi AZ1200",category:3},
    Firearm{hash:0xA4C51AAE,name:"Girardi Super400",category:3},
    Firearm{hash:0x218CBD7D,name:"Girardi Verro",category:3},
    Firearm{hash:0x8A47693C,name:"Goodwin Comshot 12",category:3},
    Firearm{hash:0x62315124,name:"Kozlov KVGA-12",category:3},
    Firearm{hash:0x6EE185AC,name:"Mason & Keen Longshot",category:3},
    Firearm{hash:0xDD26FA33,name:"Mason & Keen Shortstraw",category:3},
    Firearm{hash:0x3A7F4DE1,name:"Shrewsbury Drifter",category:3},
    Firearm{hash:0xF6A49C8C,name:"Shrewsbury Hobo",category:3},
    Firearm{hash:0xD20C3144,name:"AdB FRA",category:4},
    Firearm{hash:0x298D4E30,name:"Duke 556",category:4},
    Firearm{hash:0x1CDD313E,name:"Hillinger Heathen",category:4},
    Firearm{hash:0x01B42DD9,name:"Kozlov Hind",category:4},
    Firearm{hash:0x5DD5E66D,name:"Kozlov KZ-59",category:4},
    Firearm{hash:0xB371B958,name:"Vom Feuer VF-G1",category:4},
    Firearm{hash:0xE685E32F,name:"Hawk & Little Mediator",category:5},
    Firearm{hash:0xACBF3E81,name:"Hillinger M306",category:5},
    Firearm{hash:0xCF339C0D,name:"Hillinger M306 TMR",category:5},
    Firearm{hash:0x77080F3E,name:"Wortham W-14",category:5},
    Firearm{hash:0x5694B416,name:"Wortham W-22",category:5},
    Firearm{hash:0xF6F083A9,name:"Fairview FF-50",category:6},
    Firearm{hash:0x2F824957,name:"Fairview FF-SR",category:6},
    Firearm{hash:0x13A8DC79,name:"Fortune & Son Laird 350",category:6},
    Firearm{hash:0x3DB03763,name:"Shrewsbury SM-69",category:6},
    Firearm{hash:0xC4E9D4ED,name:"Shrewsbury SMS-01",category:6},
    Firearm{hash:0xD1882243,name:"AdB M350",category:7},
    Firearm{hash:0xF2FB85F4,name:"Goodwin LMG 6",category:7},
];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Target {ammo:u32,max:i32,weapon:u32}
fn merge(targets:&mut Vec<Target>,next:Target){
    if let Some(old)=targets.iter_mut().find(|t|t.ammo==next.ammo){
        if next.max>old.max{*old=next;}
    }else{targets.push(next);}
}
fn owned(s:&Session<'_>,p:Player,w:u32)->Result<bool,&'static str>{
    let [a,b]=p.ped.0;
    s.flag(OWNED,&[a,b,u64::from(w),0,0])
}
fn target(s:&Session<'_>,p:Player,w:u32)->Result<Option<Target>,&'static str>{
    if !s.flag(VALID,&[u64::from(w)])? || !owned(s,p,w)? || !s.flag(GUN,&[u64::from(w)])?{
        return Ok(None);
    }
    owned_target(s,p,w)
}
fn owned_target(s:&Session<'_>,p:Player,w:u32)->Result<Option<Target>,&'static str>{
    let [a,b]=p.ped.0;
    let ammo=s.scalar(AMMO_TYPE,&[a,b,u64::from(w)])?;
    if ammo==0||ammo==u32::MAX{return Ok(None);}
    let mut max=-1i32;
    if !s.flag(AMMO_MAX,&[a,b,&mut max as *mut i32 as u64,u64::from(w)])? || max==0{
        return Ok(None);
    }
    if !(1..=100_000).contains(&max){return Err("Ammo capacity out of range; no further writes.");}
    Ok(Some(Target{ammo,max,weapon:w}))
}
fn current(s:&Session<'_>,p:Player,ammo:u32)->Result<i32,&'static str>{
    let [a,b]=p.ped.0;
    let amount=s.scalar(AMMO_GET,&[a,b,u64::from(ammo)])? as i32;
    if !(0..=1_000_000).contains(&amount){return Err("Invalid reserve ammo readback.");}
    Ok(amount)
}
fn current_weapon(s:&Session<'_>,p:Player)->Result<Option<u32>,&'static str>{
    let [a,b]=p.ped.0;
    let mut weapon=0u32;
    if s.flag(CURRENT_WEAPON,&[a,b,&mut weapon as *mut u32 as u64,0,1])?
        && weapon!=0 && weapon!=u32::MAX{Ok(Some(weapon))}else{Ok(None)}
}
// NativeDB corroborates the eight-cell ABI. The upstream Scarlett trainer
// uses equipNow=true, attachPoint=0, flags=false,false, final mode=4.
fn equip_args(p:Player,weapon:u32)->[u64;8]{
    let [a,b]=p.ped.0;
    [a,b,u64::from(weapon),1,0,0,0,4]
}
// One explicit equip request, followed by bounded read-only verification
// on the serialized dispatcher. The current-weapon native reports
// selection, not necessarily draw animation or the HUD's visible state.
const EQUIP_POLL:Duration=Duration::from_millis(100);
const EQUIP_WINDOW:Duration=Duration::from_secs(3);
const EQUIP_MATCHES:u8=2;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct EquipReceipt{
    player:Player,index:u8,weapon:u32,issued:Instant,next:Instant,
    matches:u8,last:Option<u32>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum EquipPoll{Waiting,Confirmed,Expired}
impl EquipReceipt{
    fn new(player:Player,index:u8,weapon:u32,now:Instant)->Self{
        Self{player,index,weapon,issued:now,next:now+EQUIP_POLL,matches:0,last:None}
    }
    fn expired(self,now:Instant)->bool{
        now.saturating_duration_since(self.issued)>=EQUIP_WINDOW
    }
    fn observe(&mut self,weapon:Option<u32>,now:Instant)->EquipPoll{
        self.last=weapon;
        if self.expired(now){return EquipPoll::Expired;}
        if now<self.next{return EquipPoll::Waiting;}
        self.matches=if weapon==Some(self.weapon){self.matches.saturating_add(1)}else{0};
        self.next=now+EQUIP_POLL;
        if self.matches>=EQUIP_MATCHES{EquipPoll::Confirmed}else{EquipPoll::Waiting}
    }
}
static EQUIP_JOB:Mutex<Option<EquipReceipt>>=Mutex::new(None);
pub(crate) fn equip_busy()->bool{
    EQUIP_JOB.lock().unwrap_or_else(|e|e.into_inner()).is_some()
}
pub(crate) fn equip_status()->Option<String>{
    let job=*EQUIP_JOB.lock().unwrap_or_else(|e|e.into_inner());
    job.map(|j|format!("Equip VERIFY: {}",weapon_name(j.index)))
}
fn can_equip_owned(s:&Session<'_>,p:Player,w:u32)->Result<bool,&'static str>{
    Ok(s.flag(VALID,&[u64::from(w)])?&&s.flag(GUN,&[u64::from(w)])?&&owned(s,p,w)?)
}
pub(crate) fn equip(s:&Session<'_>,p:Player,index:u8)->Result<&'static str,&'static str>{
    if busy(){return Err("Previous equipment operation is pending.");}
    s.preflight(EQUIP_REQUIRED)?;
    alive(s,p)?;
    let w=weapon_hash(index).ok_or("Unknown catalog firearm.")?;
    if !can_equip_owned(s,p,w)?{
        return Err("Selected firearm unavailable or not owned.");
    }
    let current=current_weapon(s,p)?;
    s.check_player(p)?;
    if current==Some(w){return Ok("Selected firearm already selected.");}
    if !owned(s,p,w)?{return Err("Selected firearm no longer owned.");}
    s.check_player(p)?;
    s.call(SET_CURRENT_WEAPON,&equip_args(p,w),0)?;
    let receipt=EquipReceipt::new(p,index,w,Instant::now());
    *EQUIP_JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(receipt);
    crate::experiments::note(format!("Equip: {} {} (0x{w:08X}) requested once; awaiting current selection",p.name(),weapon_name(index)));
    Ok("Equip requested; verifying current weapon.")
}
fn finish_equip(j:EquipReceipt,reason:&str)->String{
    *EQUIP_JOB.lock().unwrap_or_else(|e|e.into_inner())=None;
    let message=format!("Equip {}: {reason}",weapon_name(j.index));
    crate::experiments::note(format!("{} {} last observed={:?} matching_reads={}",j.player.name(),message,j.last,j.matches));
    message
}
pub(crate) fn tick_equip(s:&Session<'_>)->Option<String>{
    let mut job=(*EQUIP_JOB.lock().unwrap_or_else(|e|e.into_inner()))?;
    let now=Instant::now();
    if job.expired(now){
        return Some(finish_equip(job,"selection unconfirmed (timeout); no retry."));
    }
    // Even before the next poll, use the existing player observation to
    // cancel an obviously stale job; each actual sample checks live identity.
    if crate::native::player_snapshot()!=Some(job.player){
        return Some(finish_equip(job,"selection unconfirmed; player changed or unavailable."));
    }
    if now<job.next{return None;}
    let observed=(||{
        alive(s,job.player)?;
        if !can_equip_owned(s,job.player,job.weapon)?{
            return Err("selected firearm no longer available or owned");
        }
        let weapon=current_weapon(s,job.player)?;
        s.check_player(job.player)?;
        Ok(weapon)
    })();
    let weapon=match observed{
        Ok(weapon)=>weapon,
        Err(reason)=>return Some(finish_equip(job,&format!("selection unconfirmed; {reason}."))),
    };
    match job.observe(weapon,Instant::now()){
        EquipPoll::Confirmed=>Some(finish_equip(job,"current selection verified.")),
        EquipPoll::Expired=>Some(finish_equip(job,"selection unconfirmed (timeout); no retry.")),
        EquipPoll::Waiting=>{
            *EQUIP_JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(job);
            None
        },
    }
}
// Shared write path for all, selected, and currently equipped owned firearms.
// The setter raises reserve ammo and caps it in the game's own inventory path.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum RaiseOutcome{
    Skipped,
    Confirmed,
    Pending{target:Target,issued:Instant,amount:i32},
}
fn require_confirmed(outcome:RaiseOutcome)->Result<bool,&'static str>{
    match outcome{
        RaiseOutcome::Skipped=>Ok(false),
        RaiseOutcome::Confirmed=>Ok(true),
        RaiseOutcome::Pending{..}=>Err("Requested reserve not confirmed; earlier writes may have applied."),
    }
}
fn raise_target(s:&Session<'_>,p:Player,t:Target,minimum:i32,require_current:bool)->Result<bool,&'static str>{
    require_confirmed(raise_target_observed(s,p,t,minimum,require_current,false)?)
}
fn raise_target_observed(s:&Session<'_>,p:Player,t:Target,minimum:i32,require_current:bool,automatic:bool)->Result<RaiseOutcome,&'static str>{
    if !(1..=t.max).contains(&minimum){return Err("Requested reserve outside current capacity.");}
    s.check_player(p)?;
    if target(s,p,t.weapon)?!=Some(t){return Err("Owned firearm or ammo capacity changed; earlier writes may have applied.");}
    let before=current(s,p,t.ammo)?;
    if require_current && current_weapon(s,p)?!=Some(t.weapon){return Ok(RaiseOutcome::Skipped);}
    if before<minimum{
        s.check_player(p)?;
        if automatic&&crate::native::assist_stop_pending(){return Ok(RaiseOutcome::Skipped);}
        let [a,b]=p.ped.0;
        // The fourth logical argument (reason) is zero in the upstream in-game test.
        let result=s.call(AMMO_SET,&[a,b,u64::from(t.ammo),minimum as u64,0],0);
        let issued=Instant::now();
        let result=result.and_then(|_|{s.check_player(p)?;current(s,p,t.ammo)});
        match result{
            Ok(after)=>{
                update_amount(p,t.ammo,after);
                if after<minimum{return Ok(RaiseOutcome::Pending{target:t,issued,amount:after});}
            },
            Err(reason)=>{invalidate();return Err(reason);}
        }
    }else{
        update_amount(p,t.ammo,before);
    }
    Ok(RaiseOutcome::Confirmed)
}
// Unarmed, melee, invalid or unsupported weapons are skipped rather than
// repeatedly calling an ambiguous current-weapon refill handler.
pub(crate) fn refill_current(s:&Session<'_>,p:Player)->Result<bool,&'static str>{
    require_confirmed(refill_current_observed(s,p,false)?)
}
fn refill_current_observed(s:&Session<'_>,p:Player,automatic:bool)->Result<RaiseOutcome,&'static str>{
    s.preflight(CURRENT_REQUIRED)?;
    alive(s,p)?;
    let Some(w)=current_weapon(s,p)? else{return Ok(RaiseOutcome::Skipped);};
    let Some(t)=target(s,p,w)? else{return Ok(RaiseOutcome::Skipped);};
    // Full reserves are the common idle-assist case. The target was just
    // validated; do not repeat its ownership/type/capacity reads unless a
    // write may be needed. No cached capacity is used for this decision.
    let amount=current(s,p,t.ammo)?;
    if amount>=t.max{
        let same_weapon=current_weapon(s,p)?==Some(w);
        s.check_player(p)?;
        if same_weapon{update_amount(p,t.ammo,amount);}
        return Ok(if same_weapon{RaiseOutcome::Confirmed}else{RaiseOutcome::Skipped});
    }
    // A real increase still uses the fully revalidated shared write path.
    let result=raise_target_observed(s,p,t,t.max,true,automatic)?;
    s.check_player(p)?;
    Ok(result)
}

// Only the periodic mode retains an unconfirmed receipt. The manual
// action and pool/bulk editors retain their immediate-readback contract.
const AMMO_VERIFY_WINDOW:Duration=Duration::from_secs(3);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct PendingAmmo{player:Player,target:Target,deadline:Instant}
impl PendingAmmo{
    fn new(player:Player,target:Target,issued:Instant)->Self{
        Self{player,target,deadline:issued+AMMO_VERIFY_WINDOW}
    }
    fn matches(self,p:Player,target:Option<Target>)->bool{
        self.player==p&&target==Some(self.target)
    }
    fn verify(self,amount:i32,now:Instant)->Result<bool,&'static str>{
        if amount>=self.target.max{return Ok(true);}
        if now>=self.deadline{return Err("Automatic reserve increase not confirmed within verification window.");}
        Ok(false)
    }
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct AmmoAttempt{pending:Option<PendingAmmo>}
impl AmmoAttempt{
    pub(crate) fn verification_pending(self)->bool{self.pending.is_some()}
}
pub(crate) fn auto_refill_current(s:&Session<'_>,p:Player,previous:AmmoAttempt)->Result<AmmoAttempt,&'static str>{
    if let Some(receipt)=previous.pending{
        // Revalidate the original owned representative and its exact
        // live ammo type/capacity. No write and no full-catalog scan.
        // Switching equipped weapons does not authorize another request
        // while this receipt is pending.
        s.preflight(INSPECT_REQUIRED)?;
        alive(s,p)?;
        if receipt.player!=p{return Err("Ammo verification player changed.");}
        let live=target(s,p,receipt.target.weapon)?;
        s.check_player(p)?;
        if !receipt.matches(p,live){
            invalidate();
            crate::experiments::note(format!("Auto ammo: {} {} verification abandoned; original ownership or capacity changed",p.name(),ammo_label(receipt.target.ammo)));
            return Ok(AmmoAttempt::default());
        }
        let amount=current(s,p,receipt.target.ammo)?;
        s.check_player(p)?;
        update_amount(p,receipt.target.ammo,amount);
        let result=receipt.verify(amount,Instant::now());
        match result{
            Ok(true)=>{
                crate::experiments::note(format!("Auto ammo: {} {} reserve confirmed {} / {}",p.name(),ammo_label(receipt.target.ammo),amount,receipt.target.max));
                return Ok(AmmoAttempt::default());
            },
            Ok(false)=>return Ok(previous),
            Err(e)=>{
                crate::experiments::note(format!("Auto ammo: {} {} final reserve {} / {}; {e}",p.name(),ammo_label(receipt.target.ammo),amount,receipt.target.max));
                return Err(e);
            },
        }
    }
    match refill_current_observed(s,p,true)?{
        RaiseOutcome::Pending{target,issued,amount}=>{
            crate::experiments::note(format!("Auto ammo: {} {} request issued, reserve {} / {}; awaiting readback",p.name(),ammo_label(target.ammo),amount,target.max));
            Ok(AmmoAttempt{pending:Some(PendingAmmo::new(p,target,issued))})
        },
        RaiseOutcome::Skipped|RaiseOutcome::Confirmed=>Ok(AmmoAttempt::default()),
    }
}
#[derive(Clone,Copy,Debug)]
enum State {Unknown,Unavailable,NotOwned,Owned,Reserve(i32,i32,u32)}
fn targets_from_states(states:&[State])->Vec<Target>{
    let mut targets=Vec::new();
    for (state,weapon) in states.iter().zip(GUNS){
        if let State::Reserve(_,max,ammo)=*state{
            merge(&mut targets,Target{ammo,max,weapon:weapon.hash});
        }
    }
    targets
}
#[derive(Clone,Copy)]
struct View {player:Player,states:[State;GUNS.len()],at:Instant,amounts_at:Instant}
static VIEW:Mutex<Option<View>>=Mutex::new(None);
const AMMO_LEASE:Duration=Duration::from_secs(1);
const SCAN_INTERVAL:Duration=Duration::from_millis(100);
const SCAN_BATCH:usize=4;
const TOPOLOGY_INTERVAL:Duration=Duration::from_secs(15);
const AMOUNT_INTERVAL:Duration=Duration::from_secs(1);
const TOPOLOGY_TTL:Duration=Duration::from_secs(30);
const AMOUNT_TTL:Duration=Duration::from_secs(5);

#[derive(Clone)]
struct Scan{cursor:usize,states:[State;GUNS.len()]}
impl Scan{
    fn new()->Self{Self{cursor:0,states:[State::Unknown;GUNS.len()]}}
    fn end(&self)->usize{(self.cursor+SCAN_BATCH).min(GUNS.len())}
}
// Explicit all-owned refill: one bounded phase per dispatcher turn.
// No native work is performed while holding the job mutex. The UI can
// request cancellation at any time, but cannot interrupt a running call.
const BULK_WINDOW:Duration=Duration::from_secs(20);
const BULK_STALL:Duration=Duration::from_secs(5);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum BulkPhase{Scan,Validate,Raise,Verify,Done}
#[derive(Clone)]
struct BulkJob{
    player:Player,scan:Scan,targets:Vec<Target>,phase:BulkPhase,cursor:usize,
    started:Instant,next:Instant,last_progress:Instant,amounts_at:Option<Instant>,
    cancel:bool,possible_writes:bool,
}
impl BulkJob{
    fn new(player:Player,now:Instant)->Self{
        Self{player,scan:Scan::new(),targets:Vec::new(),phase:BulkPhase::Scan,cursor:0,
            started:now,next:now+SCAN_INTERVAL,last_progress:now,amounts_at:None,
            cancel:false,possible_writes:false}
    }
    fn finish_scan(&mut self)->Result<(),&'static str>{
        if self.scan.cursor!=GUNS.len(){return Err("Ammo catalog scan incomplete.");}
        self.targets=targets_from_states(&self.scan.states);
        if self.targets.is_empty(){return Err("No owned catalog firearms with readable ammo capacity.");}
        self.phase=BulkPhase::Validate;
        self.cursor=0;
        Ok(())
    }
    fn batch_end(&self)->usize{
        (self.cursor+if self.phase==BulkPhase::Raise{1}else{SCAN_BATCH}).min(self.targets.len())
    }
    fn advance(&mut self,end:usize){
        self.cursor=end;
        if self.cursor==self.targets.len(){
            self.phase=match self.phase{
                BulkPhase::Validate=>BulkPhase::Raise,
                BulkPhase::Raise=>BulkPhase::Verify,
                BulkPhase::Verify=>BulkPhase::Done,
                other=>other,
            };
            self.cursor=0;
        }
    }
    fn timeout(&self,now:Instant)->Option<&'static str>{
        if now.saturating_duration_since(self.started)>=BULK_WINDOW{Some("deadline expired")}
        else if now.saturating_duration_since(self.last_progress)>=BULK_STALL{Some("script updates stalled")}
        else{None}
    }
    fn label(&self)->String{
        if self.cancel{return "Bulk ammo: cancelling".into();}
        match self.phase{
            BulkPhase::Scan=>format!("Bulk ammo: scan {}/{}",self.scan.cursor,GUNS.len()),
            BulkPhase::Validate=>format!("Bulk ammo: check {}/{}",self.cursor,self.targets.len()),
            BulkPhase::Raise=>format!("Bulk ammo: fill {}/{}",self.cursor,self.targets.len()),
            BulkPhase::Verify=>format!("Bulk ammo: verify {}/{}",self.cursor,self.targets.len()),
            BulkPhase::Done=>"Bulk ammo: confirmed".into(),
        }
    }
    fn step(&mut self,s:&Session<'_>)->Result<(),&'static str>{
        let p=self.player;
        alive(s,p)?;
        if self.phase==BulkPhase::Scan{
            let end=self.scan.end();
            scan_range(s,p,&mut self.scan,end)?;
            if self.scan.cursor==GUNS.len(){self.finish_scan()?;}
            return Ok(());
        }
        let end=self.batch_end();
        if self.phase==BulkPhase::Verify&&self.amounts_at.is_none(){
            self.amounts_at=Some(Instant::now());
        }
        for i in self.cursor..end{
            let t=self.targets[i];
            s.check_player(p)?;
            match self.phase{
                BulkPhase::Validate|BulkPhase::Verify=>{
                    if target(s,p,t.weapon)?!=Some(t){
                        return Err("Owned firearm or ammo capacity changed.");
                    }
                    let amount=current(s,p,t.ammo)?;
                    s.check_player(p)?;
                    if self.phase==BulkPhase::Verify{
                        if amount<t.max{return Err("Final ammo pool readback below requested capacity.");}
                        set_amount(&mut self.scan.states,t.ammo,amount);
                    }
                },
                BulkPhase::Raise=>{
                    // At most one pool per turn, with the original fully
                    // checked setter and immediate readback. A failure
                    // after this boundary may leave a write applied.
                    self.possible_writes=true;
                    if !raise_target(s,p,t,t.max,false)?{
                        return Err("Planned reserve increase skipped.");
                    }
                },
                _=>return Err("Invalid bulk ammo phase."),
            }
        }
        s.check_player(p)?;
        self.advance(end);
        Ok(())
    }
}
static BULK_JOB:Mutex<Option<BulkJob>>=Mutex::new(None);
fn bulk_busy()->bool{
    BULK_JOB.lock().unwrap_or_else(|e|e.into_inner()).is_some()
}
pub(crate) fn busy()->bool{equip_busy()||bulk_busy()}
pub(crate) fn bulk_status()->Option<String>{
    BULK_JOB.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map(BulkJob::label)
}
pub(crate) fn job_status()->Option<String>{
    bulk_status().or_else(equip_status)
}
pub(crate) fn bulk_cancellable()->bool{
    BULK_JOB.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|j|!j.cancel)
}
pub(crate) fn request_cancel_bulk()->&'static str{
    let mut slot=BULK_JOB.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(j)=slot.as_mut(){
        j.cancel=true;
        "Bulk ammo cancellation requested; completed changes remain."
    }else{"No bulk ammo operation pending."}
}
pub(crate) fn max_owned(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if busy(){return Err("Previous equipment operation is pending.");}
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    invalidate();
    *BULK_JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(BulkJob::new(p,Instant::now()));
    crate::experiments::note(format!("Bulk ammo: {} started explicit catalog scan",p.name()));
    Ok("Bulk ammo started; scanning owned catalog weapons.")
}
fn finish_bulk(j:BulkJob,result:Result<(),&'static str>)->String{
    let message=match result{
        Ok(())=>{
            // The final verification reads each distinct pool once. Use
            // the earliest sample times, not the end of the entire job.
            *VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(View{
                player:j.player,states:j.scan.states,at:j.started,
                amounts_at:j.amounts_at.unwrap_or(j.started),
            });
            format!("Bulk ammo: {} planned pools verified in final pass.",j.targets.len())
        },
        Err(e)=>{
            invalidate();
            format!("Bulk ammo stopped: {e}{}",if j.possible_writes{"; earlier changes may have applied."}else{"; no refill writes issued."})
        },
    };
    crate::experiments::note(format!("{} {} phase={:?} progress={}/{} elapsed_ms={}",
        j.player.name(),message,j.phase,j.cursor,j.targets.len(),j.started.elapsed().as_millis()));
    *BULK_JOB.lock().unwrap_or_else(|e|e.into_inner())=None;
    message
}
fn tick_bulk(s:&Session<'_>)->Option<String>{
    let mut job=BULK_JOB.lock().unwrap_or_else(|e|e.into_inner()).as_ref()?.clone();
    let now=Instant::now();
    if job.cancel{return Some(finish_bulk(job,Err("cancelled")));}
    if let Some(e)=job.timeout(now){return Some(finish_bulk(job,Err(e)));}
    if crate::native::player_snapshot()!=Some(job.player){
        return Some(finish_bulk(job,Err("player changed or unavailable")));
    }
    if now<job.next{return None;}
    if let Err(e)=job.step(s){return Some(finish_bulk(job,Err(e)));}
    let finished=Instant::now();
    if let Some(e)=job.timeout(finished){return Some(finish_bulk(job,Err(e)));}
    if job.phase==BulkPhase::Done{return Some(finish_bulk(job,Ok(())));}
    job.last_progress=finished;
    job.next=finished+SCAN_INTERVAL;
    // Merge any cancellation requested while the native work was running.
    let mut slot=BULK_JOB.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(current)=slot.as_ref(){job.cancel|=current.cancel;}
    *slot=Some(job);
    None
}
pub(crate) fn tick_job(s:&Session<'_>)->Option<String>{
    if bulk_busy(){tick_bulk(s)}else{tick_equip(s)}
}

struct AmmoBrowser{
    interest:Option<(Player,Instant)>,generation:u64,scan:Option<Scan>,next:Option<Instant>,
}
impl AmmoBrowser{
    const fn new()->Self{Self{interest:None,generation:0,scan:None,next:None}}
    fn current(&self,now:Instant)->Option<Player>{
        self.interest.filter(|(_,at)|now.saturating_duration_since(*at)<AMMO_LEASE).map(|(p,_)|p)
    }
    fn reset_scan(&mut self){self.generation=self.generation.wrapping_add(1);self.scan=None;}
    fn publish(&mut self,player:Option<Player>,now:Instant){
        if self.current(now)!=player||(player.is_none()&&self.interest.is_some()){self.reset_scan();}
        self.interest=player.map(|p|(p,now));
    }
    fn due(&mut self,now:Instant)->Option<(Player,u64,Option<Scan>)>{
        let player=self.current(now)?;
        if self.next.is_some_and(|at|now<at){return None;}
        self.next=Some(now+SCAN_INTERVAL);
        Some((player,self.generation,self.scan.take()))
    }
    fn matching(&self,p:Player,g:u64,now:Instant)->bool{
        self.generation==g&&self.current(now)==Some(p)
    }
}
static AMMO_BROWSER:Mutex<AmmoBrowser>=Mutex::new(AmmoBrowser::new());
pub(crate) fn ammo_interest(player:Option<Player>){
    AMMO_BROWSER.lock().unwrap_or_else(|e|e.into_inner()).publish(player,Instant::now());
}
fn set_amount(states:&mut [State],ammo:u32,amount:i32){
    for state in states{
        if let State::Reserve(n,_,key)=state{if *key==ammo{*n=amount;}}
    }
}
fn update_amount(p:Player,ammo:u32,amount:i32){
    if let Some(view)=VIEW.lock().unwrap_or_else(|e|e.into_inner()).as_mut().filter(|v|v.player==p){
        set_amount(&mut view.states,ammo,amount);
    }
}
fn readable_view(v:View,p:Option<Player>,now:Instant)->bool{
    Some(v.player)==p&&now.saturating_duration_since(v.at)<TOPOLOGY_TTL
        &&now.saturating_duration_since(v.amounts_at)<AMOUNT_TTL
}
fn alive(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    let health=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if (1..=1_000_000).contains(&health){Ok(())}else{Err("Player dead or health unavailable.")}
}
pub(crate) fn category_len(category:u8)->usize{GUNS.iter().filter(|w|w.category==category).count()}
pub(crate) fn catalog_index(category:u8,ordinal:usize)->Option<u8>{
    GUNS.iter().enumerate().filter(|(_,w)|w.category==category).nth(ordinal).map(|(i,_)|i as u8)
}
pub(crate) fn weapon_hash(index:u8)->Option<u32>{GUNS.get(usize::from(index)).map(|w|w.hash)}
pub(crate) fn invalidate(){
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    AMMO_BROWSER.lock().unwrap_or_else(|e|e.into_inner()).reset_scan();
}
pub(crate) fn weapon_name(index:u8)->&'static str{GUNS.get(usize::from(index)).map_or("Unknown",|w|w.name)}
fn read_state(s:&Session<'_>,p:Player,w:Firearm)->Result<State,&'static str>{
    s.check_player(p)?;
    Ok(if !s.flag(VALID,&[u64::from(w.hash)])?||!s.flag(GUN,&[u64::from(w.hash)])?{State::Unavailable}
    else if !owned(s,p,w.hash)?{State::NotOwned}
    else if let Some(t)=owned_target(s,p,w.hash)?{State::Reserve(0,t.max,t.ammo)}
    else{State::Owned})
}
fn read_amounts(s:&Session<'_>,p:Player,states:&mut [State;GUNS.len()])->Result<(),&'static str>{
    s.preflight(&[HEALTH_GET,AMMO_GET])?;
    alive(s,p)?;
    // Exactly one reserve read per actual shared ammo type.
    for pool in pool_samples(states){set_amount(states,pool.ammo,current(s,p,pool.ammo)?);}
    s.check_player(p)
}
fn scan_range(s:&Session<'_>,p:Player,scan:&mut Scan,end:usize)->Result<(),&'static str>{
    s.preflight(INSPECT_REQUIRED)?;
    alive(s,p)?;
    for (i,w) in GUNS.iter().enumerate().take(end).skip(scan.cursor){
        scan.states[i]=read_state(s,p,*w)?;
    }
    s.check_player(p)?;
    scan.cursor=end;
    Ok(())
}
pub(crate) fn inspect(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    invalidate();
    let mut scan=Scan::new();
    scan_range(s,p,&mut scan,GUNS.len())?;
    read_amounts(s,p,&mut scan.states)?;
    let now=Instant::now();
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(View{player:p,states:scan.states,at:now,amounts_at:now});
    Ok("Owned firearms and shared ammo pools sampled.")
}
pub(crate) fn tick_ammo(s:&Session<'_>,paused:bool){
    if paused{return;}
    let now=Instant::now();
    let job=AMMO_BROWSER.lock().unwrap_or_else(|e|e.into_inner()).due(now);
    let Some((p,generation,scan))=job else{return;};
    let old=(*VIEW.lock().unwrap_or_else(|e|e.into_inner())).filter(|v|v.player==p);
    // Finish the bounded topology batch first. A completed scan already
    // needs a fresh read of every distinct pool, so it supersedes the
    // periodic amount-only refresh of the old view in this same update.
    let mut next_view=None;
    let mut old_invalid=false;
    let needs_scan=scan.is_some()||old.is_none_or(|v|now.saturating_duration_since(v.at)>=TOPOLOGY_INTERVAL);
    let mut remaining=None;
    let mut failure=false;
    if needs_scan{
        let mut scan=scan.unwrap_or_else(Scan::new);
        let end=scan.end();
        if scan_range(s,p,&mut scan,end).is_err(){failure=true;}
        else if scan.cursor==GUNS.len(){
            if read_amounts(s,p,&mut scan.states).is_ok(){
                let at=Instant::now();
                next_view=Some(View{player:p,states:scan.states,at,amounts_at:at});
            }else{failure=true;}
        }else{remaining=Some(scan);}
    }
    // Keep an old topology's amounts fresh during intermediate batches,
    // but do not read them twice when the new topology is already ready.
    // If the old read fails, dropping that view triggers a new scan on
    // the next eligible update rather than doing unbounded work here.
    if next_view.is_none(){
        if let Some(mut view)=old.filter(|v|now.saturating_duration_since(v.amounts_at)>=AMOUNT_INTERVAL){
            if read_amounts(s,p,&mut view.states).is_ok(){
                view.amounts_at=Instant::now();
                next_view=Some(view);
            }else{old_invalid=true;}
        }
    }
    let now=Instant::now();
    let mut browser=AMMO_BROWSER.lock().unwrap_or_else(|e|e.into_inner());
    if !browser.matching(p,generation,now){return;}
    browser.scan=remaining;
    if failure{browser.scan=None;browser.next=Some(now+AMOUNT_INTERVAL);}
    if let Some(view)=next_view{
        *VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(view);
    }else if old_invalid{
        // A removed ammo type must not poison future scans: discard only
        // the failed view, retain the bounded partial topology job.
        *VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    }
}
// Group by the game's actual ammo-type hash, never by weapon class.
// The readable max for a shared pool is the highest capacity of its owned
// catalog members, as in the bulk refill path.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct AmmoPool {
    pub ammo:u32,pub amount:i32,pub max:i32,pub weapons:u8,
}
fn pool_samples(states:&[State])->Vec<AmmoPool>{
    let mut pools:Vec<AmmoPool>=Vec::new();
    for state in states{
        let State::Reserve(amount,max,ammo)=*state else{continue;};
        if let Some(pool)=pools.iter_mut().find(|p|p.ammo==ammo){
            pool.amount=amount; // latest read of the same pool
            pool.max=pool.max.max(max);
            pool.weapons=pool.weapons.saturating_add(1);
        }else{
            pools.push(AmmoPool{ammo,amount,max,weapons:1});
        }
    }
    pools.sort_by_key(|p|(ammo_name(p.ammo).unwrap_or("~"),p.ammo));
    pools
}
// Factual ammo-type keys documented in the Scarlett upstream trainer data.
// Unknown keys remain distinct and are displayed literally.
fn ammo_name(ammo:u32)->Option<&'static str>{
    Some(match ammo{
        0x743D4F54=>"Pistol",
        0x64356159=>"Revolver",
        0x6C7D23B8=>"SMG",
        0x90083D3B=>"Shotgun",
        0x0D05319F=>"Rifle",
        0x4C98087B=>"Sniper",
        0x6AA1343F=>"Machine gun",
        _=>return None,
    })
}
pub(crate) fn ammo_label(ammo:u32)->String{
    ammo_name(ammo).map_or_else(||format!("0x{ammo:08X}"),str::to_owned)
}
fn view_for(player:Option<Player>)->Option<View>{
    let now=Instant::now();
    (*VIEW.lock().unwrap_or_else(|e|e.into_inner())).filter(|v|readable_view(*v,player,now))
}
pub(crate) fn ammo_sample_ready(player:Option<Player>)->bool{view_for(player).is_some()}
pub(crate) fn sampled_pools(player:Option<Player>)->Vec<AmmoPool>{
    view_for(player).map_or_else(Vec::new,|v|pool_samples(&v.states))
}
pub(crate) fn adjust_reserve(value:i32,max:i32,direction:i32)->i32{
    (i64::from(value)+50*i64::from(direction.signum())).clamp(0,i64::from(max.max(0))) as i32
}
// Resolve the same highest-capacity representative used by the sampled
// pool, not a weapon category or an arbitrary live replacement. The
// sample supplies only a candidate, never authority for a native write.
fn sampled_target(states:&[State],ammo:u32,minimum:i32,expected_max:i32)->Result<Target,&'static str>{
    let t=targets_from_states(states).into_iter().find(|t|t.ammo==ammo)
        .ok_or("Ammo pool not in sample; refresh ammo types.")?;
    if t.max!=expected_max||!(1..=t.max).contains(&minimum){
        return Err("Reserve draft invalid or changed; refresh ammo types.");
    }
    Ok(t)
}
pub(crate) fn raise_pool(s:&Session<'_>,p:Player,ammo:u32,minimum:i32,expected_max:i32)->Result<&'static str,&'static str>{
    s.preflight(REQUIRED)?;
    alive(s,p)?;
    let view=view_for(Some(p)).ok_or("Ammo pool sample expired; refresh ammo types.")?;
    let t=sampled_target(&view.states,ammo,minimum,expected_max)?;
    // The shared write path freshly verifies validity, ownership, gun
    // classification, exact ammo hash and exact capacity of this firearm,
    // then reads the actual reserve before any raise. No full catalog
    // scan or reliance on a cached current amount. A newly acquired
    // higher-capacity firearm does not authorize raising beyond this
    // sampled, freshly revalidated bound.
    let result=raise_target(s,p,t,minimum,false)
        .and_then(|_|s.check_player(p));
    if let Err(e)=result{
        // A changed representative or uncertain readback must not leave
        // a stale actionable draft. The leased browser scans again.
        invalidate();
        return Err(e);
    }
    Ok("Shared ammo pool verified at or above requested amount.")
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn equip_uses_reviewed_cells(){
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        assert_eq!(equip_args(p,0x63701876),[12,34,0x63701876,1,0,0,0,4]);
    }
    #[test] fn equip_receipt_requires_spaced_consecutive_matches_before_deadline(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let w=GUNS[0].hash;
        let mut j=EquipReceipt::new(p,0,w,now);
        assert_eq!(j.observe(Some(w),now),EquipPoll::Waiting);
        assert_eq!(j.matches,0);
        let first=now+EQUIP_POLL;
        assert_eq!(j.observe(Some(w),first),EquipPoll::Waiting);
        assert_eq!(j.matches,1);
        assert_eq!(j.observe(Some(w),first),EquipPoll::Waiting);
        assert_eq!(j.matches,1);
        let second=first+EQUIP_POLL;
        assert_eq!(j.observe(None,second),EquipPoll::Waiting);
        assert_eq!(j.matches,0);
        assert_eq!(j.observe(Some(w),second+EQUIP_POLL),EquipPoll::Waiting);
        assert_eq!(j.observe(Some(w),second+EQUIP_POLL+EQUIP_POLL),EquipPoll::Confirmed);
        let mut late=EquipReceipt::new(p,0,w,now);
        assert_eq!(late.observe(Some(w),now+EQUIP_WINDOW),EquipPoll::Expired);
        assert_eq!(late.matches,0);
    }
    #[test] fn automatic_ammo_receipt_needs_exact_live_pool_and_confirmed_amount(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let other=Player{character:2,..p};
        let t=Target{ammo:5,max:100,weapon:10};
        let r=PendingAmmo::new(p,t,now);
        assert!(r.matches(p,Some(t)));
        assert!(!r.matches(other,Some(t)));
        assert!(!r.matches(p,None));
        assert!(!r.matches(p,Some(Target{max:200,..t})));
        assert!(!r.matches(p,Some(Target{ammo:7,..t})));
        assert!(!r.matches(p,Some(Target{weapon:11,..t})));
        assert_eq!(r.verify(50,now),Ok(false));
        assert_eq!(r.verify(99,now+Duration::from_millis(2999)),Ok(false));
        assert_eq!(r.verify(100,now+Duration::from_millis(1500)),Ok(true));
        assert_eq!(r.verify(101,now+AMMO_VERIFY_WINDOW),Ok(true));
        assert!(r.verify(99,now+AMMO_VERIFY_WINDOW).is_err());
        assert!(AmmoAttempt{pending:Some(r)}.verification_pending());
        assert!(!AmmoAttempt::default().verification_pending());
        assert!(require_confirmed(RaiseOutcome::Pending{target:t,issued:now,amount:50}).is_err());
        assert_eq!(require_confirmed(RaiseOutcome::Confirmed),Ok(true));
        assert_eq!(require_confirmed(RaiseOutcome::Skipped),Ok(false));
    }
    #[test] fn ammo_amount_changes_preserve_topology_and_update_shared_pool(){
        let mut states=[State::Reserve(1,50,5),State::Reserve(2,100,5),State::Reserve(3,10,7)];
        set_amount(&mut states,5,80);
        let pools=pool_samples(&states);
        assert!(pools.contains(&AmmoPool{ammo:5,amount:80,max:100,weapons:2}));
        assert!(pools.contains(&AmmoPool{ammo:7,amount:3,max:10,weapons:1}));
    }
    #[test] fn ammo_scan_is_bounded_and_abandons_old_lease(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let other=Player{character:2,..p};
        let mut b=AmmoBrowser::new();
        b.publish(Some(p),now);
        let (_,g,scan)=b.due(now).unwrap();
        assert!(scan.is_none());
        let mut scan=Scan::new();
        assert_eq!(scan.end(),4);
        scan.cursor=GUNS.len()-1;
        assert_eq!(scan.end(),GUNS.len());
        b.publish(Some(other),now+Duration::from_millis(20));
        assert!(!b.matching(p,g,now+Duration::from_millis(20)));
        assert!(b.due(now+Duration::from_millis(20)).is_none());
        assert_eq!(b.due(now+SCAN_INTERVAL).unwrap().0,other);
        assert!(b.due(now+Duration::from_secs(2)).is_none());
    }
    #[test] fn pools_group_by_actual_hash_not_weapon_category(){
        let pools=pool_samples(&[
            State::Reserve(12,50,0x743D4F54),
            State::Reserve(13,100,0x743D4F54),
            State::Reserve(9,40,0x64356159),
            State::NotOwned,
            State::Reserve(4,10,0x11223344),
            State::Reserve(2,20,0x55667788),
        ]);
        assert_eq!(pools.len(),4);
        assert_eq!(pools.iter().find(|p|p.ammo==0x743D4F54).copied(),
            Some(AmmoPool{ammo:0x743D4F54,amount:13,max:100,weapons:2}));
        assert_eq!(ammo_label(0x743D4F54),"Pistol");
        assert_eq!(ammo_label(0x64356159),"Revolver");
        assert_eq!(ammo_label(0x11223344),"0x11223344");
        assert!(pool_samples(&[State::Unknown,State::Owned,State::NotOwned]).is_empty());
    }
    #[test] fn reserve_editor_stays_within_reported_capacity(){
        assert_eq!(adjust_reserve(0,120,1),50);
        assert_eq!(adjust_reserve(100,120,1),120);
        assert_eq!(adjust_reserve(10,120,-1),0);
        assert_eq!(adjust_reserve(i32::MAX,120,1),120);
        assert_eq!(adjust_reserve(10,0,1),0);
    }
    #[test] fn bulk_scan_reuses_highest_capacity_representatives(){
        let states=[State::Reserve(10,50,5),State::NotOwned,State::Reserve(10,100,5),State::Reserve(1,20,7)];
        assert_eq!(targets_from_states(&states),vec![
            Target{ammo:5,max:100,weapon:GUNS[2].hash},
            Target{ammo:7,max:20,weapon:GUNS[3].hash},
        ]);
    }
    #[test] fn bulk_ammo_requires_complete_scan_and_validation_before_single_pool_writes(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let mut j=BulkJob::new(p,now);
        assert_eq!(j.phase,BulkPhase::Scan);
        assert_eq!(j.next,now+SCAN_INTERVAL);
        assert!(!j.possible_writes);
        assert!(j.finish_scan().is_err());
        j.scan.cursor=GUNS.len();
        assert!(j.finish_scan().is_err());
        for i in 0..5{j.scan.states[i]=State::Reserve(0,100,10+i as u32);}
        j.scan.states[5]=State::Reserve(0,150,10);
        j.finish_scan().unwrap();
        assert_eq!(j.targets.len(),5);
        assert_eq!(j.targets[0],Target{ammo:10,max:150,weapon:GUNS[5].hash});
        assert_eq!(j.phase,BulkPhase::Validate);
        assert_eq!(j.batch_end(),4);
        j.advance(4);
        assert_eq!(j.phase,BulkPhase::Validate);
        assert_eq!(j.batch_end(),5);
        j.advance(5);
        assert_eq!((j.phase,j.cursor),(BulkPhase::Raise,0));
        for i in 1..=5{
            assert_eq!(j.batch_end(),i);
            j.advance(i);
        }
        assert_eq!((j.phase,j.cursor),(BulkPhase::Verify,0));
        j.advance(4);
        assert_eq!(j.phase,BulkPhase::Verify);
        j.advance(5);
        assert_eq!(j.phase,BulkPhase::Done);
    }
    #[test] fn bulk_job_has_bounded_deadline_and_stall_guard(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let mut j=BulkJob::new(p,now);
        assert_eq!(j.timeout(now),None);
        assert_eq!(j.timeout(now+BULK_STALL),Some("script updates stalled"));
        j.last_progress=now+BULK_WINDOW-Duration::from_secs(1);
        assert_eq!(j.timeout(j.last_progress),None);
        assert_eq!(j.timeout(now+BULK_WINDOW),Some("deadline expired"));
        j.cancel=true;
        assert_eq!(j.label(),"Bulk ammo: cancelling");
    }
    #[test] fn selected_pool_uses_sampled_highest_capacity_representative(){
        let states=[
            State::Reserve(10,50,5),
            State::Reserve(10,100,5),
            State::Reserve(10,100,5),
            State::Reserve(1,200,7),
            State::Owned,
            State::Unknown,
        ];
        // Match the exact same tie-breaking rule as bulk merging.
        let expected=Target{ammo:5,max:100,weapon:GUNS[1].hash};
        assert_eq!(sampled_target(&states,5,50,100),Ok(expected));
        assert_eq!(sampled_target(&states,5,100,100),Ok(expected));
        assert_eq!(sampled_target(&states,7,100,200),Ok(Target{ammo:7,max:200,weapon:GUNS[3].hash}));
        assert!(sampled_target(&states,5,101,100).is_err());
        assert!(sampled_target(&states,5,0,100).is_err());
        assert!(sampled_target(&states,5,50,50).is_err());
        assert!(sampled_target(&states,5,50,200).is_err());
        assert!(sampled_target(&states,8,50,100).is_err());
    }
    #[test] fn selected_pool_candidate_requires_fresh_player_bound_view(){
        let now=Instant::now();
        let p=Player{ped:crate::native::Guid([12,34]),index:0,character:1};
        let other=Player{character:2,..p};
        let mut states=[State::Unknown;GUNS.len()];
        states[0]=State::Reserve(10,100,5);
        let view=View{player:p,states,at:now,amounts_at:now};
        assert!(readable_view(view,Some(p),now));
        assert!(!readable_view(view,Some(other),now));
        assert!(!readable_view(view,None,now));
        assert!(!readable_view(view,Some(p),now+AMOUNT_TTL));
        let refreshed=View{amounts_at:now+TOPOLOGY_TTL,..view};
        assert!(!readable_view(refreshed,Some(p),now+TOPOLOGY_TTL));
        // A changed sample maximum cannot silently accept the old draft.
        states[0]=State::Reserve(10,80,5);
        assert!(sampled_target(&states,5,50,100).is_err());
    }
    #[test] fn shared_ammo_uses_highest_reported_capacity(){
        let mut v=Vec::new();
        merge(&mut v,Target{ammo:1,max:50,weapon:10});
        merge(&mut v,Target{ammo:1,max:100,weapon:11});
        merge(&mut v,Target{ammo:1,max:20,weapon:12});
        merge(&mut v,Target{ammo:2,max:30,weapon:13});
        assert_eq!(v,vec![Target{ammo:1,max:100,weapon:11},Target{ammo:2,max:30,weapon:13}]);
    }
    #[test] fn catalog_contains_unique_nonzero_keys(){
        assert!(GUNS.iter().all(|w|w.hash!=0));
        for (i,w) in GUNS.iter().enumerate(){assert!(!GUNS[..i].iter().any(|old|old.hash==w.hash));}
        assert_eq!((0..8).map(category_len).sum::<usize>(),GUNS.len());
        for c in 0..8{assert!(catalog_index(c,category_len(c)).is_none());}
    }
}
