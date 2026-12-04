//! Bounded native collision streaming for waypoint and short forward moves.
//! Based on gta6master's Scarlett teleport research (MIT); no raw memory writes.
use crate::native::{Guid,Player,Session};
use std::{fs,io::{self,Read,Write},path::{Path,PathBuf},sync::{Mutex,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const VEHICLE:u64=0xE5D157829F6B52FE;
const IN_VEHICLE:u64=0xD86446245C11B5F8;
const ANY_VEHICLE:u64=0xE2DA35F466854298;
const COORDS:u64=0x6C660BB25792A0F9;
const HEADING:u64=0x91D0AAF83DCF226A;
pub(crate) const FORWARD:u64=0xA44F6468DBED263F;
const ACTIVE_WAYPOINT:u64=0x3954A11BDFD4E440;
const WAYPOINT:u64=0x3C0878C4D64CF2F8;
const WAYPOINT_OFF:u64=0xFDF2CBC60573BE17;
const FOCUS:u64=0x99BABF1DDA091077;
const CLEAR_FOCUS:u64=0x1B6C104179335083;
const COLLISION_REQUEST:u64=0xAF2E76B07C5728E9;
const COLLISION_READY:u64=0xEC63BA54940423B9;
const GROUND:u64=0x9CE61954D5D63565;
const MOVE:u64=0xA3DF0FC3F6E71CA9;
// Scarlett NativeDB's secondary-story-ped getter returns a two-cell GUID.
// It can also return the other protagonist parked outside the playable world.
const SECONDARY:u64=0xDA47D31E9BE29968;
const HEALTH:u64=0x158C3F087DC97878;
const ON_FOOT:u64=0x4C80A64DFE011982;
const IN_AIR:u64=0xB68DFF497791C813;
const IN_WATER:u64=0x53BB98DC221A3EDA;
const IS_PED:u64=0xD225B15A307E896E;
const VISIBLE:u64=0x805BFB3500369134;

pub(crate) const WAYPOINT_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,HEALTH,COORDS,HEADING,ACTIVE_WAYPOINT,WAYPOINT,
    FOCUS,CLEAR_FOCUS,COLLISION_REQUEST,COLLISION_READY,GROUND,MOVE];
pub(crate) const FORWARD_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,HEALTH,COORDS,HEADING,FORWARD,
    FOCUS,CLEAR_FOCUS,COLLISION_REQUEST,COLLISION_READY,MOVE];
pub(crate) const POSITION_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,HEALTH,COORDS];
pub(crate) const WAYPOINT_READ:&[u64]=&[HEALTH,ACTIVE_WAYPOINT,WAYPOINT,COORDS];
pub(crate) const WAYPOINT_CLEAR:&[u64]=&[HEALTH,ACTIVE_WAYPOINT,WAYPOINT,WAYPOINT_OFF];
pub(crate) const SAVE_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,HEALTH,COORDS,HEADING];
pub(crate) const RETURN_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,HEALTH,COORDS,HEADING,FOCUS,CLEAR_FOCUS,
    COLLISION_REQUEST,COLLISION_READY,MOVE];
pub(crate) const CANCEL_REQUIRED:&[u64]=&[CLEAR_FOCUS];
pub(crate) const COORD_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,HEALTH,COORDS,HEADING,FOCUS,CLEAR_FOCUS,COLLISION_REQUEST,COLLISION_READY,GROUND,MOVE];
pub(crate) const COMPANION_REQUIRED:&[u64]=&[VEHICLE,IN_VEHICLE,ANY_VEHICLE,COORDS,HEADING,SECONDARY,HEALTH,ON_FOOT,IN_AIR,IN_WATER,IS_PED,VISIBLE,
    FOCUS,CLEAR_FOCUS,COLLISION_REQUEST,COLLISION_READY,GROUND,MOVE];
pub(crate) const SLOT_COUNT:u8=4;
pub(crate) const XY_LIMIT:i32=99_999;
pub(crate) const STEPS:[i32;4]=[1,10,100,1000];

