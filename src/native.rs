//! Dynamic native resolution, typed cell layout and bounded script dispatch.
//! No handler addresses in configuration; no game calls from the UI thread.
use crate::{resolver::{self,Handler},trainer::{self,Action}};
use minhook::MinHook;
use std::{cell::Cell,collections::HashMap,ffi::c_void,mem::{size_of,MaybeUninit},
    sync::{Mutex,OnceLock,atomic::{AtomicBool,AtomicU8,AtomicUsize,Ordering}},
    time::{Duration,Instant}};
use windows_sys::Win32::System::{
    Diagnostics::Debug::ReadProcessMemory,
    Memory::{VirtualQuery,MEM_COMMIT,MEMORY_BASIC_INFORMATION,PAGE_GUARD,PAGE_NOACCESS,
        PAGE_EXECUTE,PAGE_EXECUTE_READ,PAGE_EXECUTE_READWRITE,PAGE_EXECUTE_WRITECOPY},
    Threading::GetCurrentProcess,
};

const TIMESTAMP:u32=0x6AF783D4;
const IMAGE_SIZE:u32=0x0B06D000;
const MIN_HANDLERS:usize=1000;
const MAX_REGIONS:usize=400_000;
const TITLE_NOT_MAPPED:&str="Supported Scarlett 1.0.2.1 image not found.";
const INIT_WAITING_TITLE:u8=4;
pub(crate) const PLAYER_INDEX:u64=0x26A8372BB81C7A4F;
pub(crate) const PLAYER_CHARACTER:u64=0x6BB683FC651CCE47;
pub(crate) const CURRENT_CHAR:u64=0x726FFB7950D1EB82;
pub(crate) const GET_PLAYER_PED:u64=0x2DFE46C8D8A0DAA1;
pub(crate) const EXISTS:u64=0xD1F0E9882BD42914;
const CORE:[u64;5]=[PLAYER_INDEX,PLAYER_CHARACTER,CURRENT_CHAR,GET_PLAYER_PED,EXISTS];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct Guid(pub [u64;2]);
impl Guid {
    fn valid(self)->bool { self.0 != [0,0] && !self.0.contains(&u64::MAX) }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct Player { pub ped:Guid,pub index:u32,pub character:u32 }
impl Player {
    pub(crate) fn name(self)->&'static str {
        match self.character { 0x2FE5AF54=>"Lucia",0x257E5BAC=>"Jason",_=>"Unknown" }
    }
}

fn read_raw(address:usize, out:*mut c_void, size:usize)->bool {
    if address<0x10000 || size==0 || address.checked_add(size).is_none() { return false; }
    let mut copied=0;
    unsafe {
        ReadProcessMemory(GetCurrentProcess(),address as *const c_void,out,size,&mut copied)!=0 && copied==size
    }
}
// Only integer and byte-array types are read here, for which every bit pattern is valid.
pub(crate) fn read<T:Copy>(address:usize)->Option<T> {
    let mut v=MaybeUninit::<T>::uninit();
    if read_raw(address,v.as_mut_ptr().cast(),size_of::<T>()) {
        Some(unsafe { v.assume_init() })
    } else { None }
}
pub(crate) fn read_vec(address:usize,size:usize)->Option<Vec<u8>> {
    if !(1..=IMAGE_SIZE as usize).contains(&size) { return None; }
    let mut bytes=vec![0u8;size];
    read_raw(address,bytes.as_mut_ptr().cast(),size).then_some(bytes)
}

#[derive(Clone,Copy)]
pub(crate) struct InternalCode { pub(crate) address:usize, fingerprint:[u8;16] }

