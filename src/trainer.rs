//! Deliberately small, native-first set of Story Mode actions.
use crate::{acquisition,assist,cash,config,equipment,experiments,spawn,native::{Guid,Player,Session},stats,teleport::{self,Destination}};
use std::time::{Duration,Instant};

const HEALTH_GET:u64=0x158C3F087DC97878;
const HEALTH_SET:u64=0x742054EA53D89812;
// The entity maximum getter and ped maximum setter were tested together upstream.
const ENTITY_HEALTH_MAX:u64=0x92E8F3C3EA28A89F;
const PED_HEALTH_MAX_SET:u64=0xB0CBE62C0A09C873;
const PED_CLEAR_BLOOD:u64=0x5A5BA7E8701DD98A;
const PED_CLEAR_DIRT:u64=0x597BAD5A9A7A26AA;
const PED_CLEAR_WETNESS:u64=0x255BC181638DF889;
const STAMINA_GET:u64=0x76C5574A88A5E358;
const STAMINA_MAX:u64=0x49EC11AA34BD501D;
const STAMINA_SET:u64=0x76405DE098A97F2F;
const VITAL_GET:u64=0x8A0D044446E8FB87;
const VITAL_MAX:u64=0x9B2B5774602469A3;
const VITAL_SET:u64=0xC3357AF4A6E5DEC9;
const FOCUS_ENABLED:u64=0xA062B76B21937A68;
const FOCUS_GET:u64=0xCB46515410D66217;
const FOCUS_ACTIVE:u64=0x82569A0F4E9DDC34;
// Port the three candidate Health/Stamina/Focus buff calls from the earlier
// MIT Menyoo native_fitness.rs. NativeDB confirms Ped + BOOL + BOOL cells,
// not the buff names/effects; no reliable readback is known.
const BUFFS:[u64;3]=[0xB47AFE1F79A7F3AB,0x5C7300FDB87C96D6,0x21568C7116B0B85B];
const BUFF_REQUIRED:&[u64]=&[HEALTH_GET,BUFFS[0],BUFFS[1],BUFFS[2]];
const WANTED_GET:u64=0xF6740262543ACD06;
const WANTED_CLEAR:u64=0x6D738559B1B46693;
const VEHICLE_GET:u64=0xE5D157829F6B52FE;
const IN_VEHICLE:u64=0xD86446245C11B5F8;
const ANY_VEHICLE:u64=0xE2DA35F466854298;
const ON_FOOT:u64=0x4C80A64DFE011982;
const IS_ENTITY_VEHICLE:u64=0xA03313B33C26950B;
const ENTITY_COORDS:u64=0x6C660BB25792A0F9;
// Scarlett NativeDB: Vector3 (two cells), float radius, model key, int flags;
// returns a two-cell Vehicle GUID. Filter flags are a cross-title hypothesis.
const CLOSEST_VEHICLE:u64=0xC9BAE7E4AD0BA2FC;
// Flag 70 is corroborated by the Scarlett trainer examples. 127 is
// still a cross-title hypothesis; never try flag 0. ViceX PORTING.md
// reports a native fault and game freeze with flag 0 on build 1.0.2.1.
// Only independently validated returns are eligible.
const CLOSEST_FLAGS:[u64;2]=[70,127];
// ViceHook 0.3.0 uses GET_ENTITY_COORDS(ped,false), radius 50, model 0,
// flags 70. This is only a query radius; every action keeps the INI limit.
const CLOSEST_SEARCH_RADIUS_M:u8=50;
const NEARBY_VEHICLE_REQUIRED:&[u64]=&[ANY_VEHICLE,ON_FOOT,IS_ENTITY_VEHICLE,ENTITY_COORDS,CLOSEST_VEHICLE,crate::native::EXISTS];
// Explicit physical selection, not another nearest-vehicle filter or pool walk.
// Scarlett NativeDB confirms 8/1 cells for the synchronous ray and 6/1
// for its result. The trace/option flags are conservative cross-title values.
const VEHICLE_RAY_START:u64=0x5CE1AA79C886F927;
const VEHICLE_RAY_RESULT:u64=0xAEF704E212175383;
const VEHICLE_RAY_FLAGS:u64=3;
const VEHICLE_RAY_OPTIONS:u64=7;
const VEHICLE_RAY_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,ANY_VEHICLE,ON_FOOT,
    IS_ENTITY_VEHICLE,ENTITY_COORDS,crate::native::EXISTS,teleport::FORWARD,
    VEHICLE_RAY_START,VEHICLE_RAY_RESULT];
const SEAT_COUNT:u64=0x00C5E83C65A878C9;
const MAX_PASSENGERS:u64=0xEA19D1F9563AA0E3;
const MODEL_VEHICLE:u64=0xD21824F5CAB09D98;
const SEAT_READ:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,MODEL_GET,MODEL_VEHICLE,MODEL_BOAT,MODEL_TRAIN,SEAT_COUNT,MAX_PASSENGERS,SEAT_FREE,SEAT_PED];
const SEAT_WRITE:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,MODEL_GET,MODEL_VEHICLE,MODEL_BOAT,MODEL_TRAIN,SEAT_COUNT,MAX_PASSENGERS,SEAT_FREE,SEAT_PED,SEAT_SET,VEHICLE_STOPPED,IN_AIR,SPEED];
const SEAT_FREE:u64=0x355B131B1FAD3E4E;
const SEAT_PED:u64=0x8F49AC9944BF22DD;
const SEAT_SET:u64=0x61E3F9C208A4F29D;
const VEHICLE_REPAIR:u64=0x562E51A9867EED7D;
const ENGINE_HEALTH:u64=0xBC4DDF7E6F240053;
const BODY_HEALTH:u64=0x81CC3E91BDEEC47A;
const TANK_HEALTH:u64=0x92AF6741E1A564CA;
const ENGINE_HEALTH_SET:u64=0x74B9AB107423A466;
const BODY_HEALTH_SET:u64=0x0D73985FAA33551B;
const TANK_HEALTH_SET:u64=0x1C4136B3954D6E71;
const LOCK_GET:u64=0xB0DB962C379802EB;
const LOCK_SET:u64=0xF8A2AA2669087595;
// RAGE.Tools Scarlett and ScriptHook VI agree on both alarm natives.
// Disarm one selected vehicle; no periodic enforcement or siren mutation.
const ALARM_GET:u64=0xBADBA0A62170658B;
const ALARM_SET:u64=0xAF1B44ADE11A2AB3;
const ALARM_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,ALARM_GET,ALARM_SET];
// Corroborated Xbox Scarlett / PS5 native signatures. The entry task owns
// the target; no nearest-car search or physics probe in this assist.
const TRY_LOCKED_VEHICLE:u64=0x201A0973BB2D72A2;
const ENTERING_VEHICLE:u64=0x27C85A0306D96E51;
pub(crate) const AUTO_UNLOCK_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,
    crate::native::EXISTS,IS_ENTITY_VEHICLE,ENTITY_COORDS,TRY_LOCKED_VEHICLE,
    ENTERING_VEHICLE,LOCK_GET,LOCK_SET];
const TYRES_BURST_GET:u64=0x04A118052839F2CC;
const TYRES_BURST_SET:u64=0xCAEF901A142F5B16;
const REPAIR_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_REPAIR,ENGINE_HEALTH,BODY_HEALTH,TANK_HEALTH,ENGINE_HEALTH_SET,BODY_HEALTH_SET,TANK_HEALTH_SET];
const VEHICLE_DIRT:u64=0x116EA2F58A73CB9F;
const VEHICLE_ENGINE:u64=0x3465D18749B305EB;
const ENGINE_RUNNING:u64=0xD33613CFE552CF8A;
const GETTING_INTO_VEHICLE:u64=0xA8DDB87144F9D4D4;
pub(crate) const AUTO_ALARM_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,
    IS_ENTITY_VEHICLE,ENTITY_COORDS,TRY_LOCKED_VEHICLE,GETTING_INTO_VEHICLE,ENTERING_VEHICLE,ALARM_GET,ALARM_SET];
pub(crate) const AUTO_START_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,
    IS_ENTITY_VEHICLE,SEAT_PED,ENGINE_RUNNING,VEHICLE_ENGINE];
// RAGE.Tools Scarlett research: needs-key setter (one access bit),
// combined key-lock predicate, and inferred hotwire requirement setter.
// PS5 native table corroborates the hashes, not the proposed semantics.
const VEHICLE_NEEDS_KEYS:u64=0xE0EF4FFB6A7C23C7;
const VEHICLE_KEY_LOCKED:u64=0x4ED3FB8C7EAA94AF;
const VEHICLE_NEEDS_HOTWIRE:u64=0xE645C63385285F13;
// One-shot access tools use the already researched Scarlett native bindings,
// not PC Menyoo RVAs or process-global immobilizer flags.
const MANUAL_KEYS_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,
    IS_ENTITY_VEHICLE,SEAT_PED,VEHICLE_KEY_LOCKED,VEHICLE_NEEDS_KEYS];
const MANUAL_HOTWIRE_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,
    IS_ENTITY_VEHICLE,SEAT_PED,VEHICLE_NEEDS_HOTWIRE];
pub(crate) const AUTO_KEYS_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,
    IS_ENTITY_VEHICLE,ENTITY_COORDS,TRY_LOCKED_VEHICLE,GETTING_INTO_VEHICLE,ENTERING_VEHICLE,SEAT_PED,
    VEHICLE_KEY_LOCKED,VEHICLE_NEEDS_KEYS];
pub(crate) const AUTO_HOTWIRE_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,crate::native::EXISTS,
    IS_ENTITY_VEHICLE,ENTITY_COORDS,TRY_LOCKED_VEHICLE,GETTING_INTO_VEHICLE,ENTERING_VEHICLE,SEAT_PED,
    VEHICLE_NEEDS_HOTWIRE];
const VEHICLE_DOORS_SHUT:u64=0xA4EE0DA55B00329B;
const VEHICLE_STOPPED:u64=0x8CECADBE873CCEE5;
const VEHICLE_FUEL:u64=0x27AF2B2CB362AC7B;
const ROTATION_GET:u64=0x3CD34B701F635079;
const ROTATION_SET:u64=0x0121BBE16337CEB2;
const UPRIGHT:u64=0x2B04D9A709095027;
const SPEED:u64=0x5ACC207E04945AEF;
const IN_AIR:u64=0xB68DFF497791C813;
const MODEL_GET:u64=0x6DEF2C9A2589560C;
const MODEL_BOAT:u64=0xA48BC4EA86630383;
const MODEL_TRAIN:u64=0x3E120E8B03F73707;
// GTA VI WEAPON::_SET_PED_INFINITE_AMMO_CLIP, two GUID cells + bool.
// https://gta6.gg/natives/0x494358BE0455E1F9/ (no getter; test only).
const INFINITE_CLIP:u64=0x494358BE0455E1F9;
const CAN_DAMAGE_SET:u64=0x46F179E0F2F92ADD;
const CAN_DAMAGE:u64=0x0D0FFA028A20618C;
const VEHICLE_STATUS_REQUIRED:&[u64]=&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,MODEL_GET,SPEED,ENGINE_HEALTH,BODY_HEALTH,TANK_HEALTH,LOCK_GET,CAN_DAMAGE];
const CLOCK_HOUR:u64=0x3D4E6E6637D30DF7;
const CLOCK_MINUTE:u64=0x47DC2440B1E9DDCE;
const CLOCK_SET:u64=0x04D21127C5AD3A60;
// Seven-cell Scarlett SET_WEATHER_TYPE ABI, plus documented scalar getters.
const WEATHER_SET:u64=0x01F6A4A5A6E8B0E5;
const WEATHER_PREV:u64=0x4358CD16B414BD51;
const WEATHER_NEXT:u64=0x09D5557CAEFDE2C9;
const WEATHER_CLEAR_OVERRIDE:u64=0x9001C33C7F5C670E;
const WEATHER_CLEAR_PERSIST:u64=0xECE1B51627A201A3;
// Optional zero-argument scalar readers, corroborated in Scarlett NativeDB.
const WEATHER_RAIN:u64=0x3ECFDDB46CE4A0B3;
const WEATHER_WIND:u64=0xFBEEAF5B004818B1;
const WEATHER_SNOW:u64=0xBE41E8F6E1A28D8F;

// Restrict the choices to presets with distinct upstream gameplay readbacks.
// The request's JOAAT key and the resolved weather hash are not interchangeable.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Weather { Sunny,Overcast,Fog }
impl Weather {
    fn keys(self)->(u32,u32){
        match self {
            Self::Sunny=>(0x614A1F91,0x57F53C65),
            Self::Overcast=>(0xBB898D2D,0x5EBC0DF0),
            Self::Fog=>(0xD61BDE01,0x9033FF87),
        }
    }
    fn matches(self,sample:[u32;2])->bool{
        sample.contains(&self.keys().1)
    }
}
// ScriptHook VI generated trainer_data.inc contains these named script keys.
// Neither has a verified resolved weather hash; never guess one.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ExtraWeather{Thunderstorm,Hurricane}
impl ExtraWeather{
    fn key(self)->u32{
        match self{Self::Thunderstorm=>0x7C1C4A13,Self::Hurricane=>0x320D0951}
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Action {
    Health,Stamina,Vitals,InspectVitalParts,CaptureArmorBaseline,CompareArmorBaseline,GrantBodyArmor,InspectBodyArmor,GrantCatalogItem(u8),InspectFocus,CaptureFocusBaseline,CompareFocusBaseline,ClearWanted,WipeCriminalId,RefillFocus,RefillAmmo,MaxOwnedAmmo,
    InspectHealth,SetMaxHealth(u32,u32),CleanPlayer,StopEngine,CloseVehicleDoors,
    InspectWeapons,InspectAmmoPools,RaiseAmmoPool(u32,i32,i32),AcquireWeapon(u8),EquipWeapon(u8),SpawnVehicle(u16,u8),CancelSpawn,RecheckSpawn,
    RepairVehicle,CleanVehicle,StartEngine,RefillFuel,TogglePlayerDamageProtection,ToggleVehicleDamageProtection,InspectVehicleStatus,InspectTracker,RemoveTracker(Option<crate::extras::TrackerBinding>),
    VehicleLock(bool,Option<VehicleTarget>),SuppressVehicleAlarm(Option<VehicleTarget>),BypassVehicleAccess(bool,Option<VehicleTarget>),SelectVehicleAhead,ClearVehicleSelection,ToggleTyreProtection,InspectSeats,MoveSeat(SeatBinding,u8),EnterSeat(SeatBinding,u8),
    InspectStats,ApplyRanks(stats::RankEdits),InspectFitness,CaptureFitnessProgress,CompareFitnessProgress,SetFitness(u8,u8,u8),MaxFitness([u8;3]),SetGymLevel(u8,u8,u8),MaxGymLevels([u8;3]),InspectCash,GrantCash(u32),
    Waypoint,WaypointAt(teleport::WaypointKey),InspectWaypoint,ClearWaypoint(teleport::WaypointKey),ToCompanion,Forward,SavePosition(u8),ReturnPosition(u8),ClearPosition(u8),PreviousPosition,
    InspectPosition,Coordinates(i32,i32),CancelTeleport,InspectClock,SetClock(u8,u8),Noon,Midnight,
    InspectWeather,SetWeather(Weather),TestWeather(ExtraWeather),ClearWeather,
    RefillAllVitals,TestAllBuffs(bool),BoostCapacities(bool),ToggleAssist(assist::Mode),EnableSurvivalAssists,ApplyAssistProfile(u16),SaveCurrentAssistPreset,PauseAssists,StopAssists,UprightVehicle,ServiceVehicle,TestInfiniteClip(bool),
}
impl Action {
    pub(crate) fn allowed(self,cfg:config::Settings)->bool{
        match self {
            Self::InspectFitness|Self::CaptureFitnessProgress|Self::CompareFitnessProgress=>cfg.fitness_saved,
            Self::SetFitness(..)|Self::MaxFitness(..)=>cfg.fitness_saved,
            Self::SetGymLevel(..)|Self::MaxGymLevels(..)=>cfg.fitness_saved&&cfg.fitness_sync,
            Self::InspectFocus|Self::CaptureFocusBaseline|Self::CompareFocusBaseline|Self::RefillFocus=>cfg.focus,
            Self::WipeCriminalId=>cfg.crime_wipe,
            Self::InspectTracker|Self::RemoveTracker(_)=>cfg.vehicle_tracker,
            Self::TestAllBuffs(_)=>cfg.buffs,
            Self::GrantBodyArmor|Self::InspectBodyArmor|Self::ToggleAssist(assist::Mode::ArmorStock)=>cfg.armor_items,
            Self::GrantCatalogItem(_)=>cfg.inventory_items,
            Self::TestWeather(_)=>cfg.weather_extra,
            Self::Forward=>cfg.forward_teleport,
            Self::TestInfiniteClip(_)=>cfg.infinite_clip,
            Self::AcquireWeapon(_)=>cfg.weapon_acquisition,
            Self::EnterSeat(..)=>cfg.nearby_vehicle_entry,
            Self::SelectVehicleAhead|Self::ClearVehicleSelection=>cfg.nearby_vehicle_lock||cfg.nearby_vehicle_entry,
            Self::ToggleAssist(assist::Mode::VehicleUnlock)=>cfg.nearby_vehicle_lock,
            Self::SpawnVehicle(..)|Self::CancelSpawn|Self::RecheckSpawn=>cfg.vehicle_spawn,
            _=>true,
        }
    }
    pub(crate) fn experimental(self)->bool{!self.allowed(config::Settings::experiments_off())}
    pub(crate) fn label(self)->&'static str {
        match self {
            Self::Health=>"Refill health",
            Self::GrantBodyArmor=>"Add armor consumable (test)",
            Self::InspectBodyArmor=>"Refresh armor stock",
            Self::GrantCatalogItem(index)=>acquisition::armor::catalog_label(index),
            Self::InspectHealth=>"Refresh runtime health",
            Self::SetMaxHealth(..)=>"Apply maximum health and refill",
            Self::CleanPlayer=>"Clean and dry current player",
            Self::StopEngine=>"Stop engine (parked driver)",
            Self::CloseVehicleDoors=>"Close doors (stopped vehicle)",
            Self::Stamina=>"Refill stamina",
            Self::Vitals=>"Refill existing armor / vitals",
            Self::InspectVitalParts=>"Refresh armor / vital parts",
            Self::CaptureArmorBaseline=>"Capture armor baseline",
            Self::CompareArmorBaseline=>"Compare armor baseline",
            Self::RefillAllVitals=>"Refill health, stamina & vitals",
            Self::TestAllBuffs(true)=>"Apply all buffs (test)",
            Self::TestAllBuffs(false)=>"Remove all buffs (test)",
            Self::BoostCapacities(false)=>"Boost all capacities +10",
            Self::BoostCapacities(true)=>"Max all capacities",
            Self::ToggleAssist(mode)=>mode.label(),
            Self::EnableSurvivalAssists=>"Enable all survival assists",
            Self::ApplyAssistProfile(_)=>"Apply selected assist preferences",
            Self::SaveCurrentAssistPreset=>"Save live assists as preset",
            Self::PauseAssists=>"Pause all (keep preferences)",
            Self::StopAssists=>"Disable all / clear preferences",
            Self::UprightVehicle=>"Upright stopped vehicle",
            Self::ServiceVehicle=>"Service vehicle (repair, clean, fuel)",
            Self::TestInfiniteClip(true)=>"No reload ON (test)",
            Self::TestInfiniteClip(false)=>"No reload OFF (test)",
            Self::InspectFocus=>"Read special ability state",
            Self::CaptureFocusBaseline=>"Capture FULL Focus baseline",
            Self::CompareFocusBaseline=>"Compare Focus baseline",
            Self::InspectWeapons=>"Refresh full catalog (optional)",
            Self::InspectAmmoPools=>"Refresh ammo types (optional)",
            Self::RaiseAmmoPool(..)=>"Raise shared ammo reserve",
            Self::AcquireWeapon(_)=>"Acquire selected firearm",
            Self::EquipWeapon(_)=>"Equip selected firearm",
            Self::SpawnVehicle(..)=>"Spawn selected vehicle",
            Self::CancelSpawn=>"Stop spawn / observation",
            Self::RecheckSpawn=>"Check last spawn",
            Self::ClearWanted=>"Clear wanted level",
            Self::WipeCriminalId=>"Wipe Criminal ID (test)",
            Self::RefillFocus=>"Refill captured Focus (test)",
            Self::InspectTracker=>"Refresh fitted tracker",
            Self::RemoveTracker(_)=>"Remove tracker mod (test)",
            Self::RefillAmmo=>"Refill current ammo type",
            Self::MaxOwnedAmmo=>"Max all owned ammo types",
            Self::SelectVehicleAhead=>"Select vehicle in front (test)",
            Self::ClearVehicleSelection=>"Return to automatic vehicle lookup",
            Self::VehicleLock(false,_)=>"Unlock vehicle",
            Self::VehicleLock(true,_)=>"Lock vehicle",
            Self::SuppressVehicleAlarm(_)=>"Disable vehicle alarm",
            Self::BypassVehicleAccess(false,_)=>"Clear key requirement (test)",
            Self::BypassVehicleAccess(true,_)=>"Clear hotwire requirement (test)",
            Self::ToggleTyreProtection=>"Toggle tyre protection",
            Self::InspectSeats=>"Refresh vehicle seats",
            Self::MoveSeat(..)=>"Move to selected free seat",
            Self::EnterSeat(..)=>"Enter selected nearby seat",
            Self::RepairVehicle=>"Repair current vehicle",
            Self::CleanVehicle=>"Clean current vehicle",
            Self::StartEngine=>"Start engine",
            Self::RefillFuel=>"Refill fuel",
            Self::TogglePlayerDamageProtection=>"Toggle player damage protection",
            Self::ToggleVehicleDamageProtection=>"Toggle vehicle damage protection",
            Self::InspectVehicleStatus=>"Refresh current vehicle status",
            Self::InspectStats=>"Refresh statistics",
            Self::ApplyRanks(_)=>"Apply capacity drafts",
            Self::InspectFitness=>"Refresh saved Fitness",
            Self::CaptureFitnessProgress=>"Capture progress baseline",
            Self::CompareFitnessProgress=>"Compare after activity",
            Self::SetFitness(..)=>"Apply saved Fitness level",
            Self::MaxFitness(..)=>"Max all Fitness levels (experimental)",
            Self::SetGymLevel(..)=>"Sync Gym level + linked capacity (test)",
            Self::MaxGymLevels(..)=>"Max Gym levels + capacities (test)",
            Self::InspectCash=>"Refresh cash balance",
            Self::GrantCash(100)=>"Add $100 (transaction)",
            Self::GrantCash(1_000)=>"Add $1,000 (transaction)",
            Self::GrantCash(10_000)=>"Add $10,000 (transaction)",
            Self::GrantCash(100_000)=>"Add $100,000 (transaction)",
            Self::GrantCash(1_000_000)=>"Add $1,000,000 (transaction)",
            Self::GrantCash(_)=>"Add selected cash (transaction)",
            Self::Waypoint|Self::WaypointAt(_)=>"Teleport to map waypoint",
            Self::InspectWaypoint=>"Refresh map waypoint",
            Self::ClearWaypoint(_)=>"Clear map waypoint",
            Self::ToCompanion=>"Teleport near other protagonist",
            Self::Forward=>"Forward 5 m",
            Self::SavePosition(_)=>"Save current position in slot",
            Self::ReturnPosition(_)=>"Teleport to saved slot",
            Self::ClearPosition(_)=>"Clear selected slot",
            Self::PreviousPosition=>"Return to previous teleport origin",
            Self::InspectPosition=>"Refresh current position",
            Self::Coordinates(..)=>"Teleport to X/Y (ground)",
            Self::CancelTeleport=>"Cancel teleport / clear focus",
            Self::InspectClock=>"Refresh game clock",
            Self::SetClock(..)=>"Apply selected game time",
            Self::Noon=>"Set time to 12:00",
            Self::Midnight=>"Set time to 00:00",
            Self::InspectWeather=>"Refresh weather state",
            Self::SetWeather(Weather::Sunny)=>"Set sunny weather",
            Self::SetWeather(Weather::Overcast)=>"Set overcast weather",
            Self::SetWeather(Weather::Fog)=>"Set foggy weather",
            Self::TestWeather(ExtraWeather::Thunderstorm)=>"Request thunderstorm (test)",
            Self::TestWeather(ExtraWeather::Hurricane)=>"Request hurricane (test)",
            Self::ClearWeather=>"Clear weather override",
        }
    }
    pub(crate) fn required(self)->&'static [u64] {
        match self {
            Self::Health=>&[HEALTH_GET,ENTITY_HEALTH_MAX,HEALTH_SET],
            Self::GrantBodyArmor|Self::InspectBodyArmor|Self::GrantCatalogItem(_)=>&[HEALTH_GET],
            Self::InspectHealth=>&[HEALTH_GET,ENTITY_HEALTH_MAX],
            Self::SetMaxHealth(..)=>&[HEALTH_GET,ENTITY_HEALTH_MAX,PED_HEALTH_MAX_SET,HEALTH_SET],
            Self::CleanPlayer=>&[HEALTH_GET,PED_CLEAR_BLOOD,PED_CLEAR_DIRT,PED_CLEAR_WETNESS],
            Self::StopEngine=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_ENGINE,VEHICLE_STOPPED,IN_AIR,SPEED,SEAT_PED],
            Self::CloseVehicleDoors=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_DOORS_SHUT,VEHICLE_STOPPED,IN_AIR,SPEED],
            Self::Stamina=>&[HEALTH_GET,STAMINA_GET,STAMINA_MAX,STAMINA_SET],
            Self::Vitals=>&[HEALTH_GET,VITAL_GET,VITAL_MAX,VITAL_SET],
            Self::InspectVitalParts|Self::CaptureArmorBaseline|Self::CompareArmorBaseline=>&[HEALTH_GET,VITAL_GET,VITAL_MAX],
            Self::TestAllBuffs(_)=>BUFF_REQUIRED,
            Self::InspectFocus|Self::CaptureFocusBaseline|Self::CompareFocusBaseline=>&[HEALTH_GET,FOCUS_ENABLED,FOCUS_ACTIVE,FOCUS_GET],
            Self::InspectWeapons|Self::InspectAmmoPools=>equipment::INSPECT_REQUIRED,
            Self::RaiseAmmoPool(..)=>equipment::REQUIRED,
            Self::AcquireWeapon(_)=>acquisition::REQUIRED,
            Self::EquipWeapon(_)=>equipment::EQUIP_REQUIRED,
            Self::SpawnVehicle(..)=>spawn::REQUIRED,
            Self::CancelSpawn=>&[],
            Self::RecheckSpawn=>spawn::RECHECK_REQUIRED,
            Self::ClearWanted=>&[WANTED_GET,WANTED_CLEAR],
            Self::WipeCriminalId=>crate::extras::CRIME_REQUIRED,
            Self::RefillFocus=>crate::extras::FOCUS_REQUIRED,
            Self::InspectTracker=>crate::extras::TRACKER_READ,
            Self::RemoveTracker(_)=>crate::extras::TRACKER_WRITE,
            Self::RefillAllVitals=>&[HEALTH_GET,ENTITY_HEALTH_MAX,HEALTH_SET,STAMINA_GET,STAMINA_MAX,STAMINA_SET,VITAL_GET,VITAL_MAX,VITAL_SET],
            Self::BoostCapacities(_)=>stats::WRITE,
            Self::ToggleAssist(mode)=>mode.required(),
            Self::EnableSurvivalAssists=>Self::RefillAllVitals.required(),
            Self::ApplyAssistProfile(_)|Self::SaveCurrentAssistPreset=>&[HEALTH_GET],
            Self::PauseAssists|Self::StopAssists=>&[],
            Self::UprightVehicle=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,ROTATION_GET,ROTATION_SET,UPRIGHT,SPEED,IN_AIR,MODEL_GET,MODEL_BOAT,MODEL_TRAIN],
            Self::ServiceVehicle=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_REPAIR,ENGINE_HEALTH,BODY_HEALTH,TANK_HEALTH,
                ENGINE_HEALTH_SET,BODY_HEALTH_SET,TANK_HEALTH_SET,VEHICLE_DIRT,VEHICLE_FUEL],
            Self::TestInfiniteClip(_)=>&[HEALTH_GET,INFINITE_CLIP],
            Self::RefillAmmo=>assist::Mode::Ammo.required(),
            Self::RepairVehicle=>REPAIR_REQUIRED,
            Self::MaxOwnedAmmo=>equipment::REQUIRED,
            Self::VehicleLock(..)=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,LOCK_GET,LOCK_SET],
            Self::SuppressVehicleAlarm(_)=>ALARM_REQUIRED,
            Self::BypassVehicleAccess(false,_)=>MANUAL_KEYS_REQUIRED,
            Self::BypassVehicleAccess(true,_)=>MANUAL_HOTWIRE_REQUIRED,
            Self::SelectVehicleAhead=>VEHICLE_RAY_REQUIRED,
            Self::ClearVehicleSelection=>&[],
            Self::ToggleTyreProtection=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,TYRES_BURST_GET,TYRES_BURST_SET],
            Self::InspectSeats=>SEAT_READ,
            Self::MoveSeat(..)|Self::EnterSeat(..)=>SEAT_WRITE,
            Self::CleanVehicle=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_DIRT],
            Self::StartEngine=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_ENGINE],
            Self::RefillFuel=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,VEHICLE_FUEL],
            Self::TogglePlayerDamageProtection=>&[HEALTH_GET,CAN_DAMAGE_SET,CAN_DAMAGE],
            Self::ToggleVehicleDamageProtection=>&[HEALTH_GET,VEHICLE_GET,IN_VEHICLE,CAN_DAMAGE_SET,CAN_DAMAGE],
            Self::InspectVehicleStatus=>VEHICLE_STATUS_REQUIRED,
            Self::InspectStats=>stats::READ,
            Self::ApplyRanks(_)=>stats::WRITE,
            Self::InspectFitness=>stats::FITNESS_READ,
            Self::CaptureFitnessProgress|Self::CompareFitnessProgress=>stats::READ,
            Self::SetFitness(..)|Self::MaxFitness(..)=>stats::FITNESS_WRITE,
            Self::SetGymLevel(..)|Self::MaxGymLevels(..)=>stats::GYM_WRITE,
            Self::InspectCash|Self::GrantCash(_)=>&[], // pinned internal worker checks in cash.rs
            Self::Waypoint|Self::WaypointAt(_)=>teleport::WAYPOINT_REQUIRED,
            Self::InspectWaypoint=>teleport::WAYPOINT_READ,
            Self::ClearWaypoint(_)=>teleport::WAYPOINT_CLEAR,
            Self::ToCompanion=>teleport::COMPANION_REQUIRED,
            Self::Forward=>teleport::FORWARD_REQUIRED,
            Self::SavePosition(_)=>teleport::SAVE_REQUIRED,
            Self::InspectPosition=>teleport::POSITION_REQUIRED,
            Self::ReturnPosition(_)|Self::PreviousPosition=>teleport::RETURN_REQUIRED,
            Self::ClearPosition(_)=>&[],
            Self::Coordinates(..)=>teleport::COORD_REQUIRED,
            Self::CancelTeleport=>teleport::CANCEL_REQUIRED,
            Self::InspectClock=>&[CLOCK_HOUR,CLOCK_MINUTE],
            Self::Noon|Self::Midnight|Self::SetClock(..)=>&[CLOCK_HOUR,CLOCK_MINUTE,CLOCK_SET],
            Self::InspectWeather=>&[WEATHER_PREV,WEATHER_NEXT],
            Self::SetWeather(_)|Self::TestWeather(_)=>&[WEATHER_SET,WEATHER_PREV,WEATHER_NEXT],
            Self::ClearWeather=>&[WEATHER_CLEAR_OVERRIDE,WEATHER_CLEAR_PERSIST,WEATHER_PREV,WEATHER_NEXT],
        }
    }
}

