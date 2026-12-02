//! Opt-in offline native research. Never install an observer automatically.
//! NativeDB evidence: three 32-bit values in three 64-bit cells, zero returns;
//! the meaning of argument 0 and 2, and the actual side effects, are unknown.
use crate::{native::{self,Context,Player,Session,read},stats};
use minhook::MinHook;
use std::{collections::VecDeque,ffi::c_void,io::Write,path::PathBuf,
    sync::{Mutex,atomic::{AtomicBool,AtomicU64,AtomicUsize,Ordering}},
    time::{Duration,Instant,SystemTime,UNIX_EPOCH}};

pub(crate) const FITNESS_NATIVE:u64=0xEBAF6C9480F85AE3;
const EXPECTED_RVA:u32=0x04463B50;
pub(crate) const TRACE_REQUIRED:&[u64]=&[FITNESS_NATIVE];
const ATTRS:[u32;3]=[0xBA36579A,0x151FA137,0xE391E9E5];
const TRACE_LIMIT:usize=64;
const LOG_LIMIT:usize=128;
const MAX_AGE:Duration=Duration::from_secs(30);

#[derive(Clone,Copy)]
struct Hook { address:usize, patched:[u8;16] }
static HOOK:Mutex<Option<Result<Hook,&'static str>>>=Mutex::new(None);
static ORIGINAL:AtomicUsize=AtomicUsize::new(0);
static CAPTURING:AtomicBool=AtomicBool::new(false);
static EPOCH:AtomicU64=AtomicU64::new(0);
static NEXT:AtomicU64=AtomicU64::new(1);

#[derive(Clone,Copy,Debug)]
struct Observation {
    id:u64, args:[u64;3], player:Option<Player>, in_update:bool, at:Instant,
}
struct Trace {
    ring:[Option<Observation>;TRACE_LIMIT], next:usize, count:u64, epoch:u64,
}
impl Trace {
    const fn new()->Self {Self{ring:[None;TRACE_LIMIT],next:0,count:0,epoch:0}}
    fn push(&mut self,obs:Observation) {
        self.ring[self.next]=Some(obs);
        self.next=(self.next+1)%TRACE_LIMIT;
        self.count=self.count.saturating_add(1);
    }
    fn latest(&self)->Option<Observation> {
        self.ring[(self.next+TRACE_LIMIT-1)%TRACE_LIMIT]
    }
    fn find(&self,id:u64)->Option<Observation>{
        self.ring.iter().flatten().copied().find(|o|o.id==id)
    }
}
static TRACE:Mutex<Trace>=Mutex::new(Trace::new());
static LOG:Mutex<VecDeque<String>>=Mutex::new(VecDeque::new());

fn attr(hash:u32)->&'static str {
    match hash {0xBA36579A=>"Strength",0x151FA137=>"Cardio",0xE391E9E5=>"Focus",
        0x9C0E774C=>"Weight",_=>"Unknown"}
}
fn stamp()->u128 {SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()}
pub(crate) fn note(msg:impl AsRef<str>) {
    let mut log=LOG.lock().unwrap_or_else(|e|e.into_inner());
    if log.len()>=LOG_LIMIT {log.pop_front();}
    log.push_back(format!("{} {}",stamp(),msg.as_ref()));
}