#[derive(Clone,Copy)]
struct Image { base:usize,text:u32,text_size:u32,pdata:u32,pdata_size:u32 }
fn range_ok(rva:u32,len:u32)->bool {
    rva!=0 && len!=0 && rva.checked_add(len).is_some_and(|v| v<=IMAGE_SIZE)
}
fn parse_image(base:usize)->Option<Image> {
    if read::<u16>(base)?!=0x5A4D { return None; }
    let offset=read::<u32>(base.checked_add(0x3c)?)?;
    if !(0x40..=0x1000).contains(&offset) { return None; }
    let pe=base.checked_add(offset as usize)?;
    if read::<u32>(pe)?!=0x4550 || read::<u16>(pe+4)?!=0x8664
        || read::<u32>(pe+8)?!=TIMESTAMP { return None; }
    let sections=read::<u16>(pe+6)? as usize;
    let optional=read::<u16>(pe+20)? as usize;
    if !(1..=96).contains(&sections) || !(0xf0..=0x1000).contains(&optional) { return None; }
    let opt=pe+24;
    if read::<u16>(opt)?!=0x20b || read::<u32>(opt+56)?!=IMAGE_SIZE
        || read::<u32>(opt+108)?<4 { return None; }
    let pdata=read::<u32>(opt+136)?;
    let pdata_size=read::<u32>(opt+140)?;
    if !range_ok(pdata,pdata_size) || pdata_size%12!=0 || pdata_size/12>2_000_000 { return None; }
    let headers=read::<u32>(opt+60)? as usize;
    if opt.checked_sub(base)?.checked_add(optional)?.checked_add(sections*40)?>headers { return None; }
    let mut text=None;
    for i in 0..sections {
        let s=opt+optional+i*40;
        if read::<[u8;8]>(s)?==*b".text\0\0\0" {
            let size=read::<u32>(s+8)?;
            let rva=read::<u32>(s+12)?;
            let flags=read::<u32>(s+36)?;
            if !range_ok(rva,size) || flags&0x20000000==0 || text.is_some() { return None; }
            text=Some((rva,size));
        }
    }
    let (text,text_size)=text?;
    Some(Image { base,text,text_size,pdata,pdata_size })
}

fn find_image()->Result<Image,&'static str> {
    let mut at=0x10000usize;
    let mut found:Option<Image>=None;
    let mut visited=std::collections::HashSet::new();
    let mut reached_end=false;
    for _ in 0..MAX_REGIONS {
        let mut mbi=MEMORY_BASIC_INFORMATION::default();
        if unsafe { VirtualQuery(at as *const c_void,&mut mbi,size_of::<MEMORY_BASIC_INFORMATION>()) }==0 {
            reached_end=true; break;
        }
        let start=mbi.BaseAddress as usize;
        let allocation=mbi.AllocationBase as usize;
        if mbi.State==MEM_COMMIT && mbi.Protect&(PAGE_NOACCESS|PAGE_GUARD)==0 {
            for candidate in [allocation,start] {
                if candidate<0x10000 || !visited.insert(candidate) { continue; }
                if let Some(image)=parse_image(candidate) {
                    if found.is_some_and(|v| v.base!=candidate) { return Err("Multiple supported title images found."); }
                    found=Some(image);
                }
            }
        }
        let Some(next)=start.checked_add(mbi.RegionSize) else { return Err("Memory range overflow."); };
        if next<=at { return Err("Memory scan did not advance."); }
        at=next;
        if at>=0x0000_8000_0000_0000 { reached_end=true; break; }
    }
    if !reached_end { return Err("Mapped image scan exceeded its limit."); }
    found.ok_or(TITLE_NOT_MAPPED)
}