const FOCUS_SAMPLE_AGE:Duration=Duration::from_secs(10);
const FOCUS_COMPARE_AGE:Duration=Duration::from_secs(30*60);
#[derive(Clone,Copy,Debug,PartialEq)]
struct FocusSlot {enabled:bool,active:bool,amount:f32}
impl FocusSlot{
    fn state(self)->&'static str{
        if self.active{"active"}else if self.enabled{"enabled"}else{"disabled"}
    }
}
#[derive(Clone,Copy,Debug)]
struct FocusView {player:Player,slots:[FocusSlot;2],context:stats::FocusContext,at:Instant}
#[derive(Clone,Copy)]
struct FocusComparison {before:FocusView,after:Option<FocusView>}
impl FocusComparison{
    fn pending(self,p:Player,now:Instant)->bool{
        self.before.player==p&&self.after.is_none()&&now.saturating_duration_since(self.before.at)<FOCUS_COMPARE_AGE
    }
}
#[derive(Default)]
struct FocusDiagnostics {view:Option<FocusView>,comparison:Option<FocusComparison>}
impl FocusDiagnostics{
    fn observe_player(&mut self,p:Option<Player>){
        if self.view.is_some_and(|v|Some(v.player)!=p){self.view=None;}
        if self.comparison.is_some_and(|c|Some(c.before.player)!=p){self.comparison=None;}
    }
    fn pending(&self,p:Option<Player>,now:Instant)->Option<FocusView>{
        let p=p?;
        self.comparison.filter(|c|c.pending(p,now)).map(|c|c.before)
    }
}
// Require the player to observe a full HUD, then actually use the ability.
// The only eligible slot is the one whose amount fell while all other
// sampled ability states stayed stable. This is correlation, not proof.
const FOCUS_REPLAY_AGE:Duration=Duration::from_secs(120);
fn same_focus_capacity(a:stats::FocusContext,b:stats::FocusContext)->bool{
    a.live_capacity==b.live_capacity&&a.saved_capacity==b.saved_capacity&&a.saved_level==b.saved_level
}
fn calibrated_focus(c:FocusComparison,p:Player,now:Instant)->Result<(u8,f32),&'static str>{
    let after=c.after.ok_or("Compare after using Focus first.")?;
    if c.before.player!=p||after.player!=p||now.saturating_duration_since(c.before.at)>=FOCUS_COMPARE_AGE
        ||now.saturating_duration_since(after.at)>=FOCUS_REPLAY_AGE{
        return Err("Focus calibration expired or player changed; capture again.");
    }
    if !same_focus_capacity(c.before.context,after.context){return Err("Focus capacity or level changed; capture again.");}
    let mut target=None;
    for (i,(a,b)) in c.before.slots.into_iter().zip(after.slots).enumerate(){
        if a.active||b.active||a.enabled!=b.enabled{
            return Err("Wait until Focus is inactive before capturing/comparing.");
        }
        if (a.amount-b.amount).abs()<=0.01{continue;}
        if target.is_some()||!a.enabled||a.amount-b.amount<=0.01
            ||!crate::extras::focus_target_valid(i as u8,a.amount)||b.amount<0.0{
            return Err("No unique bounded Focus decrease; capture full HUD and use Focus again.");
        }
        target=Some((i as u8,a.amount));
    }
    target.ok_or("Neither ability amount fell; HUD may use another meter. Export diagnostics.")
}
pub(crate) fn focus_refill_ready(player:Option<Player>)->bool{
    let Some(p)=player else{return false;};
    let state=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner());
    state.comparison.is_some_and(|c|calibrated_focus(c,p,Instant::now()).is_ok())
}
static FOCUS_DIAGNOSTICS:std::sync::Mutex<FocusDiagnostics>=std::sync::Mutex::new(FocusDiagnostics{view:None,comparison:None});
pub(crate) fn observe_focus_player(player:Option<Player>){
    if config::get().focus{
        FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner()).observe_player(player);
    }
}
fn read_focus(s:&Session<'_>,p:Player)->Result<FocusView,&'static str>{
    s.check_player(p)?;
    let health=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
    if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
    let [a,b]=p.ped.0;
    let mut slots=[FocusSlot{enabled:false,active:false,amount:0.0};2];
    for (i,v) in slots.iter_mut().enumerate(){
        s.check_player(p)?;
        let args=[a,b,i as u64];
        let enabled=s.flag(FOCUS_ENABLED,&args)?;
        let active=s.flag(FOCUS_ACTIVE,&args)?;
        let amount=s.float(FOCUS_GET,&args)?;
        if !(0.0..=1_000_000.0).contains(&amount){return Err("Invalid raw ability amount.");}
        *v=FocusSlot{enabled,active,amount};
    }
    let context=stats::focus_context(s,p)?;
    s.check_player(p)?;
    Ok(FocusView{player:p,slots,context,at:Instant::now()})
}
fn focus_change(before:FocusSlot,after:FocusSlot)->bool{
    before.enabled!=after.enabled||before.active!=after.active||(before.amount-after.amount).abs()>0.01
}
fn focus_delta_label(slot:usize,before:FocusSlot,after:FocusSlot)->String{
    let delta=if (after.amount-before.amount).abs()<=0.01{0.0}else{after.amount-before.amount};
    if before.state()!=after.state(){format!("Ability {slot}: {delta:+.2} {}>{}",before.state(),after.state())}
    else{format!("Ability {slot}: {delta:+.2} ({})",after.state())}
}
pub(crate) fn focus_compare_ready(player:Option<Player>)->bool{
    FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner()).pending(player,Instant::now()).is_some()
}
pub(crate) fn focus_compare_status(player:Option<Player>)->&'static str{
    if player.is_none(){return "no player";}
    let state=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner());
    match state.comparison.filter(|c|Some(c.before.player)==player){
        Some(c) if c.after.is_some()=>"completed",
        Some(c) if c.before.at.elapsed()>=FOCUS_COMPARE_AGE=>"expired",
        Some(_)=>"ready",
        None=>"capture first",
    }
}
// Read-only diagnostics; the old charge native did not refill the HUD.
fn focus_sample(s:&Session<'_>,p:Player,action:Action)->Result<&'static str,&'static str>{
    let before={
        let mut state=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner());
        state.view=None;
        match action{
            Action::CaptureFocusBaseline|Action::InspectFocus=>{state.comparison=None;None},
            Action::CompareFocusBaseline=>Some(state.pending(Some(p),Instant::now()).ok_or("Capture a fresh Focus baseline first.")?),
            _=>return Err("Invalid Focus diagnostic action."),
        }
    };
    let view=match read_focus(s,p){
        Ok(view)=>view,
        Err(e)=>{
            FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner()).comparison=None;
            return Err(e);
        },
    };
    let mut state=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner());
    state.view=Some(view);
    match action{
        Action::CaptureFocusBaseline=>{
            state.comparison=Some(FocusComparison{before:view,after:None});
            drop(state);
            experiments::note(format!("{} Focus baseline (read-only): slots={:?}; context={:?}",p.name(),view.slots,view.context));
            Ok("Baseline captured; HUD must be full. Use Focus, wait until inactive, then compare.")
        },
        Action::CompareFocusBaseline=>{
            let before=before.ok_or("Focus baseline unavailable.")?;
            if !state.comparison.is_some_and(|c|c.pending(p,view.at)){
                state.comparison=None;
                return Err("Focus baseline expired; capture again.");
            }
            state.comparison=Some(FocusComparison{before,after:Some(view)});
            drop(state);
            let changed:Vec<_>=(0..view.slots.len()).filter(|&i|focus_change(before.slots[i],view.slots[i])).collect();
            experiments::note(format!("{} Focus comparison: elapsed_ms={} changed_slots={changed:?}; before={:?} context={:?}; after={:?} context={:?}; correlation only, units and maximum unconfirmed",
                p.name(),view.at.saturating_duration_since(before.at).as_millis(),before.slots,before.context,view.slots,view.context));
            let calibration=calibrated_focus(FocusComparison{before,after:Some(view)},p,view.at);
            experiments::note(format!("{} Focus refill calibration: {calibration:?}; attribute candidates in context are slots 17/23/24",p.name()));
            Ok(if calibration.is_ok(){"One decreased ability slot identified; refill captured Focus available for 120 s."}
                else{"No eligible unique Focus calibration; export log. No write performed."})
        },
        Action::InspectFocus=>{
            drop(state);
            experiments::note(format!("{} raw ability slots (read-only): {:?}; context={:?}",p.name(),view.slots,view.context));
            Ok("Raw ability values sampled; units and maximum unconfirmed.")
        },
        _=>Err("Invalid Focus diagnostic action."),
    }
}
fn refill_calibrated_focus(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let comparison=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner()).comparison
        .ok_or("Capture full Focus, use it, then compare before refill.")?;
    let (slot,target)=calibrated_focus(comparison,p,Instant::now())?;
    let current=read_focus(s,p)?;
    let compared=comparison.after.ok_or("Focus comparison unavailable.")?;
    if !same_focus_capacity(comparison.before.context,current.context){
        return Err("Focus capacity or level changed; capture again.");
    }
    let i=usize::from(slot);
    let observed=current.slots[i];
    if !observed.enabled||observed.active||!(0.0..=target).contains(&observed.amount)
        ||focus_change(compared.slots[1-i],current.slots[1-i]){
        return Err("Ability state changed since comparison; capture again.");
    }
    // Consume the comparison before the one-shot setter; never replay an
    // uncertain write. Keep an independent read-only post-call sample.
    *FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner())=FocusDiagnostics::default();
    let result=crate::extras::refill_focus(s,p,slot,target,observed.amount);
    if let Ok(view)=read_focus(s,p){
        experiments::note(format!("{} after calibrated Focus test: {:?}; context={:?}; result={result:?}",p.name(),view.slots,view.context));
        FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner()).view=Some(view);
    }else{
        experiments::note(format!("{} after calibrated Focus test: readback sample unavailable; result={result:?}",p.name()));
    }
    result
}
pub(crate) fn focus_label(player:Option<Player>,slot:usize)->String{
    let state=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(c)=state.comparison.filter(|c|Some(c.before.player)==player){
        if let Some(after)=c.after{
            let (Some(&a),Some(&b))=(c.before.slots.get(slot),after.slots.get(slot))else{return "Invalid ability slot".into();};
            return focus_delta_label(slot,a,b);
        }
    }
    let Some(v)=state.view.filter(|v|Some(v.player)==player)else{return format!("Ability {slot}: sample first");};
    let Some(b)=v.slots.get(slot)else{return "Invalid ability slot".into();};
    let prefix=if state.pending(player,Instant::now()).is_some(){"base "}else{""};
    let stale=if v.at.elapsed()>=FOCUS_SAMPLE_AGE{" (stale)"}else{""};
    format!("Ability {slot} ({}): {prefix}{:.2}{stale}",b.state(),b.amount)
}
pub(crate) fn focus_context_label(player:Option<Player>,level:bool)->String{
    let state=FOCUS_DIAGNOSTICS.lock().unwrap_or_else(|e|e.into_inner());
    let Some(v)=state.view.filter(|v|Some(v.player)==player)else{
        return (if level{"Focus level (saved): sample first"}else{"Focus capacity: sample first"}).into();
    };
    let historical=state.comparison.is_some_and(|c|c.after.is_some()&&Some(c.before.player)==player);
    let stale=if historical{" (after)"}else if v.at.elapsed()>=FOCUS_SAMPLE_AGE{" (stale)"}else{""};
    if level{
        // The saved level is zero-based; display matches the fitness editor.
        let value=v.context.saved_level.map_or("?".into(),|x|(x+1).to_string());
        format!("Focus level (saved): {value}{stale}")
    }else{
        let pair=|v:Option<[u8;2]>|v.map_or("?".into(),|[a,b]|if a==b{a.to_string()}else{format!("{a}/{b}")});
        format!("Focus capacity: L {} S {}{stale}",pair(v.context.live_capacity),pair(v.context.saved_capacity))
    }
}