#[repr(C,align(16))]
#[derive(Clone,Copy,Debug)]
pub(crate) struct Vec3 { pub x:f32,pub y:f32,pub z:f32,padding:f32 }
impl Vec3 {
    pub(crate) fn new(x:f32,y:f32,z:f32)->Self { Self{x,y,z,padding:0.0} }
    pub(crate) fn valid(self)->bool { [self.x,self.y,self.z].into_iter().all(|v|v.is_finite() && v.abs()<100_000.0) }
    pub(crate) fn slots(self)->[u64;2] {
        [u64::from(self.x.to_bits()) | (u64::from(self.y.to_bits())<<32),u64::from(self.z.to_bits())]
    }
    pub(crate) fn decode(r:[u64;4])->Result<Self,&'static str>{
        let v=Self::new(f32::from_bits(r[0] as u32),f32::from_bits((r[0]>>32) as u32),f32::from_bits(r[1] as u32));
        if v.valid() { Ok(v) } else { Err("Invalid native vector.") }
    }
    pub(crate) fn distance(self,other:Self)->f32 {
        ((self.x-other.x).powi(2)+(self.y-other.y).powi(2)+(self.z-other.z).powi(2)).sqrt()
    }
}
#[derive(Clone,Copy)]
struct Saved { position:Vec3,heading:f32 }
type Slots=[[Option<Saved>;SLOT_COUNT as usize];2];
const EMPTY:Slots=[[None;SLOT_COUNT as usize];2];
const FILE_NAME:&str="vc-menu-vi-locations-v1.txt";
const FILE_HEADER:&str="VCMENU_LOCATIONS_V1";
const FILE_LIMIT:u64=4096;
struct Store {slots:Slots,revision:u64,writable:bool,status:&'static str}
static SAVED:Mutex<Store>=Mutex::new(Store{slots:EMPTY,revision:0,writable:false,status:"Storage: starting"});
impl Store{
    fn changed(&mut self){
        self.revision=self.revision.wrapping_add(1);
        if self.writable{self.status="Storage: save pending";}
    }
}
fn encode_slots(slots:Slots)->String{
    use std::fmt::Write as _;
    let mut out=format!("{FILE_HEADER}\n");
    for (i,rows) in slots.iter().enumerate(){
        let name=if i==0{"lucia"}else{"jason"};
        for (j,slot) in rows.iter().enumerate(){
            if let Some(v)=slot{
                let _=writeln!(out,"{name} {} {} {} {} {}",j+1,v.position.x,v.position.y,v.position.z,v.heading);
            }
        }
    }
    out
}
fn decode_slots(data:&str)->Result<Slots,&'static str>{
    if data.len()>FILE_LIMIT as usize{return Err("Location file too large.");}
    let mut lines=data.lines();
    if lines.next()!=Some(FILE_HEADER){return Err("Unknown location file version.");}
    let mut out=EMPTY;
    for line in lines{
        let fields:Vec<_>=line.split_whitespace().collect();
        if fields.len()!=6{return Err("Invalid location row.");}
        let i=match fields[0]{"lucia"=>0,"jason"=>1,_=>return Err("Unknown character in location file.")};
        let j=fields[1].parse::<u8>().ok().and_then(|v|v.checked_sub(1)).and_then(slot_index).ok_or("Invalid location index.")?;
        let number=|k:usize|fields[k].parse::<f32>().map_err(|_|"Invalid location number.");
        let position=Vec3::new(number(2)?,number(3)?,number(4)?);
        let heading=number(5)?;
        if !position.valid() || !valid_heading(heading) || out[i][j].is_some(){
            return Err("Invalid or duplicate saved location.");
        }
        out[i][j]=Some(Saved{position,heading});
    }
    Ok(out)
}
fn read_location_file(path:&Path)->io::Result<Option<String>>{
    match fs::File::open(path){
        Ok(file)=>{
            let mut data=String::new();
            file.take(FILE_LIMIT+1).read_to_string(&mut data)?;
            if data.len()>FILE_LIMIT as usize{return Err(io::Error::new(io::ErrorKind::InvalidData,"Location file too large"));}
            Ok(Some(data))
        },
        Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(None),
        Err(e)=>Err(e),
    }
}
fn atomic_write(path:&Path,data:&str,revision:u64)->io::Result<()>{
    let tmp=path.with_extension(format!("tmp-{}-{revision}",std::process::id()));
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written=f.write_all(data.as_bytes()).and_then(|_|f.sync_all());
    drop(f);
    let result=written.and_then(|_|fs::rename(&tmp,path));
    if result.is_err(){let _=fs::remove_file(&tmp);}
    result
}
// The new location is authoritative. Import a valid legacy file only when
// the new file is absent; the baseline is still the new path's actual state.
struct LocationSource{baseline:Option<String>,slots:Slots,imported:bool}
fn load_source(path:&Path,legacy:Option<&Path>)->Result<LocationSource,&'static str>{
    let baseline=read_location_file(path).map_err(|_|"Storage: file unreadable; session only")?;
    if let Some(data)=baseline.as_deref(){
        let slots=decode_slots(data).map_err(|_|"Storage: invalid file; session only")?;
        return Ok(LocationSource{baseline,slots,imported:false});
    }
    if let Some(legacy)=legacy.filter(|old|*old!=path){
        if let Some(data)=read_location_file(legacy).map_err(|_|"Storage: legacy file unreadable")?{
            let slots=decode_slots(&data).map_err(|_|"Storage: legacy file invalid; session only")?;
            return Ok(LocationSource{baseline:None,slots,imported:true});
        }
    }
    Ok(LocationSource{baseline:None,slots:EMPTY,imported:false})
}
// Owned by the UI thread, not the script dispatcher. Disk I/O never holds
// the shared slot mutex. Check for external file changes before each write.
pub(crate) struct LocationFile {path:PathBuf,baseline:Option<String>,attempted:u64}
impl LocationFile{
    pub(crate) fn load()->Option<Self>{
        let result=(||->Result<Self,&'static str>{
            let path=crate::config::data_path(FILE_NAME).ok_or("Storage: DLL path unavailable")?;
            let legacy=std::env::current_exe().ok().map(|exe|exe.with_file_name(FILE_NAME));
            let source=load_source(&path,legacy.as_deref())?;
            if source.imported{
                crate::experiments::note("Legacy host-side teleport locations loaded; next explicit change saves beside trainer DLL.");
            }
            let mut store=SAVED.lock().unwrap_or_else(|e|e.into_inner());
            store.slots=source.slots;
            store.writable=true;
            store.status=if source.imported{"Storage: legacy loaded; save to migrate"}
                else if source.baseline.is_some(){"Storage: loaded from disk"}else{"Storage: ready"};
            Ok(Self{path,baseline:source.baseline,attempted:store.revision})
        })();
        match result{
            Ok(file)=>Some(file),
            Err(msg)=>{SAVED.lock().unwrap_or_else(|e|e.into_inner()).status=msg;None},
        }
    }
    pub(crate) fn flush(&mut self){
        let (slots,revision)={
            let store=SAVED.lock().unwrap_or_else(|e|e.into_inner());
            if !store.writable || store.revision==self.attempted{return;}
            (store.slots,store.revision)
        };
        self.attempted=revision;
        match read_location_file(&self.path){
            Ok(current) if current==self.baseline=>{},
            _=>{
                let mut store=SAVED.lock().unwrap_or_else(|e|e.into_inner());
                store.writable=false;
                store.status="Storage: file changed/unreadable; session only";
                return;
            }
        }
        let data=encode_slots(slots);
        let result=atomic_write(&self.path,&data,revision);
        if result.is_ok(){self.baseline=Some(data);}
        let mut store=SAVED.lock().unwrap_or_else(|e|e.into_inner());
        if store.revision==revision{
            store.status=if result.is_ok(){"Storage: saved to disk"}else{"Storage: write failed; session only"};
        }
    }
}
pub(crate) fn storage_label()->&'static str{SAVED.lock().unwrap_or_else(|e|e.into_inner()).status}
static PREVIOUS:Mutex<[Option<Saved>;2]>=Mutex::new([None;2]);
#[derive(Clone,Copy)]
struct PositionSample {player:Player,position:Vec3,at:Instant}
impl PositionSample{
    fn fresh(self,player:Option<Player>,now:Instant)->bool{
        Some(self.player)==player&&now.saturating_duration_since(self.at)<Duration::from_secs(5)
    }
}
static SAMPLE:Mutex<Option<PositionSample>>=Mutex::new(None);
pub(crate) type WaypointKey=[u32;2];
fn waypoint_key(v:Vec3)->WaypointKey{[v.x.to_bits(),v.y.to_bits()]}
#[derive(Clone,Copy,Debug)]
pub(crate) enum WaypointSample{Inactive,Active{position:Vec3,distance:f32}}
impl WaypointSample{
    pub(crate) fn key(self)->Option<WaypointKey>{
        match self{Self::Inactive=>None,Self::Active{position,..}=>Some(waypoint_key(position))}
    }
    pub(crate) fn label(self)->String{
        match self{
            Self::Inactive=>"No active map waypoint".into(),
            Self::Active{position,..}=>format!("Waypoint X/Y: {:.1}, {:.1}",position.x,position.y),
        }
    }
    pub(crate) fn distance_label(self)->String{
        match self{
            Self::Inactive=>"Distance: unavailable".into(),
            Self::Active{distance,..}=>format!("Distance (horizontal): {distance:.0} m"),
        }
    }
}
#[derive(Clone,Copy)]
struct WaypointView{player:Player,sample:WaypointSample,at:Instant}
impl WaypointView{
    fn fresh(self,p:Option<Player>,now:Instant)->bool{
        Some(self.player)==p&&now.saturating_duration_since(self.at)<Duration::from_secs(3)
    }
}
static WAYPOINT_VIEW:Mutex<Option<WaypointView>>=Mutex::new(None);
pub(crate) fn sampled_waypoint(player:Option<Player>)->Option<WaypointSample>{
    (*WAYPOINT_VIEW.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|v|v.fresh(player,Instant::now())).map(|v|v.sample)
}
pub(crate) fn publish_waypoint(p:Player,sample:Option<WaypointSample>){
    let mut view=WAYPOINT_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(sample)=sample{*view=Some(WaypointView{player:p,sample,at:Instant::now()});}
    else if view.as_ref().is_some_and(|v|v.player==p){*view=None;}
}
fn read_waypoint(s:&Session<'_>)->Result<Option<Vec3>,&'static str>{
    if !s.flag(ACTIVE_WAYPOINT,&[])?{return Ok(None);}
    let w=Vec3::decode(s.call(WAYPOINT,&[],2)?)?;
    if w.x==0.0&&w.y==0.0{return Err("Waypoint position unavailable.");}
    if !s.flag(ACTIVE_WAYPOINT,&[])?{return Err("Waypoint changed while reading.");}
    Ok(Some(w))
}
fn require_waypoint(s:&Session<'_>,expected:Option<WaypointKey>)->Result<Vec3,&'static str>{
    let position=read_waypoint(s)?.ok_or("Set a map waypoint first.")?;
    if expected.is_some_and(|key|key!=waypoint_key(position)){return Err("Waypoint changed; confirm the new pin again.");}
    Ok(position)
}
pub(crate) fn waypoint_values(s:&Session<'_>,p:Player)->Result<WaypointSample,&'static str>{
    s.preflight(WAYPOINT_READ)?;
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH,&p.ped.0)?){return Err("Player unavailable.");}
    let sample=if let Some(position)=read_waypoint(s)?{
        let here=coords(s,p.ped)?;
        // Z can be a map-pin sentinel. Distance and identity use XY only.
        let distance=(position.x-here.x).hypot(position.y-here.y);
        require_waypoint(s,Some(waypoint_key(position)))?;
        WaypointSample::Active{position,distance}
    }else{WaypointSample::Inactive};
    s.check_player(p)?;
    Ok(sample)
}
pub(crate) fn inspect_waypoint(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let result=waypoint_values(s,p);
    publish_waypoint(p,result.ok());
    result.map(|v|if v.key().is_some(){"Active waypoint sampled."}else{"No active map waypoint."})
}
pub(crate) fn clear_waypoint(s:&Session<'_>,p:Player,expected:WaypointKey)->Result<&'static str,&'static str>{
    s.preflight(WAYPOINT_CLEAR)?;
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH,&p.ped.0)?){return Err("Player unavailable.");}
    require_waypoint(s,Some(expected))?;
    s.check_player(p)?;
    publish_waypoint(p,None);
    require_waypoint(s,Some(expected))?;
    s.call(WAYPOINT_OFF,&[],0)?;
    s.check_player(p)?;
    if s.flag(ACTIVE_WAYPOINT,&[])?{return Err("Waypoint removal not confirmed; no retry.");}
    publish_waypoint(p,Some(WaypointSample::Inactive));
    Ok("Map waypoint cleared and verified.")
}
fn owner(character:u32)->Option<usize>{
    match character {0x2FE5AF54=>Some(0),0x257E5BAC=>Some(1),_=>None}
}
fn slot_index(slot:u8)->Option<usize>{(slot<SLOT_COUNT).then_some(usize::from(slot))}
fn saved(player:Player,slot:u8)->Option<Saved>{
    let i=owner(player.character)?;
    let j=slot_index(slot)?;
    SAVED.lock().unwrap_or_else(|e|e.into_inner()).slots[i][j]
}
fn previous(player:Player)->Option<Saved>{
    let i=owner(player.character)?;
    PREVIOUS.lock().unwrap_or_else(|e|e.into_inner())[i]
}
pub(crate) fn saved_label(player:Option<Player>,slot:u8)->String{
    player.and_then(|p|saved(p,slot)).map_or("Empty slot".into(),|s|
        format!("Saved: {:.0}, {:.0}, {:.0}",s.position.x,s.position.y,s.position.z))
}
pub(crate) fn sampled_xy(player:Player)->Option<[i32;2]>{
    (*SAMPLE.lock().unwrap_or_else(|e|e.into_inner())).filter(|s|s.fresh(Some(player),Instant::now()))
        .map(|s|[s.position.x.round() as i32,s.position.y.round() as i32].map(|v|v.clamp(-XY_LIMIT,XY_LIMIT)))
}
pub(crate) fn sample_label(player:Option<Player>)->String{
    (*SAMPLE.lock().unwrap_or_else(|e|e.into_inner())).filter(|s|s.fresh(player,Instant::now()))
        .map_or("Current XYZ: waiting for sample".into(),|s|format!("Sample XYZ: {:.1}, {:.1}, {:.1}",s.position.x,s.position.y,s.position.z))
}
fn valid_xy(x:i32,y:i32)->bool{
    (-XY_LIMIT..=XY_LIMIT).contains(&x)&&(-XY_LIMIT..=XY_LIMIT).contains(&y)
}
#[derive(Clone,Copy)]
struct CompanionAnchor {ped:Guid,position:Vec3}
#[derive(Clone,Copy)]
struct Job { player:Player,entity:Guid,position:Vec3,heading:f32,ground:bool,companion:Option<CompanionAnchor>,
    started:Instant,placed:Option<Instant>,ready:ReadySamples,next_poll:Instant }