pub(crate) fn capturing()->bool {CAPTURING.load(Ordering::Acquire)}
pub(crate) fn stop() {
    CAPTURING.store(false,Ordering::Release);
    EPOCH.fetch_add(1,Ordering::AcqRel);
    note("Fitness observer stopped; original handler remains pass-through.");
}
fn check_hook(s:&Session<'_>,h:Hook)->bool {
    s.image_executable(h.address) && read::<[u8;16]>(h.address)==Some(h.patched)
        && ORIGINAL.load(Ordering::Acquire)!=0
}
pub(crate) fn start(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    if busy() {return Err("Replay readback pending.");}
    s.check_player(p)?;
    let mut state=HOOK.lock().unwrap_or_else(|e|e.into_inner());
    if state.is_none() {
        let address=s.observer_target(FITNESS_NATIVE,EXPECTED_RVA)?;
        let target=address as *mut c_void;
        let original=match unsafe {MinHook::create_hook(target,observe as *const () as *mut c_void)} {
            Ok(ptr) if !ptr.is_null()=>ptr,
            Ok(_)=>{let _=unsafe{MinHook::remove_hook(target)};
                *state=Some(Err("Observer has no original trampoline; restart."));
                return Err("Observer has no original trampoline; restart.");},
            Err(_)=>{*state=Some(Err("Observer creation failed; restart."));
                return Err("Observer creation failed; restart.");},
        };
        ORIGINAL.store(original as usize,Ordering::Release);
        // Keep the original callable even if enabling fails ambiguously.
        // The proxy is pinned for process lifetime; never free live trampolines.
        if unsafe{MinHook::enable_hook(target)}.is_err(){
            *state=Some(Err("Observer enable failed; restart."));
            return Err("Observer enable failed; restart.");
        }
        let Some(patched)=read::<[u8;16]>(address) else {
            *state=Some(Err("Observer patch unreadable; restart."));
            return Err("Observer patch unreadable; restart.");
        };
        *state=Some(Ok(Hook{address,patched}));
    }
    let h=match *state{Some(Ok(h))=>h,Some(Err(e))=>return Err(e),None=>unreachable!()};
    if !check_hook(s,h){return Err("Observer entry changed; restart.");}
    if capturing(){return Ok("Fitness observer already active.");}
    let epoch=EPOCH.fetch_add(1,Ordering::AcqRel).wrapping_add(1);
    {
        let mut t=TRACE.lock().unwrap_or_else(|e|e.into_inner());
        *t=Trace::new();
        t.epoch=epoch;
    }
    CAPTURING.store(true,Ordering::Release);
    note(format!("Observer started for {}. Native {:016X}; three input cells, no return.",p.name(),FITNESS_NATIVE));
    Ok("Observer active. Do a normal workout, then stop capture.")
}

extern "system" fn observe(ctx:*mut Context) {
    let addr=ORIGINAL.load(Ordering::Acquire);
    if addr==0{return;} // not reachable for an enabled hook
    let original:extern "system" fn(*mut Context)=unsafe{std::mem::transmute(addr)};
    let epoch=EPOCH.load(Ordering::Acquire);
    let sample=if capturing() {
        // Read only the established 24-byte context and three integer cells.
        // Do not dereference game pointers directly or invoke natives here.
        read::<[u64;3]>(ctx as usize).and_then(|c|{
            if c[2]!=3 {return None;} // arg_count=3, return_count=0
            let args=read::<[u64;3]>(c[0] as usize)?;
            Some((args,native::try_player_snapshot(),native::in_update()))
        })
    } else {None};
    original(ctx); // unchanged context, exactly once
    if let Some((args,player,in_update))=sample {
        if capturing() && EPOCH.load(Ordering::Acquire)==epoch {
            if let Ok(mut t)=TRACE.try_lock(){
                if t.epoch==epoch && capturing(){
                    let id=NEXT.fetch_add(1,Ordering::Relaxed);
                    t.push(Observation{id,args,player,in_update,at:Instant::now()});
                }
            }
        }
    }
}

fn canonical_cell(cell:u64)->bool {
    let low=cell as u32;
    cell==u64::from(low) || cell==(low as i32 as i64 as u64)
}
fn replay_args(args:[u64;3])->bool {
    // These are intentionally restrictive replay limits, NOT inferred
    // meanings or units. Only repeat exact observed small integer values.
    args.into_iter().all(canonical_cell)
        && args[0]<=16 && ATTRS.contains(&(args[1] as u32))
        && (1..=16).contains(&args[2])
}
fn eligible(o:Observation,p:Player)->bool{
    o.in_update && o.player==Some(p) && o.at.elapsed()<=MAX_AGE && replay_args(o.args)
}

pub(crate) fn trace_label()->String{
    let t=TRACE.lock().unwrap_or_else(|e|e.into_inner());
    format!("Capture: {} | {} calls",if capturing(){"ON"}else{"OFF"},t.count)
}
pub(crate) fn last_label()->String {
    TRACE.lock().unwrap_or_else(|e|e.into_inner()).latest().map_or(
        "Latest: no captured call".into(),|o|format!("#{} {} | i0={} i2={}",o.id,attr(o.args[1] as u32),
            o.args[0] as u32 as i32,o.args[2] as u32 as i32))
}
pub(crate) fn replay_choice(p:Option<Player>)->Option<(u64,String)> {
    let p=p?;
    if capturing() || busy(){return None;}
    TRACE.lock().unwrap_or_else(|e|e.into_inner()).ring.iter().flatten().copied()
        .filter(|o|o.id>LAST_REPLAYED.load(Ordering::Acquire) && eligible(*o,p)).max_by_key(|o|o.id)
        .map(|o|(o.id,format!("#{} {} ({},{})",o.id,attr(o.args[1] as u32),o.args[0],o.args[2])))
}

