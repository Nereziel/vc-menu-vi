//! Immutable startup settings and explicitly saved assist preferences. No game addresses.
use std::{ffi::OsString,fs,io::{self,Read,Write},os::windows::ffi::OsStringExt,path::{Path,PathBuf},sync::{Mutex,OnceLock}};
use windows_sys::Win32::{System::LibraryLoader::GetModuleFileNameW,UI::Input::KeyboardAndMouse::*};

pub(crate) const FILE_NAME:&str="vc-menu-vi.ini";
const DEFAULT_FILE:&str=include_str!("../vc-menu-vi.ini");
const LIMIT:u64=8192;
// Order is the UI intent order, shared by the hook and polling fallback.
pub(crate) const DEFAULT_KEYS:[u16;7]=[VK_INSERT,VK_UP,VK_DOWN,VK_LEFT,VK_RIGHT,VK_RETURN,VK_BACK];
const KEY_FIELDS:[&str;7]=["toggle","up","down","left","right","confirm","back"];
// Only explicit non-text/navigation keys; no modifiers, mouse buttons or
// arbitrary numeric virtual-key values. Display names fit the menu footer.
const KEY_NAMES:&[(u16,&str,&str)]=&[
    (VK_INSERT,"Insert","Ins"),(VK_DELETE,"Delete","Del"),
    (VK_HOME,"Home","Home"),(VK_END,"End","End"),
    (VK_PRIOR,"PageUp","PgUp"),(VK_NEXT,"PageDown","PgDn"),
    (VK_UP,"Up","Up"),(VK_DOWN,"Down","Down"),
    (VK_LEFT,"Left","Left"),(VK_RIGHT,"Right","Right"),
    (VK_RETURN,"Enter","Enter"),(VK_BACK,"Backspace","Bksp"),(VK_ESCAPE,"Escape","Esc"),
    (VK_F1,"F1","F1"),(VK_F2,"F2","F2"),(VK_F3,"F3","F3"),(VK_F4,"F4","F4"),
    (VK_F5,"F5","F5"),(VK_F6,"F6","F6"),(VK_F7,"F7","F7"),(VK_F8,"F8","F8"),
    (VK_F9,"F9","F9"),(VK_F10,"F10","F10"),(VK_F11,"F11","F11"),(VK_F12,"F12","F12"),
    (VK_NUMPAD0,"Numpad0","Num0"),(VK_NUMPAD1,"Numpad1","Num1"),
    (VK_NUMPAD2,"Numpad2","Num2"),(VK_NUMPAD3,"Numpad3","Num3"),
    (VK_NUMPAD4,"Numpad4","Num4"),(VK_NUMPAD5,"Numpad5","Num5"),
    (VK_NUMPAD6,"Numpad6","Num6"),(VK_NUMPAD7,"Numpad7","Num7"),
    (VK_NUMPAD8,"Numpad8","Num8"),(VK_NUMPAD9,"Numpad9","Num9"),
    (VK_ADD,"NumpadAdd","Num+"),(VK_SUBTRACT,"NumpadSubtract","Num-"),
];
fn key_code(name:&str)->Option<u16>{
    KEY_NAMES.iter().find(|(_,n,_)|n.eq_ignore_ascii_case(name)).map(|(code,_,_)|*code)
}
pub(crate) fn key_label(code:u16)->&'static str{
    KEY_NAMES.iter().find(|(k,_,_)|*k==code).map_or("?",|(_,_,label)|*label)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Theme{Vice,Midnight,Classic}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Anchor{Left,Right}

// Keep the first five legacy bits. Vehicle repair (bit 5) is pinned to
// a live GUID; keys/hotwire (bits 9/10) remain session-only experiments.
pub(crate) const ASSIST_KEYS:[&str;8]=["health","stamina","wanted","ammo","vitals",
    "vehicle_unlock","vehicle_alarm","vehicle_start"];
