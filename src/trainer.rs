//! Deliberately small, native-first set of Story Mode actions.
use crate::{cash,experiments,native::{Guid,Player,Session},stats,teleport::{self,Destination}};

const HEALTH_GET:u64=0x158C3F087DC97878;
const HEALTH_MAX:u64=0x17CDB10CB8FF5BE9;
const HEALTH_SET:u64=0x742054EA53D89812;
const STAMINA_GET:u64=0x76C5574A88A5E358;
const STAMINA_MAX:u64=0x49EC11AA34BD501D;
const STAMINA_SET:u64=0x76405DE098A97F2F;
const ARMOR_GET:u64=0x8A0D044446E8FB87;
const ARMOR_MAX:u64=0x9B2B5774602469A3;
const ARMOR_SET:u64=0xC3357AF4A6E5DEC9;
const FOCUS_ENABLED:u64=0xA062B76B21937A68;
const FOCUS_GET:u64=0xCB46515410D66217;
const FOCUS_SET:u64=0x74C5D2DAF356C98E;
const WANTED_SET:u64=0x88C97E5E37D82C5F;
const AMMO_REFILL:u64=0x543FAA0BF5D54848;
const VEHICLE_GET:u64=0xE5D157829F6B52FE;
const VEHICLE_REPAIR:u64=0x562E51A9867EED7D;
const VEHICLE_DIRT:u64=0x116EA2F58A73CB9F;
const VEHICLE_ENGINE:u64=0x3465D18749B305EB;
const VEHICLE_FUEL:u64=0x27AF2B2CB362AC7B;
const INVINCIBLE_SET:u64=0x3BD903475A3C78C9;
const CAN_DAMAGE:u64=0x0D0FFA028A20618C;
const CLOCK_HOUR:u64=0x3D4E6E6637D30DF7;
const CLOCK_MINUTE:u64=0x47DC2440B1E9DDCE;
const CLOCK_SET:u64=0x04D21127C5AD3A60;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Action {
    Health,Stamina,Armor,Focus,ClearWanted,RefillAmmo,
    RepairVehicle,CleanVehicle,StartEngine,RefillFuel,TogglePlayerInvincible,ToggleVehicleInvincible,
    InspectStats,SetRank(u8,u8,[u8;2]),InspectFitness,SetFitness(u8,u8,u8),MaxFitness([u8;3]),InspectCash,GrantCash(u32),
    Waypoint,Forward,SavePosition,ReturnPosition,CancelTeleport,Noon,Midnight,
    StartFitnessTrace,ReplayFitness(u64),
}
impl Action {
    pub(crate) fn experimental(self)->bool{
        matches!(self,Self::Focus|Self::Forward|Self::InspectFitness|Self::SetFitness(..)|Self::MaxFitness(..)
            |Self::StartFitnessTrace|Self::ReplayFitness(_))
    }
    pub(crate) fn label(self)->&'static str {
        match self {
            Self::Health=>"Refill health",
            Self::Stamina=>"Refill stamina",
            Self::Armor=>"Refill equipped armor",
            Self::Focus=>"Refill focus (experimental)",
            Self::ClearWanted=>"Clear wanted level",
            Self::RefillAmmo=>"Refill current ammo",
            Self::RepairVehicle=>"Repair current vehicle",
            Self::CleanVehicle=>"Clean current vehicle",
            Self::StartEngine=>"Start engine",
            Self::RefillFuel=>"Refill fuel",
            Self::TogglePlayerInvincible=>"Toggle invincibility",
            Self::ToggleVehicleInvincible=>"Toggle vehicle invincibility",
            Self::InspectStats=>"Refresh statistics",
            Self::SetRank(..)=>"Apply capacity rank",
            Self::InspectFitness=>"Refresh Fitness",
            Self::StartFitnessTrace=>"Start Fitness native capture",
            Self::ReplayFitness(_)=>"Replay captured Fitness native (test)",
            Self::SetFitness(..)=>"Apply saved Fitness level",
            Self::MaxFitness(..)=>"Max all Fitness levels (experimental)",
            Self::InspectCash=>"Refresh cash balance",
            Self::GrantCash(100)=>"Add $100 (transaction)",
            Self::GrantCash(1_000)=>"Add $1,000 (transaction)",
            Self::GrantCash(10_000)=>"Add $10,000 (transaction)",
            Self::GrantCash(100_000)=>"Add $100,000 (transaction)",
            Self::GrantCash(1_000_000)=>"Add $1,000,000 (transaction)",
            Self::GrantCash(_)=>"Invalid cash amount",
            Self::Waypoint=>"Teleport to map waypoint",
            Self::Forward=>"Forward 5 m (experimental)",
            Self::SavePosition=>"Save current position",
            Self::ReturnPosition=>"Return to saved position",
            Self::CancelTeleport=>"Cancel teleport / clear focus",
            Self::Noon=>"Set time to 12:00",
            Self::Midnight=>"Set time to 00:00",
        }
    }
    pub(crate) fn required(self)->&'static [u64] {
        match self {
            Self::Health=>&[HEALTH_GET,HEALTH_MAX,HEALTH_SET],
            Self::Stamina=>&[STAMINA_GET,STAMINA_MAX,STAMINA_SET],
            Self::Armor=>&[ARMOR_GET,ARMOR_MAX,ARMOR_SET],
            Self::Focus=>&[FOCUS_ENABLED,FOCUS_GET,FOCUS_SET],
            Self::ClearWanted=>&[WANTED_SET],
            Self::RefillAmmo=>&[AMMO_REFILL],
            Self::RepairVehicle=>&[VEHICLE_GET,VEHICLE_REPAIR],
            Self::CleanVehicle=>&[VEHICLE_GET,VEHICLE_DIRT],
            Self::StartEngine=>&[VEHICLE_GET,VEHICLE_ENGINE],
            Self::RefillFuel=>&[VEHICLE_GET,VEHICLE_FUEL],
            Self::TogglePlayerInvincible=>&[INVINCIBLE_SET,CAN_DAMAGE],
            Self::ToggleVehicleInvincible=>&[VEHICLE_GET,INVINCIBLE_SET,CAN_DAMAGE],
            Self::InspectStats=>stats::READ,
            Self::SetRank(..)=>stats::WRITE,
            Self::InspectFitness=>stats::FITNESS_READ,
            // The observer owns its fingerprint check after it has patched the handler.
            Self::StartFitnessTrace=>&[],
            Self::ReplayFitness(_)=>stats::FITNESS_READ,
            Self::SetFitness(..)|Self::MaxFitness(..)=>stats::FITNESS_WRITE,
            Self::InspectCash|Self::GrantCash(_)=>&[], // pinned internal worker checks in cash.rs
            Self::Waypoint=>teleport::WAYPOINT_REQUIRED,
            Self::Forward=>teleport::FORWARD_REQUIRED,
            Self::SavePosition=>teleport::SAVE_REQUIRED,
            Self::ReturnPosition=>teleport::RETURN_REQUIRED,
            Self::CancelTeleport=>teleport::CANCEL_REQUIRED,
            Self::Noon|Self::Midnight=>&[CLOCK_HOUR,CLOCK_MINUTE,CLOCK_SET],
        }
    }
}