// A ready collision query is not sufficient if the ground surface changes
// while streaming. Keep the span across the entire consecutive run.
#[derive(Clone,Copy,Default)]
struct ReadySamples { count:u8,span:Option<[f32;2]> }
impl ReadySamples{
    fn reset(&mut self){*self=Self::default();}
    fn record(&mut self,z:Option<f32>)->bool{
        if let Some(z)=z{
            if !z.is_finite(){self.reset();return false;}
            let [low,high]=self.span.unwrap_or([z,z]);
            let (low,high)=(low.min(z),high.max(z));
            if high-low>0.5{
                self.reset();
                self.span=Some([z,z]);
            }else{
                self.span=Some([low,high]);
            }
        }
        self.count=self.count.saturating_add(1);
        self.count>=3
    }
}
static JOB:Mutex<Option<Job>>=Mutex::new(None);
static BUSY:AtomicBool=AtomicBool::new(false);
static CLEANUP:AtomicBool=AtomicBool::new(false);
pub(crate) fn busy()->bool { BUSY.load(Ordering::Acquire)||CLEANUP.load(Ordering::Acquire) }
pub(crate) fn has_saved(player:Player,slot:u8)->bool {saved(player,slot).is_some()}
pub(crate) fn has_previous(player:Player)->bool {previous(player).is_some()}
fn target(s:&Session<'_>,p:Player)->Result<Guid,&'static str>{
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH,&p.ped.0)?){
        return Err("Player dead or health unavailable.");
    }
    let [a,b]=p.ped.0;
    let entity=match s.optional_guid(VEHICLE,&[a,b,0])?{
        Some(vehicle)=>{
            let [lo,hi]=vehicle.0;
            if !s.flag(IN_VEHICLE,&[a,b,lo,hi,0,0,0])?{
                return Err("Vehicle transition in progress; wait before teleporting.");
            }
            vehicle
        },
        None=>{
            // The upstream probe includes get-in transitions (last flag true).
            // Do not move the ped alone if its vehicle association is ambiguous.
            if s.flag(ANY_VEHICLE,&[a,b,0,0,1])?{
                return Err("Player vehicle unavailable or entry in progress.");
            }
            p.ped
        },
    };
    s.check_player(p)?;
    Ok(entity)
}
fn ground_foot(s:&Session<'_>,ped:Guid)->Result<bool,&'static str>{
    Ok((1..=1_000_000).contains(&s.scalar(HEALTH,&ped.0)?)
        &&s.flag(ON_FOOT,&ped.0)?&&!s.flag(IN_AIR,&ped.0)?&&!s.flag(IN_WATER,&ped.0)?)
}
fn companion_position_valid(pos:Vec3)->bool{
    pos.valid()&&pos.z.abs()<2000.0&&(pos.x!=0.0||pos.y!=0.0)
}
fn read_companion(s:&Session<'_>,p:Player)->Result<CompanionAnchor,&'static str>{
    s.check_player(p)?;
    if !ground_foot(s,p.ped)?||target(s,p)?!=p.ped{
        return Err("Teleport to other protagonist requires the active player on foot on dry ground.");
    }
    let ped=s.guid(SECONDARY,&[]).map_err(|_|"Other protagonist unavailable.")?;
    if ped==p.ped||!s.flag(IS_PED,&ped.0)?||!ground_foot(s,ped)?||!s.flag(VISIBLE,&ped.0)?{
        return Err("Other protagonist is unavailable, hidden or not on foot on dry ground.");
    }
    let position=coords(s,ped)?;
    if !companion_position_valid(position){return Err("Other protagonist may be parked outside the playable world.");}
    s.check_player(p)?;
    Ok(CompanionAnchor{ped,position})
}
fn companion_destination(anchor:CompanionAnchor)->Vec3{
    // Do not place the player on the companion's collision capsule.
    Vec3::new(anchor.position.x+3.0,anchor.position.y,anchor.position.z)
}
fn companion_ground_matches(anchor:CompanionAnchor,z:f32)->bool{
    z.is_finite()&&(z-anchor.position.z).abs()<=2.0
}
fn validate_companion_placement(s:&Session<'_>,p:Player,anchor:CompanionAnchor,dest:Vec3)->Result<(),&'static str>{
    let live=read_companion(s,p)?;
    if live.ped!=anchor.ped||live.position.distance(anchor.position)>1.0{
        return Err("Other protagonist moved or changed while loading; no move issued.");
    }
    let horizontal=Vec3::new(dest.x,dest.y,live.position.z).distance(live.position);
    if horizontal<2.0||!companion_ground_matches(live,dest.z){
        return Err("Destination no longer safely offset near the other protagonist.");
    }
    Ok(())
}
pub(crate) fn coords(s:&Session<'_>,e:Guid)->Result<Vec3,&'static str>{
    coords_with_alive(s,e,true)
}
pub(crate) fn coords_with_alive(s:&Session<'_>,e:Guid,alive:bool)->Result<Vec3,&'static str>{
    let [a,b]=e.0;
    Vec3::decode(s.call(COORDS,&[a,b,u64::from(alive)],2)?)
}
pub(crate) fn valid_heading(h:f32)->bool{h.is_finite()&&h.abs()<=std::f32::consts::TAU+0.001}
pub(crate) fn heading(s:&Session<'_>,e:Guid)->Result<f32,&'static str>{
    let h=s.float(HEADING,&e.0)?;
    if valid_heading(h) { Ok(h) } else { Err("Invalid entity heading in radians.") }
}
pub(crate) fn save(s:&Session<'_>,p:Player,slot:u8)->Result<&'static str,&'static str> {
    let i=owner(p.character).ok_or("Unknown protagonist.")?;
    let j=slot_index(slot).ok_or("Invalid location slot.")?;
    let e=target(s,p)?;
    let position=coords(s,e)?;
    let heading=heading(s,e)?;
    s.check_player(p)?;
    if target(s,p)?!=e { return Err("Vehicle changed while saving."); }
    let mut store=SAVED.lock().unwrap_or_else(|e|e.into_inner());
    store.slots[i][j]=Some(Saved{position,heading});
    store.changed();
    Ok("Position saved in character slot; check storage status.")
}
pub(crate) fn clear(p:Player,slot:u8)->Result<&'static str,&'static str>{
    let i=owner(p.character).ok_or("Unknown protagonist.")?;
    let j=slot_index(slot).ok_or("Invalid location slot.")?;
    let mut store=SAVED.lock().unwrap_or_else(|e|e.into_inner());
    store.slots[i][j]=None;
    store.changed();
    Ok("Selected location cleared.")
}
pub(crate) fn position_values(s:&Session<'_>,p:Player)->Result<Vec3,&'static str>{
    let e=target(s,p)?;
    let position=coords(s,e)?;
    s.check_player(p)?;
    if target(s,p)?!=e{return Err("Vehicle changed while reading coordinates.");}
    Ok(position)
}
pub(crate) fn publish_position(p:Player,position:Option<Vec3>){
    let mut sample=SAMPLE.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(position)=position{*sample=Some(PositionSample{player:p,position,at:Instant::now()});}
    else if sample.as_ref().is_some_and(|v|v.player==p){*sample=None;}
}
pub(crate) fn sample(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let result=position_values(s,p);
    publish_position(p,result.ok());
    result.map(|_|"Current coordinates sampled; adjust X/Y and choose ground teleport.")
}
#[derive(Clone,Copy)]
pub(crate) enum Destination { Waypoint,PreviewedWaypoint(WaypointKey),Companion,Forward,Return(u8),Previous,Coordinates(i32,i32) }
pub(crate) fn begin(s:&Session<'_>,p:Player,d:Destination)->Result<&'static str,&'static str>{
    if busy() { return Err("Teleport or streaming cleanup already pending."); }
    let e=target(s,p)?;
    let mut companion=None;
    let (position,heading,ground)=match d {
        Destination::Waypoint|Destination::PreviewedWaypoint(_)=>{
            let expected=match d{Destination::PreviewedWaypoint(key)=>Some(key),_=>None};
            let w=require_waypoint(s,expected)?;
            (w,heading(s,e)?,true)
        },
        Destination::Companion=>{
            let anchor=read_companion(s,p)?;
            if e!=p.ped{return Err("Exit the vehicle first.");}
            let dest=companion_destination(anchor);
            companion=Some(anchor);
            (dest,heading(s,e)?,true)
        },
        Destination::Forward=>{
            let pos=coords(s,e)?;
            let forward=Vec3::decode(s.call(FORWARD,&e.0,2)?)?;
            let norm=forward.distance(Vec3::new(0.0,0.0,0.0));
            if !(0.9..=1.1).contains(&norm) { return Err("Forward-vector ABI not confirmed."); }
            (Vec3::new(pos.x+5.0*forward.x,pos.y+5.0*forward.y,pos.z+5.0*forward.z),
                heading(s,e)?,false)
        },
        Destination::Return(slot)=>{
            let saved=saved(p,slot).ok_or("Save a position in this slot first.")?;
            (saved.position,saved.heading,false)
        },
        Destination::Previous=>{
            let saved=previous(p).ok_or("No previous teleport origin for this character.")?;
            (saved.position,saved.heading,false)
        },
        Destination::Coordinates(x,y)=>{
            if !valid_xy(x,y){return Err("Coordinates outside supported numeric bounds.");}
            (Vec3::new(x as f32,y as f32,1000.0),heading(s,e)?,true)
        },
    };
    if !position.valid() { return Err("Invalid teleport coordinates."); }
    s.check_player(p)?;
    if target(s,p)?!=e { return Err("Vehicle changed before teleport."); }
    if let Destination::PreviewedWaypoint(key)=d{require_waypoint(s,Some(key))?;}
    let [x,y]=position.slots();
    // Acquire the cleanup obligation before requesting streaming focus.
    CLEANUP.store(true,Ordering::Release);
    if let Err(e)=s.call(FOCUS,&[x,y,0,0],0) {
        let _=cleanup(s); return Err(e);
    }
    if let Err(e)=s.call(COLLISION_REQUEST,&[x,y],0) {
        let _=cleanup(s); return Err(e);
    }
    let now=Instant::now();
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=Some(Job{
        player:p,entity:e,position,heading,ground,companion,started:now,placed:None,ready:ReadySamples::default(),next_poll:now
    });
    BUSY.store(true,Ordering::Release);
    Ok("Loading teleport destination; cancel if necessary.")
}
fn cleanup(s:&Session<'_>)->Result<(),&'static str>{
    if CLEANUP.load(Ordering::Acquire) {
        s.call(CLEAR_FOCUS,&[],0).map_err(|_|"Streaming focus cleanup pending; restart if it cannot be cleared.")?;
        CLEANUP.store(false,Ordering::Release);
    }
    Ok(())
}
pub(crate) fn cancel(s:&Session<'_>)->Result<&'static str,&'static str>{
    *JOB.lock().unwrap_or_else(|e|e.into_inner())=None;
    BUSY.store(false,Ordering::Release);
    cleanup(s)?;
    Ok("Teleport cancelled; streaming focus cleared.")
}
fn step(s:&Session<'_>,j:&mut Job)->Result<Option<&'static str>,&'static str>{
    if j.placed.is_none()&&j.started.elapsed()>Duration::from_secs(12){
        return Err("Destination loading timed out; no move issued.");
    }
    if j.placed.is_some_and(|at|at.elapsed()>Duration::from_secs(1)){
        return Err("Teleport issued, position readback timed out.");
    }
    if Instant::now()<j.next_poll { return Ok(None); }
    j.next_poll=Instant::now()+Duration::from_millis(100);
    s.check_player(j.player)?;
    if target(s,j.player)?!=j.entity { return Err("Player or current vehicle changed."); }
    if let Some(t)=j.placed {
        if t.elapsed()<Duration::from_millis(150) { return Ok(None); }
        // A setter is issued only once. Give the simulation a bounded window
        // to expose the new position rather than failing on its first sample.
        return if coords(s,j.entity)?.distance(j.position)<5.0 {
            Ok(Some("Teleport position verified."))
        } else { Ok(None) };
    }
    let [x,y]=j.position.slots();
    s.call(COLLISION_REQUEST,&[x,y],0)?;
    if j.ground {
        // For a known nearby elevation, probe locally instead of selecting
        // the highest surface above the other character (e.g. a bridge).
        let probe_z=j.companion.map_or(j.position.z.max(1000.0),|a|a.position.z+3.0);
        let probe=Vec3::new(j.position.x,j.position.y,probe_z);
        let [a,b]=probe.slots();
        let mut z=f32::NAN;
        let mut normal=Vec3::new(f32::NAN,f32::NAN,f32::NAN);
        if !s.flag(GROUND,&[a,b,&mut z as *mut f32 as u64,&mut normal as *mut Vec3 as u64])?
            || !z.is_finite() || z.abs()>=10_000.0 {
            j.ready.reset(); return Ok(None);
        }
        let offset=if j.entity==j.player.ped {0.5} else {1.0};
        j.position.z=z+offset;
        if j.companion.is_some_and(|a|!companion_ground_matches(a,j.position.z)){
            j.ready.reset();return Ok(None);
        }
    }
    let [a,b]=j.position.slots();
    if !s.flag(COLLISION_READY,&[a,b])? { j.ready.reset(); return Ok(None); }
    if !j.ready.record(j.ground.then_some(j.position.z))||j.started.elapsed()<Duration::from_millis(200){
        return Ok(None);
    }
    s.check_player(j.player)?;
    if target(s,j.player)?!=j.entity { return Err("Vehicle changed before placement."); }
    // Capture the actual departure just before placement, not when streaming began.
    let origin=Saved{position:coords(s,j.entity)?,heading:heading(s,j.entity)?};
    let owner=owner(j.player.character).ok_or("Unknown protagonist.")?;
    s.check_player(j.player)?;
    if target(s,j.player)?!=j.entity{return Err("Vehicle changed before placement.");}
    if let Some(anchor)=j.companion{
        validate_companion_placement(s,j.player,anchor,j.position)?;
    }
    let [lo,hi]=j.entity.0;
    publish_position(j.player,None);
    s.call(MOVE,&[lo,hi,a,b,u64::from(j.heading.to_bits()),0,0,0],0)?;
    PREVIOUS.lock().unwrap_or_else(|e|e.into_inner())[owner]=Some(origin);
    j.placed=Some(Instant::now());
    Ok(None)
}
pub(crate) fn tick(s:&Session<'_>)->Option<String>{
    if !BUSY.load(Ordering::Acquire) { return None; }
    let mut slot=JOB.lock().unwrap_or_else(|e|e.into_inner());
    let outcome=match slot.as_mut() { Some(job)=>step(s,job),None=>Err("Missing teleport job.") };
    let message=match outcome {
        Ok(None)=>return None, Ok(Some(msg))=>msg.to_owned(),Err(e)=>format!("Teleport: {e}"),
    };
    *slot=None;
    BUSY.store(false,Ordering::Release);
    if let Err(e)=cleanup(s) { Some(format!("{message} {e}")) } else { Some(message) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn waypoint_identity_uses_xy_and_sample_expires(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let position=Vec3::new(123.0,456.0,-200.0);
        let sample=WaypointSample::Active{position,distance:10.0};
        assert_eq!(sample.key(),Some(waypoint_key(Vec3::new(123.0,456.0,40.0))));
        assert_ne!(sample.key(),Some(waypoint_key(Vec3::new(124.0,456.0,-200.0))));
        assert_eq!(WaypointSample::Inactive.key(),None);
        let view=WaypointView{player:p,sample,at:now};
        assert!(view.fresh(Some(p),now+Duration::from_secs(2)));
        assert!(!view.fresh(Some(p),now+Duration::from_secs(3)));
        assert!(!view.fresh(Some(Player{character:2,..p}),now));
        assert!(!view.fresh(None,now));
    }
    #[test] fn position_sample_is_player_bound_and_expires(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let sample=PositionSample{player:p,position:Vec3::new(1.0,2.0,3.0),at:now};
        assert!(sample.fresh(Some(p),now+Duration::from_secs(4)));
        assert!(!sample.fresh(Some(p),now+Duration::from_secs(5)));
        assert!(!sample.fresh(Some(Player{character:2,..p}),now));
        assert!(!sample.fresh(None,now));
    }
    #[test] fn slot_and_coordinate_limits(){
        assert_eq!(owner(0x2FE5AF54),Some(0));
        assert_eq!(owner(0x257E5BAC),Some(1));
        assert_eq!(owner(0),None);
        assert_eq!(slot_index(3),Some(3));
        assert_eq!(slot_index(4),None);
        assert!(valid_xy(-99_999,99_999));
        assert!(!valid_xy(i32::MIN,0));
        assert!(!valid_xy(0,100_000));
    }
    #[test] fn persistent_location_codec_is_strict(){
        let mut slots=EMPTY;
        slots[0][0]=Some(Saved{position:Vec3::new(-12.125,345.0,7.5),heading:0.25});
        slots[1][3]=Some(Saved{position:Vec3::new(1.0,2.0,3.0),heading:-std::f32::consts::FRAC_PI_2});
        let data=encode_slots(slots);
        let decoded=decode_slots(&data).unwrap();
        assert_eq!(encode_slots(decoded),data);
        assert!(decoded[0][3].is_none());
        assert!(decoded[1][0].is_none());
        for malformed in [
            "wrong\n",
            "VCMENU_LOCATIONS_V1\nlucia 0 1 2 3 4\n",
            "VCMENU_LOCATIONS_V1\njason 5 1 2 3 4\n",
            "VCMENU_LOCATIONS_V1\njason 1 NaN 2 3 4\n",
            "VCMENU_LOCATIONS_V1\nlucia 1 1 2 3 90\n",
            "VCMENU_LOCATIONS_V1\nlucia 1 1 2 3 4\nlucia 1 1 2 3 4\n",
        ]{assert!(decode_slots(malformed).is_err());}
        assert!(decode_slots(&"x".repeat(4097)).is_err());
    }
    #[test] fn legacy_locations_are_read_only_and_new_file_takes_precedence(){
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("vc-menu-vi-location-source-{}-{nonce}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join("new.txt");
        let legacy=dir.join("legacy.txt");
        let original=format!("{FILE_HEADER}\nlucia 1 1 2 3 1.5\n");
        let empty=format!("{FILE_HEADER}\n");
        fs::write(&legacy,&original).unwrap();
        let source=load_source(&path,Some(&legacy)).unwrap();
        assert!(source.imported&&source.baseline.is_none());
        assert_eq!(encode_slots(source.slots),original);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&legacy).unwrap(),original);
        atomic_write(&path,&empty,1).unwrap();
        let source=load_source(&path,Some(&legacy)).unwrap();
        assert!(!source.imported);
        assert_eq!(source.baseline.as_deref(),Some(empty.as_str()));
        assert_eq!(encode_slots(source.slots),empty);
        assert_eq!(fs::read_to_string(&legacy).unwrap(),original);
        fs::write(&path,"invalid").unwrap();
        assert!(load_source(&path,Some(&legacy)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(),"invalid");
        fs::remove_file(&path).unwrap();
        fs::write(&legacy,"invalid").unwrap();
        assert!(load_source(&path,Some(&legacy)).is_err());
        assert!(!path.exists());
        fs::remove_file(&legacy).unwrap();
        let source=load_source(&path,Some(&path)).unwrap();
        assert!(!source.imported&&source.baseline.is_none());
        assert_eq!(encode_slots(source.slots),empty);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn replace_location_file(){
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("vc-menu-vi-locations-test-{}-{nonce}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join("locations.txt");
        atomic_write(&path,"first",1).unwrap();
        atomic_write(&path,"second",2).unwrap();
        assert_eq!(read_location_file(&path).unwrap().as_deref(),Some("second"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn companion_destination_uses_offset_and_local_elevation(){
        let a=CompanionAnchor{ped:Guid([1,2]),position:Vec3::new(100.0,200.0,8.0)};
        let d=companion_destination(a);
        assert_eq!(d.distance(a.position),3.0);
        assert!(companion_ground_matches(a,9.0));
        assert!(!companion_ground_matches(a,11.0));
        assert!(!companion_ground_matches(a,f32::NAN));
        assert!(companion_position_valid(a.position));
        assert!(!companion_position_valid(Vec3::new(100.0,200.0,2000.0)));
        assert!(!companion_position_valid(Vec3::new(100.0,200.0,-2000.0)));
        assert!(!companion_position_valid(Vec3::new(0.0,0.0,0.0)));
    }
    #[test] fn collision_readiness_requires_three_stable_ground_samples(){
        let mut ready=ReadySamples::default();
        assert!(!ready.record(Some(10.0)));
        assert!(!ready.record(Some(10.3)));
        // Slow drift across samples must restart the window too.
        assert!(!ready.record(Some(10.6)));
        assert_eq!(ready.count,1);
        assert!(!ready.record(Some(10.8)));
        assert!(ready.record(Some(10.7)));
        ready.reset();
        assert!(!ready.record(Some(f32::NAN)));
        assert_eq!(ready.count,0);
        assert!(!ready.record(None));
        assert!(!ready.record(None));
        assert!(ready.record(None));
    }
    #[test] fn teleport_targets_require_player_and_vehicle_checks(){
        for required in [WAYPOINT_REQUIRED,FORWARD_REQUIRED,SAVE_REQUIRED,RETURN_REQUIRED,COORD_REQUIRED,COMPANION_REQUIRED]{
            assert!(required.contains(&HEALTH));
            assert!(required.contains(&IN_VEHICLE));
            assert!(required.contains(&ANY_VEHICLE));
        }
    }
    #[test] fn packed_vector_roundtrip() {
        let p=Vec3::new(-12.0,345.0,7.5); let [a,b]=p.slots();
        assert_eq!(Vec3::decode([a,b,0,0]).unwrap().distance(p),0.0);
        assert!(Vec3::decode([u64::MAX,u64::MAX,0,0]).is_err());
    }
}