struct Runtime { image:Image,handlers:HashMap<u64,Handler> }
impl Runtime {
    fn address(&self,h:Handler)->Option<usize> {
        if h.rva<self.image.text || h.rva.checked_add(16)?>self.image.text.checked_add(self.image.text_size)? {
            return None;
        }
        let addr=self.image.base.checked_add(h.rva as usize)?;
        let mut mbi=MEMORY_BASIC_INFORMATION::default();
        if unsafe { VirtualQuery(addr as *const c_void,&mut mbi,size_of::<MEMORY_BASIC_INFORMATION>()) }==0
            || mbi.State!=MEM_COMMIT || mbi.Protect&(PAGE_NOACCESS|PAGE_GUARD)!=0
            || mbi.Protect&(PAGE_EXECUTE|PAGE_EXECUTE_READ|PAGE_EXECUTE_READWRITE|PAGE_EXECUTE_WRITECOPY)==0
            || read::<[u8;16]>(addr)!=Some(h.fingerprint) { return None; }
        Some(addr)
    }
}
static RUNTIME:OnceLock<Runtime>=OnceLock::new();
static ORIGINAL:AtomicUsize=AtomicUsize::new(0);
static INIT:AtomicU8=AtomicU8::new(0); // 0 idle, 1 scanning, 2 ready, 3 failed
static RESULT:Mutex<String>=Mutex::new(String::new());
static PLAYER:Mutex<Option<(Player,Instant)>>=Mutex::new(None);
static LAST_PROBE:Mutex<Option<Instant>>=Mutex::new(None);
static EXECUTING:AtomicBool=AtomicBool::new(false);
static PENDING:Mutex<Option<Request>>=Mutex::new(None);
// A local stop does not need a player, native handler or the game-action mailbox.
// Clearing preferences is stronger than pausing; a later pause must not
// downgrade an already queued explicit clear.
const STOP_NONE:u8=0;
const STOP_PAUSE:u8=1;
const STOP_CLEAR:u8=2;
static STOP_ASSISTS:AtomicU8=AtomicU8::new(STOP_NONE);
struct Request { action:Action,target:Option<Player>,queued:Instant }
fn is_assist_change(action:Action)->bool{
    matches!(action,Action::ToggleAssist(_)|Action::EnableSurvivalAssists|Action::ApplyAssistProfile(_)|Action::SaveCurrentAssistPreset)
}
fn discard_queued_assist(pending:&mut Option<Request>){
    if pending.as_ref().is_some_and(|r|is_assist_change(r.action)){*pending=None;}
}
pub(crate) fn assist_stop_pending()->bool{STOP_ASSISTS.load(Ordering::Acquire)!=STOP_NONE}
pub(crate) fn can_pause_assists()->bool{
    assist_stop_pending()||crate::assist::any()||crate::assist::restore_pending()||
        PENDING.try_lock().is_ok_and(|p|p.as_ref().is_some_and(|r|is_assist_change(r.action)))
}
pub(crate) fn can_stop_assists()->bool{
    can_pause_assists()||crate::config::selected_assists()!=0
}
fn queue_stop(slot:&AtomicU8,clear:bool){
    slot.fetch_max(if clear{STOP_CLEAR}else{STOP_PAUSE},Ordering::AcqRel);
}
fn request_stop_assists(clear:bool){
    // Only the mailbox is locked; the dispatcher never holds it during a native call.
    let mut pending=PENDING.lock().unwrap_or_else(|e|e.into_inner());
    queue_stop(&STOP_ASSISTS,clear);
    discard_queued_assist(&mut pending);
    status(if STOP_ASSISTS.load(Ordering::Acquire)==STOP_CLEAR{
        "Disable assists and clear preferences requested."
    }else{"Pause assists requested; preferences retained."});
}
fn process_stop_assists(){
    let request=STOP_ASSISTS.swap(STOP_NONE,Ordering::AcqRel);
    match request{
        STOP_CLEAR=>{
            let _=crate::assist::stop_requested();
            let message=if crate::config::auto_sync()&&crate::config::profile_writable(){
                "Automatic assists disabled. Auto sync saves OFF preferences."
            }else{"Automatic assists disabled. Save preferences to keep OFF."};
            crate::experiments::note(message);
            status(message);
        },
        STOP_PAUSE=>{
            let _=crate::assist::stop_all();
            let message="Assists paused; preferences retained. Apply preferences to resume supported modes.";
            crate::experiments::note(message);
            status(message);
        },
        _=>{},
    }
}
thread_local! {
    static IN_UPDATE:Cell<bool>=const { Cell::new(false) };
}

pub(crate) fn status(s:impl Into<String>) {
    *RESULT.lock().unwrap_or_else(|e|e.into_inner())=s.into();
}
pub(crate) fn message()->String {
    RESULT.lock().unwrap_or_else(|e|e.into_inner()).clone()
}
pub(crate) fn ready()->bool { INIT.load(Ordering::Acquire)==2 }
pub(crate) fn has_all(hashes:&[u64])->bool {
    ready() && RUNTIME.get().is_some_and(|r| hashes.iter().all(|h|r.handlers.contains_key(h)))
}
// Publish only an identity already observed by the serialized dispatcher.
// A fresh failed identity check must invalidate the old cached protagonist,
// not allow it to cancel a handoff or target another queued action.
pub(crate) fn publish_player_observation(player:Option<Player>,now:Instant){
    *PLAYER.lock().unwrap_or_else(|e|e.into_inner())=player.map(|p|(p,now));
    crate::armor_parts::observe_player(player);
    trainer::observe_focus_player(player);
}
pub(crate) fn player_snapshot()->Option<Player> {
    (*PLAYER.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|(_,t)|t.elapsed()<Duration::from_secs(2)).map(|(p,_)|p)
}
pub(crate) fn state()->String {
    match INIT.load(Ordering::Acquire) {
        0=>"Press Insert to initialize.".into(),
        1=>"Scanning native handlers...".into(),
        2=>format!("{} handlers | {}",RUNTIME.get().map_or(0,|r|r.handlers.len()),
            player_snapshot().map_or("Waiting for Story Mode",Player::name)),
        INIT_WAITING_TITLE=>"Title not mapped; reopen menu to retry.".into(),
        _=>"Initialization refused - restart to retry.".into(),
    }
}

