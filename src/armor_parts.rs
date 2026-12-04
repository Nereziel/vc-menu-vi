//! The six existing per-ped vital handlers, independently associated with
//! CArmourPart by Project Mandy (cdbcb143ed27ddfdcfff3a9cceaa0e408e4fe84b).
//! Only the existing scanned native path is called. The upstream RVAs and
//! SHA-256 values below are read-only evidence for the diagnostic label.
use crate::native::{self,Player,Session};
use std::sync::{Mutex,OnceLock};
use std::time::{Duration,Instant};
use windows_sys::Win32::Security::Cryptography::{BCryptHash,BCRYPT_SHA256_ALG_HANDLE};

const HEALTH:u64=0x158C3F087DC97878;
const GET:u64=0x8A0D044446E8FB87;
const MAX:u64=0x9B2B5774602469A3;
const SET:u64=0xC3357AF4A6E5DEC9;
const LIMIT:f32=100_000.0;
const READ:&[u64]=&[HEALTH,GET,MAX];
const WRITE:&[u64]=&[HEALTH,GET,MAX,SET];
const SAMPLE_AGE:Duration=Duration::from_secs(10);
const BINDINGS:[(u64,u32);3]=[(GET,0x04BC_B960),(MAX,0x04BC_D1B0),(SET,0x04BD_79E0)];
const EVIDENCE:[(u32,usize,&str);5]=[
    (0x0596_A020,77,"917ce3f977adf9414462590d76696b8a62bf2d68880c093613797f66b5dc29c3"),
    (0x04BB_7960,45,"5c07629c95770ecb2cc1ce9130cc33dedc8cb46cf9c81e88fbdfb08b926a70ac"),
    (0x013A_DB60,17,"58f670b5845ae7eaae4470f2884d9b8141dbbc05e3250efae1ef2746740a0274"),
    (0x02B8_4B60,61,"142d34bc7955ac003e8d04b84b62b07f2d9ef89b4ad298ed74827765e671f8f6"),
    (0x02B8_4BA0,206,"11de69875be6c52a49c9bc0ae477cc8398fe3f8ee710116dae2336132cbfd23b"),
];
static PROFILE:OnceLock<Result<(),&'static str>>=OnceLock::new();

fn sha256_hex(bytes:&mut [u8])->Option<String>{
    let mut digest=[0u8;32];
    let length=u32::try_from(bytes.len()).ok()?;
    // Windows 10+ CNG pseudo-handle: no provider lifetime to manage.
    let status=unsafe{BCryptHash(BCRYPT_SHA256_ALG_HANDLE,std::ptr::null_mut(),0,
        bytes.as_mut_ptr(),length,digest.as_mut_ptr(),32)};
    if status<0{return None;}
    Some(digest.iter().map(|b|format!("{b:02x}")).collect())
}
fn qualify(s:&Session<'_>)->Result<(),&'static str>{
    if BINDINGS.into_iter().any(|(hash,rva)|!s.native_at_rva(hash,rva)){
        return Err("Armor native binding differs from research.");
    }
    for (rva,len,expected) in EVIDENCE{
        let at=s.image_data(rva,len).ok_or("Armor evidence span unavailable.")?;
        let end=at.checked_add(len-1).ok_or("Armor evidence span invalid.")?;
        if !s.image_executable(at)||!s.image_executable(end){return Err("Armor evidence span not executable.");}
        let mut bytes=native::read_vec(at,len).ok_or("Armor evidence span unreadable.")?;
        if sha256_hex(&mut bytes).as_deref()!=Some(expected)||native::read_vec(at,len).as_deref()!=Some(bytes.as_slice()){
            return Err("Armor evidence fingerprint differs.");
        }
    }
    let type_id=s.image_data(0x06DD_56A0,4).and_then(native::read::<u32>);
    if type_id!=Some(0xB8B2_ADB0){return Err("Armor reflection type differs.");}
    Ok(())
}
pub(crate) fn profile_label()->&'static str{
    match PROFILE.get(){
        Some(Ok(()))=>"CArmourPart evidence matched",
        Some(Err(_))=>"Raw vitals; armor mapping unverified",
        None=>"Armor mapping: refresh first",
    }
}