#[derive(Clone,Copy,Debug)]
struct Sample { levels:[Option<u8>;3] }
fn sample(s:&Session<'_>,p:Player)->Result<Sample,&'static str>{
    Ok(Sample{levels:stats::collect_fitness(s,p)?.levels})
}
fn level_text(v:Option<u8>)->String {v.map_or("?".into(),|v|(v+1).to_string())}
fn sample_text(s:Sample)->String {
    let [a,b,c]=s.levels;
    format!("STR {} | CAR {} | FOC {}",level_text(a),level_text(b),level_text(c))
}

#[derive(Clone,Copy)]
struct ResultView { id:u64,player:Player,before:Sample,after:Option<Sample>,stage:&'static str }
static RESULT:Mutex<Option<ResultView>>=Mutex::new(None);
struct Job { id:u64,player:Player,at:Instant,stage:u8 }
static JOB:Mutex<Option<Job>>=Mutex::new(None);
static BUSY:AtomicBool=AtomicBool::new(false);
static LAST_REPLAYED:AtomicU64=AtomicU64::new(0);
pub(crate) fn busy()->bool{BUSY.load(Ordering::Acquire)}
pub(crate) fn result_label(before:bool,p:Option<Player>)->String {
    let r=*RESULT.lock().unwrap_or_else(|e|e.into_inner());
    let prefix=if before{"Before"}else{"After"};
    let Some(r)=r.filter(|r|Some(r.player)==p) else{return format!("{prefix}: no test");};
    if before{format!("Before: {}",sample_text(r.before))}
    else{r.after.map_or(format!("After: {}",r.stage),|a|format!("{}: {}",r.stage,sample_text(a)))}
}
fn set_after(id:u64,s:Option<Sample>,stage:&'static str){
    let mut r=RESULT.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(r)=r.as_mut().filter(|r|r.id==id){r.after=s;r.stage=stage;}
}

pub(crate) fn replay(s:&Session<'_>,p:Player,id:u64)->Result<&'static str,&'static str>{
    if capturing() || busy(){return Err("Stop capture and finish earlier test first.");}
    let h=match *HOOK.lock().unwrap_or_else(|e|e.into_inner()){
        Some(Ok(h))=>h,_=>return Err("No installed Fitness observer."),
    };
    if !check_hook(s,h){return Err("Observer patch changed; restart.");}
    let o=TRACE.lock().unwrap_or_else(|e|e.into_inner()).find(id).ok_or("Captured call expired.")?;
    if !eligible(o,p){return Err("No recent matching bounded Fitness call.");}
    if id<=LAST_REPLAYED.load(Ordering::Acquire){return Err("Captured call already tested; record a fresh workout.");}
    let before=sample(s,p)?;
    let i=ATTRS.iter().position(|&a|a==o.args[1] as u32).ok_or("Unknown Fitness attribute.")?;
    if before.levels[i].is_none(){return Err("Selected Fitness stat cannot be read.");}
    s.check_player(p)?;
    if !check_hook(s,h) || !eligible(o,p){return Err("Captured target changed or expired.");}
    LAST_REPLAYED.store(id,Ordering::Release); // never automatically retry
    *RESULT.lock().unwrap_or_else(|e|e.into_inner())=Some(ResultView{
        id,player:p,before,after:None,stage:"Issued"
    });
    note(format!("REPLAY #{} {} args=[{:#018X},{:#018X},{:#018X}] BEFORE saved={:?}",
        id,p.name(),o.args[0],o.args[1],o.args[2],before.levels));
    // We call only the original trampoline of this one installed native.
    // Unknown parameter semantics remain a risk even for a recorded tuple.
    let original=ORIGINAL.load(Ordering::Acquire);
    unsafe{s.replay_fitness_original(original,o.args);}
    let after=sample(s,p).ok();
    set_after(id,after,"After 0s");
    note(format!("REPLAY #{} immediate saved={:?}",id,after.map(|s|s.levels)));
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{id,player:p,at:Instant::now(),stage:0});
    BUSY.store(true,Ordering::Release);
    Ok("Test issued once. Checking saved levels at 1s and 5s.")
}

pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !busy(){return None;}
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let Some(j)=slot.as_mut() else {BUSY.store(false,Ordering::Release);return Some("Missing test state.".into());};
    let (due,stage)=if j.stage==0{(Duration::from_secs(1),"After 1s")}else{(Duration::from_secs(5),"After 5s")};
    if j.at.elapsed()<due{return None;}
    if s.check_player(j.player).is_err(){
        note(format!("REPLAY #{} readback cancelled: player changed.",j.id));
        set_after(j.id,None,"Player changed");
        *slot=None;BUSY.store(false,Ordering::Release);
        return Some("Fitness test readback cancelled: player changed.".into());
    }
    let data=sample(s,j.player).ok();
    set_after(j.id,data,stage);
    note(format!("REPLAY #{} {} saved={:?}",j.id,stage,data.map(|s|s.levels)));
    if j.stage==0{j.stage=1;return None;}
    *slot=None;BUSY.store(false,Ordering::Release);
    Some("Fitness test finished. Readback is saved stats only; export diagnostics.".into())
}