pub(crate) fn vehicle(s:&Session<'_>,p:Player)->Result<Guid,&'static str> {
    s.check_player(p)?;
    let [lo,hi]=p.ped.0;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?){
        return Err("Player dead or health unavailable.");
    }
    let v=s.guid(VEHICLE_GET,&[lo,hi,0]).map_err(|_|"Enter a current vehicle first.")?;
    // Require occupancy of this exact vehicle, not an associated vehicle.
    let [a,b]=v.0;
    if !s.flag(IN_VEHICLE,&[lo,hi,a,b,0,0,0])?{
        return Err("Player is not confirmed inside the current vehicle.");
    }
    s.check_player(p)?;
    Ok(v)
}
fn check_vehicle(s:&Session<'_>,p:Player,v:Guid)->Result<(),&'static str>{
    if vehicle(s,p)?!=v{return Err("Current vehicle changed.");}
    Ok(())
}
// The new lookup is optional: missing nearby handlers must not disable
// ordinary lock/unlock when the protagonist is inside a vehicle.
pub(crate) fn nearby_lock_available()->bool{
    config::get().nearby_vehicle_lock&&(crate::native::has_all(NEARBY_VEHICLE_REQUIRED)||crate::native::has_all(VEHICLE_RAY_REQUIRED))
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct VehicleTarget{vehicle:Guid,nearby:bool}
fn closest_vehicle_args(position:teleport::Vec3,radius:u8,flags:u64)->[u64;5]{
    let [xy,z]=position.slots();
    [xy,z,u64::from(f32::from(radius).to_bits()),0,flags]
}
fn raw_candidate(cells:[u64;2])->Option<Guid>{
    (cells!=[0,0]&&!cells.contains(&u64::MAX)).then_some(Guid(cells))
}
fn vehicle_candidate(s:&Session<'_>,hash:u64,args:&[u64])->Result<Option<Guid>,&'static str>{
    let cells=s.call(hash,args,2)?;
    let Some(v)=raw_candidate([cells[0],cells[1]])else{return Ok(None);};
    if s.flag(crate::native::EXISTS,&v.0)?{Ok(Some(v))}else{Ok(None)}
}
// A lingering association after exit is not proof of actual occupancy.
fn occupied_target(s:&Session<'_>,p:Player)->Result<Option<VehicleTarget>,&'static str>{
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?){return Err("Player dead or health unavailable.");}
    let [a,b]=p.ped.0;
    let Some(v)=vehicle_candidate(s,VEHICLE_GET,&[a,b,0])?else{return Ok(None);};
    let [lo,hi]=v.0;
    if !s.flag(IN_VEHICLE,&[a,b,lo,hi,0,0,0])?{return Ok(None);}
    s.check_player(p)?;
    Ok(Some(VehicleTarget{vehicle:v,nearby:false}))
}
fn nearby_position_ok(origin:teleport::Vec3,target:teleport::Vec3,radius:u8)->bool{
    origin.valid()&&target.valid()&&(2..=12).contains(&radius)
        &&origin.distance(target)<=f32::from(radius)&&(origin.z-target.z).abs()<=2.5
}
fn check_on_foot(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    s.check_player(p)?;
    let [a,b]=p.ped.0;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?)
        ||s.flag(ANY_VEHICLE,&[a,b,0,0,1])?
        ||!s.flag(ON_FOOT,&p.ped.0)?
        ||occupied_target(s,p)?.is_some(){
        return Err("Stand on foot beside the vehicle; wait for entry/exit to finish.");
    }
    Ok(())
}
fn check_nearby_target(s:&Session<'_>,p:Player,v:Guid,radius:u8)->Result<(),&'static str>{
    check_on_foot(s,p)?;
    if !s.flag(crate::native::EXISTS,&v.0)?||!s.flag(IS_ENTITY_VEHICLE,&v.0)?{
        return Err("Nearby vehicle no longer valid.");
    }
    if !nearby_position_ok(teleport::coords_with_alive(s,p.ped,false)?,teleport::coords_with_alive(s,v,false)?,radius){
        return Err("Nearby vehicle out of range; move closer.");
    }
    s.check_player(p)
}
fn lock_target(s:&Session<'_>,p:Player,cfg:config::Settings)->Result<VehicleTarget,&'static str>{
    if let Some(target)=occupied_target(s,p)?{return Ok(target);}
    if !cfg.nearby_vehicle_lock{return Err("Enter a current vehicle; nearby lookup disabled in INI.");}
    selected_or_nearby_vehicle(s,p,cfg.nearby_vehicle_radius_m)
}
// A failed, stale or out-of-range explicit selection is authoritative until
// cleared; neither lock nor seat actions may substitute a different vehicle.
fn selected_or_nearby_vehicle(s:&Session<'_>,p:Player,radius:u8)->Result<VehicleTarget,&'static str>{
    if let Some(selected)=manual_vehicle_result(p,std::time::Instant::now()){
        let v=selected?;
        check_nearby_target(s,p,v,radius)?;
        return Ok(VehicleTarget{vehicle:v,nearby:true});
    }
    find_nearby_vehicle(s,p,radius)
}
fn find_nearby_vehicle(s:&Session<'_>,p:Player,radius:u8)->Result<VehicleTarget,&'static str>{
    s.preflight(NEARBY_VEHICLE_REQUIRED).map_err(|_|"Nearby vehicle lookup unavailable.")?;
    check_on_foot(s,p)?;
    let origin=teleport::coords_with_alive(s,p.ped,false)?;
    let mut best:Option<(Guid,f32)>=None;
    let mut outside_range=false;
    let mut seen=[None;CLOSEST_FLAGS.len()];
    for (i,flags) in CLOSEST_FLAGS.into_iter().enumerate(){
        s.check_player(p)?;
        let Some(v)=vehicle_candidate(s,CLOSEST_VEHICLE,&closest_vehicle_args(origin,CLOSEST_SEARCH_RADIUS_M,flags))?else{continue;};
        if seen[..i].contains(&Some(v)){continue;}
        seen[i]=Some(v);
        if !s.flag(IS_ENTITY_VEHICLE,&v.0)?{continue;}
        let position=teleport::coords_with_alive(s,v,false)?;
        if !nearby_position_ok(origin,position,radius){outside_range=true;continue;}
        let distance=origin.distance(position);
        if best.is_none_or(|(_,old)|distance<old){best=Some((v,distance));}
    }
    let (v,_)=best.ok_or(if outside_range{
        "Vehicle detected beyond action range or vertical limit."
    }else{"No valid vehicle detected (50 m search)."})?;
    check_nearby_target(s,p,v,radius)?;
    Ok(VehicleTarget{vehicle:v,nearby:true})
}
pub(crate) fn nearby_entry_available()->bool{
    config::get().nearby_vehicle_entry&&(crate::native::has_all(NEARBY_VEHICLE_REQUIRED)||crate::native::has_all(VEHICLE_RAY_REQUIRED))
}
fn seat_target(s:&Session<'_>,p:Player)->Result<VehicleTarget,&'static str>{
    if let Some(target)=occupied_target(s,p)?{return Ok(target);}
    let cfg=config::get();
    if !cfg.nearby_vehicle_entry{return Err("Enter a current vehicle; nearby entry disabled in INI.");}
    selected_or_nearby_vehicle(s,p,cfg.nearby_vehicle_radius_m)
}
// Shared short synchronous ray: explicit selection or the separately opted-in
// ahead-unlock assist. No automatic menu-preview probes or pool traversal.
fn vehicle_ray_segment(origin:teleport::Vec3,forward:teleport::Vec3,radius:u8)
    ->Result<(teleport::Vec3,teleport::Vec3),&'static str>{
    if !origin.valid()||!forward.valid()||!(2..=12).contains(&radius){
        return Err("Invalid vehicle ray origin or range.");
    }
    let norm=forward.distance(teleport::Vec3::new(0.0,0.0,0.0));
    let horizontal=forward.x.hypot(forward.y);
    if !(0.9..=1.1).contains(&norm)||horizontal<0.5{return Err("Invalid player forward direction.");}
    let start=teleport::Vec3::new(origin.x,origin.y,origin.z+0.3);
    let distance=f32::from(radius)/horizontal;
    let end=teleport::Vec3::new(start.x+forward.x*distance,start.y+forward.y*distance,start.z);
    if !start.valid()||!end.valid(){return Err("Vehicle ray outside coordinate range.");}
    Ok((start,end))
}
fn vehicle_ray_args(start:teleport::Vec3,end:teleport::Vec3,ignore:Guid)->[u64;8]{
    let [a,b]=start.slots();let [c,d]=end.slots();let [lo,hi]=ignore.0;
    [a,b,c,d,VEHICLE_RAY_FLAGS,lo,hi,VEHICLE_RAY_OPTIONS]
}
#[repr(C,align(16))]
struct VehicleRayOutput{
    hit:u64,_pad:u64,end:teleport::Vec3,normal:teleport::Vec3,entity:[u64;2],
}
fn vehicle_ray_hit(s:&Session<'_>,p:Player,radius:u8)->Result<Option<Guid>,&'static str>{
    let origin=teleport::coords_with_alive(s,p.ped,false)?;
    let forward=teleport::Vec3::decode(s.call(teleport::FORWARD,&p.ped.0,2)?)?;
    let (start,end)=vehicle_ray_segment(origin,forward,radius)?;
    s.check_player(p)?;
    let handle=s.scalar(VEHICLE_RAY_START,&vehicle_ray_args(start,end,p.ped))?;
    if handle==0{return Ok(None);}
    let mut out=VehicleRayOutput{hit:0,_pad:0,
        end:teleport::Vec3::new(f32::NAN,f32::NAN,f32::NAN),
        normal:teleport::Vec3::new(f32::NAN,f32::NAN,f32::NAN),entity:[0,0]};
    // Confirmed output signature: handle, BOOL*, Vector3*, Vector3*,
    // Entity* (two-cell script GUID), BOOL. Stack storage is aligned and
    // remains alive for the synchronous native call only.
    let result=s.scalar(VEHICLE_RAY_RESULT,&[u64::from(handle),
        &mut out.hit as *mut u64 as u64,&mut out.end as *mut teleport::Vec3 as u64,
        &mut out.normal as *mut teleport::Vec3 as u64,out.entity.as_mut_ptr() as u64,0])?;
    if result!=2{return Ok(None);}
    if out.hit!=1||!out.end.valid()||start.distance(out.end)>f32::from(radius)+0.5{
        return Ok(None);
    }
    Ok(raw_candidate(out.entity))
}
fn ray_vehicle(s:&Session<'_>,p:Player,radius:u8)->Result<Guid,&'static str>{
    s.preflight(VEHICLE_RAY_REQUIRED)?;
    check_on_foot(s,p)?;
    let v=vehicle_ray_hit(s,p,radius)?.ok_or("No completed vehicle ray hit; face the side of the car and select again.")?;
    check_nearby_target(s,p,v,radius)?;
    Ok(v)
}
const MANUAL_VEHICLE_TTL:std::time::Duration=std::time::Duration::from_secs(30);
#[derive(Clone,Copy)]
struct ManualVehicleSelection{
    player:Player,at:std::time::Instant,result:Result<Guid,&'static str>,
}
impl ManualVehicleSelection{
    fn checked(self,player:Player,now:std::time::Instant)->Result<Guid,&'static str>{
        if self.player!=player{return Err("Selected vehicle belongs to an earlier player; select again.");}
        if now.saturating_duration_since(self.at)>=MANUAL_VEHICLE_TTL{return Err("Vehicle selection expired; select again.");}
        self.result
    }
}
fn manual_vehicle_result(p:Player,now:std::time::Instant)->Option<Result<Guid,&'static str>>{
    let view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if !view.current_scope(now).is_some_and(ProtectionScope::vehicle_selection){return None;}
    view.manual.map(|m|m.checked(p,now))
}
pub(crate) fn manual_vehicle_error(player:Option<Player>)->Option<&'static str>{
    manual_vehicle_result(player?,std::time::Instant::now())?.err()
}
fn select_vehicle_ahead(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let now=std::time::Instant::now();
    let generation={
        let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
        let scope=view.current_scope(now).ok_or("Open Vehicle access / protection or Vehicle seats first.")?;
        if !scope.vehicle_selection(){return Err("Open Vehicle access / protection or Vehicle seats first.");}
        if scope==ProtectionScope::VehicleSeats&&!config::get().nearby_vehicle_entry{
            return Err("Nearby entry disabled in INI.");
        }
        // A failed manual pick must not silently fall back to another car.
        view.manual=Some(ManualVehicleSelection{player:p,at:now,result:Err("Vehicle selection pending.")});
        view.sample=None;view.last_probe=None;view.generation=view.generation.wrapping_add(1);
        view.generation
    };
    invalidate_seats();
    let result=ray_vehicle(s,p,config::get().nearby_vehicle_radius_m);
    let now=std::time::Instant::now();
    let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if view.generation!=generation||!view.current_scope(now).is_some_and(ProtectionScope::vehicle_selection){
        return Err("Vehicle selection cancelled: menu changed.");
    }
    view.manual=Some(ManualVehicleSelection{player:p,at:now,result});
    view.sample=None;view.last_probe=None;
    drop(view);
    crate::experiments::note(format!("Explicit vehicle ray selection: {} {:?}",p.name(),result));
    result.map(|_|"Vehicle selected; check preview before lock, alarm or seat actions.")
}
fn clear_vehicle_selection()->Result<&'static str,&'static str>{
    let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if !view.current_scope(std::time::Instant::now()).is_some_and(ProtectionScope::vehicle_selection){
        return Err("Open Vehicle access / protection or Vehicle seats first.");
    }
    view.manual=None;view.sample=None;view.last_probe=None;view.generation=view.generation.wrapping_add(1);
    drop(view);
    invalidate_seats();
    Ok("Automatic vehicle lookup restored.")
}
fn set_vehicle_lock(s:&Session<'_>,p:Player,lock:bool,expected:Option<VehicleTarget>)->Result<&'static str,&'static str>{
    let cfg=config::get();
    let expected=expected.ok_or("Wait for a vehicle preview before locking/unlocking.")?;
    let target=lock_target(s,p,cfg)?;
    if target!=expected{return Err("Displayed vehicle changed; confirm the new target again.");}
    let v=target.vehicle;
    let wanted=if lock{2}else{1};
    let before=s.scalar(LOCK_GET,&v.0)?;
    // Re-resolve the same target before issuing a write, not a stale UI
    // sample or a different newly-arrived car.
    if lock_target(s,p,cfg)?!=target{return Err("Lock target changed; retry beside the intended vehicle.");}
    if before!=wanted{
        let [a,b]=v.0;
        s.call(LOCK_SET,&[a,b,u64::from(wanted)],0)?;
    }
    if target.nearby{
        check_nearby_target(s,p,v,cfg.nearby_vehicle_radius_m)
            .map_err(|_|"Door lock request issued or unnecessary; nearby target no longer valid.")?;
    }else{
        check_vehicle(s,p,v)?;
    }
    if s.scalar(LOCK_GET,&v.0)?!=wanted{return Err("Door lock readback differs.");}
    Ok(match (target.nearby,lock){
        (false,true)=>"Current vehicle locked (state 2).",
        (false,false)=>"Current vehicle unlocked (state 1).",
        (true,true)=>"Nearby vehicle locked (state 2).",
        (true,false)=>"Nearby vehicle unlocked (state 1).",
    })
}
// Require two quiet observations spanning at least one second before
// forgetting an attempt. A single missing signal or delayed scheduler
// turn is not proof of a new entry. Cached targets NEVER authorize writes.
const ENTRY_QUIET:Duration=Duration::from_secs(1);
const UNLOCK_VERIFY_WINDOW:Duration=Duration::from_secs(3);
fn quiet_expired(since:&mut Option<Instant>,now:Instant)->bool{
    let first=*since.get_or_insert(now);
    now.saturating_duration_since(first)>=ENTRY_QUIET
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum UnlockIssue{MissingTarget,InvalidOrDistantTarget,ChangedTarget}
impl UnlockIssue{
    fn label(self)->&'static str{
        match self{
            Self::MissingTarget=>"entry signal present but no valid task vehicle",
            Self::InvalidOrDistantTarget=>"task vehicle invalid or outside action range",
            Self::ChangedTarget=>"task target changed during validation",
        }
    }
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct UnlockAttempt{
    handled:Option<Guid>,issue:Option<UnlockIssue>,quiet_since:Option<Instant>,
    verify_until:Option<Instant>,
    ahead_candidate:Option<(Guid,Instant)>,
    ahead_probe_at:Option<Instant>,
}
impl UnlockAttempt{
    pub(crate) fn confirmed(v:Guid)->Self{Self{handled:Some(v),..Self::default()}}
    fn pending(v:Guid,issued:Instant)->Self{
        Self{verify_until:Some(issued+UNLOCK_VERIFY_WINDOW),..Self::confirmed(v)}
    }
    pub(crate) fn verification_pending(self)->bool{self.verify_until.is_some()}
    fn verify(self,observed:Option<u32>,now:Instant)->Result<Self,&'static str>{
        let deadline=self.verify_until.ok_or("No pending unlock verification.")?;
        let v=self.handled.ok_or("Missing unlock verification target.")?;
        if observed==Some(1){return Ok(Self{ahead_probe_at:self.ahead_probe_at,..Self::confirmed(v)});}
        if now>=deadline{
            return Err(if observed.is_some(){"Automatic door unlock not confirmed within verification window."}
                else{"Automatic door unlock unconfirmed: target unavailable or out of range."});
        }
        Ok(self)
    }
    fn unresolved(mut self,p:Player,issue:UnlockIssue,signal:UnlockSignal)->Self{
        if self.issue!=Some(issue){
            crate::experiments::note(format!("Auto unlock: {} {signal:?}: {}.",p.name(),issue.label()));
        }
        self.issue=Some(issue);
        self.quiet_since=None;
        self
    }
    fn signal_seen(mut self)->Self{
        self.quiet_since=None;
        self.ahead_candidate=None;
        self
    }
    fn ahead_quiet(self,now:Instant)->Self{
        // Keep the probe throttle even when a miss clears the candidate.
        let mut next=self.quiet(now);
        next.ahead_probe_at=self.ahead_probe_at;
        next
    }
    fn ahead_seen(mut self,v:Guid,now:Instant)->(Self,bool){
        let confirmed=self.ahead_candidate.is_some_and(|(previous,at)|
            previous==v&&(AHEAD_PROBE_SPACING..=AHEAD_OBSERVATION_TTL).contains(&now.saturating_duration_since(at)));
        self.ahead_candidate=Some((v,now));
        self.quiet_since=None;
        self.issue=None;
        (self,confirmed)
    }
    fn observed(mut self)->Self{
        self.issue=None;
        self.signal_seen()
    }
    fn quiet(mut self,now:Instant)->Self{
        // A pending write must never become eligible again merely because
        // the entry task disappeared while the game applied the request.
        if self.verification_pending(){return self;}
        self.ahead_candidate=None;
        if self.handled.is_none()&&self.issue.is_none(){return Self::default();}
        if quiet_expired(&mut self.quiet_since,now){Self::default()}else{self}
    }
    fn handled(self,v:Guid)->bool{self.handled==Some(v)}
}
fn entry_vehicle_args(p:Player)->[u64;3]{
    let [a,b]=p.ped.0;
    [a,b,0]
}
fn entry_vehicle_in_range(s:&Session<'_>,p:Player,v:Guid,radius:u8)->Result<bool,&'static str>{
    if !s.flag(crate::native::EXISTS,&v.0)?||!s.flag(IS_ENTITY_VEHICLE,&v.0)?{return Ok(false);}
    Ok(nearby_position_ok(teleport::coords_with_alive(s,p.ped,false)?,
        teleport::coords_with_alive(s,v,false)?,radius))
}
// The ordinary entry flag is an optional additional signal: it must
// never authorize unlocking an ambiguous lock state or a different car.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum UnlockSignal{LockedAttempt,Entering}
impl UnlockSignal{
    fn needs_unlock(self,state:u32)->bool{
        state==2||(self==Self::LockedAttempt&&state!=1)
    }
}
fn unlock_signal(s:&Session<'_>,p:Player)->Result<Option<UnlockSignal>,&'static str>{
    if s.flag(TRY_LOCKED_VEHICLE,&p.ped.0)?{return Ok(Some(UnlockSignal::LockedAttempt));}
    if s.preflight(&[GETTING_INTO_VEHICLE]).is_ok()
        &&s.flag(GETTING_INTO_VEHICLE,&p.ped.0)?{
        return Ok(Some(UnlockSignal::Entering));
    }
    Ok(None)
}
// A pending receipt is checked on the existing scheduler, never via
// a new thread, task search or another setter. No read of an unvalidated
// entity; no substitute car. The original task need not still exist.
fn verify_unlock(s:&Session<'_>,p:Player,attempt:UnlockAttempt,radius:u8)->Result<UnlockAttempt,&'static str>{
    let v=attempt.handled.ok_or("Missing unlock verification target.")?;
    s.check_player(p)?;
    let observed=if entry_vehicle_in_range(s,p,v,radius)?{
        Some(s.scalar(LOCK_GET,&v.0)?)
    }else{None};
    s.check_player(p)?;
    let result=attempt.verify(observed,Instant::now());
    match result{
        Ok(next) if !next.verification_pending()=>{
            experiments::note(format!("Auto unlock: {} target {:?} lock confirmed (1)",p.name(),v));
            invalidate_protection();
            invalidate_vehicle_status();
        },
        Err(e)=>experiments::note(format!("Auto unlock: {} target {:?} final lock={observed:?}; {e}",p.name(),v)),
        _=>{},
    }
    result
}
// Use only existing checked natives, at most two short probes per second.
const AHEAD_PROBE_SPACING:Duration=Duration::from_millis(500);
const AHEAD_OBSERVATION_TTL:Duration=Duration::from_secs(2);
const AHEAD_MAX_RADIUS:u8=4;
// Same player-control/cutscene signatures used by the law actions.
const AHEAD_CONTROL_ON:u64=0xBF3072E0CFFAE89E;
const AHEAD_CUTSCENE:u64=0x5729033625EDA6F2;
const AHEAD_UNLOCK_EXTRA:&[u64]=&[VEHICLE_STOPPED,IN_AIR,SPEED,SEAT_PED,SEAT_FREE,AHEAD_CONTROL_ON,AHEAD_CUTSCENE];
pub(crate) fn ahead_unlock_available(s:&Session<'_>)->bool{
    s.preflight(VEHICLE_RAY_REQUIRED).is_ok()&&s.preflight(AHEAD_UNLOCK_EXTRA).is_ok()
}
fn ahead_context(s:&Session<'_>,p:Player)->Result<bool,&'static str>{
    s.check_player(p)?;
    let [a,b]=p.ped.0;
    Ok(s.flag(AHEAD_CONTROL_ON,&[u64::from(p.index)])?&&!s.flag(AHEAD_CUTSCENE,&[])?
        &&s.flag(ON_FOOT,&p.ped.0)?&&!s.flag(ANY_VEHICLE,&[a,b,0,0,1])?
        &&occupied_target(s,p)?.is_none())
}
fn ahead_target_ready(s:&Session<'_>,p:Player,v:Guid,radius:u8)->Result<bool,&'static str>{
    if !entry_vehicle_in_range(s,p,v,radius)?||s.scalar(LOCK_GET,&v.0)?!=2{
        return Ok(false);
    }
    let [a,b]=v.0;
    Ok(s.flag(VEHICLE_STOPPED,&v.0)?&&!s.flag(IN_AIR,&v.0)?
        &&(0.0..=0.5).contains(&s.float(SPEED,&v.0)?)
        &&s.optional_guid(SEAT_PED,&[a,b,u64::MAX])?.is_none()
        &&s.flag(SEAT_FREE,&[a,b,u64::MAX])?)
}
fn ahead_unlock_attempt(s:&Session<'_>,p:Player,mut attempt:UnlockAttempt,radius:u8)
    ->Result<UnlockAttempt,&'static str>{
    let now=Instant::now();
    if !ahead_unlock_available(s){return Ok(attempt.quiet(now));}
    if attempt.ahead_probe_at.is_some_and(|at|now.saturating_duration_since(at)<AHEAD_PROBE_SPACING){
        return Ok(attempt);
    }
    attempt.ahead_probe_at=Some(now);
    let radius=radius.min(AHEAD_MAX_RADIUS);
    if !ahead_context(s,p)?{return Ok(attempt.ahead_quiet(now));}
    let Some(v)=vehicle_ray_hit(s,p,radius)?else{return Ok(attempt.ahead_quiet(now));};
    if attempt.handled(v){return Ok(attempt.observed());}
    if !ahead_target_ready(s,p,v,radius)?{return Ok(attempt.ahead_quiet(now));}
    let (attempt,confirmed)=attempt.ahead_seen(v,now);
    // The second independently scheduled hit must name the same exact GUID.
    // If an entry task has started, leave it to the original task-based path.
    if !confirmed{return Ok(attempt);}
    if unlock_signal(s,p)?.is_some(){return Ok(attempt.signal_seen());}
    if !ahead_context(s,p)?||!ahead_target_ready(s,p,v,radius)?{
        return Ok(attempt.ahead_quiet(Instant::now()));
    }
    s.check_player(p)?;
    if crate::native::assist_stop_pending(){return Ok(attempt);}
    let [a,b]=v.0;
    s.call(LOCK_SET,&[a,b,1],0)?;
    let issued=Instant::now();
    invalidate_protection();
    invalidate_vehicle_status();
    experiments::note(format!("Auto unlock: {} ahead ray target {:?} lock 2; state-1 request issued, awaiting readback",p.name(),v));
    let pending=UnlockAttempt{ahead_probe_at:attempt.ahead_probe_at,..UnlockAttempt::pending(v,issued)};
    verify_unlock(s,p,pending,radius)
}
pub(crate) fn auto_unlock_attempt(s:&Session<'_>,p:Player,attempt:UnlockAttempt)->Result<UnlockAttempt,&'static str>{
    s.preflight(AUTO_UNLOCK_REQUIRED)?;
    s.check_player(p)?;
    let cfg=config::get();
    if !cfg.nearby_vehicle_lock{return Err("Nearby vehicle locking disabled in INI.");}
    let radius=cfg.nearby_vehicle_radius_m;
    // Exclusively verify this single outstanding request. A newly
    // observed target cannot bypass the pending-write boundary.
    if attempt.verification_pending(){return verify_unlock(s,p,attempt,radius);}
    let Some(signal)=unlock_signal(s,p)?else{
        return if cfg.auto_unlock_ahead{ahead_unlock_attempt(s,p,attempt,radius)}
            else{Ok(attempt.quiet(Instant::now()))};
    };
    // Unlike the manual lock action, an actual entry transition is expected.
    // Still refuse an already occupied vehicle or a dead/changed protagonist.
    if occupied_target(s,p)?.is_some(){return Ok(attempt.quiet(Instant::now()));}
    // An intervening positive entry observation breaks the quiet period,
    // including when the signal disappears again during revalidation.
    let attempt=attempt.signal_seen();
    let Some(v)=vehicle_candidate(s,ENTERING_VEHICLE,&entry_vehicle_args(p))?
        else{return Ok(attempt.unresolved(p,UnlockIssue::MissingTarget,signal));};
    if attempt.handled(v){return Ok(attempt.observed());}
    if !entry_vehicle_in_range(s,p,v,radius)?{
        return Ok(attempt.unresolved(p,UnlockIssue::InvalidOrDistantTarget,signal));
    }
    let observed=s.scalar(LOCK_GET,&v.0)?;
    if !signal.needs_unlock(observed){return Ok(attempt.observed());}
    s.check_player(p)?;
    let Some(signal)=unlock_signal(s,p)?else{return Ok(attempt.quiet(Instant::now()));};
    if occupied_target(s,p)?.is_some(){return Ok(attempt.quiet(Instant::now()));}
    if vehicle_candidate(s,ENTERING_VEHICLE,&entry_vehicle_args(p))?!=Some(v){
        return Ok(attempt.unresolved(p,UnlockIssue::ChangedTarget,signal));
    }
    if !entry_vehicle_in_range(s,p,v,radius)?{
        return Ok(attempt.unresolved(p,UnlockIssue::InvalidOrDistantTarget,signal));
    }
    // A previous paired alarm/key step or the game can change the lock
    // state. Check it again with the fresh entry signal before any write.
    let before=s.scalar(LOCK_GET,&v.0)?;
    if !signal.needs_unlock(before){return Ok(attempt.observed());}
    s.check_player(p)?;
    if crate::native::assist_stop_pending(){return Ok(attempt);}
    let [a,b]=v.0;
    s.call(LOCK_SET,&[a,b,1],0)?;
    let issued=Instant::now();
    // Invalidate cached status at issue time, regardless of immediate
    // readback. Later scheduled reads can confirm delayed state changes.
    invalidate_protection();
    invalidate_vehicle_status();
    experiments::note(format!("Auto unlock: {} {signal:?} target {:?} lock {before}; state-1 request issued, awaiting readback",p.name(),v));
    verify_unlock(s,p,UnlockAttempt::pending(v,issued),radius)
}
// Entry assists accept a real entry task or a confirmed occupied vehicle.
// Access-requirement edits only accept the driver when already seated.
// Never substitute a nearest car for a missing task GUID.
fn entry_assist_target(s:&Session<'_>,p:Player,driver_only:bool)->Result<Option<Guid>,&'static str>{
    if let Some(target)=occupied_target(s,p)?{
        let v=target.vehicle;
        if !s.flag(IS_ENTITY_VEHICLE,&v.0)?{return Ok(None);}
        let [a,b]=v.0;
        if driver_only&&s.optional_guid(SEAT_PED,&[a,b,u64::MAX])?!=Some(p.ped){return Ok(None);}
        return Ok(Some(v));
    }
    if !s.flag(TRY_LOCKED_VEHICLE,&p.ped.0)?&&!s.flag(GETTING_INTO_VEHICLE,&p.ped.0)?{return Ok(None);}
    let Some(v)=vehicle_candidate(s,ENTERING_VEHICLE,&entry_vehicle_args(p))?else{return Ok(None);};
    Ok(entry_vehicle_in_range(s,p,v,config::get().nearby_vehicle_radius_m)?.then_some(v))
}
// Preventive disarm plus at most one corrective request if the same
// continuously observed vehicle starts sounding. No permanent write loop.
const ALARM_MAX_REQUESTS:u8=2;
const ALARM_SETTLE:Duration=Duration::from_millis(750);
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct AlarmAttempt{
    vehicle:Option<Guid>,requests:u8,quiet_since:Option<Instant>,
    last_request:Option<Instant>,awaiting_inactive:bool,
}
impl AlarmAttempt{
    pub(crate) fn for_vehicle(self,v:Guid)->Self{
        if self.vehicle==Some(v){Self{quiet_since:None,..self}}
        else{Self{vehicle:Some(v),..Self::default()}}
    }
    fn quiet(mut self,now:Instant)->Self{
        if self.vehicle.is_none(){return Self::default();}
        if quiet_expired(&mut self.quiet_since,now){Self::default()}else{self}
    }
    pub(crate) fn verification_pending(self)->bool{self.awaiting_inactive}
    fn should_disarm(self,active:bool,now:Instant)->Result<bool,&'static str>{
        if self.requests==0{return Ok(true);}
        if !active{return Ok(false);}
        if self.last_request.is_some_and(|at|now.saturating_duration_since(at)<ALARM_SETTLE){return Ok(false);}
        if self.requests>=ALARM_MAX_REQUESTS{return Err("Vehicle alarm active after two disarm requests.");}
        Ok(true)
    }
    fn issued(mut self,now:Instant,active:bool)->Self{
        self.requests+=1;
        self.last_request=Some(now);
        self.awaiting_inactive=active;
        self
    }
    fn observed(mut self,active:bool)->Self{
        if !active{self.awaiting_inactive=false;}
        self
    }
}
pub(crate) fn auto_unalarm_attempt(s:&Session<'_>,p:Player,previous:AlarmAttempt)->Result<AlarmAttempt,&'static str>{
    s.preflight(AUTO_ALARM_REQUIRED)?;
    s.check_player(p)?;
    let Some(v)=entry_assist_target(s,p,false)?else{return Ok(previous.quiet(Instant::now()));};
    let mut attempt=previous.for_vehicle(v);
    let before=s.flag(ALARM_GET,&v.0)?;
    if attempt.verification_pending()&&!before{
        experiments::note(format!("Auto unalarm: {} target {:?} inactive readback confirmed after request {}",p.name(),v,attempt.requests));
    }
    attempt=attempt.observed(before);
    if !attempt.should_disarm(before,Instant::now())?{return Ok(attempt);}
    if entry_assist_target(s,p,false)?!=Some(v){
        // A live target was observed this turn, but not confirmed twice.
        // Preserve the last request record and break the quiet period.
        return Ok(AlarmAttempt{quiet_since:None,..previous});
    }
    // Re-read before the corrective request in case the game has already
    // stopped the alarm. The first request remains preventive.
    if attempt.requests!=0&&!s.flag(ALARM_GET,&v.0)?{
        if attempt.verification_pending(){
            experiments::note(format!("Auto unalarm: {} target {:?} inactive readback confirmed after request {}",p.name(),v,attempt.requests));
        }
        return Ok(attempt.observed(false));
    }
    s.check_player(p)?;
    if crate::native::assist_stop_pending(){return Ok(previous);}
    s.call(ALARM_SET,&vehicle_false_args(v),0)?;
    let issued=Instant::now();
    s.check_player(p)?;
    // The entry task can end between the request and its readback.
    // Revalidate the actual GUID without substituting a new target.
    if !s.flag(crate::native::EXISTS,&v.0)?||!s.flag(IS_ENTITY_VEHICLE,&v.0)?{
        return Err("Auto unalarm issued; vehicle no longer confirmed.");
    }
    let after=s.flag(ALARM_GET,&v.0)?;
    attempt=attempt.issued(issued,after);
    experiments::note(format!("Auto unalarm: {} target {:?} request {} / {} active {before} -> {after}",p.name(),v,attempt.requests,ALARM_MAX_REQUESTS));
    // Wait for the game update before a corrective request or failure.
    Ok(attempt)
}
// The proposed key-lock getter tests two access bits, but this setter
// changes only one. Report the observed predicate, not an actual key item
// grant. Do not try another unverified setter if the predicate stays true.
pub(crate) fn auto_keys_attempt(s:&Session<'_>,p:Player,previous:Option<Guid>)->Result<Option<Guid>,&'static str>{
    s.preflight(AUTO_KEYS_REQUIRED)?;
    s.check_player(p)?;
    let Some(v)=entry_assist_target(s,p,true)?else{return Ok(None);};
    if previous==Some(v){return Ok(previous);}
    let before=s.flag(VEHICLE_KEY_LOCKED,&v.0)?;
    if !before{return Ok(Some(v));}
    if entry_assist_target(s,p,true)?!=Some(v){return Ok(previous);}
    s.check_player(p)?;
    if crate::native::assist_stop_pending(){return Ok(previous);}
    s.call(VEHICLE_NEEDS_KEYS,&vehicle_false_args(v),0)?;
    s.check_player(p)?;
    if !s.flag(crate::native::EXISTS,&v.0)?||!s.flag(IS_ENTITY_VEHICLE,&v.0)?{
        return Err("Key requirement clear issued; vehicle no longer confirmed.");
    }
    let after=s.flag(VEHICLE_KEY_LOCKED,&v.0)?;
    crate::experiments::note(format!("Auto clone key (requirement test): {} target {:?} key-lock {before} -> {after}",p.name(),v));
    if after{return Err("Key-lock predicate remains set; key bypass unconfirmed.");}
    Ok(Some(v))
}
// No verified getter for the hotwire requirement. Send one false request
// for the observed entry/driver vehicle, never maintain it continuously.
pub(crate) fn auto_hotwire_attempt(s:&Session<'_>,p:Player,previous:Option<Guid>)->Result<Option<Guid>,&'static str>{
    s.preflight(AUTO_HOTWIRE_REQUIRED)?;
    s.check_player(p)?;
    let Some(v)=entry_assist_target(s,p,true)?else{return Ok(None);};
    if previous==Some(v){return Ok(previous);}
    if entry_assist_target(s,p,true)?!=Some(v){return Ok(previous);}
    s.check_player(p)?;
    if crate::native::assist_stop_pending(){return Ok(previous);}
    s.call(VEHICLE_NEEDS_HOTWIRE,&vehicle_false_args(v),0)?;
    s.check_player(p)?;
    if !s.flag(crate::native::EXISTS,&v.0)?||!s.flag(IS_ENTITY_VEHICLE,&v.0)?{
        return Err("Hotwire clear issued; vehicle no longer confirmed.");
    }
    crate::experiments::note(format!("Auto hotwire: {} target {:?} requirement clear requested; effect unverified",p.name(),v));
    Ok(Some(v))
}
pub(crate) fn current_driver_vehicle(s:&Session<'_>,p:Player)->Result<Option<Guid>,&'static str>{
    let Some(target)=occupied_target(s,p)?else{return Ok(None);};
    let v=target.vehicle;
    if !s.flag(IS_ENTITY_VEHICLE,&v.0)?{return Ok(None);}
    let [a,b]=v.0;
    if s.optional_guid(SEAT_PED,&[a,b,u64::MAX])?!=Some(p.ped){return Ok(None);}
    s.check_player(p)?;
    Ok(Some(v))
}
fn new_driver_vehicle(previous:Option<Guid>,current:Option<Guid>)->Option<Guid>{
    current.filter(|v|previous!=Some(*v))
}
fn engine_start_args(v:Guid)->[u64;5]{
    let [a,b]=v.0;
    [a,b,1,1,0]
}
const ENGINE_VERIFY_WINDOW:std::time::Duration=std::time::Duration::from_secs(3);
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct EngineAttempt{
    vehicle:Option<Guid>,verify_until:Option<Instant>,quiet_since:Option<Instant>,
}
impl EngineAttempt{
    pub(crate) fn observed(vehicle:Option<Guid>)->Self{Self{vehicle,..Self::default()}}
    fn pending(v:Guid,now:Instant)->Self{
        Self{vehicle:Some(v),verify_until:Some(now+ENGINE_VERIFY_WINDOW),quiet_since:None}
    }
    pub(crate) fn verification_pending(self)->bool{self.verify_until.is_some()}
    fn driver_seen(mut self)->Self{
        self.quiet_since=None;
        self
    }
    fn without_driver(mut self,now:Instant)->Self{
        if self.vehicle.is_none(){return Self::default();}
        let quiet=quiet_expired(&mut self.quiet_since,now);
        // Missing driver is not permission to read/write the cached GUID.
        // Keep the receipt until both its deadline and the quiet debounce.
        if quiet&&self.verify_until.is_none_or(|deadline|now>=deadline){
            Self::default()
        }else{self}
    }
    fn verify(self,running:bool,now:std::time::Instant)->Result<Self,&'static str>{
        if running{return Ok(Self::observed(self.vehicle));}
        if self.verify_until.is_some_and(|deadline|now>=deadline){
            return Err("Engine start not confirmed within verification window.");
        }
        Ok(self)
    }
}
pub(crate) fn auto_start_attempt(s:&Session<'_>,p:Player,previous:EngineAttempt)->Result<EngineAttempt,&'static str>{
    s.preflight(AUTO_START_REQUIRED)?;
    let current=current_driver_vehicle(s,p)?;
    let Some(v)=current else{
        let next=previous.without_driver(Instant::now());
        if previous.verification_pending()&&!next.verification_pending(){
            experiments::note(format!("Auto start engine: {} target {:?} confirmation abandoned; no driver vehicle",p.name(),previous.vehicle));
        }
        return Ok(next);
    };
    if new_driver_vehicle(previous.vehicle,current).is_none(){
        let previous=previous.driver_seen();
        if !previous.verification_pending(){return Ok(previous);}
        let running=s.flag(ENGINE_RUNNING,&v.0)?;
        if current_driver_vehicle(s,p)?!=Some(v){return Ok(previous.without_driver(Instant::now()));}
        let result=previous.verify(running,Instant::now());
        if running{
            crate::experiments::note(format!("Auto start engine: {} target {:?} running verified",p.name(),v));
            invalidate_vehicle_status();
        }
        return result;
    }
    if s.flag(ENGINE_RUNNING,&v.0)?{
        if current_driver_vehicle(s,p)?!=Some(v){return Ok(previous);}
        if previous.verification_pending(){
            experiments::note(format!("Auto start engine: {} prior target {:?} confirmation abandoned; different driver vehicle",p.name(),previous.vehicle));
        }
        return Ok(EngineAttempt::observed(current));
    }
    if current_driver_vehicle(s,p)?!=Some(v){return Ok(previous);}
    s.check_player(p)?;
    if crate::native::assist_stop_pending(){return Ok(previous);}
    if previous.verification_pending(){
        experiments::note(format!("Auto start engine: {} prior target {:?} confirmation abandoned; different driver vehicle",p.name(),previous.vehicle));
    }
    s.call(VEHICLE_ENGINE,&engine_start_args(v),0)?;
    let pending=EngineAttempt::pending(v,Instant::now());
    invalidate_vehicle_status();
    if current_driver_vehicle(s,p)?!=Some(v){
        experiments::note(format!("Auto start engine: {} target {:?} request issued; driver target changed before readback",p.name(),v));
        return Ok(pending.without_driver(Instant::now()));
    }
    let running=s.flag(ENGINE_RUNNING,&v.0)?;
    experiments::note(format!("Auto start engine: {} target {:?} running immediately={running}",p.name(),v));
    // Observe the result on later scheduler ticks without any repeated
    // engine-on requests. Once verified, a manual engine stop stays stopped.
    if running{Ok(EngineAttempt::observed(current))}
    else{Ok(pending)}
}
fn vehicle_false_args(v:Guid)->[u64;3]{
    let [a,b]=v.0;
    [a,b,0]
}
fn suppress_vehicle_alarm(s:&Session<'_>,p:Player,expected:Option<VehicleTarget>)->Result<&'static str,&'static str>{
    s.preflight(ALARM_REQUIRED)?;
    let cfg=config::get();
    let expected=expected.ok_or("Wait for a vehicle preview before disabling its alarm.")?;
    let target=lock_target(s,p,cfg)?;
    if target!=expected{return Err("Displayed vehicle changed; confirm the new target again.");}
    let v=target.vehicle;
    let before=s.flag(ALARM_GET,&v.0)?;
    if lock_target(s,p,cfg)?!=target{return Err("Alarm target changed; select again.");}
    // Disarm even if the alarm is not currently sounding. The getter only
    // reports activation, not whether an inactive alarm is armed.
    s.call(ALARM_SET,&vehicle_false_args(v),0)?;
    if target.nearby{
        check_nearby_target(s,p,v,cfg.nearby_vehicle_radius_m)
            .map_err(|_|"Alarm disable requested; nearby target no longer valid.")?;
    }else{
        check_vehicle(s,p,v).map_err(|_|"Alarm disable requested; current vehicle changed.")?;
    }
    let after=s.flag(ALARM_GET,&v.0).map_err(|_|"Alarm disable requested; readback unavailable.")?;
    crate::experiments::note(format!("Vehicle alarm disable: {} nearby={} before_active={} after_active={}",p.name(),target.nearby,before,after));
    if after{return Err("Alarm still active; disable not confirmed.");}
    Ok(if before{"Vehicle alarm no longer active."}
        else{"Alarm disable requested; alarm inactive."})
}
// The manual tools bind the displayed vehicle and revalidate the same
// GUID before and after the request. An occupied target requires the driver;
// an on-foot target uses the existing range/explicit-ray selection checks.
fn check_manual_access_target(s:&Session<'_>,p:Player,target:VehicleTarget,cfg:config::Settings)->Result<(),&'static str>{
    let v=target.vehicle;
    if target.nearby{
        check_nearby_target(s,p,v,cfg.nearby_vehicle_radius_m)?;
    }else{
        check_vehicle(s,p,v)?;
        let [a,b]=v.0;
        if s.optional_guid(SEAT_PED,&[a,b,u64::MAX])?!=Some(p.ped){
            return Err("Manual key/hotwire action requires the driver seat or an on-foot target.");
        }
    }
    if !s.flag(crate::native::EXISTS,&v.0)?||!s.flag(IS_ENTITY_VEHICLE,&v.0)?{
        return Err("Vehicle no longer valid.");
    }
    s.check_player(p)
}
fn bypass_vehicle_access(s:&Session<'_>,p:Player,hotwire:bool,expected:Option<VehicleTarget>)->Result<&'static str,&'static str>{
    s.preflight(if hotwire{MANUAL_HOTWIRE_REQUIRED}else{MANUAL_KEYS_REQUIRED})?;
    let cfg=config::get();
    let expected=expected.ok_or("Wait for a vehicle preview before clearing its access requirement.")?;
    let target=lock_target(s,p,cfg)?;
    if target!=expected{return Err("Displayed vehicle changed; confirm the new target again.");}
    check_manual_access_target(s,p,target,cfg)?;
    let v=target.vehicle;
    // The inferred combined key-lock predicate may test more than the bit
    // this setter changes. Do not retry or use a different setter.
    if !hotwire&&!s.flag(VEHICLE_KEY_LOCKED,&v.0)?{
        check_manual_access_target(s,p,target,cfg)?;
        return Ok("Key-lock predicate already clear; no request issued.");
    }
    if lock_target(s,p,cfg)?!=target{return Err("Access target changed; select again.");}
    check_manual_access_target(s,p,target,cfg)?;
    let setter=if hotwire{VEHICLE_NEEDS_HOTWIRE}else{VEHICLE_NEEDS_KEYS};
    s.call(setter,&vehicle_false_args(v),0)?;
    check_manual_access_target(s,p,target,cfg)
        .map_err(|_|"Access clear requested; vehicle/player no longer confirmed.")?;
    if hotwire{
        crate::experiments::note(format!("Manual hotwire: {} target {:?} nearby={} requirement clear requested; effect unverified",p.name(),v,target.nearby));
        return Ok("Hotwire clear requested; effect unverified.");
    }
    let after=s.flag(VEHICLE_KEY_LOCKED,&v.0).map_err(|_|"Key clear requested; readback unavailable.")?;
    crate::experiments::note(format!("Manual key requirement: {} target {:?} nearby={} key-lock true -> {after}",p.name(),v,target.nearby));
    if after{return Err("Key-lock predicate remains set; key bypass unconfirmed.");}
    Ok("Key-lock predicate clear; no key item granted.")
}
fn set_all_buffs(s:&Session<'_>,p:Player,enable:bool)->Result<&'static str,&'static str>{
    s.preflight(BUFF_REQUIRED)?;
    for (i,&hash) in BUFFS.iter().enumerate(){
        let result=(||{
            s.check_player(p)?;
            if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?){
                return Err("Player dead or health unavailable.");
            }
            let [a,b]=p.ped.0;
            s.call(hash,&[a,b,u64::from(enable),1],0)?;
            Ok(())
        })();
        if let Err(reason)=result{
            experiments::note(format!("Buff candidate {hash:016X} failed: {reason}"));
            return Err(if i==0{reason}else{"Partial buff dispatch; earlier requests may have applied."});
        }
        experiments::note(format!("Buff candidate {hash:016X}: enable={enable}; call issued."));
    }
    s.check_player(p).map_err(|_|"Buff calls issued; protagonist changed before completion.")?;
    Ok(if enable{"All three buff calls issued; check HUD icons."}
        else{"All three buff removal calls issued; check HUD icons."})
}
// Read-only protection snapshots, requested by the visible menu page.
// The UI only publishes interest; the serialized script dispatcher owns
// every native read. No continuous enforcement of damage/tyre flags.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ProtectionScope { Player,Vehicle,VehicleSeats }
impl ProtectionScope{
    fn vehicle_selection(self)->bool{matches!(self,Self::Vehicle|Self::VehicleSeats)}
}
#[derive(Clone,Copy)]
pub(crate) struct ProtectionSample{
    player:Player,scope:ProtectionScope,at:std::time::Instant,
    pub damage_protected:Option<bool>,pub tyres_protected:Option<bool>,pub lock:Option<u32>,
    pub target:Option<VehicleTarget>,pub target_error:Option<&'static str>,
    model:Option<u64>,distance:Option<f32>,manual:bool,
}
impl ProtectionSample{
    pub(crate) fn target_label(self)->String{
        let Some(target)=self.target else{return self.target_error.unwrap_or("Waiting for vehicle").into();};
        let prefix=if self.manual{"Selected"}else if target.nearby{"Nearby"}else{"Current"};
        let name=self.model.map_or("vehicle".into(),|model|
            crate::vehicle_catalog::name_for_model(model).map_or_else(||format!("{model:016X}"),str::to_owned));
        if let Some(distance)=self.distance{format!("{prefix}: {name} ({distance:.1} m)")}
        else{format!("{prefix}: {name}")}
    }
    pub(crate) fn lock_label(self,lock:bool)->String{
        let verb=if lock{"Lock"}else{"Unlock"};
        match self.target{
            Some(target)=>format!("{verb} {} vehicle [{}]",if self.manual{"selected"}else if target.nearby{"nearby"}else{"current"},sampled_lock_label(self.lock)),
            None=>format!("{verb}: no confirmed vehicle"),
        }
    }
}
#[derive(Default)]
struct ProtectionView{
    interest:Option<(ProtectionScope,std::time::Instant)>,
    last_probe:Option<std::time::Instant>,
    sample:Option<ProtectionSample>,
    manual:Option<ManualVehicleSelection>,
    generation:u64,
}
static PROTECTION_VIEW:std::sync::Mutex<ProtectionView>=std::sync::Mutex::new(ProtectionView{
    interest:None,last_probe:None,sample:None,manual:None,generation:0,
});
const PROTECTION_LEASE:std::time::Duration=std::time::Duration::from_secs(1);
const PROTECTION_INTERVAL:std::time::Duration=std::time::Duration::from_millis(500);
impl ProtectionView{
    fn interest(&mut self,scope:Option<ProtectionScope>,now:std::time::Instant){
        let previous=self.interest.filter(|(_,at)|now.saturating_duration_since(*at)<PROTECTION_LEASE).map(|(scope,_)|scope);
        if previous!=scope||scope.is_none()&&self.interest.is_some(){
            self.generation=self.generation.wrapping_add(1);
            self.sample=None;
            // Keep the explicit selection only across the two vehicle access
            // pages while the original UI lease is still alive.
            if !(previous.is_some_and(ProtectionScope::vehicle_selection)
                &&scope.is_some_and(ProtectionScope::vehicle_selection)){
                self.manual=None;
            }
            self.last_probe=None;
        }
        self.interest=scope.map(|scope|(scope,now));
    }
    fn current_scope(&self,now:std::time::Instant)->Option<ProtectionScope>{
        self.interest.filter(|(_,at)|now.saturating_duration_since(*at)<PROTECTION_LEASE).map(|(scope,_)|scope)
    }
    fn sampled(&self,player:Option<Player>,scope:ProtectionScope,now:std::time::Instant)->Option<ProtectionSample>{
        if self.current_scope(now)!=Some(scope){return None;}
        self.sample.filter(|sample|Some(sample.player)==player&&sample.scope==scope
            &&now.saturating_duration_since(sample.at)<PROTECTION_LEASE)
    }
}
pub(crate) fn protection_interest(scope:Option<ProtectionScope>){
    let now=std::time::Instant::now();
    let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    let previous=view.current_scope(now);
    let seats_changed=previous!=scope&&(previous==Some(ProtectionScope::VehicleSeats)
        ||scope==Some(ProtectionScope::VehicleSeats));
    view.interest(scope,now);
    drop(view);
    if seats_changed{invalidate_seats();}
}
pub(crate) fn sampled_protection(player:Option<Player>,scope:ProtectionScope)->Option<ProtectionSample>{
    PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner()).sampled(player,scope,std::time::Instant::now())
}
fn invalidate_protection(){
    let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    view.sample=None;view.last_probe=None;
    view.generation=view.generation.wrapping_add(1);
}
pub(crate) fn protection_label(value:Option<bool>)->&'static str{
    match value{Some(true)=>"ON",Some(false)=>"OFF",None=>"?"}
}
pub(crate) fn sampled_lock_label(value:Option<u32>)->String{
    match value{Some(1)=>"unlocked".into(),Some(2)=>"locked".into(),Some(v)=>format!("state {v}"),None=>"?".into()}
}
fn read_protection(s:&Session<'_>,p:Player,scope:ProtectionScope)->Result<ProtectionSample,&'static str>{
    s.preflight(&[HEALTH_GET])?;
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?){return Err("Player unavailable.");}
    let mut sample=ProtectionSample{player:p,scope,at:std::time::Instant::now(),
        damage_protected:None,tyres_protected:None,lock:None,target:None,target_error:None,model:None,distance:None,manual:false};
    if scope==ProtectionScope::Player{
        sample.damage_protected=s.preflight(&[CAN_DAMAGE]).and_then(|_|s.flag(CAN_DAMAGE,&p.ped.0)).ok().map(|v|!v);
        s.check_player(p)?;
        return Ok(sample);
    }
    s.preflight(&[VEHICLE_GET,IN_VEHICLE])?;
    let cfg=config::get();
    let target=match lock_target(s,p,cfg){
        Ok(target)=>target,
        Err(e)=>{s.check_player(p)?;sample.target_error=Some(e);return Ok(sample);}
    };
    let v=target.vehicle;
    sample.lock=s.preflight(&[LOCK_GET]).and_then(|_|s.scalar(LOCK_GET,&v.0)).ok();
    sample.model=s.preflight(&[MODEL_GET]).and_then(|_|s.call(MODEL_GET,&v.0,1))
        .ok().map(|r|r[0]).filter(|model|*model!=0&&*model!=u64::MAX);
    if target.nearby{
        // Preview only lock state. Do not expose nearby tyre/damage toggles.
        sample.distance=Some(teleport::coords_with_alive(s,p.ped,false)?.distance(teleport::coords_with_alive(s,v,false)?));
        check_nearby_target(s,p,v,cfg.nearby_vehicle_radius_m)?;
    }else{
        sample.damage_protected=s.preflight(&[CAN_DAMAGE]).and_then(|_|s.flag(CAN_DAMAGE,&v.0)).ok().map(|v|!v);
        sample.tyres_protected=s.preflight(&[TYRES_BURST_GET]).and_then(|_|s.flag(TYRES_BURST_GET,&v.0)).ok().map(|v|!v);
        check_vehicle(s,p,v)?;
    }
    sample.target=Some(target);
    sample.manual=target.nearby&&manual_vehicle_result(p,std::time::Instant::now())==Some(Ok(target.vehicle));
    sample.at=std::time::Instant::now();
    Ok(sample)
}
pub(crate) fn tick_protection(s:&Session<'_>,paused:bool){
    if paused{
        // Do not publish a previously sampled flag while a write or a
        // diagnostic/streaming job may be changing it.
        let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
        view.sample=None;
        return;
    }
    let now=std::time::Instant::now();
    let (scope,generation)={
        let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
        let Some(scope)=view.current_scope(now) else{view.sample=None;return;};
        // Seat sampling has its own existing read lease. This scope only
        // preserves selection; do not perform extra lock/protection reads.
        if scope==ProtectionScope::VehicleSeats{return;}
        if view.last_probe.is_some_and(|at|now.saturating_duration_since(at)<PROTECTION_INTERVAL){return;}
        view.last_probe=Some(now);
        (scope,view.generation)
    };
    let sample=crate::native::player_snapshot().and_then(|p|read_protection(s,p,scope).ok());
    let mut view=PROTECTION_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if view.generation==generation&&view.current_scope(std::time::Instant::now())==Some(scope){
        view.sample=sample;
    }
}
// Scarlett model keys are 64-bit. Seat indices are signed: -1 is the
// driver, 0 is the first passenger. The UI uses a zero-based ordinal.
const SEAT_LIMIT:usize=64;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum SeatState {Unavailable,Free,Occupied,Player}
impl SeatState{
    pub(crate) fn label(self)->&'static str{
        match self{Self::Unavailable=>"Unavailable",Self::Free=>"Free",Self::Occupied=>"Occupied",Self::Player=>"Current seat"}
    }
}
// Bind a seat request to the exact layout/origin the user selected, not
// merely the current contents of a periodically refreshed cache.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct SeatBinding{
    vehicle:Guid,model:u64,count:u8,current:Option<u8>,
}
#[derive(Clone,Copy)]
pub(crate) struct SeatSample{
    player:Player,pub vehicle:Guid,model:u64,pub count:u8,pub current:Option<u8>,
    states:[SeatState;SEAT_LIMIT],at:std::time::Instant,manual:bool,
}
impl SeatSample{
    pub(crate) fn state(self,slot:u8)->SeatState{
        if slot<self.count{self.states[usize::from(slot)]}else{SeatState::Unavailable}
    }
    pub(crate) fn nearby(self)->bool{self.current.is_none()}
    pub(crate) fn target_label(self)->String{
        let name=crate::vehicle_catalog::name_for_model(self.model);
        match self.current{
            Some(slot)=>format!("Current: {} ({} seats)",seat_label(slot),self.count),
            None=>format!("{}: {} ({} seats)",if self.manual{"Selected"}else{"Nearby"},name.unwrap_or("Road vehicle"),self.count),
        }
    }
    pub(crate) fn binding(self)->SeatBinding{
        SeatBinding{vehicle:self.vehicle,model:self.model,count:self.count,current:self.current}
    }
    pub(crate) fn action(self,slot:u8)->Action{
        if self.nearby(){Action::EnterSeat(self.binding(),slot)}else{Action::MoveSeat(self.binding(),slot)}
    }
    pub(crate) fn accepts(self,action:Action)->bool{
        match action{
            Action::EnterSeat(_,slot)|Action::MoveSeat(_,slot)=>self.state(slot)==SeatState::Free&&self.action(slot)==action,
            _=>false,
        }
    }
}
static SEAT_VIEW:std::sync::Mutex<Option<SeatSample>>=std::sync::Mutex::new(None);
fn invalidate_seats(){
    *SEAT_VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
}
pub(crate) fn sampled_seats(player:Option<Player>)->Option<SeatSample>{
    (*SEAT_VIEW.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|v|Some(v.player)==player
            &&v.at.elapsed()<std::time::Duration::from_secs(if v.nearby(){10}else{30}))
}
fn seat_arg(slot:u8,count:u8)->Option<u64>{
    if slot>=count||count==0||usize::from(count)>SEAT_LIMIT{return None;}
    Some(if slot==0{u64::MAX}else{u64::from(slot-1)})
}
pub(crate) fn seat_label(slot:u8)->String{
    match slot{0=>"Driver".into(),1=>"Front passenger".into(),_=>format!("Passenger seat {slot}")}
}
fn seat_count(model_count:u32,passengers:u32)->Option<u8>{
    if !(1..=SEAT_LIMIT as u32).contains(&model_count)||passengers.checked_add(1)!=Some(model_count){return None;}
    Some(model_count as u8)
}
fn check_seat_context(s:&Session<'_>,p:Player,target:VehicleTarget)->Result<(),&'static str>{
    if target.nearby{
        let cfg=config::get();
        if !cfg.nearby_vehicle_entry{return Err("Nearby entry disabled in INI.");}
        check_nearby_target(s,p,target.vehicle,cfg.nearby_vehicle_radius_m)
    }else{check_vehicle(s,p,target.vehicle)}
}
fn seat_layout(s:&Session<'_>,p:Player,target:VehicleTarget)->Result<(u64,u8),&'static str>{
    check_seat_context(s,p,target)?;
    let v=target.vehicle;
    let model=s.call(MODEL_GET,&v.0,1)?[0];
    if model==0||model==u64::MAX||!s.flag(MODEL_VEHICLE,&[model])?||s.flag(MODEL_BOAT,&[model])?||s.flag(MODEL_TRAIN,&[model])?{
        return Err("Seat switching unavailable for this model.");
    }
    // The nearest-vehicle filter is not proven on VI. Limit the new
    // on-foot path to the existing road catalog, not an arbitrary entity.
    if target.nearby&&crate::vehicle_catalog::name_for_model(model).is_none(){
        return Err("Nearby model not in supported road vehicle catalog.");
    }
    let count=seat_count(s.scalar(SEAT_COUNT,&[model])?,s.scalar(MAX_PASSENGERS,&v.0)?)
        .ok_or("Model and vehicle seat counts disagree or are unavailable.")?;
    Ok((model,count))
}
fn read_seats(s:&Session<'_>,p:Player,target:VehicleTarget)->Result<SeatSample,&'static str>{
    let health=s.scalar(HEALTH_GET,&p.ped.0)?;
    if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
    let (model,count)=seat_layout(s,p,target)?;
    let v=target.vehicle;
    let [a,b]=v.0;
    let mut states=[SeatState::Unavailable;SEAT_LIMIT];
    let mut current=None;
    for slot in 0..count{
        // Full distance checks before and after the read; keep per-seat
        // checks light for the on-foot path.
        if target.nearby{s.check_player(p)?;}else{check_vehicle(s,p,v)?;}
        let args=[a,b,seat_arg(slot,count).ok_or("Invalid seat index.")?];
        states[usize::from(slot)]=match s.optional_guid(SEAT_PED,&args)?{
            Some(occupant) if occupant==p.ped=>{
                if current.replace(slot).is_some(){return Err("Player reported in multiple seats.");}
                SeatState::Player
            },
            Some(_)=>SeatState::Occupied,
            None if s.flag(SEAT_FREE,&args)?=>SeatState::Free,
            None=>SeatState::Unavailable,
        };
    }
    check_seat_context(s,p,target)?;
    if target.nearby{
        if current.is_some(){return Err("Player entered a vehicle during the sample.");}
    }else{
        let slot=current.ok_or("Player is not seated in the current vehicle.")?;
        if s.optional_guid(SEAT_PED,&[a,b,seat_arg(slot,count).ok_or("Invalid current seat.")?])?!=Some(p.ped){
            return Err("Player seat changed during sample.");
        }
    }
    let at=std::time::Instant::now();
    let manual=target.nearby&&manual_vehicle_result(p,at)==Some(Ok(v));
    Ok(SeatSample{player:p,vehicle:v,model,count,current,states,at,manual})
}
pub(crate) fn seat_values(s:&Session<'_>,p:Player)->Result<SeatSample,&'static str>{
    let target=seat_target(s,p)?;
    let sample=read_seats(s,p,target)?;
    // The nearest vehicle can change while its layout is being read.
    if seat_target(s,p)?!=target{return Err("Selected vehicle changed during sample.");}
    Ok(sample)
}
pub(crate) fn publish_seats(p:Player,sample:Option<SeatSample>){
    let mut view=SEAT_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if sample.is_some()||view.as_ref().is_some_and(|v|v.player==p){*view=sample;}
}
fn inspect_seats(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    invalidate_seats();
    let sample=seat_values(s,p)?;
    publish_seats(p,Some(sample));
    Ok(if sample.nearby(){"Nearby vehicle seats sampled."}else{"Current vehicle seat occupancy sampled."})
}
fn move_seat(s:&Session<'_>,p:Player,binding:SeatBinding,slot:u8,nearby:bool)->Result<&'static str,&'static str>{
    let v=binding.vehicle;
    let target=VehicleTarget{vehicle:v,nearby};
    let action=if nearby{Action::EnterSeat(binding,slot)}else{Action::MoveSeat(binding,slot)};
    if !sampled_seats(Some(p)).is_some_and(|sample|sample.accepts(action)){
        return Err("Seat selection expired, became occupied or target changed; select again.");
    }
    invalidate_seats();
    if seat_target(s,p)?!=target{return Err("Selected vehicle changed; refresh seats.");}
    let live=read_seats(s,p,target)?;
    if live.binding()!=binding{
        return Err("Vehicle layout or current seat changed; select again.");
    }
    if live.state(slot)!=SeatState::Free{return Err("Selected seat is no longer free.");}
    if !s.flag(VEHICLE_STOPPED,&v.0)?||s.flag(IN_AIR,&v.0)?||!(0.0..=0.5).contains(&s.float(SPEED,&v.0)?){
        return Err("Stop the vehicle on the ground first.");
    }
    let [a,b]=v.0;
    let destination=[a,b,seat_arg(slot,live.count).ok_or("Invalid selected seat.")?];
    if let Some(current)=live.current{
        let origin=[a,b,seat_arg(current,live.count).ok_or("Invalid current seat.")?];
        check_vehicle(s,p,v)?;
        if s.optional_guid(SEAT_PED,&origin)?!=Some(p.ped){return Err("Player left the sampled seat.");}
    }
    // Re-resolve the exact selected/nearest GUID immediately before entry.
    // Never select a replacement car if the original target changes.
    if seat_target(s,p)?!=target{return Err("Selected vehicle changed; refresh seats.");}
    if s.optional_guid(SEAT_PED,&destination)?.is_some()||!s.flag(SEAT_FREE,&destination)?{
        return Err("Selected seat no longer free.");
    }
    check_seat_context(s,p,target)?;
    if !s.flag(VEHICLE_STOPPED,&v.0)?||s.flag(IN_AIR,&v.0)?||!(0.0..=0.5).contains(&s.float(SPEED,&v.0)?){
        return Err("Vehicle moved before seat request.");
    }
    s.check_player(p)?;
    let [lo,hi]=p.ped.0;
    // Explicit game seat placement, not normal enter animation. No lock
    // change, NPC ejection or retry.
    s.call(SEAT_SET,&[lo,hi,a,b,destination[2]],0)?;
    check_vehicle(s,p,v).map_err(|_|"Seat request issued; occupancy not confirmed.")?;
    if s.optional_guid(SEAT_PED,&destination)?!=Some(p.ped){return Err("Seat change not confirmed by occupant readback.");}
    if let Ok(updated)=read_seats(s,p,VehicleTarget{vehicle:v,nearby:false}){
        *SEAT_VIEW.lock().unwrap_or_else(|e|e.into_inner())=Some(updated);
    }
    Ok(if nearby{"Nearby vehicle entered; selected seat verified."}else{"Selected seat occupancy verified."})
}
// A fresh, protagonist-bound sample is a draft baseline, not a save-stat.
pub(crate) type HealthSample=[u32;2];
type HealthView=Option<(Player,HealthSample,std::time::Instant)>;
static HEALTH_VIEW:std::sync::Mutex<HealthView>=std::sync::Mutex::new(None);
pub(crate) const MIN_HEALTH:u32=100;
pub(crate) const MAX_HEALTH:u32=1000;
pub(crate) fn valid_health_target(value:u32)->bool{
    (MIN_HEALTH..=MAX_HEALTH).contains(&value)
}
pub(crate) fn adjust_health_target(value:u32,direction:i32)->u32{
    (i64::from(value)+i64::from(direction.signum())*25).clamp(i64::from(MIN_HEALTH),i64::from(MAX_HEALTH)) as u32
}
fn invalidate_health(){
    *HEALTH_VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
}
fn valid_health_sample([current,maximum]:HealthSample)->bool{
    (1..=1_000_000).contains(&current)&&(1..=1_000_000).contains(&maximum)
}
pub(crate) fn health_values(s:&Session<'_>,p:Player)->Result<HealthSample,&'static str>{
    s.check_player(p)?;
    let [a,b]=p.ped.0;
    let sample=[s.scalar(HEALTH_GET,&p.ped.0)?,s.scalar(ENTITY_HEALTH_MAX,&[a,b,0])?];
    s.check_player(p)?;
    if !valid_health_sample(sample){return Err("Player dead or runtime health unavailable.");}
    Ok(sample)
}
pub(crate) fn publish_health(p:Player,sample:Option<HealthSample>){
    let mut view=HEALTH_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(sample)=sample{*view=Some((p,sample,std::time::Instant::now()));}
    else if view.as_ref().is_some_and(|(player,_,_)|*player==p){*view=None;}
}
fn read_health(s:&Session<'_>,p:Player)->Result<HealthSample,&'static str>{
    let sample=health_values(s,p)?;
    publish_health(p,Some(sample));
    Ok(sample)
}
// Use the same verified entity maximum as the max-health editor. Never
// reduce current health when a temporary buff places it above that maximum.
fn refill_health(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let [current,maximum]=health_values(s,p)?;
    if current>=maximum{return Ok("Health already at or above runtime maximum.");}
    s.check_player(p)?;
    // Recheck immediately before the write rather than using a UI sample.
    let [current,live_max]=health_values(s,p)?;
    if live_max!=maximum{return Err("Runtime maximum changed; no health write issued.");}
    if current>=live_max{return Ok("Health already at or above runtime maximum.");}
    let [a,b]=p.ped.0;
    // Keep an unchanged maximum-health draft across a normal refill.
    // Replace the sample on verified readback; clear it on any failed write.
    if let Err(e)=s.call(HEALTH_SET,&[a,b,u64::from(live_max),0,0,0,0],0){
        publish_health(p,None);return Err(e);
    }
    let sample=health_values(s,p).map_err(|_|{
        publish_health(p,None);"Health refill requested; readback unavailable."
    })?;
    let [after,after_max]=sample;
    if after_max!=live_max||after<after_max{
        publish_health(p,None);return Err("Health refill not confirmed against runtime maximum.");
    }
    publish_health(p,Some(sample));
    Ok("Health refill verified against runtime maximum.")
}
fn valid_stamina_sample(current:f32,max:f32)->bool{
    (0.0..=100_000.0).contains(&current)&&(0.01..=100_000.0).contains(&max)
}
fn stamina_values(s:&Session<'_>,p:Player)->Result<(f32,f32),&'static str>{
    s.check_player(p)?;
    if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?){
        return Err("Player dead or health unavailable.");
    }
    let current=s.float(STAMINA_GET,&p.ped.0)?;
    let max=s.float(STAMINA_MAX,&p.ped.0)?;
    s.check_player(p)?;
    if !valid_stamina_sample(current,max){return Err("Stamina scale unavailable.");}
    Ok((current,max))
}
pub(crate) fn sampled_health(player:Option<Player>)->Option<HealthSample>{
    (*HEALTH_VIEW.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|(p,_,at)|Some(*p)==player&&at.elapsed()<std::time::Duration::from_secs(30))
        .map(|(_,sample,_)|sample)
}
fn set_max_health(s:&Session<'_>,p:Player,value:u32,expected:u32)->Result<&'static str,&'static str>{
    if !valid_health_target(value){return Err("Maximum health outside editor range.");}
    if sampled_health(Some(p)).map(|v|v[1])!=Some(expected){
        return Err("Health draft expired; refresh runtime health.");
    }
    invalidate_health();
    let before=read_health(s,p)?;
    if before[1]!=expected{return Err("Maximum health changed; review the new sample.");}
    s.check_player(p)?;
    let [a,b]=p.ped.0;
    if value!=expected{
        invalidate_health();
        s.call(PED_HEALTH_MAX_SET,&[a,b,u64::from(value)],0)?;
        if read_health(s,p).map_err(|_|"Maximum health requested; readback unavailable.")?[1]!=value{
            return Err("Maximum health request not confirmed; no refill attempted.");
        }
    }
    s.check_player(p)?;
    invalidate_health();
    s.call(HEALTH_SET,&[a,b,u64::from(value),0,0,0,0],0)
        .map_err(|_|"Maximum health verified; refill request failed.")?;
    let after=read_health(s,p).map_err(|_|"Maximum health/refill requested; readback unavailable.")?;
    if after==[value,value]{Ok("Runtime maximum health and refill verified.")}
    else{Err("Maximum health/refill readback differs; earlier changes may have applied.")}
}
fn clean_player(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let health=s.scalar(HEALTH_GET,&p.ped.0)?;
    if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
    for hash in [PED_CLEAR_BLOOD,PED_CLEAR_DIRT,PED_CLEAR_WETNESS]{
        s.check_player(p).map_err(|_|"Player changed; earlier cleaning may have applied.")?;
        s.call(hash,&p.ped.0,0).map_err(|_|"Cleaning incomplete; earlier requests may have applied.")?;
    }
    Ok("Blood, dirt and wetness clear requested (visual check).")
}
fn stopped_vehicle_action(s:&Session<'_>,p:Player,stop_engine:bool)->Result<&'static str,&'static str>{
    let health=s.scalar(HEALTH_GET,&p.ped.0)?;
    if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
    let v=vehicle(s,p)?;
    check_vehicle(s,p,v)?;
    if !s.flag(VEHICLE_STOPPED,&v.0)?||s.flag(IN_AIR,&v.0)?||!(0.0..=0.5).contains(&s.float(SPEED,&v.0)?){
        return Err("Stop the vehicle on the ground first.");
    }
    let [a,b]=v.0;
    if stop_engine&&s.optional_guid(SEAT_PED,&[a,b,u64::MAX])?!=Some(p.ped){
        return Err("Engine stop requires the current driver.");
    }
    check_vehicle(s,p,v)?;
    if stop_engine{
        s.call(VEHICLE_ENGINE,&[a,b,0,1,0],0)?;
        Ok("Engine stop requested; normal auto-start remains enabled.")
    }else{
        s.call(VEHICLE_DOORS_SHUT,&[a,b,1],0)?;
        Ok("Close vehicle doors requested (not verified).")
    }
}
pub(crate) type Clock=[u8;2];
static CLOCK_VIEW:std::sync::Mutex<Option<(Player,Clock,std::time::Instant)>>=std::sync::Mutex::new(None);
fn valid_clock(hour:u8,minute:u8)->bool{hour<24&&minute<60}
pub(crate) fn clock_values(s:&Session<'_>,p:Player)->Result<Clock,&'static str>{
    s.check_player(p)?;
    // Read hour around minute to avoid combining samples across rollover.
    for _ in 0..2{
        let h=s.scalar(CLOCK_HOUR,&[])?;
        let m=s.scalar(CLOCK_MINUTE,&[])?;
        let h2=s.scalar(CLOCK_HOUR,&[])?;
        if h>23||h2>23||m>59{return Err("Invalid clock readback.");}
        if h==h2{
            s.check_player(p)?;
            return Ok([h as u8,m as u8]);
        }
    }
    Err("Game clock changed during sample.")
}
pub(crate) fn publish_clock(p:Player,sample:Option<Clock>){
    let mut view=CLOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(clock)=sample{*view=Some((p,clock,std::time::Instant::now()));}
    else if view.as_ref().is_some_and(|(player,_,_)|*player==p){*view=None;}
}
fn read_clock(s:&Session<'_>,p:Player)->Result<Clock,&'static str>{
    let clock=clock_values(s,p)?;
    publish_clock(p,Some(clock));
    Ok(clock)
}
pub(crate) fn sampled_clock(player:Option<Player>)->Option<Clock>{
    (*CLOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|(p,_,at)|Some(*p)==player&&at.elapsed()<std::time::Duration::from_secs(5))
        .map(|(_,clock,_)|clock)
}
fn refresh_clock(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    *CLOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    read_clock(s,p)?;
    Ok("Game time sampled.")
}
fn set_clock(s:&Session<'_>,p:Player,hour:u8,minute:u8)->Result<&'static str,&'static str>{
    if !valid_clock(hour,minute){return Err("Invalid game time.");}
    s.check_player(p)?;
    *CLOCK_VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
    s.call(CLOCK_SET,&[u64::from(hour),u64::from(minute),0,1],0)?;
    if read_clock(s,p)?==[hour,minute]{Ok("Selected game time verified.")}
    else{Err("Game time request issued; immediate readback differs.")}
}
#[derive(Clone,Copy)]
pub(crate) struct WeatherSample{
    hashes:[u32;2],
    // Optional raw readings: no assumptions about units or normalized ranges.
    metrics:[Option<f32>;3],
}
type WeatherView=Option<(Player,WeatherSample,std::time::Instant)>;
static WEATHER_VIEW:std::sync::Mutex<WeatherView>=std::sync::Mutex::new(None);
fn invalidate_weather(){
    *WEATHER_VIEW.lock().unwrap_or_else(|e|e.into_inner())=None;
}
fn weather_hashes(s:&Session<'_>,p:Player)->Result<[u32;2],&'static str>{
    s.check_player(p)?;
    let hashes=[s.scalar(WEATHER_PREV,&[])?,s.scalar(WEATHER_NEXT,&[])?];
    s.check_player(p)?;
    if hashes.contains(&0)||hashes.contains(&u32::MAX){return Err("Weather state unavailable.");}
    Ok(hashes)
}
fn valid_weather_metric(v:f32)->bool{
    // Reject malformed/extreme readback, not a claimed game-defined cap.
    (0.0..=1000.0).contains(&v)
}
pub(crate) fn weather_values(s:&Session<'_>,p:Player)->Result<WeatherSample,&'static str>{
    let hashes=weather_hashes(s,p)?;
    let metrics=[WEATHER_RAIN,WEATHER_WIND,WEATHER_SNOW].map(|hash|
        s.preflight(&[hash]).and_then(|_|s.float(hash,&[])).ok().filter(|v|valid_weather_metric(*v)));
    s.check_player(p)?;
    Ok(WeatherSample{hashes,metrics})
}
pub(crate) fn publish_weather(p:Player,sample:Option<WeatherSample>){
    let mut view=WEATHER_VIEW.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(sample)=sample{*view=Some((p,sample,std::time::Instant::now()));}
    else if view.as_ref().is_some_and(|(player,_,_)|*player==p){*view=None;}
}
fn read_weather(s:&Session<'_>,p:Player)->Result<[u32;2],&'static str>{
    // Manual setters depend only on the already-required hash getters. A new
    // write discards old metrics; the visible page will sample them again.
    let hashes=weather_hashes(s,p)?;
    publish_weather(p,Some(WeatherSample{hashes,metrics:[None;3]}));
    Ok(hashes)
}
fn sampled_weather(player:Option<Player>)->Option<WeatherSample>{
    (*WEATHER_VIEW.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|(p,_,at)|Some(*p)==player&&at.elapsed()<std::time::Duration::from_secs(5))
        .map(|(_,sample,_)|sample)
}
fn weather_name(hash:u32)->String{
    match hash{
        0x57F53C65=>"Sunny".into(),
        0x5EBC0DF0=>"Overcast".into(),
        0x9033FF87=>"Fog".into(),
        _=>format!("0x{hash:08X}"),
    }
}
pub(crate) fn weather_label(player:Option<Player>)->String{
    sampled_weather(player).map_or("Weather: waiting for sample".into(),|v|{
        let [prev,next]=v.hashes;
        if prev==next{format!("Weather: {}",weather_name(prev))}
        else{format!("Weather: {} -> {}",weather_name(prev),weather_name(next))}
    })
}
pub(crate) fn weather_raw_label(player:Option<Player>)->String{
    sampled_weather(player).map_or("Weather hashes: unavailable".into(),|v|{
        let [prev,next]=v.hashes;
        format!("Hashes: {prev:08X} -> {next:08X}")
    })
}
pub(crate) fn weather_metrics_label(player:Option<Player>)->String{
    let [rain,wind,snow]=sampled_weather(player).map_or([None;3],|v|v.metrics)
        .map(|v|v.map_or("?".into(),|value|format!("{value:.2}")));
    format!("Rain {rain} | Wind {wind} | Snow {snow}")
}
fn set_weather(s:&Session<'_>,p:Player,weather:Weather)->Result<&'static str,&'static str>{
    invalidate_weather();
    let before=read_weather(s,p)?;
    let (key,_)=weather.keys();
    s.check_player(p)?;
    invalidate_weather();
    // Same argument values as the upstream in-game test. No repeated override.
    s.call(WEATHER_SET,&[u64::from(key),1,1,0,0,0,1],0)?;
    let after=read_weather(s,p).map_err(|_|"Weather requested; readback unavailable.")?;
    if weather.matches(after)&&!weather.matches(before){
        Ok("Weather request: expected resolved hash observed.")
    }else if weather.matches(after){
        Ok("Requested weather hash already present; no visual verification.")
    }else{
        Err("Weather requested; expected hash not observed yet.")
    }
}
fn test_weather(s:&Session<'_>,p:Player,weather:ExtraWeather)->Result<&'static str,&'static str>{
    invalidate_weather();
    let before=read_weather(s,p)?;
    s.check_player(p)?;
    invalidate_weather();
    // Exactly the same seven-cell form used by the confirmed presets.
    // These are one-shot candidate requests, never repeated automatically.
    let key=weather.key();
    s.call(WEATHER_SET,&[u64::from(key),1,1,0,0,0,1],0)?;
    let after=read_weather(s,p).map_err(|_|"Test weather requested; readback unavailable.")?;
    crate::experiments::note(format!("Weather test {key:08X}: {:08X}/{:08X} -> {:08X}/{:08X}",
        before[0],before[1],after[0],after[1]));
    if before==after{Err("Test weather requested; hashes unchanged.")}
    else{Ok("Test request issued; hashes changed, type unverified.")}
}
fn clear_weather(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    invalidate_weather();
    s.check_player(p)?;
    s.call(WEATHER_CLEAR_OVERRIDE,&[],0)?;
    s.check_player(p).map_err(|_|"Override clear requested; player changed.")?;
    s.call(WEATHER_CLEAR_PERSIST,&[],0).map_err(|_|"Override clear requested; persistence clear failed.")?;
    read_weather(s,p).map_err(|_|"Weather clear requested; readback unavailable.")?;
    // The pair of type getters does not report whether an override is active.
    Ok("Weather override and persistence clear requested (not verified).")
}
const HEALTH_PAIRS:[(u64,u64);3]=[(ENGINE_HEALTH,ENGINE_HEALTH_SET),(BODY_HEALTH,BODY_HEALTH_SET),(TANK_HEALTH,TANK_HEALTH_SET)];
fn normalized_vehicle_health(v:f32)->bool{(0.0..=1.01).contains(&v)}
fn vehicle_health(s:&Session<'_>,v:Guid,get:u64)->Result<f32,&'static str>{
    let health=s.float(get,&v.0)?;
    if normalized_vehicle_health(health){Ok(health)}else{Err("Unsupported vehicle health scale.")}
}
#[derive(Clone,Copy)]
pub(crate) struct VehicleStatus {
    player:Player,pub model:u64,pub health:[Option<f32>;3],
    pub speed_kmh:Option<f32>,pub lock:u32,pub can_damage:bool,at:std::time::Instant,
}
static VEHICLE_STATUS:std::sync::Mutex<Option<VehicleStatus>>=std::sync::Mutex::new(None);
fn invalidate_vehicle_status(){
    *VEHICLE_STATUS.lock().unwrap_or_else(|e|e.into_inner())=None;
}
pub(crate) fn sampled_vehicle_status(player:Option<Player>)->Option<VehicleStatus>{
    (*VEHICLE_STATUS.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|v|Some(v.player)==player&&v.at.elapsed()<std::time::Duration::from_secs(5))
}
fn speed_kmh(speed:f32)->Option<f32>{
    if (0.0..=1000.0).contains(&speed){Some(speed*3.6)}else{None}
}
pub(crate) fn lock_label(lock:u32)->String{
    match lock{1=>"Unlocked (1)".into(),2=>"Locked (2)".into(),_=>format!("Native state: {lock}")}
}
pub(crate) fn vehicle_status_values(s:&Session<'_>,p:Player)->Result<VehicleStatus,&'static str>{
    let v=vehicle(s,p)?;
    let model=s.call(MODEL_GET,&v.0,1)?[0];
    if model==0||model==u64::MAX{return Err("Vehicle model unavailable.");}
    let mut health=[None;3];
    for (i,(get,_)) in HEALTH_PAIRS.into_iter().enumerate(){
        check_vehicle(s,p,v)?;
        health[i]=vehicle_health(s,v,get).ok();
    }
    let speed=speed_kmh(s.float(SPEED,&v.0)?);
    let lock=s.scalar(LOCK_GET,&v.0)?;
    let can_damage=s.flag(CAN_DAMAGE,&v.0)?;
    check_vehicle(s,p,v)?;
    Ok(VehicleStatus{player:p,model,health,speed_kmh:speed,lock,can_damage,at:std::time::Instant::now()})
}
pub(crate) fn publish_vehicle_status(p:Player,sample:Option<VehicleStatus>){
    let mut view=VEHICLE_STATUS.lock().unwrap_or_else(|e|e.into_inner());
    if sample.is_some()||view.as_ref().is_some_and(|v|v.player==p){*view=sample;}
}
fn inspect_vehicle_status(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    invalidate_vehicle_status();
    let sample=vehicle_status_values(s,p)?;
    publish_vehicle_status(p,Some(sample));
    Ok("Current vehicle status sampled.")
}
// Scarlett health is a normalized fraction, not GTA V's 0..1000 scale.
// Auto mode repairs only when damage is actually observed. Manual repair also
// invokes SET_VEHICLE_FIXED for cosmetic/wheel damage not reflected in health.
pub(crate) fn repair_vehicle(s:&Session<'_>,p:Player,v:Guid,force:bool)->Result<(),&'static str>{
    s.preflight(REPAIR_REQUIRED)?;
    check_vehicle(s,p,v)?;
    let mut damaged=false;
    for (get,_) in HEALTH_PAIRS{damaged|=vehicle_health(s,v,get)?<0.99;}
    if !damaged && !force{return Ok(());}
    invalidate_vehicle_status();
    check_vehicle(s,p,v)?;
    let [a,b]=v.0;
    s.call(VEHICLE_REPAIR,&[a,b],0)?;
    for (get,set) in HEALTH_PAIRS{
        check_vehicle(s,p,v)?;
        if vehicle_health(s,v,get)?<0.99{
            s.call(set,&[a,b,u64::from(1.0f32.to_bits())],0)?;
        }
    }
    check_vehicle(s,p,v)?;
    for (get,_) in HEALTH_PAIRS{
        if vehicle_health(s,v,get)?<0.99{return Err("Vehicle repair readback incomplete; earlier changes may have applied.");}
    }
    Ok(())
}
// The same six-pool ABI is independently associated with CArmourPart by
// Project Mandy. Armor item acquisition is separate. No extra setter or loop.
fn refill_vitals(s:&Session<'_>,p:Player)->Result<bool,&'static str>{
    crate::armor_parts::refill(s,p,false)
}
pub(crate) fn maintain_vitals(s:&Session<'_>,p:Player)->Result<(),&'static str>{
    // No currently defined part is an idle observation, not a native error.
    crate::armor_parts::refill(s,p,true).map(|_|())
}
fn upright(s:&Session<'_>,p:Player)->Result<&'static str,&'static str>{
    let v=vehicle(s,p)?;
    let [a,b]=v.0;
    // GET_ENTITY_MODEL returns a full 64-bit model key on Scarlett.
    let model=s.call(MODEL_GET,&v.0,1)?[0];
    if model==0 || model==u64::MAX || s.flag(MODEL_BOAT,&[model])? || s.flag(MODEL_TRAIN,&[model])?{
        return Err("Upright is for stopped road vehicles, not boats or trains.");
    }
    if s.flag(IN_AIR,&v.0)? || !(0.0..=2.0).contains(&s.float(SPEED,&v.0)?){
        return Err("Stop the vehicle on the ground first.");
    }
    let tolerance=u64::from(5.0f32.to_bits());
    if s.flag(UPRIGHT,&[a,b,tolerance])?{return Ok("Vehicle is already upright.");}
    let r=s.call(ROTATION_GET,&[a,b,2],2)?;
    let angles=[f32::from_bits(r[0] as u32),f32::from_bits((r[0]>>32) as u32),f32::from_bits(r[1] as u32)];
    if !angles.iter().all(|v|v.is_finite() && v.abs()<=360.0){return Err("Invalid rotation vector.");}
    s.check_player(p)?;
    if vehicle(s,p)?!=v || s.flag(IN_AIR,&v.0)? || !(0.0..=2.0).contains(&s.float(SPEED,&v.0)?){
        return Err("Vehicle changed or moved.");
    }
    // Vector3 occupies two cells: (x,y) and (z,padding).
    s.call(ROTATION_SET,&[a,b,0,u64::from(angles[2].to_bits()),2,1],0)?;
    if s.flag(UPRIGHT,&[a,b,tolerance])?{Ok("Vehicle upright verified.")}
    else{Ok("Upright request issued; immediate readback differs.")}
}

pub(crate) fn execute(s:&Session<'_>,p:Player,action:Action)->Result<&'static str,&'static str> {
    if !action.allowed(config::get()){return Err("Feature disabled in vc-menu-vi.ini.");}
    s.preflight(action.required())?;
    s.check_player(p)?;
    let [lo,hi]=p.ped.0;
    if matches!(action,Action::TogglePlayerDamageProtection|Action::ToggleVehicleDamageProtection|
        Action::ToggleTyreProtection|Action::VehicleLock(..)|Action::SuppressVehicleAlarm(_)|Action::BypassVehicleAccess(..)){
        invalidate_protection();
    }
    // Never present a stale status sample after a manual vehicle mutation.
    if matches!(action,Action::ServiceVehicle|Action::RepairVehicle|Action::CleanVehicle|
        Action::StartEngine|Action::StopEngine|Action::CloseVehicleDoors|Action::RefillFuel|
        Action::VehicleLock(..)|Action::SuppressVehicleAlarm(_)|Action::BypassVehicleAccess(..)|Action::ToggleTyreProtection|Action::ToggleVehicleDamageProtection|
        Action::UprightVehicle|Action::MoveSeat(..)|Action::EnterSeat(..)){
        invalidate_vehicle_status();
    }
    match action {
        Action::InspectVehicleStatus=>inspect_vehicle_status(s,p),
        Action::InspectHealth=>{
            invalidate_health();
            read_health(s,p)?;
            Ok("Runtime health sampled.")
        },
        Action::SetMaxHealth(value,expected)=>set_max_health(s,p,value,expected),
        Action::CleanPlayer=>clean_player(s,p),
        Action::StopEngine=>stopped_vehicle_action(s,p,true),
        Action::CloseVehicleDoors=>stopped_vehicle_action(s,p,false),
        Action::Health=>refill_health(s,p),
        Action::Stamina=>{
            let (current,max)=stamina_values(s,p)?;
            if current<max*0.98 {
                s.check_player(p)?;
                // Preserve the existing upstream fractional argument. Do not
                // retry a setter whose units have not been independently proven.
                s.call(STAMINA_SET,&[lo,hi,u64::from(1.0f32.to_bits())],0)?;
                let (after,after_max)=stamina_values(s,p)
                    .map_err(|_|"Stamina refill requested; readback unavailable.")?;
                if after<after_max*0.98{return Err("Stamina refill not confirmed.");}
            }
            Ok("Stamina verified.")
        },
        Action::InspectVitalParts=>crate::armor_parts::inspect(s,p),
        Action::CaptureArmorBaseline=>crate::armor_parts::capture_baseline(s,p),
        Action::CompareArmorBaseline=>crate::armor_parts::compare_baseline(s,p),
        Action::Vitals=>{
            if refill_vitals(s,p)?{Ok("Defined armor/vital parts checked and refilled.")}
            else{Ok("No armor/vital capacity; obtain/equip armor first. No write.")}
        },
        Action::RefillAllVitals=>{
            execute(s,p,Action::Health)?;
            execute(s,p,Action::Stamina).map_err(|_|"Health refilled; stamina could not be confirmed.")?;
            match refill_vitals(s,p){
                Ok(true)=>Ok("Health, stamina and body vitals verified."),
                Ok(false)=>Ok("Health and stamina verified; no active body vitals."),
                Err(_)=>Err("Health and stamina refilled; body vitals unconfirmed."),
            }
        },
        Action::BoostCapacities(max)=>stats::boost_all(s,p,max),
        Action::ToggleAssist(mode)=>assist::toggle(s,p,mode),
        Action::EnableSurvivalAssists=>assist::enable_survival(s,p),
        Action::ApplyAssistProfile(mask)=>assist::apply_profile(s,p,mask),
        Action::SaveCurrentAssistPreset=>assist::save_current_preset(s,p),
        Action::PauseAssists=>assist::stop_all(),
        Action::StopAssists=>assist::stop_requested(),
        Action::UprightVehicle=>upright(s,p),
        Action::ServiceVehicle=>{
            // Pin one vehicle for the complete service, even if a script changes the active vehicle.
            let v=vehicle(s,p)?;
            let [a,b]=v.0;
            repair_vehicle(s,p,v,true)?;
            s.check_player(p).map_err(|_|"Repair completed; player changed.")?;
            if vehicle(s,p)!=Ok(v){return Err("Repair requested; vehicle changed.");}
            s.call(VEHICLE_DIRT,&[a,b,0],0).map_err(|_|"Repair requested; cleaning failed.")?;
            s.check_player(p).map_err(|_|"Repair/clean requested; player changed.")?;
            if vehicle(s,p)!=Ok(v){return Err("Repair/clean requested; vehicle changed.");}
            s.call(VEHICLE_FUEL,&[a,b,u64::from(1.0f32.to_bits())],0)
                .map_err(|_|"Repair/clean requested; fuel refill failed.")?;
            Ok("Vehicle health verified; cleaning and fuel requested.")
        },
        Action::TestInfiniteClip(enable)=>{
            let health=s.scalar(HEALTH_GET,&p.ped.0)? as i32;
            if !(1..=1_000_000).contains(&health){return Err("Player dead or health unavailable.");}
            s.check_player(p)?;
            s.call(INFINITE_CLIP,&[lo,hi,u64::from(enable)],0)?;
            if enable {Ok("No reload requested (unverified). Turn OFF before switching player.")}
            else {Ok("No reload OFF requested (unverified). Restart if necessary.")}
        },
        Action::InspectFocus|Action::CaptureFocusBaseline|Action::CompareFocusBaseline=>focus_sample(s,p,action),
        Action::WipeCriminalId=>crate::extras::wipe_criminal_id(s,p),
        Action::RefillFocus=>refill_calibrated_focus(s,p),
        Action::InspectTracker=>crate::extras::inspect_tracker(s,p),
        Action::RemoveTracker(binding)=>crate::extras::remove_tracker(s,p,binding),
        Action::ClearWanted=>{
            let current=s.scalar(WANTED_GET,&p.ped.0)?;
            if current>6{return Err("Wanted level outside documented range.");}
            if current!=0{
                s.check_player(p)?;
                s.call(WANTED_CLEAR,&p.ped.0,0)?;
                if s.scalar(WANTED_GET,&p.ped.0)?!=0{return Err("Clear wanted not confirmed.");}
            }
            Ok("Wanted level 0 verified.")
        },
        Action::RefillAmmo=>assist::refill_ammo(s,p),
        Action::MaxOwnedAmmo=>equipment::max_owned(s,p),
        Action::InspectWeapons=>acquisition::refresh(s,p),
        Action::InspectAmmoPools=>equipment::inspect(s,p),
        Action::RaiseAmmoPool(ammo,amount,max)=>equipment::raise_pool(s,p,ammo,amount,max),
        Action::AcquireWeapon(i)=>acquisition::acquire(s,p,i),
        Action::GrantBodyArmor=>acquisition::armor::grant(s,p),
        Action::InspectBodyArmor=>acquisition::armor::inspect(s,p),
        Action::GrantCatalogItem(index)=>acquisition::armor::grant_catalog(s,p,index),
        Action::EquipWeapon(i)=>equipment::equip(s,p,i),
        Action::SpawnVehicle(i,distance)=>spawn::begin(s,p,i,distance),
        Action::CancelSpawn=>spawn::cancel(s),
        Action::RecheckSpawn=>spawn::recheck(s,p),
        Action::RepairVehicle=>{
            let v=vehicle(s,p)?;
            repair_vehicle(s,p,v,true)?;
            Ok("Engine, body and tank health verified at full.")
        },
        Action::VehicleLock(lock,expected)=>set_vehicle_lock(s,p,lock,expected),
        Action::SuppressVehicleAlarm(expected)=>suppress_vehicle_alarm(s,p,expected),
        Action::BypassVehicleAccess(hotwire,expected)=>bypass_vehicle_access(s,p,hotwire,expected),
        Action::SelectVehicleAhead=>select_vehicle_ahead(s,p),
        Action::ClearVehicleSelection=>clear_vehicle_selection(),
        Action::TestAllBuffs(enable)=>set_all_buffs(s,p,enable),
        Action::InspectSeats=>inspect_seats(s,p),
        Action::MoveSeat(binding,slot)=>move_seat(s,p,binding,slot,false),
        Action::EnterSeat(binding,slot)=>move_seat(s,p,binding,slot,true),
        Action::ToggleTyreProtection=>{
            let v=vehicle(s,p)?;
            let burst=s.flag(TYRES_BURST_GET,&v.0)?;
            check_vehicle(s,p,v)?;
            let [a,b]=v.0;
            s.call(TYRES_BURST_SET,&[a,b,u64::from(!burst)],0)?;
            check_vehicle(s,p,v)?;
            if s.flag(TYRES_BURST_GET,&v.0)?==burst{return Err("Tyre protection readback unchanged.");}
            Ok(if burst{"Tyre protection enabled (one-shot)."}else{"Tyre protection disabled."})
        },
        Action::CleanVehicle|Action::StartEngine=>{
            let v=vehicle(s,p)?;
            s.check_player(p)?;
            if vehicle(s,p)?!=v { return Err("Current vehicle changed."); }
            let [a,b]=v.0;
            match action {
                Action::CleanVehicle=>{ s.call(VEHICLE_DIRT,&[a,b,0],0)?; },
                Action::StartEngine=>{ s.call(VEHICLE_ENGINE,&[a,b,1,1,0],0)?; },
                _=>unreachable!(),
            }
            Ok("Vehicle request issued.")
        },
        Action::InspectStats=>stats::refresh(s,p),
        Action::ApplyRanks(edits)=>stats::apply_drafts(s,p,edits),
        Action::InspectFitness=>stats::refresh_fitness(s,p),
        Action::CaptureFitnessProgress=>stats::capture_progress(s,p),
        Action::CompareFitnessProgress=>stats::compare_progress(s,p),
        Action::SetFitness(i,value,expected)=>stats::set_level(s,p,i,value,expected),
        Action::MaxFitness(expected)=>stats::max_fitness(s,p,expected),
        Action::SetGymLevel(i,value,expected)=>stats::set_gym_level(s,p,i,value,expected),
        Action::MaxGymLevels(expected)=>stats::max_gym_levels(s,p,expected),
        Action::InspectCash=>cash::refresh(s,p),
        Action::GrantCash(amount)=>cash::grant(s,p,amount),
        Action::Waypoint=>teleport::begin(s,p,Destination::Waypoint),
        Action::WaypointAt(key)=>teleport::begin(s,p,Destination::PreviewedWaypoint(key)),
        Action::InspectWaypoint=>teleport::inspect_waypoint(s,p),
        Action::ClearWaypoint(key)=>teleport::clear_waypoint(s,p,key),
        Action::ToCompanion=>teleport::begin(s,p,Destination::Companion),
        Action::Forward=>teleport::begin(s,p,Destination::Forward),
        Action::SavePosition(slot)=>teleport::save(s,p,slot),
        Action::ReturnPosition(slot)=>teleport::begin(s,p,Destination::Return(slot)),
        Action::ClearPosition(slot)=>teleport::clear(p,slot),
        Action::PreviousPosition=>teleport::begin(s,p,Destination::Previous),
        Action::InspectPosition=>teleport::sample(s,p),
        Action::Coordinates(x,y)=>teleport::begin(s,p,Destination::Coordinates(x,y)),
        Action::CancelTeleport=>teleport::cancel(s),
        Action::RefillFuel=>{
            let v=vehicle(s,p)?;
            s.check_player(p)?;
            if vehicle(s,p)?!=v { return Err("Current vehicle changed."); }
            let [a,b]=v.0;
            s.call(VEHICLE_FUEL,&[a,b,u64::from(1.0f32.to_bits())],0)?;
            Ok("Fuel refill requested.")
        },
        Action::TogglePlayerDamageProtection|Action::ToggleVehicleDamageProtection=>{
            let is_vehicle=action==Action::ToggleVehicleDamageProtection;
            let e=if is_vehicle{vehicle(s,p)?}else{
                if !(1..=1_000_000).contains(&s.scalar(HEALTH_GET,&p.ped.0)?){
                    return Err("Player dead or health unavailable.");
                }
                p.ped
            };
            let before=s.flag(CAN_DAMAGE,&e.0)?;
            if is_vehicle{check_vehicle(s,p,e)?;}else{s.check_player(p)?;}
            let [a,b]=e.0;
            // Use the setter that actually corresponds to the getter.
            s.call(CAN_DAMAGE_SET,&[a,b,u64::from(!before)],0)?;
            if is_vehicle{check_vehicle(s,p,e)?;}else{s.check_player(p)?;}
            if s.flag(CAN_DAMAGE,&e.0)?==before{return Err("Damage flag readback unchanged.");}
            Ok(if before{"Damage disabled (one-shot flag verified)."}else{"Damage enabled (flag verified)."})
        },
        Action::InspectClock=>refresh_clock(s,p),
        Action::SetClock(hour,minute)=>set_clock(s,p,hour,minute),
        Action::Noon=>set_clock(s,p,12,0),
        Action::Midnight=>set_clock(s,p,0,0),
        Action::InspectWeather=>{
            invalidate_weather();
            publish_weather(p,Some(weather_values(s,p)?));
            Ok("Weather hashes and available metrics sampled.")
        },
        Action::SetWeather(weather)=>set_weather(s,p,weather),
        Action::TestWeather(weather)=>test_weather(s,p,weather),
        Action::ClearWeather=>clear_weather(s,p),
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn config_gates_all_experimental_actions(){
        let off=config::Settings::experiments_off();
        for action in [Action::InspectFitness,Action::CaptureFitnessProgress,Action::CompareFitnessProgress,Action::SetFitness(0,1,0),Action::MaxFitness([0;3]),
            Action::InspectFocus,
            Action::TestInfiniteClip(true),Action::TestInfiniteClip(false),Action::TestAllBuffs(true),Action::TestAllBuffs(false)]{
            assert!(action.experimental());
            assert!(!action.allowed(off));
        }
        for action in [Action::Health,Action::Waypoint,Action::ToCompanion,Action::GrantCash(100),Action::RepairVehicle,
            Action::MaxOwnedAmmo,Action::InspectStats,Action::ToggleAssist(assist::Mode::Ammo),Action::Forward,Action::SpawnVehicle(0,10),Action::CancelSpawn,Action::AcquireWeapon(0),Action::EquipWeapon(0)]{
            assert!(!action.experimental());
            assert!(action.allowed(off));
        }
        let saved=config::Settings{fitness_saved:true,..off};
        assert!(Action::SetFitness(0,1,0).allowed(saved));
        assert!(Action::InspectFitness.allowed(saved));
        for action in [Action::SetGymLevel(0,1,0),Action::MaxGymLevels([0;3])]{
            assert!(action.experimental());
            assert!(!action.allowed(off));
            assert!(!action.allowed(saved));
            assert!(!action.allowed(config::Settings{fitness_sync:true,..off}));
            assert!(action.allowed(config::Settings{fitness_sync:true,..saved}));
            assert_eq!(action.required(),stats::GYM_WRITE);
        }
        for action in [Action::CaptureFitnessProgress,Action::CompareFitnessProgress]{
            assert!(action.allowed(saved));
            assert_eq!(action.required(),stats::READ);
        }
        let no_acquire=config::Settings{weapon_acquisition:false,..off};
        assert!(!Action::AcquireWeapon(0).allowed(no_acquire));
        assert!(Action::EquipWeapon(0).allowed(no_acquire));
        assert!(!Action::TestInfiniteClip(true).allowed(off));
        let no_spawn=config::Settings{vehicle_spawn:false,..off};
        assert!(!Action::SpawnVehicle(0,10).allowed(no_spawn));
        assert!(!Action::CancelSpawn.allowed(no_spawn));
        assert!(!Action::RecheckSpawn.allowed(no_spawn));
        assert!(Action::RecheckSpawn.allowed(off));
        assert!(Action::Forward.allowed(no_spawn));
        let no_forward=config::Settings{forward_teleport:false,..off};
        assert!(!Action::Forward.allowed(no_forward));
        assert!(Action::SpawnVehicle(0,10).allowed(no_forward));
        assert!(Action::AcquireWeapon(0).allowed(off));
        let diag=config::Settings{diagnostics:true,..off};
        assert!(Action::AcquireWeapon(0).allowed(diag));
        assert!(!Action::InspectFocus.allowed(diag));
    }
    #[test] fn focus_diagnostics_are_read_only_and_opt_in(){
        let cfg=config::Settings{focus:true,..config::Settings::experiments_off()};
        for action in [Action::InspectFocus,Action::CaptureFocusBaseline,Action::CompareFocusBaseline]{
            assert!(action.allowed(cfg));
            assert!(!action.allowed(config::Settings::default()));
            assert_eq!(action.required(),&[HEALTH_GET,FOCUS_ENABLED,FOCUS_ACTIVE,FOCUS_GET]);
        }
    }
    #[test] fn focus_comparison_expires_and_cannot_follow_a_changed_player(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let other=Player{character:2,..p};
        let slot=FocusSlot{enabled:true,active:false,amount:10.0};
        let before=FocusView{player:p,slots:[slot;2],context:stats::FocusContext::default(),at:now};
        let mut state=FocusDiagnostics{view:Some(before),comparison:Some(FocusComparison{before,after:None})};
        assert!(state.pending(Some(p),now).is_some());
        assert!(state.pending(Some(other),now).is_none());
        assert!(state.pending(Some(p),now+FOCUS_COMPARE_AGE).is_none());
        state.observe_player(Some(p));
        assert!(state.pending(Some(p),now).is_some());
        state.observe_player(Some(other));
        assert!(state.view.is_none()&&state.comparison.is_none());
        state.comparison=Some(FocusComparison{before,after:Some(before)});
        assert!(state.pending(Some(p),now).is_none());
        state.observe_player(None);
        assert!(state.comparison.is_none());
    }
    #[test] fn calibrated_focus_uses_one_measured_slot_and_rejects_ambiguous_changes(){
        let now=Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:1};
        let slot=FocusSlot{enabled:true,active:false,amount:10.0};
        let before=FocusView{player:p,slots:[slot;2],context:stats::FocusContext::default(),at:now};
        let after=FocusView{slots:[slot,FocusSlot{amount:4.0,..slot}],..before};
        let c=FocusComparison{before,after:Some(after)};
        assert_eq!(calibrated_focus(c,p,now),Ok((1,10.0)));
        assert!(calibrated_focus(c,p,now+FOCUS_REPLAY_AGE).is_err());
        assert!(calibrated_focus(c,Player{character:2,..p},now).is_err());
        let ambiguous=FocusView{slots:[FocusSlot{amount:5.0,..slot};2],..after};
        assert!(calibrated_focus(FocusComparison{before,after:Some(ambiguous)},p,now).is_err());
        let active=FocusView{slots:[slot,FocusSlot{amount:4.0,active:true,..slot}],..after};
        assert!(calibrated_focus(FocusComparison{before,after:Some(active)},p,now).is_err());
        assert!(calibrated_focus(FocusComparison{before,after:Some(before)},p,now).is_err());
        let other_capacity=FocusView{context:stats::FocusContext{live_capacity:Some([10,10]),..after.context},..after};
        assert!(calibrated_focus(FocusComparison{before,after:Some(other_capacity)},p,now).is_err());
    }
    #[test] fn focus_delta_uses_raw_amount_not_a_percent_or_level(){
        let before=FocusSlot{enabled:true,active:false,amount:10.0};
        let after=FocusSlot{active:true,amount:6.5,..before};
        assert!(focus_change(before,after));
        assert!(focus_change(before,FocusSlot{active:true,..before}));
        assert!(!focus_change(before,FocusSlot{amount:10.001,..before}));
        assert_eq!(focus_delta_label(0,before,after),"Ability 0: -3.50 enabled>active");
        assert_eq!(focus_delta_label(1,before,before),"Ability 1: +0.00 (enabled)");
    }
    #[test] fn closest_vehicle_abi_and_nearby_distance_guard(){
        let p=teleport::Vec3::new(1.0,2.0,3.0);
        let [a,b]=p.slots();
        assert_eq!(CLOSEST_FLAGS,[70,127]);
        assert!(!CLOSEST_FLAGS.contains(&0));
        assert_eq!(CLOSEST_SEARCH_RADIUS_M,50);
        assert_eq!(closest_vehicle_args(p,CLOSEST_SEARCH_RADIUS_M,70),[a,b,u64::from(50.0f32.to_bits()),0,70]);
        // The larger query radius must never become the allowed write radius.
        assert!(!nearby_position_ok(p,teleport::Vec3::new(21.0,2.0,3.0),6));
        assert!(!nearby_position_ok(p,teleport::Vec3::new(21.0,2.0,3.0),CLOSEST_SEARCH_RADIUS_M));
        for flags in CLOSEST_FLAGS{assert_eq!(closest_vehicle_args(p,6,flags),[a,b,u64::from(6.0f32.to_bits()),0,flags]);}
        assert_eq!(raw_candidate([0,0]),None);
        assert_eq!(raw_candidate([u64::MAX,0]),None);
        assert_eq!(raw_candidate([12,34]),Some(Guid([12,34])));
        assert!(nearby_position_ok(p,teleport::Vec3::new(4.0,6.0,3.0),6));
        assert!(!nearby_position_ok(p,teleport::Vec3::new(8.0,2.0,3.0),6));
        assert!(!nearby_position_ok(p,teleport::Vec3::new(1.0,2.0,6.0),6));
        assert!(!nearby_position_ok(p,teleport::Vec3::new(f32::NAN,0.0,0.0),6));
        assert!(!Action::VehicleLock(false,None).required().contains(&CLOSEST_VEHICLE));
        assert!(NEARBY_VEHICLE_REQUIRED.contains(&CLOSEST_VEHICLE));
    }
    #[test] fn ordinary_entry_only_unlocks_explicit_state_two(){
        for state in [0,1,2,3,4,7,10,u32::MAX]{
            assert_eq!(UnlockSignal::Entering.needs_unlock(state),state==2);
            assert_eq!(UnlockSignal::LockedAttempt.needs_unlock(state),state!=1);
        }
        // The extra entry signal is optional; the original locked-attempt
        // path must remain available when this handler is missing.
        assert!(!AUTO_UNLOCK_REQUIRED.contains(&GETTING_INTO_VEHICLE));
    }
    #[test] fn auto_unlock_is_bound_to_attempt_and_entry_guid(){
        let p=Player{ped:Guid([12,34]),index:0,character:0x2FE5AF54};
        let v=Guid([56,78]);
        assert_eq!(entry_vehicle_args(p),[12,34,0]);
        let attempt=UnlockAttempt::confirmed(v);
        assert!(attempt.handled(v));
        assert!(!attempt.handled(Guid([90,12])));
        assert!(!UnlockAttempt::default().handled(v));
        let missing=attempt.unresolved(p,UnlockIssue::MissingTarget,UnlockSignal::LockedAttempt);
        assert!(missing.handled(v));
        assert_eq!(missing.issue,Some(UnlockIssue::MissingTarget));
        assert_eq!(missing.unresolved(p,UnlockIssue::MissingTarget,UnlockSignal::LockedAttempt),missing);
        assert!(AUTO_UNLOCK_REQUIRED.contains(&TRY_LOCKED_VEHICLE));
        assert!(AUTO_UNLOCK_REQUIRED.contains(&ENTERING_VEHICLE));
        assert!(AUTO_UNLOCK_REQUIRED.contains(&LOCK_GET));
        assert!(AUTO_UNLOCK_REQUIRED.contains(&LOCK_SET));
        assert!(!AUTO_UNLOCK_REQUIRED.contains(&CLOSEST_VEHICLE));
        assert!(!AUTO_UNLOCK_REQUIRED.contains(&VEHICLE_RAY_START));
        assert!(!AUTO_UNLOCK_REQUIRED.contains(&ALARM_SET));
        let cfg=config::Settings{nearby_vehicle_lock:false,..config::Settings::default()};
        assert!(!Action::ToggleAssist(assist::Mode::VehicleUnlock).allowed(cfg));
    }
    #[test] fn ahead_unlock_needs_two_fresh_matching_observations(){
        let now=Instant::now();
        let a=Guid([1,2]);let b=Guid([3,4]);
        let (first,confirmed)=UnlockAttempt::default().ahead_seen(a,now);
        assert!(!confirmed);
        assert!(!first.ahead_seen(a,now+Duration::from_millis(499)).1);
        assert!(first.ahead_seen(a,now+AHEAD_PROBE_SPACING).1);
        assert!(!first.ahead_seen(b,now+AHEAD_PROBE_SPACING).1);
        assert!(!first.ahead_seen(a,now+AHEAD_OBSERVATION_TTL+Duration::from_millis(1)).1);
        assert!(!first.signal_seen().ahead_seen(a,now+AHEAD_PROBE_SPACING).1);
        let mut first=first;
        first.ahead_probe_at=Some(now);
        let missed=first.ahead_quiet(now+AHEAD_PROBE_SPACING);
        assert_eq!(missed.ahead_probe_at,Some(now));
        assert!(!missed.ahead_seen(a,now+AHEAD_PROBE_SPACING).1);
        assert_eq!(AHEAD_MAX_RADIUS,4);
        assert!(AHEAD_UNLOCK_EXTRA.contains(&SEAT_FREE));
        assert!(AHEAD_UNLOCK_EXTRA.contains(&AHEAD_CONTROL_ON));
    }
    #[test] fn delayed_unlock_confirmation_never_rearms_the_pending_request(){
        let now=Instant::now();
        let v=Guid([1,2]);
        let pending=UnlockAttempt::pending(v,now);
        assert!(pending.verification_pending());
        assert!(pending.handled(v));
        assert_eq!(pending.quiet(now+ENTRY_QUIET),pending);
        assert_eq!(pending.quiet(now+UNLOCK_VERIFY_WINDOW),pending);
        assert_eq!(pending.verify(Some(2),now),Ok(pending));
        assert_eq!(pending.verify(None,now+Duration::from_millis(2999)),Ok(pending));
        let confirmed=UnlockAttempt::confirmed(v);
        assert_eq!(pending.verify(Some(1),now+Duration::from_millis(1500)),Ok(confirmed));
        assert!(!confirmed.verification_pending());
        // Accept an actual state-1 readback on the first scheduled
        // observation after the deadline, but never issue another write.
        assert_eq!(pending.verify(Some(1),now+UNLOCK_VERIFY_WINDOW),Ok(confirmed));
        assert!(pending.verify(Some(2),now+UNLOCK_VERIFY_WINDOW).is_err());
        assert!(pending.verify(None,now+UNLOCK_VERIFY_WINDOW).is_err());
        assert!(!UnlockAttempt::default().verification_pending());
    }
    #[test] fn short_entry_signal_gaps_do_not_rearm_unlock_or_alarm(){
        let now=Instant::now();
        let v=Guid([1,2]);
        let unlock=UnlockAttempt::confirmed(v);
        let once=unlock.quiet(now);
        assert!(once.handled(v));
        assert!(once.quiet(now+Duration::from_millis(999)).handled(v));
        // A later positive observation is not a second quiet sample,
        // even after a long scheduling gap.
        assert_eq!(once.observed(),unlock);
        assert!(once.signal_seen().quiet(now+ENTRY_QUIET).handled(v));
        assert_eq!(once.quiet(now+ENTRY_QUIET),UnlockAttempt::default());
        let mut alarm=AlarmAttempt::default().for_vehicle(v);
        alarm.requests=ALARM_MAX_REQUESTS;
        let once=alarm.quiet(now);
        assert_eq!(once.requests,ALARM_MAX_REQUESTS);
        assert_eq!(once.for_vehicle(v),alarm);
        assert_eq!(once.quiet(now+Duration::from_millis(999)).requests,ALARM_MAX_REQUESTS);
        assert!(once.for_vehicle(v).should_disarm(true,now).is_err());
        assert_eq!(once.quiet(now+ENTRY_QUIET),AlarmAttempt::default());
        assert_eq!(once.for_vehicle(Guid([3,4])).requests,0);
    }
    #[test] fn alarm_requests_are_bounded_per_continuously_observed_vehicle(){
        let now=Instant::now();
        let a=Guid([1,2]);let b=Guid([3,4]);
        let mut attempt=AlarmAttempt::default().for_vehicle(a);
        assert_eq!(attempt.should_disarm(false,now),Ok(true));
        attempt=attempt.issued(now,true);
        assert!(attempt.verification_pending());
        assert_eq!(attempt.for_vehicle(a),attempt);
        assert_eq!(attempt.should_disarm(false,now),Ok(false));
        assert_eq!(attempt.should_disarm(true,now+Duration::from_millis(749)),Ok(false));
        assert_eq!(attempt.should_disarm(true,now+ALARM_SETTLE),Ok(true));
        attempt=attempt.issued(now+ALARM_SETTLE,true);
        assert_eq!(attempt.requests,ALARM_MAX_REQUESTS);
        assert_eq!(attempt.should_disarm(false,now+ALARM_SETTLE),Ok(false));
        assert_eq!(attempt.should_disarm(true,now+ALARM_SETTLE),Ok(false));
        assert!(attempt.should_disarm(true,now+ALARM_SETTLE+ALARM_SETTLE).is_err());
        assert!(!attempt.observed(false).verification_pending());
        assert_eq!(attempt.observed(false).requests,ALARM_MAX_REQUESTS);
        assert_eq!(attempt.for_vehicle(b),AlarmAttempt::default().for_vehicle(b));
        assert_eq!(AlarmAttempt::default().for_vehicle(a).requests,0);
    }
    #[test] fn engine_short_driver_gap_does_not_restart_the_same_vehicle(){
        let now=Instant::now();
        let v=Guid([1,2]);
        let observed=EngineAttempt::observed(Some(v));
        let gap=observed.without_driver(now);
        assert_eq!(gap.vehicle,Some(v));
        assert_eq!(gap.driver_seen(),observed);
        assert_eq!(gap.without_driver(now+ENTRY_QUIET),EngineAttempt::default());
        let pending=EngineAttempt::pending(v,now);
        let gap=pending.without_driver(now);
        assert!(gap.verification_pending());
        assert_eq!(gap.without_driver(now+ENTRY_QUIET).vehicle,Some(v));
        assert_eq!(gap.driver_seen(),pending);
        assert_eq!(gap.without_driver(now+ENGINE_VERIFY_WINDOW),EngineAttempt::default());
        let late=pending.without_driver(now+ENGINE_VERIFY_WINDOW);
        assert!(late.verification_pending());
        assert_eq!(late.driver_seen(),pending);
    }
    #[test] fn delayed_engine_confirmation_does_not_schedule_a_second_start(){
        let now=std::time::Instant::now();
        let v=Guid([1,2]);
        let observed=EngineAttempt::observed(Some(v));
        let pending=EngineAttempt::pending(v,now);
        assert_eq!(pending.verify(false,now),Ok(pending));
        assert_eq!(pending.verify(true,now),Ok(observed));
        assert!(pending.verify(false,now+ENGINE_VERIFY_WINDOW).is_err());
        assert_eq!(observed.verify(false,now+ENGINE_VERIFY_WINDOW),Ok(observed));
        assert_eq!(new_driver_vehicle(pending.vehicle,Some(v)),None);
        assert_eq!(EngineAttempt::default().vehicle,None);
    }
    #[test] fn independent_entry_assists_use_confirmed_targets_and_driver_transitions(){
        let a=Guid([1,2]);let b=Guid([3,4]);
        assert_eq!(new_driver_vehicle(None,None),None);
        assert_eq!(new_driver_vehicle(None,Some(a)),Some(a));
        assert_eq!(new_driver_vehicle(Some(a),Some(a)),None);
        assert_eq!(new_driver_vehicle(Some(a),None),None);
        assert_eq!(new_driver_vehicle(Some(a),Some(b)),Some(b));
        assert_eq!(engine_start_args(a),[1,2,1,1,0]);
        for mode in [assist::Mode::VehicleAlarm,assist::Mode::VehicleStart]{
            assert!(Action::ToggleAssist(mode).allowed(config::Settings::experiments_off()));
            assert!(!mode.required().contains(&CLOSEST_VEHICLE));
            assert!(!mode.required().contains(&VEHICLE_RAY_START));
            assert!(!mode.required().contains(&LOCK_SET));
        }
        assert!(AUTO_ALARM_REQUIRED.contains(&ALARM_SET)&&AUTO_ALARM_REQUIRED.contains(&ALARM_GET));
        assert!(AUTO_ALARM_REQUIRED.contains(&ENTERING_VEHICLE)&&AUTO_ALARM_REQUIRED.contains(&GETTING_INTO_VEHICLE));
        assert!(AUTO_START_REQUIRED.contains(&ENGINE_RUNNING)&&AUTO_START_REQUIRED.contains(&VEHICLE_ENGINE));
        assert!(AUTO_START_REQUIRED.contains(&SEAT_PED));
        assert!(!AUTO_START_REQUIRED.contains(&ALARM_SET));
    }
    #[test] fn access_requirement_assists_use_independent_natives(){
        for mode in [assist::Mode::VehicleKeys,assist::Mode::VehicleHotwire]{
            assert!(Action::ToggleAssist(mode).allowed(config::Settings::experiments_off()));
            assert!(mode.required().contains(&SEAT_PED));
            assert!(mode.required().contains(&ENTERING_VEHICLE));
            assert!(!mode.required().contains(&CLOSEST_VEHICLE));
            assert!(!mode.required().contains(&VEHICLE_RAY_START));
            assert!(!mode.required().contains(&LOCK_SET));
            assert!(!mode.required().contains(&ALARM_SET));
            assert!(!mode.required().contains(&VEHICLE_ENGINE));
        }
        assert!(AUTO_KEYS_REQUIRED.contains(&VEHICLE_KEY_LOCKED));
        assert!(AUTO_KEYS_REQUIRED.contains(&VEHICLE_NEEDS_KEYS));
        assert!(!AUTO_KEYS_REQUIRED.contains(&VEHICLE_NEEDS_HOTWIRE));
        assert!(AUTO_HOTWIRE_REQUIRED.contains(&VEHICLE_NEEDS_HOTWIRE));
        assert!(!AUTO_HOTWIRE_REQUIRED.contains(&VEHICLE_NEEDS_KEYS));
        assert!(!AUTO_HOTWIRE_REQUIRED.contains(&VEHICLE_KEY_LOCKED));
        assert!(!AUTO_START_REQUIRED.contains(&VEHICLE_NEEDS_KEYS));
        assert!(!AUTO_UNLOCK_REQUIRED.contains(&VEHICLE_NEEDS_HOTWIRE));
        assert_eq!(vehicle_false_args(Guid([12,34])),[12,34,0]);
    }
    #[test] fn manual_access_tools_use_separate_known_native_bindings(){
        let keys=Action::BypassVehicleAccess(false,None);
        let hotwire=Action::BypassVehicleAccess(true,None);
        assert_eq!(keys.required(),MANUAL_KEYS_REQUIRED);
        assert_eq!(hotwire.required(),MANUAL_HOTWIRE_REQUIRED);
        assert!(keys.required().contains(&VEHICLE_KEY_LOCKED));
        assert!(keys.required().contains(&VEHICLE_NEEDS_KEYS));
        assert!(!keys.required().contains(&VEHICLE_NEEDS_HOTWIRE));
        assert!(hotwire.required().contains(&VEHICLE_NEEDS_HOTWIRE));
        assert!(!hotwire.required().contains(&VEHICLE_KEY_LOCKED));
        assert!(!hotwire.required().contains(&VEHICLE_NEEDS_KEYS));
        for action in [keys,hotwire]{
            assert!(action.required().contains(&SEAT_PED));
            assert!(action.required().contains(&crate::native::EXISTS));
            assert!(!action.required().contains(&VEHICLE_RAY_START));
            assert!(!action.required().contains(&CLOSEST_VEHICLE));
        }
    }
    #[test] fn alarm_disarm_is_one_shot_with_pinned_guid_and_readback(){
        assert_eq!(vehicle_false_args(Guid([12,34])),[12,34,0]);
        let action=Action::SuppressVehicleAlarm(None);
        assert!(action.allowed(config::Settings::experiments_off()));
        assert_eq!(action.required(),ALARM_REQUIRED);
        assert!(action.required().contains(&ALARM_GET));
        assert!(action.required().contains(&ALARM_SET));
        assert!(!action.required().contains(&VEHICLE_RAY_START));
        assert!(!action.required().contains(&CLOSEST_VEHICLE));
        assert!(!Action::VehicleLock(false,None).required().contains(&ALARM_SET));
    }
    #[test] fn vehicle_ray_is_bounded_and_uses_documented_cell_layout(){
        let origin=teleport::Vec3::new(10.0,20.0,3.0);
        let forward=teleport::Vec3::new(0.0,1.0,0.0);
        let (start,end)=vehicle_ray_segment(origin,forward,6).unwrap();
        assert_eq!((start.x,start.y,start.z),(10.0,20.0,3.3));
        assert_eq!((end.x,end.y,end.z),(10.0,26.0,3.3));
        assert!(vehicle_ray_segment(origin,forward,13).is_err());
        assert!(vehicle_ray_segment(origin,teleport::Vec3::new(0.0,0.0,1.0),6).is_err());
        assert!(vehicle_ray_segment(origin,teleport::Vec3::new(2.0,0.0,0.0),6).is_err());
        let [a,b]=start.slots();let [c,d]=end.slots();
        assert_eq!(vehicle_ray_args(start,end,Guid([12,34])),[a,b,c,d,3,12,34,7]);
        assert_eq!(std::mem::align_of::<VehicleRayOutput>(),16);
        assert_eq!(std::mem::offset_of!(VehicleRayOutput,end),16);
        assert_eq!(std::mem::offset_of!(VehicleRayOutput,normal),32);
        assert_eq!(std::mem::offset_of!(VehicleRayOutput,entity),48);
        assert_eq!(std::mem::size_of::<VehicleRayOutput>(),64);
        assert!(VEHICLE_RAY_REQUIRED.contains(&VEHICLE_RAY_START));
        assert!(VEHICLE_RAY_REQUIRED.contains(&VEHICLE_RAY_RESULT));
        assert!(!Action::VehicleLock(false,None).required().contains(&VEHICLE_RAY_START));
    }
    #[test] fn explicit_vehicle_pick_never_silently_substitutes_a_car(){
        let now=std::time::Instant::now();
        let p=Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54};
        let pick=ManualVehicleSelection{player:p,at:now,result:Ok(Guid([3,4]))};
        assert_eq!(pick.checked(p,now),Ok(Guid([3,4])));
        assert!(pick.checked(p,now+MANUAL_VEHICLE_TTL).is_err());
        assert!(pick.checked(Player{ped:Guid([5,6]),..p},now).is_err());
        let failed=ManualVehicleSelection{result:Err("no hit"),..pick};
        assert_eq!(failed.checked(p,now),Err("no hit"));
        let mut view=ProtectionView::default();
        view.interest(Some(ProtectionScope::Vehicle),now);
        view.manual=Some(pick);
        view.interest(Some(ProtectionScope::Vehicle),now);
        assert!(view.manual.is_some());
        view.interest(Some(ProtectionScope::VehicleSeats),now);
        assert_eq!(view.manual.unwrap().checked(p,now),Ok(Guid([3,4])));
        view.interest(Some(ProtectionScope::Vehicle),now);
        assert!(view.manual.is_some());
        view.interest(Some(ProtectionScope::VehicleSeats),now+PROTECTION_LEASE);
        assert!(view.manual.is_none());
        view.manual=Some(failed);
        view.interest(None,now+PROTECTION_LEASE);
        assert!(view.manual.is_none());
        let entry_only=config::Settings{nearby_vehicle_lock:false,..config::Settings::default()};
        assert!(Action::SelectVehicleAhead.allowed(entry_only));
        assert!(Action::ClearVehicleSelection.allowed(entry_only));
        let off=config::Settings{nearby_vehicle_entry:false,..entry_only};
        assert!(!Action::SelectVehicleAhead.allowed(off));
        assert!(!Action::ClearVehicleSelection.allowed(off));
    }
    #[test] fn all_buffs_require_all_three_distinct_candidates(){
        let cfg=config::Settings{buffs:true,..config::Settings::experiments_off()};
        assert!(Action::TestAllBuffs(true).allowed(cfg));
        assert!(Action::TestAllBuffs(false).allowed(cfg));
        assert!(!Action::InspectFocus.allowed(cfg));
        assert_eq!(Action::TestAllBuffs(true).required(),BUFF_REQUIRED);
        assert_eq!(Action::TestAllBuffs(false).required(),BUFF_REQUIRED);
        assert!(BUFFS.iter().enumerate().all(|(i,h)|!BUFFS[..i].contains(h)));
    }
    #[test] fn vehicle_status_units_and_unknown_lock_states(){
        assert_eq!(speed_kmh(0.0),Some(0.0));
        assert!((speed_kmh(10.0).unwrap()-36.0).abs()<0.001);
        assert!(speed_kmh(f32::NAN).is_none());
        assert!(speed_kmh(-1.0).is_none());
        assert_eq!(lock_label(2),"Locked (2)");
        assert_eq!(lock_label(7),"Native state: 7");
        for action in [Action::InspectVehicleStatus,Action::RepairVehicle,Action::ServiceVehicle,
            Action::ToggleVehicleDamageProtection,Action::InspectSeats,Action::CleanVehicle]{
            assert!(action.required().contains(&IN_VEHICLE));
            assert!(action.required().contains(&HEALTH_GET));
            assert!(!action.experimental());
        }
        assert!(Action::TogglePlayerDamageProtection.required().contains(&CAN_DAMAGE_SET));
    }
    #[test] fn seat_ordinals_use_signed_native_indices_and_checked_counts(){
        assert_eq!(seat_count(4,3),Some(4));
        assert_eq!(seat_count(1,0),Some(1));
        assert_eq!(seat_count(4,4),None);
        assert_eq!(seat_count(65,64),None);
        assert_eq!(seat_count(0,u32::MAX),None);
        assert_eq!(seat_arg(0,4),Some(u64::MAX));
        assert_eq!(seat_arg(1,4),Some(0));
        assert_eq!(seat_arg(3,4),Some(2));
        assert_eq!(seat_arg(4,4),None);
        assert_eq!(seat_arg(0,0),None);
        assert_eq!(seat_label(0),"Driver");
        assert!(!Action::InspectSeats.experimental());
        let binding=SeatBinding{vehicle:Guid([1,2]),model:3,count:4,current:Some(0)};
        assert!(!Action::MoveSeat(binding,1).experimental());
        let entry=Action::EnterSeat(SeatBinding{current:None,..binding},1);
        assert!(!entry.experimental());
        assert!(entry.allowed(config::Settings::default()));
        assert!(!entry.allowed(config::Settings{nearby_vehicle_entry:false,..config::Settings::default()}));
        assert!(Action::MoveSeat(binding,1).allowed(config::Settings{nearby_vehicle_entry:false,..config::Settings::default()}));
    }
    #[test] fn seat_samples_keep_entry_and_current_move_distinct(){
        let mut sample=SeatSample{player:Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54},
            vehicle:Guid([3,4]),model:crate::vehicle_catalog::get(0).unwrap().model,count:4,current:None,
            states:[SeatState::Free;SEAT_LIMIT],at:std::time::Instant::now(),manual:false};
        assert!(sample.nearby());
        assert!(sample.target_label().starts_with("Nearby:"));
        assert!(SeatSample{manual:true,..sample}.target_label().starts_with("Selected:"));
        let entry=sample.action(0);
        assert_eq!(entry,Action::EnterSeat(sample.binding(),0));
        assert!(sample.accepts(entry));
        let other_vehicle=SeatSample{vehicle:Guid([5,6]),..sample};
        assert!(!other_vehicle.accepts(entry));
        let other_model=SeatSample{model:sample.model.wrapping_add(1),..sample};
        assert!(!other_model.accepts(entry));
        sample.states[0]=SeatState::Occupied;
        assert!(!sample.accepts(entry));
        sample.current=Some(0);
        sample.states[0]=SeatState::Player;
        assert!(!sample.nearby());
        assert!(!sample.accepts(entry));
        let move_action=sample.action(1);
        assert_eq!(move_action,Action::MoveSeat(sample.binding(),1));
        assert!(sample.accepts(move_action));
        assert!(!SeatSample{current:Some(2),..sample}.accepts(move_action));
        assert!(!SeatSample{count:3,..sample}.accepts(move_action));
        assert_eq!(sample.state(4),SeatState::Unavailable);
    }
    #[test] fn protection_snapshot_is_scoped_and_expires(){
        let now=std::time::Instant::now();
        let player=Player{ped:Guid([1,2]),index:0,character:0x2FE5AF54};
        let other=Player{ped:Guid([3,4]),index:0,character:0x257E5BAC};
        let mut view=ProtectionView::default();
        view.interest(Some(ProtectionScope::Vehicle),now);
        view.sample=Some(ProtectionSample{player,scope:ProtectionScope::Vehicle,at:now,
            damage_protected:Some(true),tyres_protected:None,lock:Some(2),
            target:Some(VehicleTarget{vehicle:Guid([5,6]),nearby:false}),target_error:None,model:None,distance:None,manual:false});
        assert_eq!(view.sampled(Some(player),ProtectionScope::Vehicle,now).unwrap().damage_protected,Some(true));
        assert!(view.sampled(Some(other),ProtectionScope::Vehicle,now).is_none());
        assert!(view.sampled(Some(player),ProtectionScope::Player,now).is_none());
        assert!(view.sampled(Some(player),ProtectionScope::Vehicle,now+PROTECTION_LEASE).is_none());
        view.interest(Some(ProtectionScope::Player),now);
        assert!(view.sample.is_none());
        view.interest(None,now);
        assert!(view.current_scope(now).is_none());
        assert_eq!(protection_label(Some(true)),"ON");
        assert_eq!(protection_label(Some(false)),"OFF");
        assert_eq!(protection_label(None),"?");
        assert_eq!(sampled_lock_label(Some(7)),"state 7");
    }
    #[test] fn resource_refills_use_validated_live_values(){
        assert!(valid_health_sample([200,100]));
        assert!(valid_health_sample([1,100]));
        assert!(!valid_health_sample([0,100]));
        assert!(!valid_health_sample([100,0]));
        assert!(!valid_health_sample([u32::MAX,100]));
        assert!(valid_stamina_sample(0.0,100.0));
        assert!(!valid_stamina_sample(f32::NAN,100.0));
        assert!(!valid_stamina_sample(100.0,0.0));
        assert!(!valid_stamina_sample(-1.0,100.0));
        assert!(Action::Health.required().contains(&ENTITY_HEALTH_MAX));
        assert!(Action::RefillAllVitals.required().contains(&ENTITY_HEALTH_MAX));
        assert!(Action::Stamina.required().contains(&HEALTH_GET));
    }
    #[test] fn health_editor_bounds(){
        assert!(!valid_health_target(99));
        assert!(valid_health_target(100));
        assert!(valid_health_target(1000));
        assert!(!valid_health_target(1001));
        assert_eq!(adjust_health_target(200,1),225);
        assert_eq!(adjust_health_target(200,-1),175);
        assert_eq!(adjust_health_target(100,-1),100);
        assert_eq!(adjust_health_target(1000,1),1000);
        assert_eq!(adjust_health_target(u32::MAX,1),1000);
        for action in [Action::InspectHealth,Action::SetMaxHealth(200,100),Action::CleanPlayer,Action::StopEngine,Action::CloseVehicleDoors]{
            assert!(!action.experimental());
        }
    }
    #[test] fn clock_bounds(){
        assert!(valid_clock(0,0));assert!(valid_clock(23,59));
        assert!(!valid_clock(24,0));assert!(!valid_clock(12,60));
    }
    #[test] fn weather_choices_distinguish_request_and_resolved_hash(){
        for (weather,request,resolved) in [
            (Weather::Sunny,0x614A1F91,0x57F53C65),
            (Weather::Overcast,0xBB898D2D,0x5EBC0DF0),
            (Weather::Fog,0xD61BDE01,0x9033FF87),
        ]{
            assert_eq!(weather.keys(),(request,resolved));
            assert!(weather.matches([resolved,1]));
            assert!(weather.matches([1,resolved]));
            assert!(!weather.matches([request,1]));
            assert!(!Action::SetWeather(weather).experimental());
        }
        assert!(!Action::ClearWeather.experimental());
        assert_eq!(Action::ClearWeather.required().len(),4);
    }
    #[test] fn weather_labels_only_name_confirmed_resolved_hashes(){
        assert_eq!(weather_name(0x57F53C65),"Sunny");
        assert_eq!(weather_name(0x5EBC0DF0),"Overcast");
        assert_eq!(weather_name(0x9033FF87),"Fog");
        assert_eq!(weather_name(0x614A1F91),"0x614A1F91");
        assert_eq!(weather_name(0x7C1C4A13),"0x7C1C4A13");
        for (weather,key) in [(ExtraWeather::Thunderstorm,0x7C1C4A13),(ExtraWeather::Hurricane,0x320D0951)]{
            assert_eq!(weather.key(),key);
            let action=Action::TestWeather(weather);
            assert!(action.experimental());
            assert!(!action.allowed(config::Settings::default()));
            assert!(action.allowed(config::Settings{weather_extra:true,..config::Settings::experiments_off()}));
            assert_eq!(action.required(),Action::SetWeather(Weather::Sunny).required());
        }
        assert!(valid_weather_metric(0.0));
        assert!(valid_weather_metric(1.0));
        assert!(!valid_weather_metric(-1.0));
        assert!(!valid_weather_metric(f32::NAN));
        assert!(!valid_weather_metric(f32::INFINITY));
        assert!(!Action::InspectWeather.required().contains(&WEATHER_RAIN));
        assert!(!Action::SetWeather(Weather::Sunny).required().contains(&WEATHER_WIND));
    }
    #[test] fn scarlett_vehicle_health_is_normalized(){
        assert!(normalized_vehicle_health(0.0));
        assert!(normalized_vehicle_health(1.0));
        assert!(!normalized_vehicle_health(1000.0));
        assert!(!normalized_vehicle_health(-1.0));
        assert!(!normalized_vehicle_health(f32::NAN));
    }
}