#[derive(Clone,Copy,Debug,PartialEq)]
struct Part{current:f32,max:f32}
impl Part{
    fn checked(current:f32,max:f32)->Result<Option<Self>,&'static str>{
        if !max.is_finite()||!current.is_finite()||max>LIMIT||current>LIMIT{
            return Err("Armor/vital value outside supported range.");
        }
        // Preserve the established absent-record convention. A negative
        // current is never written, and a nonpositive maximum is not invented.
        if max<=0.0||current<0.0{return Ok(None);}
        Ok(Some(Self{current,max}))
    }
    fn tolerance(self)->f32{(self.max*0.01).max(0.01)}
    fn needs_refill(self)->bool{self.current<self.max-self.tolerance()}
    fn verified(self,actual:Self)->bool{
        actual.max==self.max&&!actual.needs_refill()
    }
}
#[derive(Clone,Copy)]
struct Sample{player:Player,parts:[Option<Part>;6],at:Instant}
static VIEW:Mutex<Option<Sample>>=Mutex::new(None);
fn invalidate(){
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
}
fn publish(p:Player,parts:[Option<Part>;6]){
    *VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(Sample{player:p,parts,at:Instant::now()});
}
fn label(view:Option<Sample>,p:Option<Player>,index:usize,now:Instant)->String{
    let Some(sample)=view.filter(|v|Some(v.player)==p)else{return format!("Part {index}: refresh first");};
    let stale=if now.saturating_duration_since(sample.at)>=SAMPLE_AGE{" (stale)"}else{""};
    match sample.parts.get(index){
        Some(Some(part))=>format!("Part {index}: {:.2} / {:.2}{stale}",part.current,part.max),
        Some(None)=>format!("Part {index}: not defined{stale}"),
        None=>"Invalid part index".into(),
    }
}
pub(crate) fn part_label(p:Option<Player>,index:usize)->String{
    label(*VIEW.lock().unwrap_or_else(|e|e.into_inner()),p,index,Instant::now())
}
fn read_part(s:&Session<'_>,p:Player,index:usize)->Result<Option<Part>,&'static str>{
    let [a,b]=p.ped.0;
    let max=s.float(MAX,&[a,b,index as u64])?;
    let current=s.float(GET,&[a,b,index as u64])?;
    Part::checked(current,max)
}
fn read_all(s:&Session<'_>,p:Player)->Result<[Option<Part>;6],&'static str>{
    s.check_player(p)?;
    let health=s.scalar(HEALTH,&p.ped.0)? as i32;
    if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
    let mut parts=[None;6];
    for (index,slot) in parts.iter_mut().enumerate(){*slot=read_part(s,p,index)?;}
    s.check_player(p)?;
    Ok(parts)
}
pub(crate) fn inspect(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    invalidate();
    s.preflight(READ)?;
    let parts=read_all(s,p)?;
    let profile=PROFILE.get_or_init(||qualify(s));
    crate::experiments::note(format!("{} armor/vital diagnostic: profile={profile:?} parts={parts:?}",p.name()));
    s.check_player(p)?;
    publish(p,parts);
    Ok(if profile.is_ok(){"Armor part evidence matched; raw values sampled."}
        else{"Raw vital values sampled; armor mapping not verified for this image."})
}
pub(crate) fn refill(s:&Session<'_>,p:Player,automatic:bool)->Result<bool,&'static str>{
    invalidate();
    s.preflight(WRITE)?;
    let mut parts=read_all(s,p)?;
    let [a,b]=p.ped.0;
    for (index,slot) in parts.iter_mut().enumerate(){
        let Some(initial)=*slot else{continue;};
        if !initial.needs_refill(){continue;}
        // Re-read immediately before writing. A changed maximum or a
        // disappearing definition must not receive the old capacity.
        s.check_player(p)?;
        let current=read_part(s,p,index)?;
        let Some(current)=current else{*slot=None;continue;};
        if current.max!=initial.max{return Err("Armor/vital capacity changed; refill stopped.");}
        if current.needs_refill(){
            s.check_player(p)?;
            if automatic&&native::assist_stop_pending(){return Err("Automatic armor/vital refill cancelled.");}
            s.call(SET,&[a,b,u64::from(current.max.to_bits()),index as u64],0)?;
            s.check_player(p)?;
            let actual=read_part(s,p,index)?.ok_or("Armor/vital part disappeared after refill.")?;
            if !current.verified(actual){return Err("Armor/vital readback failed; earlier refills may have applied.");}
            *slot=Some(actual);
        }else{*slot=Some(current);}
    }
    s.check_player(p)?;
    let defined=parts.iter().any(Option::is_some);
    publish(p,parts);
    Ok(defined)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn sha256_matches_known_vector(){
        let mut bytes=*b"abc";
        assert_eq!(sha256_hex(&mut bytes).as_deref(),Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }
    #[test] fn absent_parts_never_receive_an_invented_capacity(){
        assert_eq!(Part::checked(0.0,0.0),Ok(None));
        assert_eq!(Part::checked(-1.0,100.0),Ok(None));
        assert_eq!(Part::checked(0.0,-1.0),Ok(None));
        assert!(Part::checked(f32::NAN,100.0).is_err());
        assert!(Part::checked(0.0,LIMIT+1.0).is_err());
        let damaged=Part::checked(20.0,100.0).unwrap().unwrap();
        let full=Part::checked(100.0,100.0).unwrap().unwrap();
        let changed=Part::checked(80.0,80.0).unwrap().unwrap();
        assert!(damaged.needs_refill());
        assert!(!full.needs_refill());
        assert!(damaged.verified(full));
        assert!(!damaged.verified(changed));
        assert!(!damaged.verified(damaged));
    }
    #[test] fn part_samples_are_player_bound_and_stale_after_ten_seconds(){
        let now=Instant::now();
        let p=Player{ped:native::Guid([1,2]),index:0,character:1};
        let other=Player{character:2,..p};
        let mut parts=[None;6];
        parts[0]=Some(Part{current:20.0,max:50.0});
        let sample=Some(Sample{player:p,parts,at:now});
        assert_eq!(label(sample,Some(p),0,now),"Part 0: 20.00 / 50.00");
        assert_eq!(label(sample,Some(p),1,now),"Part 1: not defined");
        assert_eq!(label(sample,Some(other),0,now),"Part 0: refresh first");
        assert!(label(sample,Some(p),0,now+SAMPLE_AGE).ends_with("(stale)"));
    }
}