// Only an initial absent-image observation may be retried. Never retry
// an ambiguous scan, a partially installed runtime or a hook failure.
fn may_initialize(state:u8)->bool{matches!(state,0|INIT_WAITING_TITLE)}
fn scan_failure_state(reason:&str)->u8{
    if reason==TITLE_NOT_MAPPED{INIT_WAITING_TITLE}else{3}
}
pub(crate) fn request_init() {
    let state=INIT.load(Ordering::Acquire);
    if !may_initialize(state)||INIT.compare_exchange(state,1,Ordering::AcqRel,Ordering::Acquire).is_err(){return;}
    if std::thread::Builder::new().name("vc-native-init".into()).spawn(||{
        let image=match find_image(){
            Ok(image)=>image,
            Err(reason)=>{
                let next=scan_failure_state(reason);
                status(if next==INIT_WAITING_TITLE{"Supported title not mapped yet. Close and reopen after Story Mode loads."}else{reason});
                INIT.store(next,Ordering::Release);
                return;
            }
        };
        match install(image) {
            Ok(())=>{ status("Ready. Actions run in script update."); INIT.store(2,Ordering::Release); },
            Err(e)=>{ status(e); INIT.store(3,Ordering::Release); },
        }
    }).is_err() {
        status("Could not start native resolver.");
        INIT.store(3,Ordering::Release);
    }
}

fn install(image:Image)->Result<(),&'static str> {
    status("Reading title code and exception directory.");
    let text=read_vec(image.base+image.text as usize,image.text_size as usize).ok_or("Title .text unreadable.")?;
    let pdata=read_vec(image.base+image.pdata as usize,image.pdata_size as usize).ok_or("PE exception directory unreadable.")?;
    let resolved=resolver::resolve(image.text,&text,&pdata)?;
    drop(text); drop(pdata);
    if resolved.handlers.len()<MIN_HANDLERS || !CORE.iter().all(|h|resolved.handlers.contains_key(h)) {
        return Err("Native resolution failed core validation.");
    }
    let update=resolved.update;
    let runtime=Runtime { image,handlers:resolved.handlers };
    let address=runtime.address(update).ok_or("Script UpdateAll address changed.")?;
    if !CORE.iter().all(|h|runtime.handlers.get(h).is_some_and(|v|runtime.address(*v).is_some())) {
        return Err("Core native fingerprint validation failed.");
    }
    // Optional internal reward workers must not prevent ordinary native initialization.
    crate::cash::prepare(&Session {runtime:&runtime});
    crate::acquisition::prepare(&Session {runtime:&runtime});
    crate::spawn::prepare(&Session {runtime:&runtime});
    status(format!("Resolved {} unique handlers; {} ambiguous hashes excluded.",runtime.handlers.len(),resolved.ambiguous));
    RUNTIME.set(runtime).map_err(|_|"Native runtime already installed.")?;
    let target=address as *mut c_void;
    let original=unsafe { MinHook::create_hook(target,update_detour as *const () as *mut c_void) }
        .map_err(|_|"Could not create script-update hook.")?;
    if original.is_null() {
        let _=unsafe { MinHook::remove_hook(target) };
        return Err("Missing original script-update trampoline.");
    }
    ORIGINAL.store(original as usize,Ordering::Release);
    // Keep the trampoline and module mapped for the lifetime of the host.
    // On ambiguous enable failure, do not free an original a callback may use.
    unsafe { MinHook::enable_hook(target) }.map_err(|_|"Script hook enable failed; restart game.")?;
    Ok(())
}

#[repr(C)]
pub(crate) struct Context {
    args:*mut u64,
    result:*mut u64,
    arg_count:u32,
    return_count:u32,
}
const _:()={
    assert!(std::mem::size_of::<Context>()==0x18);
    assert!(std::mem::offset_of!(Context,args)==0);
    assert!(std::mem::offset_of!(Context,result)==8);
    assert!(std::mem::offset_of!(Context,arg_count)==0x10);
    assert!(std::mem::offset_of!(Context,return_count)==0x14);
};
#[repr(align(16))]
struct Aligned<const N:usize>([u64;N]);

