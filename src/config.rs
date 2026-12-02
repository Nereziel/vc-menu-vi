//! Optional, immutable, fail-closed experiment settings. No game addresses.
use std::{fs,io::{self,Read,Write},path::Path,sync::OnceLock};

pub(crate) const FILE_NAME:&str="vc-menu-vi.ini";
const DEFAULT_FILE:&str=include_str!("../vc-menu-vi.ini");
const LIMIT:u64=8192;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct Settings {
    pub fitness_saved:bool,
    pub fitness_native:bool,
    pub focus:bool,
    pub forward_teleport:bool,
    pub infinite_clip:bool,
    pub weapon_acquisition:bool,
    pub vehicle_spawn:bool,
    pub diagnostics:bool,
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
fn fail(message:impl Into<String>)->Loaded{Loaded{settings:Settings::default(),warning:Some(message.into())}}
fn parse(data:&str)->Result<Settings,String>{
    if data.len()>LIMIT as usize{return Err("file too large".into());}
    let mut settings=Settings::default();
    let mut section=false;
    let mut seen=0u8;
    for (i,line) in data.trim_start_matches('\u{feff}').lines().enumerate(){
        let line=line.trim();
        let err=|why:&str|format!("line {}: {why}",i+1);
        if line.is_empty()||line.starts_with(';')||line.starts_with('#'){continue;}
        if line=="[experiments]"{
            if section{return Err(err("duplicate section"));}
            section=true;continue;
        }
        if !section{return Err(err("expected [experiments]"));}
        let (key,value)=line.split_once('=').ok_or_else(||err("expected key = true/false"))?;
        let (bit,field)=match key.trim(){
            "fitness_saved"=>(1,&mut settings.fitness_saved),
            "fitness_native"=>(2,&mut settings.fitness_native),
            "focus"=>(4,&mut settings.focus),
            "forward_teleport"=>(8,&mut settings.forward_teleport),
            "infinite_clip"=>(16,&mut settings.infinite_clip),
            "weapon_acquisition"=>(32,&mut settings.weapon_acquisition),
            "diagnostics"=>(64,&mut settings.diagnostics),
            "vehicle_spawn"=>(128,&mut settings.vehicle_spawn),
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
        return fail("Config unreadable; experiments OFF");
    }
    match parse(&data){
        Ok(settings)=>Loaded{settings,warning:None},
        Err(e)=>fail(format!("Config {e}; experiments OFF")),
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
                        return fail("Config creation failed; experiments OFF");
                    }
                    Loaded{settings:Settings::default(),warning:None}
                },
                Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{
                    match fs::File::open(path){Ok(file)=>read_config(file),Err(_)=>fail("Config unreadable; experiments OFF")}
                },
                Err(_)=>fail("Config creation failed; experiments OFF"),
            }
        },
        Err(_)=>fail("Config unreadable; experiments OFF"),
    }
}
// Called on the UI thread before the first native initialization. Do not
// reload during gameplay: an observer or persistent test flag can be active.
pub(crate) fn init(){
    LOADED.get_or_init(||match std::env::current_exe(){
        Ok(host)=>load_file(&host.with_file_name(FILE_NAME)),
        Err(_)=>fail("Config host path unavailable; experiments OFF"),
    });
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn default_config_is_all_off(){
        assert_eq!(parse(DEFAULT_FILE).unwrap(),Settings::default());
        assert!(!parse("").unwrap().any());
    }
    #[test] fn independent_settings_and_bom(){
        let s=parse("\u{feff};comment\r\n[experiments]\r\nfocus = true\r\nfitness_saved = false\r\n").unwrap();
        assert_eq!(s,Settings{focus:true,..Settings::default()});
        assert!(s.any());
        assert!(parse("[experiments]\nweapon_acquisition=true").unwrap().weapon_acquisition);
        assert!(parse("[experiments]\ndiagnostics=true").unwrap().diagnostics);
        assert!(parse("[experiments]\nvehicle_spawn=true").unwrap().vehicle_spawn);
    }
    #[test] fn reject_entire_invalid_config(){
        for data in [
            "focus=true","[wrong]\nfocus=true",
            "[experiments]\nfocus=true\nfocus=false",
            "[experiments]\nfocus=true\nunknown=true",
            "[experiments]\nfocus=yes","[experiments]\nfocus=true\n[experiments]",
            "[experiments]\nfitness_saved",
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
        assert!(invalid.warning.is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(),bad);
        fs::remove_dir_all(dir).unwrap();
    }
}