fn vehicle(s:&Session<'_>,p:Player)->Result<Guid,&'static str> {
    let [lo,hi]=p.ped.0;
    s.guid(VEHICLE_GET,&[lo,hi,0]).map_err(|_|"Enter a current vehicle first.")
}
pub(crate) fn execute(s:&Session<'_>,p:Player,action:Action)->Result<&'static str,&'static str> {
    s.preflight(action.required())?;
    s.check_player(p)?;
    let [lo,hi]=p.ped.0;
    match action {
        Action::Health=>{
            let max=s.scalar(HEALTH_MAX,&p.ped.0)? as i32;
            let current=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
            if !(1..=1_000_000).contains(&max) || current<=0 { return Err("Player dead or health unavailable."); }
            if current<max {
                s.check_player(p)?;
                s.call(HEALTH_SET,&[lo,hi,max as u64,0,0,0,0],0)?;
                if (s.scalar(HEALTH_GET,&p.ped.0)? as i32)<max { return Err("Health refill not confirmed."); }
            }
            Ok("Health verified.")
        },
        Action::Stamina=>{
            let max=s.float(STAMINA_MAX,&p.ped.0)?;
            let current=s.float(STAMINA_GET,&p.ped.0)?;
            if !(0.01..=100_000.0).contains(&max) || current<0.0 { return Err("Stamina scale unavailable."); }
            if current<max*0.98 {
                s.check_player(p)?;
                s.call(STAMINA_SET,&[lo,hi,u64::from(1.0f32.to_bits())],0)?;
                if s.float(STAMINA_GET,&p.ped.0)?<max*0.98 { return Err("Stamina refill not confirmed."); }
            }
            Ok("Stamina verified.")
        },
        Action::Armor=>{
            let mut parts=[None;6];
            for part in 0..6 {
                let max=s.float(ARMOR_MAX,&[lo,hi,part as u64])?;
                let current=s.float(ARMOR_GET,&[lo,hi,part as u64])?;
                if max>0.0 && max<=100_000.0 && current>=0.0 { parts[part]=Some((max,current)); }
            }
            if parts.iter().all(Option::is_none) { return Err("No equipped armor; equip a vest first."); }
            for (part,value) in parts.into_iter().enumerate() {
                let Some((max,current))=value else { continue; };
                let tolerance=(max*0.01).max(0.01);
                if current<max-tolerance {
                    s.check_player(p)?;
                    s.call(ARMOR_SET,&[lo,hi,u64::from(max.to_bits()),part as u64],0)?;
                    if s.float(ARMOR_GET,&[lo,hi,part as u64])?<max-tolerance {
                        return Err("Armor readback failed; earlier parts may have changed.");
                    }
                }
            }
            Ok("Equipped armor verified.")
        },
        Action::Focus=>{
            let mut meters=[None;2];
            for slot in 0..2 {
                if s.flag(FOCUS_ENABLED,&[lo,hi,slot as u64])? {
                    let v=s.float(FOCUS_GET,&[lo,hi,slot as u64])?;
                    if !(0.0..=1.01).contains(&v) { return Err("Unsupported focus meter scale."); }
                    meters[slot]=Some(v);
                }
            }
            if meters.iter().all(Option::is_none) { return Err("No enabled focus slot."); }
            for (slot,value) in meters.into_iter().enumerate() {
                let Some(v)=value else { continue; };
                if v<0.99 {
                    s.check_player(p)?;
                    s.call(FOCUS_SET,&[lo,hi,slot as u64,u64::from(1.0f32.to_bits())],0)?;
                    if !(0.99..=1.01).contains(&s.float(FOCUS_GET,&[lo,hi,slot as u64])?) {
                        return Err("Focus refill not confirmed.");
                    }
                }
            }
            Ok("Enabled focus slots verified.")
        },
        Action::ClearWanted=>{
            s.call(WANTED_SET,&[lo,hi,0],0)?;
            Ok("Clear wanted request issued.")
        },
        Action::RefillAmmo=>{
            if s.flag(AMMO_REFILL,&p.ped.0)? { Ok("Ammo refill returned success.") }
            else { Err("Ammo refill rejected; check equipped weapon.") }
        },
        Action::RepairVehicle|Action::CleanVehicle|Action::StartEngine=>{
            let v=vehicle(s,p)?;
            s.check_player(p)?;
            if vehicle(s,p)?!=v { return Err("Current vehicle changed."); }
            let [a,b]=v.0;
            match action {
                Action::RepairVehicle=>{ s.call(VEHICLE_REPAIR,&[a,b],0)?; },
                Action::CleanVehicle=>{ s.call(VEHICLE_DIRT,&[a,b,0],0)?; },
                Action::StartEngine=>{ s.call(VEHICLE_ENGINE,&[a,b,1,1,0],0)?; },
                _=>unreachable!(),
            }
            Ok("Vehicle request issued.")
        },
        Action::InspectStats=>stats::refresh(s,p),
        Action::SetRank(i,value,expected)=>stats::set_rank(s,p,i,value,expected),
        Action::InspectFitness=>stats::refresh_fitness(s,p),
        Action::StartFitnessTrace=>experiments::start(s,p),
        Action::ReplayFitness(id)=>experiments::replay(s,p,id),
        Action::SetFitness(i,value,expected)=>stats::set_level(s,p,i,value,expected),
        Action::MaxFitness(expected)=>stats::max_fitness(s,p,expected),
        Action::InspectCash=>cash::refresh(s,p),
        Action::GrantCash(amount)=>cash::grant(s,p,amount),
        Action::Waypoint=>teleport::begin(s,p,Destination::Waypoint),
        Action::Forward=>teleport::begin(s,p,Destination::Forward),
        Action::SavePosition=>teleport::save(s,p),
        Action::ReturnPosition=>teleport::begin(s,p,Destination::Return),
        Action::CancelTeleport=>teleport::cancel(s),
        Action::RefillFuel=>{
            let v=vehicle(s,p)?;
            s.check_player(p)?;
            if vehicle(s,p)?!=v { return Err("Current vehicle changed."); }
            let [a,b]=v.0;
            s.call(VEHICLE_FUEL,&[a,b,u64::from(1.0f32.to_bits())],0)?;
            Ok("Fuel refill requested.")
        },
        Action::TogglePlayerInvincible|Action::ToggleVehicleInvincible=>{
            let e=if action==Action::TogglePlayerInvincible {p.ped} else {vehicle(s,p)?};
            let before=s.flag(CAN_DAMAGE,&e.0)?;
            s.check_player(p)?;
            if action==Action::ToggleVehicleInvincible && vehicle(s,p)?!=e {
                return Err("Current vehicle changed.");
            }
            let [a,b]=e.0;
            s.call(INVINCIBLE_SET,&[a,b,u64::from(before)],0)?;
            if s.flag(CAN_DAMAGE,&e.0)?==before { return Err("Invincibility readback unchanged."); }
            Ok(if before {"Invincibility enabled (one-shot)."} else {"Invincibility disabled."})
        },
        Action::Noon|Action::Midnight=>{
            let hour=if action==Action::Noon {12} else {0};
            s.call(CLOCK_SET,&[hour,0,0,1],0)?;
            if s.scalar(CLOCK_HOUR,&[])?==hour as u32 && s.scalar(CLOCK_MINUTE,&[])?==0 {
                Ok("Clock verified.")
            } else { Ok("Clock request issued; immediate readback differs.") }
        },
    }
}