// Construction stays private to the script-update callback.
pub(crate) struct Session<'a> { runtime:&'a Runtime }
impl Session<'_> {
    // Restrict internal workers to the pinned PE image, including manually
    // mapped titles whose allocation type is not MEM_IMAGE. Never accept
    // executable memory from some unrelated allocation.
    fn image_page(&self,address:usize,len:usize,exec:bool)->bool {
        let image=self.runtime.image;
        let Some(end)=address.checked_add(len) else {return false;};
        let Some(image_end)=image.base.checked_add(IMAGE_SIZE as usize) else {return false;};
        if len==0 || address<image.base || end>image_end { return false; }
        let mut mbi=MEMORY_BASIC_INFORMATION::default();
        if unsafe {VirtualQuery(address as *const c_void,&mut mbi,size_of::<MEMORY_BASIC_INFORMATION>())}==0
            || mbi.AllocationBase as usize!=image.base || mbi.State!=MEM_COMMIT
            || mbi.Protect&(PAGE_NOACCESS|PAGE_GUARD)!=0
            || (exec && mbi.Protect&(PAGE_EXECUTE|PAGE_EXECUTE_READ|PAGE_EXECUTE_READWRITE|PAGE_EXECUTE_WRITECOPY)==0)
        { return false; }
        (mbi.BaseAddress as usize).checked_add(mbi.RegionSize).is_some_and(|v|end<=v)
    }
    pub(crate) fn image_data(&self,rva:u32,len:usize)->Option<usize>{
        let address=self.runtime.image.base.checked_add(rva as usize)?;
        self.image_page(address,len,false).then_some(address)
    }
    pub(crate) fn image_executable(&self,address:usize)->bool{
        let image=self.runtime.image;
        let Some(offset)=address.checked_sub(image.base) else {return false;};
        offset>=image.text as usize
            && offset<(image.text as usize+image.text_size as usize)
            && self.image_page(address,1,true)
    }
    pub(crate) fn internal_entry(&self,rva:u32,allow_leaf:bool)->Result<InternalCode,&'static str>{
        let image=self.runtime.image;
        let address=image.base.checked_add(rva as usize).ok_or("Internal worker address overflow.")?;
        if !self.image_executable(address) || !self.image_executable(address.checked_add(15).ok_or("Internal address overflow.")?)
            || !self.image_page(address,16,true) { return Err("Internal worker not executable in the title image."); }
        // Windows x64 leaf getters may lack unwind records; the submit worker
        // must be a true function entry. Reject addresses inside another record.
        let mut lo=0usize;
        let mut hi=(image.pdata_size/12) as usize;
        let mut entry=false;
        while lo<hi {
            let mid=lo+(hi-lo)/2;
            let at=image.base+image.pdata as usize+mid*12;
            let [start,end,_]=read::<[u32;3]>(at).ok_or("Internal unwind record unreadable.")?;
            if end<=start || end>IMAGE_SIZE { return Err("Malformed internal unwind record."); }
            if start==rva {
                if start<image.text || end>image.text+image.text_size { return Err("Invalid internal function extent."); }
                entry=true;break;
            }
            if start<rva {
                if rva<end { return Err("Internal worker points inside another function."); }
                lo=mid+1;
            } else { hi=mid; }
        }
        if !entry && !allow_leaf { return Err("Internal submit worker has no matching unwind entry."); }
        let fingerprint=read::<[u8;16]>(address).ok_or("Internal worker fingerprint unreadable.")?;
        if fingerprint==[0;16] || fingerprint==[0xCC;16] {return Err("Internal worker entry invalid.");}
        Ok(InternalCode{address,fingerprint})
    }
    pub(crate) fn internal_current(&self,code:InternalCode)->bool{
        self.image_page(code.address,16,true) && self.image_executable(code.address)
            && read::<[u8;16]>(code.address)==Some(code.fingerprint)
    }
    // Read-only corroboration of a published native binding. Never dispatch
    // through the supplied RVA: the normal scanned handler remains authoritative.
    pub(crate) fn native_at_rva(&self,hash:u64,rva:u32)->bool{
        self.runtime.handlers.get(&hash).and_then(|h|self.runtime.address(*h))
            .is_some_and(|address|address.checked_sub(self.runtime.image.base)==Some(rva as usize))
    }
    pub(crate) fn preflight(&self,hashes:&[u64])->Result<(),&'static str> {
        if hashes.iter().all(|h| self.runtime.handlers.get(h)
            .is_some_and(|v|self.runtime.address(*v).is_some())) { Ok(()) }
        else { Err("Native missing, ambiguous or changed.") }
    }
    pub(crate) fn call(&self,hash:u64,args:&[u64],ret:u32)->Result<[u64;4],&'static str> {
        if args.len()>32 || ret>4 { return Err("Invalid native call frame."); }
        let h=self.runtime.handlers.get(&hash).ok_or("Native handler unavailable.")?;
        let address=self.runtime.address(*h).ok_or("Native handler changed.")?;
        let mut a=Aligned([0u64;32]); a.0[..args.len()].copy_from_slice(args);
        let mut r=Aligned([u64::MAX;4]);
        let mut c=Context { args:a.0.as_mut_ptr(),
            result:if ret==0 { std::ptr::null_mut() } else { r.0.as_mut_ptr() },
            arg_count:args.len() as u32,return_count:ret };
        let handler:extern "system" fn(*mut Context)=unsafe { std::mem::transmute(address) };
        handler(&mut c);
        Ok(r.0)
    }
    pub(crate) fn scalar(&self,hash:u64,args:&[u64])->Result<u32,&'static str> {
        let v=self.call(hash,args,1)?[0] as u32;
        if v==u32::MAX { Err("Native scalar unavailable.") } else { Ok(v) }
    }
    pub(crate) fn flag(&self,hash:u64,args:&[u64])->Result<bool,&'static str> {
        match self.call(hash,args,1)?[0] as u8 { 0=>Ok(false),1=>Ok(true),_=>Err("Invalid native boolean.") }
    }
    pub(crate) fn float(&self,hash:u64,args:&[u64])->Result<f32,&'static str> {
        let v=f32::from_bits(self.scalar(hash,args)?);
        if v.is_finite() { Ok(v) } else { Err("Invalid native float.") }
    }
    pub(crate) fn optional_guid(&self,hash:u64,args:&[u64])->Result<Option<Guid>,&'static str> {
        let r=self.call(hash,args,2)?;
        let g=Guid([r[0],r[1]]);
        if g.0==[0,0] { return Ok(None); }
        if g.valid() && self.flag(EXISTS,&g.0)? { Ok(Some(g)) } else { Err("Invalid entity GUID.") }
    }
    pub(crate) fn guid(&self,hash:u64,args:&[u64])->Result<Guid,&'static str> {
        self.optional_guid(hash,args)?.ok_or("Entity unavailable.")
    }
    pub(crate) fn player(&self)->Result<Player,&'static str> {
        let index=self.scalar(PLAYER_INDEX,&[])?;
        let hash=self.scalar(PLAYER_CHARACTER,&[u64::from(index)])?;
        let character=match hash { 0xD058819F=>0x2FE5AF54,0x072B3FF4=>0x257E5BAC,
            _=>return Err("No supported Story Mode protagonist.") };
        if self.scalar(CURRENT_CHAR,&[])?!=character { return Err("Protagonist changing."); }
        let ped=self.guid(GET_PLAYER_PED,&[u64::from(index)])?;
        Ok(Player { ped,index,character })
    }
    pub(crate) fn check_player(&self,p:Player)->Result<(),&'static str> {
        if self.player()?==p { Ok(()) } else { Err("Player changed; action cancelled.") }
    }
}

