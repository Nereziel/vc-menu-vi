//! Capacity rank editor for the active story character. The 0–100 paired
//! capacity values are distinct from the actual strength/cardio/focus levels.
//! Based on gta6master and the Menyoo native fitness research (MIT).
use crate::native::{Player,Session};
use std::sync::Mutex;
use std::time::{Duration,Instant};

const RANK_GET:u64=0x5BEA2E0B99571F5A;
const RANK_SET:u64=0xC9441974E6FA0BD7;
const SAVE_GET:u64=0x37FD10C1898043D5;
const SAVE_SET:u64=0x6A19A1115B220A20;
pub(crate) const READ:&[u64]=&[RANK_GET,SAVE_GET];
pub(crate) const WRITE:&[u64]=&[RANK_GET,RANK_SET,SAVE_GET,SAVE_SET];
const ITEMS:[u32;4]=[0x9DCAFF51,0xBCE54899,0x5370CE85,0x3FCF821A];
const KINDS:[u32;2]=[0xE118B47E,0x87F41B44];
const LEVEL_KIND:u32=0x29BF0DEE;
const LEVEL_ITEMS:[u32;3]=[0xBA36579A,0x151FA137,0xE391E9E5];
const LEVEL_MAX:[i32;3]=[4,3,3];
pub(crate) const NAMES:[&str;4]=["Health capacity","Stamina capacity","Melee stamina capacity","Focus capacity"];

#[repr(C,align(16))]
struct StatId { kind:u32,item:u32,scope:u32,index:i32 }
#[derive(Clone,Copy,Debug)]
pub(crate) struct Snapshot {
    pub player:Player,
    pub ranks:[[u8;2];4],
    pub levels:[Option<u8>;3],
    pub observed:Instant,
}
static SNAPSHOT:Mutex<Option<Snapshot>>=Mutex::new(None);

pub(crate) fn snapshot(player:Player)->Option<Snapshot> {
    (*SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|s|s.player==player && s.observed.elapsed()<Duration::from_secs(30))
}

fn scope(p:Player)->Result<u32,&'static str>{
    match p.character { 0x2FE5AF54=>Ok(0xB3634B85),0x257E5BAC=>Ok(0x25350E5C),
        _=>Err("Unknown protagonist stat scope.") }
}
fn rank(s:&Session<'_>,p:Player,slot:u32)->Result<u8,&'static str> {
    let v=s.scalar(RANK_GET,&[p.character as u64,slot as u64])?;
    if v<=100 { Ok(v as u8) } else { Err("Capacity rank outside 0-100.") }
}
fn pair(s:&Session<'_>,p:Player,i:usize)->Result<[u8;2],&'static str> {
    Ok([rank(s,p,i as u32)?,rank(s,p,i as u32+30)?])
}
fn saved(s:&Session<'_>,id:&StatId)->Result<i32,&'static str> {
    let mut value=i32::MIN;
    if s.flag(SAVE_GET,&[id as *const StatId as u64,&mut value as *mut i32 as u64])?
        && value!=i32::MIN { Ok(value) }
    else { Err("Save-stat value unavailable.") }
}
fn collect(s:&Session<'_>,p:Player)->Result<Snapshot,&'static str> {
    s.preflight(READ)?;
    let scope=scope(p)?;
    let mut ranks=[[0;2];4];
    for (i,pair_out) in ranks.iter_mut().enumerate() { *pair_out=pair(s,p,i)?; }
    let mut levels=[None;3];
    for i in 0..3 {
        let id=StatId {kind:LEVEL_KIND,item:LEVEL_ITEMS[i],scope,index:-1};
        if let Ok(v)=saved(s,&id) {
            if (0..=LEVEL_MAX[i]).contains(&v) { levels[i]=Some(v as u8); }
        }
    }
    s.check_player(p)?;
    Ok(Snapshot {player:p,ranks,levels,observed:Instant::now()})
}
pub(crate) fn refresh(s:&Session<'_>,p:Player)->Result<&'static str,&'static str> {
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=None;
    let data=collect(s,p)?;
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=Some(data);
    Ok("Capacity ranks read. Fitness levels are read-only.")
}

pub(crate) fn set_rank(s:&Session<'_>,p:Player,i:u8,value:u8,expected:[u8;2])
    ->Result<&'static str,&'static str>
{
    let i=i as usize;
    if i>=ITEMS.len() || value>100 { return Err("Invalid capacity edit."); }
    s.preflight(WRITE)?;
    s.check_player(p)?;
    let scope=scope(p)?;
    if pair(s,p,i)?!=expected { return Err("Rank changed since selection; refresh statistics."); }
    // Both persistent values must be readable before making any change.
    let ids=KINDS.map(|kind|StatId {kind,item:ITEMS[i],scope,index:-1});
    for id in &ids {
        if !(0..=100).contains(&saved(s,id)?) { return Err("Save-stat capacity outside 0-100."); }
    }
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=None;
    for slot in [i as u32,i as u32+30] {
        s.check_player(p)?;
        s.call(RANK_SET,&[p.character as u64,slot as u64,value as u64],0)?;
        if rank(s,p,slot)?!=value { return Err("Rank readback mismatch; earlier writes may have applied."); }
    }
    for id in &ids {
        s.check_player(p)?;
        if !s.flag(SAVE_SET,&[id as *const StatId as u64,value as u64])?
            || saved(s,id)?!=value as i32
        { return Err("Save-stat write/readback failed; earlier writes may have applied."); }
    }
    let data=collect(s,p)?;
    if data.ranks[i]!=[value,value] { return Err("Final capacity readback mismatch."); }
    *SNAPSHOT.lock().unwrap_or_else(|e|e.into_inner())=Some(data);
    Ok("Capacity rank and paired save values verified.")
}