pub(crate) const ASSIST_BITS:[u16;ASSIST_KEYS.len()]=[1,2,4,8,16,64,128,256];
pub(crate) const ASSIST_MASK:u16=0x01DF;
// Match assist::Mode discriminants, including session-only modes. Saving a
// timing preference does not opt a session-only mode into startup restore.
pub(crate) const INTERVAL_KEYS:[&str;12]=["health_interval_ms","stamina_interval_ms","wanted_interval_ms","ammo_interval_ms","vitals_interval_ms","vehicle_repair_interval_ms","vehicle_unlock_interval_ms","vehicle_alarm_interval_ms","vehicle_start_interval_ms","vehicle_keys_interval_ms","vehicle_hotwire_interval_ms","armor_stock_interval_ms"];
pub(crate) const DEFAULT_INTERVALS:[u16;INTERVAL_KEYS.len()]=[500,750,1500,750,4000,2000,250,250,500,250,250,5000];
const INTERVAL_PRESETS:[u16;13]=[250,500,750,1000,1500,2000,3000,4000,5000,7500,10000,15000,30000];
pub(crate) const ARMOR_INTERVAL_INDEX:usize=11;
fn minimum_interval(index:usize)->u16{if index==ARMOR_INTERVAL_INDEX{2000}else{250}}
fn valid_interval(index:usize,ms:u16)->bool{
    index<INTERVAL_KEYS.len()&&(minimum_interval(index)..=30000).contains(&ms)
}
fn next_interval(ms:u16,direction:i32)->u16{
    if direction>0{INTERVAL_PRESETS.into_iter().find(|&v|v>ms).unwrap_or(30000)}
    else if direction<0{INTERVAL_PRESETS.into_iter().rev().find(|&v|v<ms).unwrap_or(250)}
    else{ms}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct AssistProfile{pub mask:u16,pub auto_sync:bool,pub resume_on_switch:bool,pub intervals:[u16;INTERVAL_KEYS.len()]}
impl Default for AssistProfile{
    fn default()->Self{Self{mask:0,auto_sync:false,resume_on_switch:false,intervals:DEFAULT_INTERVALS}}
}
impl AssistProfile{
    fn set(&mut self,mask:u16,on:bool){
        let mask=mask&ASSIST_MASK;
        if on{self.mask|=mask;}else{self.mask&=!mask;}
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct Settings {
    pub enabled:bool,
    pub theme:Theme,
    pub scale_percent:u16,
    pub anchor:Anchor,
    pub assists:AssistProfile,
    pub capture_keys:bool,
    pub repeat_navigation:bool,
    pub repeat_delay_ms:u16,
    pub repeat_interval_ms:u16,
    pub double_confirm_weapon:bool,
    pub double_confirm_spawn:bool,
    pub confirmation_timeout_ms:u16,
    pub keys:[u16;7],
    pub fitness_saved:bool,
    pub fitness_sync:bool,
    pub focus:bool,
    pub forward_teleport:bool,
    pub infinite_clip:bool,
    pub weapon_acquisition:bool,
    pub vehicle_spawn:bool,
    pub nearby_vehicle_lock:bool,
    pub nearby_vehicle_entry:bool,
    pub auto_unlock_ahead:bool,
    pub nearby_vehicle_radius_m:u8,
    pub buffs:bool,
    pub armor_items:bool,
    pub crime_wipe:bool,
    pub crime_wipe_strict_context:bool,
    pub vehicle_tracker:bool,
    pub inventory_items:bool,
    pub weather_extra:bool,
    pub diagnostics:bool,
}
impl Default for Settings {
    fn default()->Self{
        Self{enabled:true,theme:Theme::Vice,scale_percent:100,anchor:Anchor::Left,assists:AssistProfile::default(),
            capture_keys:true,repeat_navigation:true,repeat_delay_ms:350,
            repeat_interval_ms:75,double_confirm_weapon:true,double_confirm_spawn:true,confirmation_timeout_ms:5000,keys:DEFAULT_KEYS,fitness_saved:true,fitness_sync:false,
            focus:false,forward_teleport:true,infinite_clip:true,weapon_acquisition:true,
            vehicle_spawn:true,nearby_vehicle_lock:true,nearby_vehicle_entry:true,auto_unlock_ahead:false,nearby_vehicle_radius_m:6,buffs:true,armor_items:false,crime_wipe:false,crime_wipe_strict_context:true,vehicle_tracker:false,inventory_items:false,weather_extra:false,diagnostics:true}
    }
}
impl Settings {
    pub(crate) fn experiments_off()->Self{Self{fitness_saved:false,focus:false,infinite_clip:false,buffs:false,armor_items:false,weather_extra:false,diagnostics:false,..Self::default()}}
    pub(crate) fn confirmation_timeout(self)->std::time::Duration{
        std::time::Duration::from_millis(u64::from(self.confirmation_timeout_ms))
    }
    pub(crate) fn any(self)->bool{
        self.focus||
        self.infinite_clip||self.buffs||self.armor_items||self.weather_extra||self.diagnostics
    }
}
struct Loaded {settings:Settings,warning:Option<String>}
static LOADED:OnceLock<Loaded>=OnceLock::new();
pub(crate) fn get()->Settings{LOADED.get().map_or_else(Settings::default,|c|c.settings)}
pub(crate) fn warning()->Option<&'static str>{LOADED.get().and_then(|c|c.warning.as_deref())}
// Keep the regular polling menu available for recovery, but never install
// keyboard capture or expose optional features/experiments when the config cannot be trusted.
fn fail(message:impl Into<String>)->Loaded{
    Loaded{settings:Settings{capture_keys:false,forward_teleport:false,vehicle_spawn:false,nearby_vehicle_lock:false,nearby_vehicle_entry:false,weapon_acquisition:false,..Settings::experiments_off()},warning:Some(message.into())}
}
fn parse(data:&str)->Result<Settings,String>{
    if data.len()>LIMIT as usize{return Err("file too large".into());}
    let mut settings=Settings::default();
    let mut section=0u8;
    let mut sections=0u8;
    let mut seen=0u64;
    for (i,line) in data.trim_start_matches('\u{feff}').lines().enumerate(){
        let line=line.trim();
        let err=|why:&str|format!("line {}: {why}",i+1);
        if line.is_empty()||line.starts_with(';')||line.starts_with('#'){continue;}
        if line.starts_with('['){
            section=match line{"[experiments]"=>1,"[menu]"=>2,"[keys]"=>4,"[features]"=>8,"[assists]"=>16,_=>return Err(err("unknown section"))};
            if sections&section!=0{return Err(err("duplicate section"));}
            sections|=section;continue;
        }
        if section==0{return Err(err("expected [menu], [keys], [features], [experiments] or [assists]"));}
        let (key,value)=line.split_once('=').ok_or_else(||err("expected key = value"))?;
        let key=key.trim();
        let value=value.trim();
        let slot=match (section,key){
            (1,"fitness_saved")=>0,(1,"fitness_native")=>1,(1,"focus")=>2,
            // Legacy experiment keys alias the new feature settings. The same
            // slots reject duplicates across the two sections.
            (1|8,"forward_teleport")=>3,(1,"infinite_clip")=>4,
            (1|8,"weapon_acquisition")=>5,(1,"diagnostics")=>6,(1|8,"vehicle_spawn")=>7,
            (2,"enabled")=>8,(2,"capture_keys")=>9,(2,"repeat_navigation")=>10,
            (2,"repeat_delay_ms")=>11,(2,"repeat_interval_ms")=>12,
            (4,name)=>13+KEY_FIELDS.iter().position(|&k|k==name).ok_or_else(||err("unknown key binding"))?,
            (8,"nearby_vehicle_lock")=>20,(8,"nearby_vehicle_radius_m")=>21,(1,"buffs")=>22,
            (8,"nearby_vehicle_entry")=>23,(8,"auto_unlock_ahead")=>58,
            (2,"double_confirm_weapon")=>24,(2,"double_confirm_spawn")=>25,(2,"confirmation_timeout_ms")=>26,(1,"weather_extra")=>27,
            (2,"theme")=>28,(2,"scale_percent")=>29,(2,"anchor")=>30,
            (16,"auto_sync")=>31,
            (1,"armor_items")=>52,
            (16,"resume_on_switch")=>53,
            (1,"crime_wipe")=>54,(1,"crime_wipe_strict_context")=>59,(1,"vehicle_tracker")=>55,(1,"inventory_items")=>56,(1,"fitness_sync")=>57,
            (16,name)=>ASSIST_KEYS.iter().position(|&k|k==name).map(|i|32+i)
                .or_else(||INTERVAL_KEYS.iter().position(|&k|k==name).map(|i|40+i))
                .ok_or_else(||err("unknown saved assist or interval"))?,
            _=>return Err(err("unknown setting")),
        };
        let bit=1u64<<slot;
        if seen&bit!=0{return Err(err("duplicate setting"));}
        seen|=bit;
        let boolean=||match value{"true"=>Ok(true),"false"=>Ok(false),_=>Err(err("expected true or false"))};
        match slot{
            0=>settings.fitness_saved=boolean()?,
            // Retired after a reported system crash. Parse the legacy key
            // to preserve old INIs, but never authorize capture or replay.
            1=>{let _=boolean()?;},
            2=>settings.focus=boolean()?,
            3=>settings.forward_teleport=boolean()?,
            4=>settings.infinite_clip=boolean()?,
            5=>settings.weapon_acquisition=boolean()?,
            6=>settings.diagnostics=boolean()?,
            7=>settings.vehicle_spawn=boolean()?,
            8=>settings.enabled=boolean()?,
            9=>settings.capture_keys=boolean()?,
            10=>settings.repeat_navigation=boolean()?,
            11=>settings.repeat_delay_ms=value.parse::<u16>().ok().filter(|v|(100..=2000).contains(v))
                .ok_or_else(||err("repeat_delay_ms must be 100..2000"))?,
            12=>settings.repeat_interval_ms=value.parse::<u16>().ok().filter(|v|(40..=1000).contains(v))
                .ok_or_else(||err("repeat_interval_ms must be 40..1000"))?,
            20=>settings.nearby_vehicle_lock=boolean()?,
            21=>settings.nearby_vehicle_radius_m=value.parse::<u8>().ok().filter(|v|(2..=12).contains(v))
                .ok_or_else(||err("nearby_vehicle_radius_m must be 2..12"))?,
            22=>settings.buffs=boolean()?,
            23=>settings.nearby_vehicle_entry=boolean()?,
            24=>settings.double_confirm_weapon=boolean()?,
            25=>settings.double_confirm_spawn=boolean()?,
            26=>settings.confirmation_timeout_ms=value.parse::<u16>().ok().filter(|v|(1000..=15000).contains(v))
                .ok_or_else(||err("confirmation_timeout_ms must be 1000..15000"))?,
            27=>settings.weather_extra=boolean()?,
            28=>settings.theme=match value.to_ascii_lowercase().as_str(){
                "vice"=>Theme::Vice,"midnight"=>Theme::Midnight,"classic"=>Theme::Classic,
                _=>return Err(err("theme must be vice, midnight or classic")),
            },
            29=>settings.scale_percent=value.parse::<u16>().ok().filter(|v|(75..=150).contains(v))
                .ok_or_else(||err("scale_percent must be 75..150"))?,
            30=>settings.anchor=match value.to_ascii_lowercase().as_str(){
                "left"=>Anchor::Left,"right"=>Anchor::Right,_=>return Err(err("anchor must be left or right")),
            },
            31=>settings.assists.auto_sync=boolean()?,
            32..=39=>settings.assists.set(ASSIST_BITS[slot-32],boolean()?),
            40..=51=>settings.assists.intervals[slot-40]=value.parse::<u16>().ok().filter(|&v|valid_interval(slot-40,v))
                .ok_or_else(||err("assist interval outside supported range (armor stock: 2000..30000 ms; others: 250..30000 ms)"))?,
            52=>settings.armor_items=boolean()?,
            53=>settings.assists.resume_on_switch=boolean()?,
            54=>settings.crime_wipe=boolean()?,55=>settings.vehicle_tracker=boolean()?,56=>settings.inventory_items=boolean()?,57=>settings.fitness_sync=boolean()?,58=>settings.auto_unlock_ahead=boolean()?,59=>settings.crime_wipe_strict_context=boolean()?,
            _=>settings.keys[slot-13]=key_code(value).ok_or_else(||err("unsupported key name"))?,
        }
    }
    for (i,&key) in settings.keys.iter().enumerate(){
        if settings.keys[..i].contains(&key){return Err("duplicate virtual-key binding".into());}
    }
    Ok(settings)
}
fn read_config(file:fs::File)->Loaded{
    let mut data=String::new();
    if file.take(LIMIT+1).read_to_string(&mut data).is_err(){
        return fail("Config unreadable; capture/optional features OFF");
    }
    match parse(&data){
        Ok(settings)=>Loaded{settings,warning:None},
        Err(e)=>fail(format!("Config {e}; capture/optional features OFF")),
    }
}
fn load_file(path:&Path)->Loaded{
    match fs::File::open(path){
        Ok(file)=>read_config(file),
        Err(e) if e.kind()==io::ErrorKind::NotFound=>{
            // Never replace an existing config. If another instance creates it,
            // read the winner instead of truncating it.
            match fs::OpenOptions::new().write(true).create_new(true).open(path){
                Ok(mut file)=>{
                    if file.write_all(DEFAULT_FILE.as_bytes()).is_err(){
                        return fail("Config creation failed; capture/optional features OFF");
                    }
                    Loaded{settings:Settings::default(),warning:None}
                },
                Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{
                    match fs::File::open(path){Ok(file)=>read_config(file),Err(_)=>fail("Config unreadable; capture/optional features OFF")}
                },
                Err(_)=>fail("Config creation failed; capture/optional features OFF"),
            }
        },
        Err(_)=>fail("Config unreadable; capture/optional features OFF"),
    }
}
// Resolve the real DLL directory once, outside DllMain. All trainer files
// share this root regardless of loader, executable name or working directory.
static DATA_DIR:OnceLock<Option<PathBuf>>=OnceLock::new();
fn dll_directory(dll:&Path)->Option<PathBuf>{
    if !dll.is_absolute()||dll.file_name().is_none(){return None;}
    dll.parent().map(Path::to_owned)
}
fn module_directory(module:usize)->Option<PathBuf>{
    if module==0{return None;}
    let mut buf=vec![0u16;32768];
    let n=unsafe{GetModuleFileNameW(module as _,buf.as_mut_ptr(),buf.len() as u32)} as usize;
    if n==0||n>=buf.len(){return None;}
    dll_directory(&PathBuf::from(OsString::from_wide(&buf[..n])))
}
pub(crate) fn data_directory()->Option<&'static Path>{
    DATA_DIR.get().and_then(|path|path.as_deref())
}
pub(crate) fn data_path(name:&str)->Option<PathBuf>{
    data_directory().map(|dir|dir.join(name))
}
// Called from the successful DXGI factory path or the opt-in hosted
// bootstrap thread, outside DllMain and before starting the UI or
// installing any hooks. Never reload.
pub(crate) fn init(module:usize)->Settings{
    LOADED.get_or_init(||{
        DATA_DIR.get_or_init(||module_directory(module));
        match data_path(FILE_NAME){
            Some(path)=>load_file(&path),
            None=>fail("Trainer DLL directory unavailable; capture/optional features OFF"),
        }
    }).settings
}
// Only explicit successful choices update selected. Safety stops and
// failed native operations never erase the launch profile.
struct ProfileState{
    selected:AssistProfile,saved:AssistProfile,pending:Option<AssistProfile>,
    writable:bool,status:&'static str,
}
impl ProfileState{
    fn new(profile:AssistProfile)->Self{
        Self{selected:profile,saved:profile,pending:None,writable:false,status:"Storage unavailable"}
    }
    fn queue(&mut self){
        if self.writable{self.pending=Some(self.selected);self.status="Saving";}
    }
    fn change(&mut self,mask:u16,on:bool){
        let old=self.selected;
        self.selected.set(mask,on);
        if self.selected!=old&&self.selected.auto_sync{self.queue();}
    }
    // Explicit live snapshot replaces only restorable bits, preserving
    // timing, switch-resume, auto-sync and unrelated configuration.
    fn capture_live(&mut self,mask:u16)->bool{
        if !self.writable{return false;}
        self.selected.mask=mask&ASSIST_MASK;
        self.queue();
        true
    }
    fn interval(&mut self,index:usize,value:u16){
        if !valid_interval(index,value){return;}
        let Some(current)=self.selected.intervals.get_mut(index)else{return;};
        if *current==value{return;}
        *current=value;
        if self.selected.auto_sync{self.queue();}
    }
    fn flip_resume_on_switch(&mut self)->bool{
        self.selected.resume_on_switch=!self.selected.resume_on_switch;
        if self.selected.auto_sync{self.queue();}
        self.selected.resume_on_switch
    }
    fn flip(&mut self,bit:u16)->Option<bool>{
        if bit.count_ones()!=1||bit&ASSIST_MASK!=bit{return None;}
        let on=self.selected.mask&bit==0;
        self.change(bit,on);
        Some(on)
    }
}
static PROFILE:OnceLock<Mutex<ProfileState>>=OnceLock::new();
fn profile()->&'static Mutex<ProfileState>{
    PROFILE.get_or_init(||Mutex::new(ProfileState::new(get().assists)))
}
pub(crate) fn select_assists(mask:u16,on:bool){
    profile().lock().unwrap_or_else(|e|e.into_inner()).change(mask,on);
}
pub(crate) fn toggle_assist_preference(bit:u16)->Option<bool>{
    profile().lock().unwrap_or_else(|e|e.into_inner()).flip(bit)
}
pub(crate) fn selected_assists()->u16{
    profile().lock().unwrap_or_else(|e|e.into_inner()).selected.mask
}
pub(crate) fn assist_intervals()->[u16;INTERVAL_KEYS.len()]{
    profile().lock().unwrap_or_else(|e|e.into_inner()).selected.intervals
}
pub(crate) fn adjust_assist_interval(index:usize,direction:i32){
    let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
    if let Some(&value)=state.selected.intervals.get(index){state.interval(index,next_interval(value,direction).max(minimum_interval(index)));}
}
pub(crate) fn reset_assist_interval(index:usize){
    let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
    if let Some(&value)=DEFAULT_INTERVALS.get(index){state.interval(index,value);}
}
pub(crate) fn profile_writable()->bool{
    profile().lock().unwrap_or_else(|e|e.into_inner()).writable
}
pub(crate) fn resume_on_switch()->bool{
    profile().lock().unwrap_or_else(|e|e.into_inner()).selected.resume_on_switch
}
pub(crate) fn toggle_resume_on_switch()->bool{
    profile().lock().unwrap_or_else(|e|e.into_inner()).flip_resume_on_switch()
}
pub(crate) fn auto_sync()->bool{
    profile().lock().unwrap_or_else(|e|e.into_inner()).selected.auto_sync
}
pub(crate) fn save_toggles()->&'static str{
    let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
    if !state.writable{return "Toggle storage unavailable; check INI.";}
    state.queue();
    "Saving assist preferences and intervals to INI..."
}
pub(crate) fn save_live_toggles(mask:u16)->Result<&'static str,&'static str>{
    let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
    if !state.capture_live(mask){return Err("Toggle storage unavailable; check INI.");}
    Ok("Saving current live assists as startup preferences...")
}
pub(crate) fn toggle_auto_sync()->&'static str{
    let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
    if !state.writable{return "Toggle storage unavailable; check INI.";}
    state.selected.auto_sync=!state.selected.auto_sync;
    // Persist the sync switch itself on either transition.
    state.queue();
    if state.selected.auto_sync{"Auto sync enabled; saving preferences."}
    else{"Auto sync disabled; saving preferences."}
}
pub(crate) fn profile_label()->String{
    let state=profile().lock().unwrap_or_else(|e|e.into_inner());
    let status=if !state.writable||state.status=="Save failed"{state.status}
        else if state.pending.is_some(){"Saving"}
        else if state.selected!=state.saved{"Unsaved"}
        else{state.status};
    format!("{}/{} {}",state.selected.mask.count_ones(),ASSIST_KEYS.len(),status)
}