pub(crate) fn export()->Result<PathBuf,String>{
    // Called only by the UI. Bounded snapshot; no disk IO from native hooks.
    let (rows,count)={
        let t=TRACE.lock().unwrap_or_else(|e|e.into_inner());
        let mut rows=t.ring.iter().flatten().copied().collect::<Vec<_>>();
        rows.sort_by_key(|o|o.id);(rows,t.count)
    };
    let notes=LOG.lock().unwrap_or_else(|e|e.into_inner()).iter().cloned().collect::<Vec<_>>();
    let mut report=format!("VC Menu VI diagnostics\nUnix milliseconds: {}\n{}\n\
        Build: Scarlett 1.0.2.1 / 6AF783D4\nFitness candidate: {:016X} / three cells -> void\n\
        Argument meanings UNVERIFIED. Snapshot association is not a native target.\n\
        Capture active: {} | total observed: {} | retained: {}\n",
        stamp(),native::state(),FITNESS_NATIVE,capturing(),count,rows.len());
    for o in rows {
        use std::fmt::Write as _;
        let _=writeln!(report,"CALL #{} age_ms={} player={} index={:?} in_update={} attribute={} raw=[{:#018X},{:#018X},{:#018X}]",
            o.id,o.at.elapsed().as_millis(),o.player.map_or("unknown",Player::name),
            o.player.map(|p|p.index),o.in_update,attr(o.args[1] as u32),o.args[0],o.args[1],o.args[2]);
    }
    report.push_str("\nRecent experiment events (saved levels are zero-based):\n");
    for n in notes {report.push_str(&n);report.push('\n');}
    let base=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.to_owned()))
        .unwrap_or_else(std::env::temp_dir);
    let path=base.join(format!("vc-menu-vi-diagnostics-{}.log",stamp()));
    let mut out=std::fs::OpenOptions::new().create_new(true).write(true).open(&path)
        .map_err(|e|format!("Could not create diagnostics log: {e}"))?;
    out.write_all(report.as_bytes()).map_err(|e|format!("Could not write diagnostics log: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn replay_requires_small_observed_integer_shape(){
        assert!(replay_args([0,0xBA36579A,1]));
        assert!(replay_args([16,0x151FA137,16]));
        assert!(replay_args([2,0xFFFF_FFFF_E391_E9E5,3]));
        assert!(!replay_args([17,0xBA36579A,1]));
        assert!(!replay_args([0,0x9C0E774C,1])); // weight excluded
        assert!(!replay_args([0,0x151FA137,0]));
        assert!(!replay_args([0,0x151FA137,17]));
        assert!(!replay_args([0,0x1234_5678_BA36_579A,1]));
    }
    #[test] fn trace_retains_bounded_latest_calls(){
        let mut t=Trace::new();
        for id in 1..=80{
            t.push(Observation{id,args:[0,0xBA36579A,1],player:None,in_update:false,at:Instant::now()});
        }
        assert_eq!(t.count,80);
        assert_eq!(t.latest().unwrap().id,80);
        assert!(t.find(1).is_none());
        assert_eq!(t.ring.iter().flatten().count(),TRACE_LIMIT);
    }
}
