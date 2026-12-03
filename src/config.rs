//! Immutable startup settings; experimental actions are available by default. No game addresses.
use std::{ffi::OsString,fs,io::{self,Read,Write},os::windows::ffi::OsStringExt,path::{Path,PathBuf},sync::OnceLock};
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

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct Settings {
    pub enabled:bool,
    pub theme:Theme,
    pub scale_percent:u16,
    pub anchor:Anchor,
    pub capture_keys:bool,
    pub repeat_navigation:bool,
    pub repeat_delay_ms:u16,
    pub repeat_interval_ms:u16,
    pub double_confirm_weapon:bool,
    pub double_confirm_spawn:bool,
    pub confirmation_timeout_ms:u16,
    pub keys:[u16;7],
    pub fitness_saved:bool,
    pub focus:bool,
    pub forward_teleport:bool,
    pub infinite_clip:bool,
    pub weapon_acquisition:bool,
    pub vehicle_spawn:bool,
    pub nearby_vehicle_lock:bool,
    pub nearby_vehicle_entry:bool,
    pub nearby_vehicle_radius_m:u8,
    pub buffs:bool,
    pub weather_extra:bool,
    pub diagnostics:bool,
}
impl Default for Settings {
    fn default()->Self{
        Self{enabled:true,theme:Theme::Vice,scale_percent:100,anchor:Anchor::Left,
            capture_keys:true,repeat_navigation:true,repeat_delay_ms:350,
            repeat_interval_ms:75,double_confirm_weapon:true,double_confirm_spawn:true,confirmation_timeout_ms:5000,keys:DEFAULT_KEYS,fitness_saved:true,
            focus:true,forward_teleport:true,infinite_clip:true,weapon_acquisition:true,
            vehicle_spawn:true,nearby_vehicle_lock:true,nearby_vehicle_entry:true,nearby_vehicle_radius_m:6,buffs:true,weather_extra:false,diagnostics:true}
    }
}
impl Settings {
    pub(crate) fn experiments_off()->Self{Self{fitness_saved:false,focus:false,infinite_clip:false,buffs:false,weather_extra:false,diagnostics:false,..Self::default()}}
    pub(crate) fn confirmation_timeout(self)->std::time::Duration{
        std::time::Duration::from_millis(u64::from(self.confirmation_timeout_ms))
    }
    pub(crate) fn any(self)->bool{
        self.fitness_saved||self.focus||
        self.infinite_clip||self.buffs||self.weather_extra||self.diagnostics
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
    let mut seen=0u32;
    for (i,line) in data.trim_start_matches('\u{feff}').lines().enumerate(){
        let line=line.trim();
        let err=|why:&str|format!("line {}: {why}",i+1);
        if line.is_empty()||line.starts_with(';')||line.starts_with('#'){continue;}
        if line.starts_with('['){
            section=match line{"[experiments]"=>1,"[menu]"=>2,"[keys]"=>4,"[features]"=>8,_=>return Err(err("unknown section"))};
            if sections&section!=0{return Err(err("duplicate section"));}
            sections|=section;continue;
        }
        if section==0{return Err(err("expected [menu], [keys], [features] or [experiments]"));}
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
            (8,"nearby_vehicle_entry")=>23,
            (2,"double_confirm_weapon")=>24,(2,"double_confirm_spawn")=>25,(2,"confirmation_timeout_ms")=>26,(1,"weather_extra")=>27,
            (2,"theme")=>28,(2,"scale_percent")=>29,(2,"anchor")=>30,
            _=>return Err(err("unknown setting")),
        };
        let bit=1u32<<slot;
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
// Use the actual loaded proxy path, not the working directory or host EXE.
// The smoke test can then use an isolated copy without touching the user's INI.
fn config_path(module:usize)->Option<PathBuf>{
    if module==0{return None;}
    let mut buf=vec![0u16;32768];
    let n=unsafe{GetModuleFileNameW(module as _,buf.as_mut_ptr(),buf.len() as u32)} as usize;
    if n==0||n>=buf.len(){return None;}
    let dll=PathBuf::from(OsString::from_wide(&buf[..n]));
    Some(dll.with_file_name(FILE_NAME))
}
// Called after successful DXGI factory forwarding, outside DllMain and before
// pinning the proxy, starting the UI, or installing any hooks. Never reload.
pub(crate) fn init(module:usize)->Settings{
    LOADED.get_or_init(||match config_path(module){
        Some(path)=>load_file(&path),
        None=>fail("Config proxy path unavailable; capture/optional features OFF"),
    }).settings
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn default_config_enables_all_experiments(){
        assert_eq!(parse(DEFAULT_FILE).unwrap(),Settings::default());
        assert_eq!(parse("").unwrap(),Settings::default());
        assert!(Settings::default().enabled&&Settings::default().capture_keys);
        assert!(Settings::default().any());
        assert!(!Settings::experiments_off().any());
        assert!(Settings::default().vehicle_spawn&&Settings::default().forward_teleport);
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
        assert_eq!(s,Settings{fitness_saved:false,..Settings::default()});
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
