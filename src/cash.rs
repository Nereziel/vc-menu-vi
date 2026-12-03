//! Scarlett 1.0.2.1 reward transactions, ported from the previously tested
//! Menyoo transaction path and oakboat/gta6master (both MIT).
//! This is an isolated known-build internal-function exception to native-first.
//! Never write the balance directly or retry a reward whose outcome is unknown.
use crate::native::{InternalCode,Player,Session,read};
use std::{ffi::c_void,sync::{Mutex,OnceLock,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const INVENTORY_GET:u32=0x02ED_E700;
const BALANCE_GET:u32=0x00B1_EF00;
const REWARD_SUBMIT:u32=0x01BD_FAB0;
const REQUEST_VTABLE:u32=0x0670_ED20;
const INVALID_TRANSACTION:u32=0x0AB3_CD80;
const BATCH:i64=100_000;
const MAX_BALANCE:i64=2_000_000_000;
const MAX_GRANT:i64=1_000_000;
pub(crate) const MIN_GRANT:u32=100;
pub(crate) const GRANT_STEPS:[u32;4]=[100,1_000,10_000,100_000];
pub(crate) fn valid_amount(amount:u32)->bool{
    (MIN_GRANT..=MAX_GRANT as u32).contains(&amount) && amount%MIN_GRANT==0
}
pub(crate) fn adjust_amount(amount:u32,step:u32,direction:i32)->u32{
    (i64::from(amount)+i64::from(step)*i64::from(direction.signum())).clamp(i64::from(MIN_GRANT),MAX_GRANT) as u32
}
pub(crate) fn amount_label(amount:u32)->String{
    let digits=amount.to_string();
    let mut out=String::from("$");
    for (i,c) in digits.chars().enumerate(){if i>0&&(digits.len()-i)%3==0{out.push(',');}out.push(c);}
    out
}

#[repr(C)]
struct CashReward { hash:u32,amount:f32,flags:u32 }
#[repr(C)]
struct RewardRequest {
    vtable:u64,context:u64,kind:u32,flags:u32,reason:u32,reserved:u32,
    capacity:u32,count:u32,rewards:*const CashReward,
    extra_capacity:u32,extra_count:u32,extra:*const c_void,
}
const _:()={
    assert!(std::mem::size_of::<CashReward>()==12);
    assert!(std::mem::size_of::<RewardRequest>()==0x40);
    assert!(std::mem::offset_of!(RewardRequest,rewards)==0x28);
    assert!(std::mem::offset_of!(RewardRequest,extra)==0x38);
};

struct Workers {
    inventory:InternalCode,balance:InternalCode,submit:InternalCode,
    vtable:usize,first:usize,sentinel:usize,
}
static WORKERS:OnceLock<Result<Workers,&'static str>>=OnceLock::new();
pub(crate) fn prepare(s:&Session<'_>) {
    let _=WORKERS.set((||{
        let inventory=s.internal_entry(INVENTORY_GET,true)?;
        let balance=s.internal_entry(BALANCE_GET,true)?;
        let submit=s.internal_entry(REWARD_SUBMIT,false)?;
        let vtable=s.image_data(REQUEST_VTABLE,8).ok_or("Cash request vtable unavailable.")?;
        let first=read::<usize>(vtable).filter(|v|s.image_executable(*v))
            .ok_or("Cash request vtable target invalid.")?;
        let sentinel=s.image_data(INVALID_TRANSACTION,4).ok_or("Cash transaction sentinel unavailable.")?;
        read::<u32>(sentinel).ok_or("Cash transaction sentinel unreadable.")?;
        Ok(Workers{inventory,balance,submit,vtable,first,sentinel})
    })());
}
fn workers()->Result<&'static Workers,&'static str> {
    match WORKERS.get() {
        Some(Ok(w))=>Ok(w),Some(Err(e))=>Err(*e),None=>Err("Cash workers not validated."),
    }
}
pub(crate) fn available()->bool { workers().is_ok() }
pub(crate) fn unavailable_reason()->&'static str { workers().err().unwrap_or("Cash transaction available.") }

impl Workers {
    fn check(&self,s:&Session<'_>)->Result<(),&'static str>{
        if !s.internal_current(self.inventory) || !s.internal_current(self.balance)
            || !s.internal_current(self.submit)
            || s.image_data(REQUEST_VTABLE,8)!=Some(self.vtable)
            || read::<usize>(self.vtable)!=Some(self.first)
            || !s.image_executable(self.first)
            || s.image_data(INVALID_TRANSACTION,4)!=Some(self.sentinel)
        { return Err("Cash worker/vtable changed; restart game."); }
        Ok(())
    }
    fn inventory(&self,s:&Session<'_>)->Result<usize,&'static str>{
        if !s.internal_current(self.inventory) { return Err("Cash inventory getter changed."); }
        let get:extern "system" fn()->usize=unsafe{std::mem::transmute(self.inventory.address)};
        let owner=get();
        if owner<0x10000 || read::<u64>(owner).is_none() {
            Err("Player inventory unavailable.")
        } else { Ok(owner) }
    }
    fn balance(&self,s:&Session<'_>,owner:usize)->Result<i64,&'static str>{
        if !s.internal_current(self.balance) || read::<u64>(owner).is_none() {
            return Err("Cash balance getter or inventory unavailable.");
        }
        let get:extern "system" fn(usize,u32,u32)->i64=unsafe{std::mem::transmute(self.balance.address)};
        let amount=get(owner,0x7C40_7083,0x96F2_DE61);
        if (0..=MAX_BALANCE).contains(&amount) { Ok(amount) }
        else { Err("Cash balance outside supported range.") }
    }
}
#[derive(Clone,Copy)]
struct BalanceSample{player:Player,amount:i64,at:Instant}
static BALANCE_VIEW:Mutex<Option<BalanceSample>>=Mutex::new(None);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum ReceiptState{Pending,Confirmed,Unconfirmed}
#[derive(Clone,Copy)]
struct Receipt{player:Player,expected:i64,transaction:Option<u32>,state:ReceiptState}
static RECEIPT:Mutex<Option<Receipt>>=Mutex::new(None);

pub(crate) fn publish_balance(p:Player,amount:Option<i64>){
    let mut view=BALANCE_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(amount)=amount{*view=Some(BalanceSample{player:p,amount,at:Instant::now()});}
    else if view.as_ref().is_some_and(|v|v.player==p){*view=None;}
}
fn view(p:Player,observed:i64,expected:i64,transaction:Option<u32>){
    publish_balance(p,Some(observed));
    *RECEIPT.lock().unwrap_or_else(|e|e.into_inner())=Some(Receipt{
        player:p,expected,transaction,state:ReceiptState::Pending,
    });
}
fn finish_receipt(state:ReceiptState){
    if let Some(r)=RECEIPT.lock().unwrap_or_else(|e|e.into_inner()).as_mut().filter(|r|r.state==ReceiptState::Pending){
        r.state=state;
    }
}
pub(crate) fn balance_label(player:Option<Player>)->String {
    if !available(){return "Balance: workers unavailable".into();}
    let v=(*BALANCE_VIEW.lock().unwrap_or_else(|e|e.into_inner())).filter(|v|Some(v.player)==player);
    match v{
        Some(v) if v.at.elapsed()<Duration::from_secs(10)=>format!("Balance: {}",amount_label(v.amount as u32)),
        Some(v)=>format!("Last read: {} (stale)",amount_label(v.amount as u32)),
        None=>"Balance: waiting for sample".into(),
    }
}
fn receipt_status(receipt:Option<ReceiptState>,pending:bool,cooldown:bool)->&'static str{
    if pending{"Pending"}
    else if cooldown{"Unconfirmed / cooldown"}
    else{match receipt{
        Some(ReceiptState::Confirmed)=>"Last confirmed",
        Some(ReceiptState::Pending|ReceiptState::Unconfirmed)=>"Last unconfirmed",
        None=>"Idle",
    }}
}
pub(crate) fn transaction_label(player:Option<Player>)->String {
    if !available(){return "Transaction: workers unavailable".into();}
    let r=(*RECEIPT.lock().unwrap_or_else(|e|e.into_inner())).filter(|r|Some(r.player)==player);
    let status=receipt_status(r.map(|r|r.state),busy(),cooling_down());
    match r{
        Some(r)=>format!("{} | ID {} | target {}",status,
            r.transaction.map_or("?".into(),|id|format!("{id:08X}")),amount_label(r.expected as u32)),
        None=>format!("Transaction: {status}"),
    }
}

struct Job {
    player:Player,inventory:usize,remaining:i64,expected:i64,transaction:Option<u32>,
    submitted:Instant,last_poll:Instant,attempted:bool,
}
static ACTIVE:AtomicBool=AtomicBool::new(false);
static JOB:Mutex<Option<Job>>=Mutex::new(None);
static COOLDOWN:Mutex<Option<Instant>>=Mutex::new(None);
pub(crate) fn busy()->bool { ACTIVE.load(Ordering::Acquire) }
fn cooling_down()->bool {
    COOLDOWN.lock().unwrap_or_else(|e|e.into_inner()).is_some_and(|t|Instant::now()<t)
}
pub(crate) fn can_grant()->bool { available() && !busy() && !cooling_down() }
fn finish(uncertain:bool) {
    if uncertain {
        *COOLDOWN.lock().unwrap_or_else(|e|e.into_inner())=Some(Instant::now()+Duration::from_secs(10));
    }
    ACTIVE.store(false,Ordering::Release);
}
fn batch(balance:i64,remaining:i64)->Option<(i64,i64)> {
    if !(0..=MAX_BALANCE).contains(&balance) || !(1..=MAX_GRANT).contains(&remaining)
        || balance.checked_add(remaining)?>MAX_BALANCE { return None; }
    let amount=remaining.min(BATCH);
    Some((amount,balance.checked_add(amount)?))
}
fn same_owner(s:&Session<'_>,w:&Workers,p:Player,owner:usize)->Result<(),&'static str>{
    s.check_player(p)?;
    if w.inventory(s)?==owner { Ok(()) } else { Err("Player inventory changed.") }
}
pub(crate) fn balance_values(s:&Session<'_>,p:Player)->Result<i64,&'static str>{
    if busy(){return Err("Cash transaction pending.");}
    let w=workers()?;
    // Keep the existing known-build worker/fingerprint checks even on reads.
    w.check(s)?;
    s.check_player(p)?;
    let owner=w.inventory(s)?;
    let balance=w.balance(s,owner)?;
    same_owner(s,w,p,owner)?;
    Ok(balance)
}
pub(crate) fn refresh(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if busy(){return Err("Cash transaction pending.");}
    let result=balance_values(s,p);
    publish_balance(p,result.ok());
    result.map(|_|"Cash balance read.")
}
fn submit_batch(s:&Session<'_>,w:&Workers,j:&mut Job)->Result<(),&'static str>{
    w.check(s)?;
    same_owner(s,w,j.player,j.inventory)?;
    let before=w.balance(s,j.inventory)?;
    let (amount,expected)=batch(before,j.remaining).ok_or("Cash reward exceeds supported balance/amount.")?;
    let invalid=read::<u32>(w.sentinel).ok_or("Cash transaction sentinel unreadable.")?;
    let reward=CashReward{hash:0x64C3_5A35,amount:amount as f32,flags:0};
    let request=RewardRequest {
        vtable:w.vtable as u64,context:0,kind:0xBC94_03C8,flags:0,reason:0xE945_8527,
        reserved:0,capacity:1,count:1,rewards:&reward,
        extra_capacity:0,extra_count:0,extra:std::ptr::null(),
    };
    let submit:extern "system" fn(usize,*mut u32,*const RewardRequest,u8)=
        unsafe{std::mem::transmute(w.submit.address)};
    same_owner(s,w,j.player,j.inventory)?;
    if !s.internal_current(w.submit) { return Err("Cash submit worker changed."); }
    let mut transaction=invalid;
    // The pinned worker deep-copies reward storage into its own request.
    // Once attempted, even an invalid ID is treated as an uncertain result.
    j.attempted=true;
    j.expected=expected;
    j.transaction=None;
    view(j.player,before,expected,None);
    submit(j.inventory,&mut transaction,&request,2);
    if transaction==invalid { return Err("Cash reward returned invalid transaction ID; not retried."); }
    j.transaction=Some(transaction);
    j.remaining-=amount;
    j.submitted=Instant::now();
    j.last_poll=j.submitted;
    view(j.player,before,expected,j.transaction);
    Ok(())
}
pub(crate) fn grant(s:&Session<'_>,p:Player,amount:u32)->Result<&'static str,&'static str>{
    if !valid_amount(amount) { return Err("Cash must be $100-$1,000,000 in multiples of $100."); }
    if !can_grant() { return Err(if !available(){unavailable_reason()}else{"Cash transaction pending or cooling down."}); }
    let w=workers()?;
    w.check(s)?;
    s.check_player(p)?;
    let inventory=w.inventory(s)?;
    let now=Instant::now();
    let mut j=Job{player:p,inventory,remaining:i64::from(amount),expected:0,
        transaction:None,submitted:now,last_poll:now,attempted:false};
    ACTIVE.store(true,Ordering::Release);
    match submit_batch(s,w,&mut j) {
        Ok(())=>{
            *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(j);
            Ok("Cash reward submitted; awaiting balance.")
        },
        Err(e)=>{if j.attempted{finish_receipt(ReceiptState::Unconfirmed);}finish(j.attempted);Err(e)},
    }
}
fn step(s:&Session<'_>,j:&mut Job)->Result<Option<&'static str>,&'static str>{
    if j.last_poll.elapsed()<Duration::from_millis(100) { return Ok(None); }
    j.last_poll=Instant::now();
    let w=workers()?;
    same_owner(s,w,j.player,j.inventory)?;
    let actual=w.balance(s,j.inventory)?;
    same_owner(s,w,j.player,j.inventory)?;
    view(j.player,actual,j.expected,j.transaction);
    if actual==j.expected {
        if j.remaining==0 { return Ok(Some("Cash reward confirmed by balance readback.")); }
        submit_batch(s,w,j)?;
    } else if j.submitted.elapsed()>=Duration::from_secs(10) {
        return Err("Cash balance unconfirmed; stopped without retrying.");
    }
    Ok(None)
}
pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !busy() { return None; }
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let outcome=match slot.as_mut(){Some(j)=>step(s,j),None=>Err("Missing cash job.")};
    match outcome {
        Ok(None)=>None,
        Ok(Some(msg))=>{*slot=None;finish_receipt(ReceiptState::Confirmed);finish(false);Some(msg.to_owned())},
        Err(e)=>{*slot=None;finish_receipt(ReceiptState::Unconfirmed);finish(true);Some(format!("Cash: {e} Previous reward may still settle."))},
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn transaction_receipt_remains_unconfirmed_after_cooldown(){
        assert_eq!(receipt_status(None,false,false),"Idle");
        assert_eq!(receipt_status(Some(ReceiptState::Pending),true,false),"Pending");
        assert_eq!(receipt_status(Some(ReceiptState::Unconfirmed),false,true),"Unconfirmed / cooldown");
        assert_eq!(receipt_status(Some(ReceiptState::Unconfirmed),false,false),"Last unconfirmed");
        assert_eq!(receipt_status(Some(ReceiptState::Confirmed),false,false),"Last confirmed");
    }
    #[test] fn amounts_and_limits(){
        for amount in [100,1000,1500,12_300,1_000_000]{assert!(valid_amount(amount));}
        for amount in [0,99,101,1_000_100,u32::MAX]{assert!(!valid_amount(amount));}
        assert_eq!(adjust_amount(100,1000,-1),100);
        assert_eq!(adjust_amount(999_900,100_000,1),1_000_000);
        assert_eq!(adjust_amount(1000,100,1),1100);
        assert_eq!(amount_label(1_000_000),"$1,000,000");
        assert_eq!(amount_label(100),"$100");
        assert_eq!(batch(0,100),Some((100,100)));
        assert_eq!(batch(200,1000),Some((1000,1200)));
        assert_eq!(batch(200,1_000_000),Some((100_000,100_200)));
        assert_eq!(batch(MAX_BALANCE-100,100),Some((100,MAX_BALANCE)));
        assert_eq!(batch(MAX_BALANCE-1,100),None);
        assert_eq!(batch(-1,100),None);
        assert_eq!(batch(0,0),None);
        assert_eq!(batch(0,MAX_GRANT+1),None);
    }
}
