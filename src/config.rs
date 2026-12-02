//! Immutable startup settings; experimental actions remain opt-in. No game addresses.
use std::{ffi::OsString,fs,io::{self,Read,Write},os::windows::ffi::OsStringExt,path::{Path,PathBuf},sync::OnceLock};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

pub(crate) const FILE_NAME:&str="vc-menu-vi.ini";
const DEFAULT_FILE:&str=include_str!("../vc-menu-vi.ini");
const LIMIT:u64=8192;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct Settings {
    pub enabled:bool,
    pub capture_keys:bool,
    pub fitness_saved:bool,
    pub fitness_native:bool,
    pub focus:bool,
    pub forward_teleport:bool,
    pub infinite_clip:bool,
    pub weapon_acquisition:bool,
    pub vehicle_spawn:bool,
    pub diagnostics:bool,
}
impl Default for Settings {
    fn default()->Self{
        Self{enabled:true,capture_keys:true,fitness_saved:false,fitness_native:false,
            focus:false,forward_teleport:false,infinite_clip:false,weapon_acquisition:false,
            vehicle_spawn:false,diagnostics:false}
    }
}
impl Settings {
    pub(crate) fn any(self)->bool{
        self.fitness_saved||self.fitness_native||self.focus||self.forward_teleport||
        self.infinite_clip||self.weapon_acquisition||self.vehicle_spawn||self.diagnostics
    }
}
struct Loaded {settings:Settings,warning:Option<String>}
static LOADED:OnceLock<Loaded>=OnceLock::new();
pub(crate) fn get()->Settings{LOADED.get().map_or_else(Settings::default,|c|c.settings)}
pub(crate) fn warning()->Option<&'static str>{LOADED.get().and_then(|c|c.warning.as_deref())}
// Keep the regular polling menu available for recovery, but never install
// keyboard capture or expose experiments when the config cannot be trusted.
fn fail(message:impl Into<String>)->Loaded{
    Loaded{settings:Settings{capture_keys:false,..Settings::default()},warning:Some(message.into())}
}
fn parse(data:&str)->Result<Settings,String>{
    if data.len()>LIMIT as usize{return Err("file too large".into());}
    let mut settings=Settings::default();
    let mut section=0u8;
    let mut sections=0u8;
    let mut seen=0u16;
    for (i,line) in data.trim_start_matches('\u{feff}').lines().enumerate(){
        let line=line.trim();
        let err=|why:&str|format!("line {}: {why}",i+1);
        if line.is_empty()||line.starts_with(';')||line.starts_with('#'){continue;}
        if line.starts_with('['){
            section=match line{"[experiments]"=>1,"[menu]"=>2,_=>return Err(err("unknown section"))};
            if sections&section!=0{return Err(err("duplicate section"));}
            sections|=section;continue;
        }
        if section==0{return Err(err("expected [menu] or [experiments]"));}
        let (key,value)=line.split_once('=').ok_or_else(||err("expected key = true/false"))?;
        let (bit,field)=match (section,key.trim()){
            (1,"fitness_saved")=>(1,&mut settings.fitness_saved),
            (1,"fitness_native")=>(2,&mut settings.fitness_native),
            (1,"focus")=>(4,&mut settings.focus),
            (1,"forward_teleport")=>(8,&mut settings.forward_teleport),
            (1,"infinite_clip")=>(16,&mut settings.infinite_clip),
            (1,"weapon_acquisition")=>(32,&mut settings.weapon_acquisition),
            (1,"diagnostics")=>(64,&mut settings.diagnostics),
            (1,"vehicle_spawn")=>(128,&mut settings.vehicle_spawn),
            (2,"enabled")=>(256,&mut settings.enabled),
            (2,"capture_keys")=>(512,&mut settings.capture_keys),
            _=>return Err(err("unknown setting")),
        };
        if seen&bit!=0{return Err(err("duplicate setting"));}
        seen|=bit;
        *field=match value.trim(){"true"=>true,"false"=>false,_=>return Err(err("expected true or false"))};
    }
    Ok(settings)
}
fn read_config(file:fs::File)->Loaded{
    let mut data=String::new();
    if file.take(LIMIT+1).read_to_string(&mut data).is_err(){
        return fail("Config unreadable; capture/experiments OFF");
    }
    match parse(&data){
        Ok(settings)=>Loaded{settings,warning:None},
        Err(e)=>fail(format!("Config {e}; capture/experiments OFF")),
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
                        return fail("Config creation failed; capture/experiments OFF");
                    }
                    Loaded{settings:Settings::default(),warning:None}
                },
                Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{
                    match fs::File::open(path){Ok(file)=>read_config(file),Err(_)=>fail("Config unreadable; capture/experiments OFF")}
                },
                Err(_)=>fail("Config creation failed; capture/experiments OFF"),
            }
        },
        Err(_)=>fail("Config unreadable; capture/experiments OFF"),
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
        None=>fail("Config proxy path unavailable; capture/experiments OFF"),
    }).settings
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn default_config_keeps_menu_and_capture_on_but_experiments_off(){
        assert_eq!(parse(DEFAULT_FILE).unwrap(),Settings::default());
        assert_eq!(parse("").unwrap(),Settings::default());
        assert!(Settings::default().enabled&&Settings::default().capture_keys);
        assert!(!Settings::default().any());
    }
    #[test] fn independent_settings_and_bom(){
        let s=parse("\u{feff};comment\r\n[experiments]\r\nfocus = true\r\nfitness_saved = false\r\n").unwrap();
        assert_eq!(s,Settings{focus:true,..Settings::default()});
        assert!(s.any());
        assert!(parse("[experiments]\nweapon_acquisition=true").unwrap().weapon_acquisition);
        assert!(parse("[experiments]\ndiagnostics=true").unwrap().diagnostics);
        assert!(parse("[experiments]\nvehicle_spawn=true").unwrap().vehicle_spawn);
    }
    #[test] fn menu_settings_are_independent_and_legacy_ini_still_works(){
        let old=parse("[experiments]\nfocus=true\n").unwrap();
        assert!(old.enabled&&old.capture_keys&&old.focus);
        let polling=parse("[menu]\ncapture_keys=false\n").unwrap();
        assert!(polling.enabled&&!polling.capture_keys&&!polling.any());
        let disabled=parse("[experiments]\nvehicle_spawn=true\n[menu]\nenabled=false\ncapture_keys=false\n").unwrap();
        assert!(!disabled.enabled&&!disabled.capture_keys&&disabled.vehicle_spawn);
        let reversed=parse("[menu]\nenabled=true\n[experiments]\nfocus=true\n").unwrap();
        assert!(reversed.enabled&&reversed.capture_keys&&reversed.focus);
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
        assert!(invalid.warning.is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(),bad);
        fs::remove_dir_all(dir).unwrap();
    }
}