pub(crate) fn submit(action:Action){submit_inner(action,None);}
pub(crate) fn submit_for_player(action:Action,player:Player){submit_inner(action,Some(player));}
fn submit_inner(action:Action,expected_player:Option<Player>) {
    if !action.allowed(crate::config::get()){status("Feature disabled in vc-menu-vi.ini.");return;}
    if matches!(action,Action::StopAssists|Action::PauseAssists){
        request_stop_assists(action==Action::StopAssists);
        return;
    }
    if is_assist_change(action)&&assist_stop_pending(){status("Stopping automatic assists; confirm again after completion.");return;}
    if !ready() || !has_all(action.required()) { status("Action unavailable: native handler missing."); return; }
    if crate::cash::busy() || crate::acquisition::busy() || crate::equipment::busy() { return; } // preserve in-flight status
    if action==Action::CancelSpawn{
        if !crate::spawn::busy(){status("No active vehicle spawn.");return;}
        if let Ok(mut p)=PENDING.try_lock(){
            if p.is_none(){*p=Some(Request{action,target:None,queued:Instant::now()});status("Spawn stop queued.");}
        }
        return;
    }
    if crate::spawn::busy(){return;}
    if matches!(action,Action::SpawnVehicle(..))&&!crate::spawn::available(){status(crate::spawn::state_label());return;}
    if matches!(action,Action::InspectCash|Action::GrantCash(_)) && !crate::cash::available() {
        status(crate::cash::unavailable_reason());return;
    }
    if matches!(action,Action::GrantCash(_)) && !crate::cash::can_grant() {
        status("Previous cash reward unconfirmed; refresh after cooldown.");return;
    }
    if crate::teleport::busy() && action!=Action::CancelTeleport {
        status("Teleport pending; wait or select Cancel teleport."); return;
    }
    if action==Action::CancelTeleport {
        if let Ok(mut p)=PENDING.try_lock() {
            let queued_move=p.as_ref().is_some_and(|r|matches!(r.action,
                Action::Waypoint|Action::WaypointAt(_)|Action::ToCompanion|Action::Forward|Action::ReturnPosition(_)|Action::PreviousPosition|Action::Coordinates(..)));
            if !crate::teleport::busy() && !queued_move {
                status("No teleport pending.");
                return;
            }
            if p.is_some() && !queued_move && !p.as_ref().is_some_and(|r|r.action==Action::CancelTeleport) {
                status("Another action is queued; retry cancellation.");
                return;
            }
            *p=Some(Request { action,target:None,queued:Instant::now() });
            status("Teleport cancellation queued.");
        }
        return;
    }
    let Some(target)=player_snapshot() else { status("Waiting for a valid Story Mode player."); return; };
    if expected_player.is_some_and(|p|p!=target){status("Player changed; confirm the selected action again.");return;}
    if let Action::AcquireWeapon(index)=action{
        if !crate::acquisition::can_acquire(Some(target),index){
            status(crate::acquisition::unavailable_reason(Some(target),index));return;
        }
    }
    let Ok(mut p)=PENDING.try_lock() else { status("Script mailbox busy."); return; };
    if p.is_some() { status("An action is already queued."); return; }
    *p=Some(Request { action,target:Some(target),queued:Instant::now() });
    status(match action{
        Action::GrantCash(amount)=>format!("Queued: add {} (transaction)",crate::cash::amount_label(amount)),
        Action::SetClock(h,m)=>format!("Queued: set game time to {h:02}:{m:02}"),
        _=>format!("Queued: {}",action.label()),
    });
}