fn read_profile_file(path:&Path)->io::Result<String>{
    let mut data=String::new();
    fs::File::open(path)?.take(LIMIT+1).read_to_string(&mut data)?;
    if data.len()>LIMIT as usize{return Err(io::Error::new(io::ErrorKind::InvalidData,"INI too large"));}
    Ok(data)
}
const RESUME_FIELD:usize=1+ASSIST_KEYS.len()+INTERVAL_KEYS.len();
fn profile_field(name:&str)->Option<usize>{
    if name=="auto_sync"{Some(0)}
    else if name=="resume_on_switch"{Some(RESUME_FIELD)}
    else{ASSIST_KEYS.iter().position(|&key|key==name).map(|i|i+1)
        .or_else(||INTERVAL_KEYS.iter().position(|&key|key==name).map(|i|i+1+ASSIST_KEYS.len()))}
}
fn profile_value(profile:AssistProfile,index:usize)->String{
    if index==0{profile.auto_sync.to_string()}
    else if index==RESUME_FIELD{profile.resume_on_switch.to_string()}
    else if index<=ASSIST_KEYS.len(){(profile.mask&ASSIST_BITS[index-1]!=0).to_string()}
    else{profile.intervals[index-1-ASSIST_KEYS.len()].to_string()}
}
fn append_profile_fields(out:&mut String,seen:u32,profile:AssistProfile,newline:&str){
    for (i,key) in std::iter::once("auto_sync").chain(ASSIST_KEYS).chain(INTERVAL_KEYS).chain(std::iter::once("resume_on_switch")).enumerate(){
        if seen&(1u32<<i)!=0{continue;}
        if !out.is_empty()&&!out.ends_with('\n'){out.push_str(newline);}
        out.push_str(&format!("{key} = {}{newline}",profile_value(profile,i)));
    }
}
// Change only the managed profile key lines. Preserve all unrelated sections,
// comments, BOM and existing line endings. Validate both input and output.
fn rewrite_profile(data:&str,profile:AssistProfile)->Result<String,String>{
    let settings=parse(data)?;
    let newline=if data.contains("\r\n"){"\r\n"}else{"\n"};
    let mut out=String::new();
    let data=if let Some(rest)=data.strip_prefix('\u{feff}'){out.push('\u{feff}');rest}else{data};
    let mut in_assists=false;
    let mut found=false;
    let mut seen=0u32;
    for line in data.split_inclusive('\n'){
        let trimmed=line.trim();
        if trimmed.starts_with('['){
            if in_assists{append_profile_fields(&mut out,seen,profile,newline);}
            in_assists=trimmed=="[assists]";
            found|=in_assists;
        }
        if in_assists{
            if let Some(index)=trimmed.split_once('=').and_then(|(key,_)|profile_field(key.trim())){
                let ending=if line.ends_with("\r\n"){"\r\n"}else if line.ends_with('\n'){"\n"}else{""};
                let (prefix,_)=line.split_once('=').expect("parsed key");
                // Leave already-correct lines byte-for-byte unchanged.
                let current=trimmed.split_once('=').map(|(_,value)|value.trim());
                let value=profile_value(profile,index);
                if current==Some(value.as_str()){out.push_str(line);}
                else{out.push_str(prefix);out.push_str(&format!("= {value}{ending}"));}
                seen|=1u32<<index;
                continue;
            }
        }
        out.push_str(line);
    }
    if in_assists{append_profile_fields(&mut out,seen,profile,newline);}
    if !found{
        if !out.is_empty()&&out!="\u{feff}"{
            if !out.ends_with('\n'){out.push_str(newline);}
            out.push_str(newline);
        }
        out.push_str("[assists]");
        out.push_str(newline);
        append_profile_fields(&mut out,0,profile,newline);
    }
    if parse(&out)?!=(Settings{assists:profile,..settings}){
        return Err("Profile rewrite changed unrelated settings".into());
    }
    Ok(out)
}
fn write_profile_file(path:&Path,baseline:&str,data:&str)->io::Result<()>{
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default().as_nanos();
    let tmp=path.with_extension(format!("ini.tmp-{}-{nonce}",std::process::id()));
    let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written=file.write_all(data.as_bytes()).and_then(|_|file.sync_all());
    drop(file);
    let result=written.and_then(|_|{
        // Recheck the file after flushing the temporary file. Do not
        // knowingly overwrite external edits or an invalid config.
        if read_profile_file(path)?!=baseline{
            return Err(io::Error::new(io::ErrorKind::WouldBlock,"INI changed"));
        }
        fs::rename(&tmp,path)
    });
    if result.is_err(){let _=fs::remove_file(&tmp);}
    result
}
// The UI thread owns the file. The script dispatcher only updates the
// small preference mutex; no disk I/O or native calls under that mutex.
pub(crate) struct ProfileFile{path:PathBuf,baseline:String}
impl ProfileFile{
    pub(crate) fn load()->Option<Self>{
        if warning().is_some(){return None;}
        let path=data_path(FILE_NAME)?;
        let baseline=read_profile_file(&path).ok()?;
        if parse(&baseline).ok()!=Some(get()){return None;}
        let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
        state.writable=true;
        state.status="Saved";
        Some(Self{path,baseline})
    }
    pub(crate) fn flush(&mut self){
        let requested={
            let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
            if !state.writable{return;}
            state.pending.take()
        };
        let Some(requested)=requested else{return;};
        let current=read_profile_file(&self.path);
        if current.as_deref().ok()!=Some(self.baseline.as_str()){
            let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
            state.writable=false;state.pending=None;
            state.status="INI changed; restart";
            return;
        }
        let result=rewrite_profile(&self.baseline,requested)
            .map_err(|why|io::Error::new(io::ErrorKind::InvalidData,why))
            .and_then(|data|{
                if data!=self.baseline{write_profile_file(&self.path,&self.baseline,&data)?;}
                self.baseline=data;
                Ok(())
            });
        let mut state=profile().lock().unwrap_or_else(|e|e.into_inner());
        match result{
            Ok(())=>{state.saved=requested;state.status=if state.pending.is_some(){"Saving"}else{"Saved"};},
            Err(e)=>{
                state.status="Save failed";
                if e.kind()==io::ErrorKind::WouldBlock{state.writable=false;state.pending=None;state.status="INI changed; restart";}
            },
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn trainer_data_root_follows_the_loaded_dll(){
        let proxy=Path::new(r"C:\Games\Story\dxgi.dll");
        let hosted=Path::new(r"C:\Users\Tester\AppData\Local\darner\mods\vc-menu-vi.dll");
        assert_eq!(dll_directory(proxy).unwrap().join(FILE_NAME),proxy.with_file_name(FILE_NAME));
        assert_eq!(dll_directory(hosted).unwrap().join(FILE_NAME),hosted.with_file_name(FILE_NAME));
        assert!(dll_directory(Path::new("dxgi.dll")).is_none());
        assert!(dll_directory(Path::new(r"C:\")).is_none());
    }
    #[test] fn armor_items_are_an_explicit_opt_in(){
        assert!(!Settings::default().armor_items);
        assert!(!Settings::experiments_off().armor_items);
        assert!(parse("[experiments]\narmor_items=true").unwrap().armor_items);
        assert!(parse("[experiments]\narmor_items=true\narmor_items=false").is_err());
        assert!(!fail("bad").settings.armor_items);
    }
    #[test] fn catalog_is_independent_of_armor_and_off_by_default(){
        assert!(!Settings::default().inventory_items);
        let s=parse("[experiments]\ninventory_items=true").unwrap();
        assert!(s.inventory_items&&!s.armor_items);
        assert!(!fail("bad").settings.inventory_items);
        assert!(parse("[experiments]\ninventory_items=true\ninventory_items=false").is_err());
    }
    #[test] fn law_and_tracker_tools_are_independent_opt_ins(){
        let default=Settings::default();
        assert!(!default.crime_wipe&&!default.vehicle_tracker);
        assert!(default.crime_wipe_strict_context);
        let law=parse("[experiments]\ncrime_wipe=true").unwrap();
        assert!(law.crime_wipe&&!law.vehicle_tracker);
        let tracker=parse("[experiments]\nvehicle_tracker=true").unwrap();
        assert!(!tracker.crime_wipe&&tracker.vehicle_tracker);
        assert!(parse("[experiments]\nvehicle_tracker=true\nvehicle_tracker=false").is_err());
        assert!(!fail("bad").settings.crime_wipe&&!fail("bad").settings.vehicle_tracker);
        let relaxed=parse("[experiments]\ncrime_wipe=true\ncrime_wipe_strict_context=false").unwrap();
        assert!(relaxed.crime_wipe&&!relaxed.crime_wipe_strict_context);
        assert!(law.crime_wipe_strict_context);
        assert!(!parse("[experiments]\ncrime_wipe_strict_context=false").unwrap().crime_wipe);
        assert!(parse("[experiments]\ncrime_wipe_strict_context=maybe").is_err());
        assert!(parse("[experiments]\ncrime_wipe_strict_context=true\ncrime_wipe_strict_context=false").is_err());
        assert!(fail("bad").settings.crime_wipe_strict_context);
    }
    #[test] fn gym_sync_is_an_explicit_opt_in_not_legacy_capture(){
        assert!(!Settings::default().fitness_sync);
        assert!(!Settings::experiments_off().fitness_sync);
        assert!(!fail("bad").settings.fitness_sync);
        assert!(parse("[experiments]\nfitness_sync=true").unwrap().fitness_sync);
        assert!(!parse("[experiments]\nfitness_native=true").unwrap().fitness_sync);
        assert!(parse("[experiments]\nfitness_sync=true\nfitness_sync=false").is_err());
    }
    #[test] fn default_config_enables_all_experiments(){
        assert_eq!(parse(DEFAULT_FILE).unwrap(),Settings::default());
        assert_eq!(parse("").unwrap(),Settings::default());
        assert!(Settings::default().enabled&&Settings::default().capture_keys);
        assert!(Settings::default().any());
        assert!(!Settings::experiments_off().any());
        assert!(Settings::default().vehicle_spawn&&Settings::default().forward_teleport);
    }
    #[test] fn saved_assists_parse_and_preserve_unrelated_ini(){
        let original="\u{feff}; keep me\r\n[menu]\r\ntheme=classic\r\n[assists]\r\n; keep this too\r\nhealth=false\r\n[features]\r\nvehicle_spawn=false";
        let wanted=AssistProfile{mask:0b01001,auto_sync:true,..AssistProfile::default()};
        let data=rewrite_profile(original,wanted).unwrap();
        assert!(data.starts_with("\u{feff}; keep me\r\n[menu]\r\ntheme=classic\r\n"));
        assert!(data.contains("; keep this too\r\nhealth= true\r\n"));
        assert!(data.ends_with("[features]\r\nvehicle_spawn=false"));
        assert_eq!(parse(&data).unwrap(),Settings{theme:Theme::Classic,vehicle_spawn:false,assists:wanted,..Settings::default()});
        assert_eq!(rewrite_profile(&data,wanted).unwrap(),data);
        for old in ["","[keys]\ntoggle=F8","[assists]\nhealth=false","\u{feff}"]{
            assert_eq!(parse(&rewrite_profile(old,wanted).unwrap()).unwrap().assists,wanted);
        }
        assert!(rewrite_profile("[assists]\nhealth=bad",wanted).is_err());
        assert!(parse("[assists]\nhealth=true\nhealth=false").is_err());
        assert!(parse("[assists]\nvehicle_repair=true").is_err());
        assert_eq!(fail("bad").settings.assists,AssistProfile::default());
    }
    #[test] fn vehicle_preferences_round_trip_without_changing_legacy_bits(){
        let legacy="[assists]\nhealth=true\nammo=true\n";
        assert_eq!(parse(legacy).unwrap().assists.mask,9);
        let all=AssistProfile{mask:ASSIST_MASK,auto_sync:true,..AssistProfile::default()};
        let rewritten=rewrite_profile(legacy,all).unwrap();
        for key in ["vehicle_unlock","vehicle_alarm","vehicle_start"]{
            assert!(rewritten.contains(&format!("{key} = true")));
        }
        assert_eq!(parse(&rewritten).unwrap().assists,all);
        assert_eq!(rewrite_profile(&rewritten,all).unwrap(),rewritten);
        assert_eq!(parse("[assists]\nvehicle_start=true").unwrap().assists.mask,256);
        for key in ["vehicle_repair","vehicle_keys","vehicle_hotwire"]{
            assert!(parse(&format!("[assists]\n{key}=true")).is_err());
        }
        assert!(parse("[assists]\nvehicle_unlock=true\nvehicle_unlock=false").is_err());
        let mut state=ProfileState::new(all);
        state.writable=true;
        state.change(ASSIST_MASK,false);
        assert_eq!(state.pending.unwrap().mask,0);
    }
    #[test] fn intervals_round_trip_and_default_on_legacy_ini(){
        let legacy="[assists]\nhealth=true\n";
        assert_eq!(parse(legacy).unwrap().assists.intervals,DEFAULT_INTERVALS);
        let mut profile=parse(legacy).unwrap().assists;
        for (i,value) in profile.intervals.iter_mut().enumerate(){*value=(250+(i as u16)*125).max(minimum_interval(i));}
        let data=rewrite_profile(legacy,profile).unwrap();
        assert_eq!(parse(&data).unwrap().assists,profile);
        assert_eq!(rewrite_profile(&data,profile).unwrap(),data);
        assert_eq!(parse("[assists]\nvehicle_start_interval_ms=30000").unwrap().assists.intervals[8],30000);
        for bad in ["249","30001","-1","no","500.5"]{
            assert!(parse(&format!("[assists]\nhealth_interval_ms={bad}")).is_err());
        }
        assert!(parse("[assists]\nhealth_interval_ms=500\nhealth_interval_ms=750").is_err());
        assert_eq!(next_interval(250,-1),250);
        assert_eq!(next_interval(30000,1),30000);
        assert_eq!(next_interval(600,1),750);
        assert_eq!(next_interval(600,-1),500);
        let mut state=ProfileState::new(profile);
        state.writable=true;
        state.interval(0,1500);
        assert_eq!(state.selected.intervals[0],1500);
        assert!(state.pending.is_none());
        state.selected.auto_sync=true;
        state.interval(10,30000);
        assert_eq!(state.pending.unwrap().intervals[10],30000);
        state.interval(0,100);
        assert_eq!(state.selected.intervals[0],1500);
        assert_eq!(state.selected.mask,1);
    }
    #[test] fn armor_stock_has_a_slower_persisted_interval_but_no_launch_toggle(){
        assert_eq!(parse("").unwrap().assists.intervals[ARMOR_INTERVAL_INDEX],5000);
        let s=parse("[experiments]\narmor_items=true\n[assists]\narmor_stock_interval_ms=2000").unwrap();
        assert!(s.armor_items);
        assert_eq!(s.assists.intervals[ARMOR_INTERVAL_INDEX],2000);
        assert_eq!(s.assists.mask,0);
        assert!(parse("[assists]\narmor_stock_interval_ms=1999").is_err());
        assert!(parse("[assists]\narmor_stock=true").is_err());
        let mut state=ProfileState::new(s.assists);
        state.interval(ARMOR_INTERVAL_INDEX,250);
        assert_eq!(state.selected.intervals[ARMOR_INTERVAL_INDEX],2000);
    }
    #[test] fn character_switch_resume_is_opt_in_and_round_trips(){
        let legacy="[assists]\nhealth=true\n";
        let initial=parse(legacy).unwrap().assists;
        assert!(!initial.resume_on_switch);
        let mut state=ProfileState::new(initial);
        state.writable=true;
        assert!(state.flip_resume_on_switch());
        assert_eq!(state.selected.mask,initial.mask);
        assert!(state.pending.is_none());
        let data=rewrite_profile(legacy,state.selected).unwrap();
        assert_eq!(parse(&data).unwrap().assists,state.selected);
        assert_eq!(rewrite_profile(&data,state.selected).unwrap(),data);
        assert!(data.contains("resume_on_switch = true"));
        state.selected.auto_sync=true;
        assert!(!state.flip_resume_on_switch());
        assert!(!state.pending.unwrap().resume_on_switch);
        assert!(parse("[assists]\nresume_on_switch=maybe").is_err());
        assert!(parse("[assists]\nresume_on_switch=true\nresume_on_switch=false").is_err());
    }
    #[test] fn profile_sync_tracks_explicit_choices_only(){
        let mut state=ProfileState::new(AssistProfile::default());
        state.writable=true;
        state.change(1,true);
        assert_eq!(state.selected.mask,1);
        assert_eq!(state.saved.mask,0);
        assert!(state.pending.is_none());
        state.queue();
        assert_eq!(state.pending.unwrap().mask,1);
        state.selected.auto_sync=true;
        state.change(8,true);
        assert_eq!(state.pending.unwrap().mask,9);
        state.change(32,true); // vehicle repair is not persisted.
        assert_eq!(state.selected.mask,9);
        state.change(ASSIST_MASK,false);
        assert_eq!(state.pending.unwrap().mask,0);
    }
    #[test] fn capture_live_preset_excludes_session_modes_and_preserves_settings(){
        let original=AssistProfile{mask:1,auto_sync:false,resume_on_switch:true,..AssistProfile::default()};
        let mut state=ProfileState::new(original);
        assert!(!state.capture_live(u16::MAX));
        assert_eq!(state.selected,original);
        assert!(state.pending.is_none());
        state.writable=true;
        assert!(state.capture_live(8|32|512|1024|2048));
        assert_eq!(state.selected.mask,8);
        assert_eq!(state.selected.intervals,original.intervals);
        assert_eq!(state.selected.auto_sync,original.auto_sync);
        assert_eq!(state.selected.resume_on_switch,original.resume_on_switch);
        assert_eq!(state.saved,original);
        assert_eq!(state.pending,Some(state.selected));
        assert!(state.capture_live(0));
        assert_eq!(state.pending.unwrap().mask,0);
    }
    #[test] fn preference_edit_only_changes_the_selected_profile(){
        let original=AssistProfile{mask:1,auto_sync:false,..AssistProfile::default()};
        let mut state=ProfileState::new(original);
        state.writable=true;
        assert_eq!(state.flip(1),Some(false));
        assert_eq!(state.flip(8),Some(true));
        assert_eq!(state.flip(32),None);
        assert_eq!(state.flip(3),None);
        assert_eq!(state.flip(0),None);
        assert_eq!(state.selected.mask,8);
        assert_eq!(state.saved,original);
        assert!(state.pending.is_none());
        state.selected.auto_sync=true;
        assert_eq!(state.flip(8),Some(false));
        assert_eq!(state.pending.unwrap().mask,0);
    }
    #[test] fn profile_write_refuses_external_changes(){
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("vc-menu-vi-profile-{}-{nonce}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join(FILE_NAME);
        let old="[menu]\ntheme=vice\n";
        let data=rewrite_profile(old,AssistProfile{mask:1,auto_sync:false,..AssistProfile::default()}).unwrap();
        fs::write(&path,old).unwrap();
        write_profile_file(&path,old,&data).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(),data);
        fs::write(&path,"[menu]\ntheme=classic\n").unwrap();
        assert!(write_profile_file(&path,&data,old).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(),"[menu]\ntheme=classic\n");
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test] fn appearance_defaults_and_validation(){
        let defaults=Settings::default();
        assert_eq!((defaults.theme,defaults.scale_percent,defaults.anchor),(Theme::Vice,100,Anchor::Left));
        let s=parse("[menu]\ntheme=Midnight\nscale_percent=125\nanchor=RIGHT").unwrap();
        assert_eq!((s.theme,s.scale_percent,s.anchor),(Theme::Midnight,125,Anchor::Right));
        assert_eq!(parse("[menu]\ntheme=classic\nscale_percent=75").unwrap().theme,Theme::Classic);
        assert_eq!(parse("[menu]\nscale_percent=150").unwrap().scale_percent,150);
        for data in [
            "[menu]\nscale_percent=74","[menu]\nscale_percent=151","[menu]\nscale_percent=1.5",
            "[menu]\ntheme=unknown","[menu]\nanchor=middle","[menu]\ntheme=vice\ntheme=classic",
            "[features]\nscale_percent=100","[menu]\nanchor=left\nanchor=right",
        ]{assert!(parse(data).is_err(),"{data}");}
        let recovered=fail("invalid").settings;
        assert_eq!((recovered.theme,recovered.scale_percent,recovered.anchor),(Theme::Vice,100,Anchor::Left));
    }
    #[test] fn additional_weather_is_explicit_opt_in(){
        assert!(!Settings::default().weather_extra);
        assert!(!Settings::experiments_off().weather_extra);
        assert!(parse("[experiments]\nweather_extra=true").unwrap().weather_extra);
        assert!(!parse("[experiments]\nweather_extra=false").unwrap().weather_extra);
        assert!(parse("[features]\nweather_extra=true").is_err());
        assert!(parse("[experiments]\nweather_extra=true\nweather_extra=false").is_err());
        assert!(parse("[experiments]\nweather_extra=1").is_err());
        assert!(!fail("invalid").settings.weather_extra);
    }
    #[test] fn retired_capture_flag_is_accepted_but_has_no_effect(){
        assert_eq!(parse("[experiments]\nfitness_native=true").unwrap(),Settings::default());
        assert_eq!(parse("[experiments]\nfitness_native=false").unwrap(),Settings::default());
        let off="[experiments]\nfitness_saved=false\nfocus=false\ninfinite_clip=false\nbuffs=false\ndiagnostics=false\nfitness_native=true";
        assert_eq!(parse(off).unwrap(),Settings::experiments_off());
        assert!(!parse(off).unwrap().any());
        assert!(parse("[experiments]\nfitness_native=true\nfitness_native=false").is_err());
    }
    #[test] fn independent_settings_and_bom(){
        let s=parse("\u{feff};comment\r\n[experiments]\r\nfocus = true\r\nfitness_saved = false\r\n").unwrap();
        assert_eq!(s,Settings{fitness_saved:false,focus:true,..Settings::default()});
        assert!(s.any());
        assert!(parse("[experiments]\nweapon_acquisition=true").unwrap().weapon_acquisition);
        assert!(parse("[experiments]\ndiagnostics=true").unwrap().diagnostics);
        assert!(parse("[experiments]\nvehicle_spawn=true").unwrap().vehicle_spawn);
    }
    #[test] fn menu_settings_are_independent_and_legacy_ini_still_works(){
        let old=parse("[experiments]\nfocus=true\n").unwrap();
        assert!(old.enabled&&old.capture_keys&&old.focus);
        let polling=parse("[menu]\ncapture_keys=false\n").unwrap();
        assert!(polling.enabled&&!polling.capture_keys&&polling.any());
        let disabled=parse("[experiments]\nvehicle_spawn=true\n[menu]\nenabled=false\ncapture_keys=false\n").unwrap();
        assert!(!disabled.enabled&&!disabled.capture_keys&&disabled.vehicle_spawn);
        let reversed=parse("[menu]\nenabled=true\n[experiments]\nfocus=true\n").unwrap();
        assert!(reversed.enabled&&reversed.capture_keys&&reversed.focus);
    }
    #[test] fn independent_confirmation_settings_and_bounds(){
        let defaults=Settings::default();
        assert!(defaults.double_confirm_weapon&&defaults.double_confirm_spawn);
        assert_eq!(defaults.confirmation_timeout_ms,5000);
        let s=parse("[menu]\ndouble_confirm_weapon=false\nconfirmation_timeout_ms=3000").unwrap();
        assert!(!s.double_confirm_weapon&&s.double_confirm_spawn);
        assert_eq!(s.confirmation_timeout(),std::time::Duration::from_secs(3));
        let s=parse("[menu]\ndouble_confirm_spawn=false").unwrap();
        assert!(s.double_confirm_weapon&&!s.double_confirm_spawn);
        for data in [
            "[menu]\nconfirmation_timeout_ms=999",
            "[menu]\nconfirmation_timeout_ms=15001",
            "[menu]\ndouble_confirm_weapon=0",
            "[menu]\ndouble_confirm_spawn=true\ndouble_confirm_spawn=false",
            "[features]\ndouble_confirm_spawn=false",
        ]{assert!(parse(data).is_err(),"{data}");}
        assert!(fail("invalid").settings.double_confirm_weapon);
        assert!(fail("invalid").settings.double_confirm_spawn);
    }
    #[test] fn configurable_keys_and_repeat_settings(){
        let s=parse("[keys]\ntoggle=f8\nup=Numpad8\ndown=Numpad2\nleft=Numpad4\nright=Numpad6\nconfirm=Numpad5\nback=Numpad0\n[menu]\nrepeat_navigation=false\nrepeat_delay_ms=600\nrepeat_interval_ms=120\n").unwrap();
        assert_eq!(s.keys,[VK_F8,VK_NUMPAD8,VK_NUMPAD2,VK_NUMPAD4,VK_NUMPAD6,VK_NUMPAD5,VK_NUMPAD0]);
        assert!(!s.repeat_navigation);
        assert_eq!((s.repeat_delay_ms,s.repeat_interval_ms),(600,120));
        let one=parse("[keys]\ntoggle=F10").unwrap();
        assert_eq!(one.keys[0],VK_F10);
        assert_eq!(&one.keys[1..],&DEFAULT_KEYS[1..]);
        assert_eq!(key_label(VK_F10),"F10");
        assert_eq!(key_label(VK_NUMPAD5),"Num5");
        assert_eq!(parse("[keys]\nup=Down\ndown=Up").unwrap().keys[1..3],[VK_DOWN,VK_UP]);
    }
    #[test] fn acquisition_is_a_regular_feature_with_legacy_alias(){
        let off=Settings::experiments_off();
        assert!(off.weapon_acquisition&&!off.any());
        assert!(!parse("[features]\nweapon_acquisition=false").unwrap().weapon_acquisition);
        assert!(!parse("[experiments]\nweapon_acquisition=false").unwrap().weapon_acquisition);
        assert!(parse("[features]\nweapon_acquisition=true\n[experiments]\nweapon_acquisition=false").is_err());
    }
    #[test] fn regular_features_and_legacy_aliases(){
        let off=parse("[features]\nvehicle_spawn=false\nforward_teleport=false\n").unwrap();
        assert!(!off.vehicle_spawn&&!off.forward_teleport&&off.any());
        let legacy=parse("[experiments]\nvehicle_spawn=false\nforward_teleport=true\n").unwrap();
        assert!(!legacy.vehicle_spawn&&legacy.forward_teleport&&legacy.any());
        let mixed=parse("[features]\nvehicle_spawn=true\n[experiments]\nforward_teleport=false\nfocus=true").unwrap();
        assert!(mixed.vehicle_spawn&&!mixed.forward_teleport&&mixed.any());
        assert!(parse("[features]\nvehicle_spawn=true\n[experiments]\nvehicle_spawn=false").is_err());
        assert!(parse("[features]\nfocus=true").is_err());
    }
    #[test] fn ahead_unlock_is_explicit_opt_in(){
        assert!(!Settings::default().auto_unlock_ahead);
        assert!(parse("[features]\nauto_unlock_ahead=true").unwrap().auto_unlock_ahead);
        assert!(!parse("[features]\nauto_unlock_ahead=false").unwrap().auto_unlock_ahead);
        assert!(parse("[features]\nauto_unlock_ahead=true\nauto_unlock_ahead=false").is_err());
        assert!(parse("[features]\nauto_unlock_ahead=maybe").is_err());
        assert!(!fail("invalid").settings.auto_unlock_ahead);
    }
    #[test] fn nearby_entry_is_independent_of_lock_and_experiments(){
        let defaults=Settings::default();
        assert!(defaults.nearby_vehicle_entry);
        assert!(Settings::experiments_off().nearby_vehicle_entry);
        let lock_off=parse("[features]\nnearby_vehicle_lock=false").unwrap();
        assert!(!lock_off.nearby_vehicle_lock&&lock_off.nearby_vehicle_entry);
        let entry_off=parse("[features]\nnearby_vehicle_entry=false").unwrap();
        assert!(!entry_off.nearby_vehicle_entry&&entry_off.nearby_vehicle_lock);
        assert!(parse("[features]\nnearby_vehicle_entry=maybe").is_err());
        assert!(!fail("invalid").settings.nearby_vehicle_entry);
    }
    #[test] fn nearby_lock_and_buffs_settings_are_independent(){
        let defaults=Settings::default();
        assert!(defaults.nearby_vehicle_lock&&defaults.buffs);
        assert_eq!(defaults.nearby_vehicle_radius_m,6);
        let s=parse("[features]\nnearby_vehicle_lock=false\nnearby_vehicle_radius_m=12\n[experiments]\nbuffs=true").unwrap();
        assert!(!s.nearby_vehicle_lock&&s.buffs&&s.any());
        assert_eq!(s.nearby_vehicle_radius_m,12);
        assert!(parse("[features]\nnearby_vehicle_radius_m=1").is_err());
        assert!(parse("[features]\nnearby_vehicle_radius_m=13").is_err());
        assert!(parse("[experiments]\nbuffs=true\nbuffs=false").is_err());
        assert!(parse("[features]\nbuffs=true").is_err());
    }
    #[test] fn reject_entire_invalid_config(){
        for data in [
            "focus=true","[wrong]\nfocus=true",
            "[experiments]\nfocus=true\nfocus=false",
            "[experiments]\nfocus=true\nunknown=true",
            "[experiments]\nfocus=yes","[experiments]\nfocus=true\n[experiments]",
            "[experiments]\nfitness_saved",
            "[menu]\nenabled=0",
            "[menu]\ncapture_keys=false\ncapture_keys=true",
            "[menu]\nenabled=false\n[menu]",
            "[menu]\nfocus=true",
            "[experiments]\nenabled=false",
            "[menu]\ncapture_keys=false\n[experiments]\nunknown=true",
            "[keys]\ntoggle=Up",
            "[keys]\ntoggle=F8\nconfirm=f8",
            "[keys]\ntoggle=F8\ntoggle=F9",
            "[keys]\ntoggle=Shift",
            "[keys]\ntoggle=A",
            "[keys]\ntoggle=0x2D",
            "[keys]\nunknown=F8",
            "[keys]\n[keys]",
            "[menu]\nrepeat_delay_ms=99",
            "[menu]\nrepeat_delay_ms=2001",
            "[menu]\nrepeat_interval_ms=39",
            "[menu]\nrepeat_interval_ms=1001",
            "[menu]\nrepeat_navigation=0",
        ]{assert!(parse(data).is_err(),"{data}");}
        assert!(parse(&" ".repeat(8193)).is_err());
    }
    #[test] fn create_missing_preserve_invalid_file(){
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("vc-menu-vi-config-{}-{nonce}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join(FILE_NAME);
        let first=load_file(&path);
        assert_eq!(first.settings,Settings::default());
        assert!(first.warning.is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(),DEFAULT_FILE);
        let bad="[experiments]\nfocus=true\nunknown=true\n";
        fs::write(&path,bad).unwrap();
        let invalid=load_file(&path);
        assert!(!invalid.settings.any());
        assert!(invalid.settings.enabled&&!invalid.settings.capture_keys);
        assert!(!invalid.settings.vehicle_spawn&&!invalid.settings.forward_teleport&&!invalid.settings.nearby_vehicle_lock&&!invalid.settings.buffs&&!invalid.settings.weapon_acquisition);
        assert!(invalid.warning.is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(),bad);
        fs::remove_dir_all(dir).unwrap();
    }
}