struct Execution;
impl Drop for Execution {
    fn drop(&mut self) { EXECUTING.store(false,Ordering::Release); }
}
struct Recursion;
impl Drop for Recursion { fn drop(&mut self) { IN_UPDATE.with(|c|c.set(false)); } }

extern "system" fn update_detour(collection:*mut c_void) {
    let addr=ORIGINAL.load(Ordering::Acquire);
    if addr==0 { return; }
    let original:extern "system" fn(*mut c_void)=unsafe { std::mem::transmute(addr) };
    if IN_UPDATE.with(|c|c.replace(true)) {
        original(collection); return;
    }
    let _recursion=Recursion;
    original(collection);
    if !ready() || EXECUTING.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).is_err() {
        return;
    }
    let _execution=Execution;
    let Some(runtime)=RUNTIME.get() else { return; };
    let session=Session { runtime };
    let now=Instant::now();
    if let Ok(mut last)=LAST_PROBE.try_lock() {
        if last.is_none_or(|t|t.elapsed()>=Duration::from_millis(300)) {
            publish_player_observation(session.player().ok(),now);
            *last=Some(now);
        }
    }
    let request=PENDING.try_lock().ok().and_then(|mut p|p.take());
    let had_request=request.is_some();
    if let Some(r)=request {
        let outcome=if is_assist_change(r.action)&&assist_stop_pending(){
            Err("Automatic assist request cancelled.")
        } else if r.action==Action::CancelSpawn {
            crate::spawn::cancel(&session)
        } else if crate::spawn::busy() {
            Err("Vehicle spawn pending.")
        } else if crate::acquisition::busy() {
            Err("Inventory transaction readback pending.")
        } else if crate::cash::busy() {
            Err("Cash reward pending; no additional action issued.")
        } else if crate::equipment::busy() {
            Err("Equipment operation pending.")
        } else if r.action==Action::CancelTeleport {
            crate::teleport::cancel(&session)
        } else if r.queued.elapsed()>Duration::from_secs(2) {
            Err("Queued action expired; retry in gameplay.")
        } else if crate::teleport::busy() {
            Err("Teleport pending.")
        } else if let Some(target)=r.target {
            session.check_player(target).and_then(|_|trainer::execute(&session,target,r.action))
        } else { Err("Missing action target.") };
        let message=match outcome { Ok(s)=>s.to_owned(),Err(e)=>format!("Action refused/failed: {e}") };
        if r.action.experimental() {crate::experiments::note(format!("{}: {}",r.action.label(),message));}
        status(message);
    }
    if let Some(message)=crate::teleport::tick(&session) { status(message); }
    if let Some(message)=crate::cash::tick(&session) { status(message); }
    if let Some(message)=crate::acquisition::tick(&session) { status(message); }
    if let Some(message)=crate::spawn::tick(&session) { status(message); }
    // Remember the equipment job even on the update that completes it,
    // so no automatic work or passive native read follows its last batch.
    let equipment_work=crate::equipment::busy();
    if let Some(message)=crate::equipment::tick_job(&session) { status(message); }
    // No competing writes during an explicit equipment job, queued action,
    // streaming job, cash or inventory transaction.
    let pending=PENDING.try_lock().map_or(true,|p|p.is_some());
    let foreground=had_request || pending || equipment_work || crate::equipment::busy() || crate::teleport::busy() || crate::cash::busy() || crate::acquisition::busy() || crate::spawn::busy();
    // Clear local assist state even when a streaming/transaction job is active.
    // If a toggle was already executing when stop was requested, clear it too.
    process_stop_assists();
    let (assist_work,message)=crate::assist::tick(&session,foreground);
    if let Some(message)=message{status(message);}
    // A stop requested while an assist was inside a native is handled now,
    // before allowing another automatic operation on this dispatcher.
    process_stop_assists();
    // Foreground jobs still run the paused paths (including invalidation).
    // An assist merely defers passive reads until the next idle update;
    // treating it as a foreground job would flicker/clear valid samples.
    if foreground||!assist_work{
        trainer::tick_protection(&session,foreground);
        crate::stats::tick_read(&session,foreground);
        crate::acquisition::tick_browser(&session,foreground);
        crate::equipment::tick_ammo(&session,foreground);
    }
}

#[cfg(test)]
mod mailbox_tests{
    use super::*;
    fn request(action:Action)->Option<Request>{
        Some(Request{action,target:None,queued:Instant::now()})
    }
    #[test] fn pause_and_clear_coalesce_without_downgrading_clear(){
        let slot=AtomicU8::new(STOP_NONE);
        queue_stop(&slot,false);
        assert_eq!(slot.load(Ordering::Acquire),STOP_PAUSE);
        queue_stop(&slot,true);
        queue_stop(&slot,false);
        assert_eq!(slot.swap(STOP_NONE,Ordering::AcqRel),STOP_CLEAR);
        assert_eq!(slot.load(Ordering::Acquire),STOP_NONE);
        queue_stop(&slot,false);
        assert_eq!(slot.swap(STOP_NONE,Ordering::AcqRel),STOP_PAUSE);
    }
    #[test] fn stop_discards_queued_assist_changes_only(){
        for action in [Action::ToggleAssist(crate::assist::Mode::Ammo),Action::EnableSurvivalAssists,Action::ApplyAssistProfile(5),Action::SaveCurrentAssistPreset]{
            let mut pending=request(action);
            discard_queued_assist(&mut pending);
            assert!(pending.is_none());
        }
        for action in [Action::Waypoint,Action::GrantCash(100),Action::CancelTeleport,Action::CancelSpawn,Action::Health]{
            let mut pending=request(action);
            discard_queued_assist(&mut pending);
            assert_eq!(pending.map(|r|r.action),Some(action));
        }
        let mut pending=None;
        discard_queued_assist(&mut pending);
        assert!(pending.is_none());
    }
}

#[cfg(test)]
mod init_state_tests{
    use super::*;
    #[test] fn only_missing_image_before_install_is_retryable(){
        for state in 0..=u8::MAX{
            assert_eq!(may_initialize(state),state==0||state==INIT_WAITING_TITLE);
        }
        assert_eq!(scan_failure_state(TITLE_NOT_MAPPED),INIT_WAITING_TITLE);
        for reason in ["Multiple supported title images found.","Mapped image scan exceeded its limit.","Memory scan did not advance.","Native resolution failed core validation.","Could not create script-update hook."]{
            assert_eq!(scan_failure_state(reason),3);
        }
    }
}
