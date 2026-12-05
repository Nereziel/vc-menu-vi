//! Compact, categorized, in-process Win32 UI. Insert is the default toggle key.
use crate::{acquisition,assist,cash,config,equipment,experiments,input,native,spawn,stats,teleport,trainer::{self,Action,Weather,ExtraWeather},vehicle_catalog};
use std::{cell::{Cell,OnceCell},sync::{Mutex,OnceLock}};
use std::time::{Duration,Instant};
use windows_sys::Win32::{
    Foundation::{HWND,LPARAM,LRESULT,RECT,WPARAM},
    Graphics::Gdi::{BeginPaint,EndPaint,CreateSolidBrush,DeleteObject,FillRect,GetStockObject,
        SelectObject,SetBkMode,SetTextColor,CreateFontW,DrawTextW,DEFAULT_GUI_FONT,PAINTSTRUCT,TRANSPARENT,
        HDC,HFONT,InvalidateRect,CreateCompatibleDC,CreateCompatibleBitmap,DeleteDC,BitBlt,SRCCOPY,
        DT_SINGLELINE,DT_VCENTER,DT_RIGHT,DT_CENTER,DT_NOPREFIX,DT_END_ELLIPSIS,DT_WORDBREAK},
    System::Threading::GetCurrentProcessId,
    UI::{Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::*},
};

const WIDTH:i32=448;
const ROW:i32=32;
const FIRST:i32=132;
const FOOTER:i32=100;
const MAX_ROWS:usize=9;
const INSET:i32=10;
#[cfg(test)]
const MAX_HEIGHT:i32=FIRST+ROW*MAX_ROWS as i32+FOOTER;

// Use one logical coordinate system for text, rectangles, window sizing and
// hit testing. Scale each boundary, not the row height repeatedly, so fractional
// percentages cannot accumulate a one-pixel error across the rows.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Scale(u16);
impl Scale{
    fn px(self,n:i32)->i32{n*i32::from(self.0)/100}
    fn bounds(self,r:RECT)->RECT{
        rect(self.px(r.left),self.px(r.top),self.px(r.right),self.px(r.bottom))
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Layout{rows:usize,scale:Scale}
impl Layout{
    fn new(rows:usize,scale:Scale)->Self{Self{rows,scale}}
    fn configured(rows:usize)->Self{Self::new(rows,Scale(config::get().scale_percent))}
    fn bottom(self)->i32{FIRST+ROW*self.rows as i32}
    fn logical_height(self)->i32{self.bottom()+FOOTER}
    fn width(self)->i32{self.scale.px(WIDTH)}
    fn height(self)->i32{self.scale.px(self.logical_height())}
    fn row(self,i:usize)->RECT{rect(INSET,FIRST+i as i32*ROW,WIDTH-INSET,FIRST+(i+1) as i32*ROW)}
    fn hit(self,x:i32,y:i32)->Option<usize>{
        (0..self.rows).find(|&i|{
            let r=self.scale.bounds(self.row(i));
            (r.left..r.right).contains(&x)&&(r.top..r.bottom).contains(&y)
        })
    }
    fn position(self,host:RECT,anchor:config::Anchor)->(i32,i32,i32){
        // Fit inside the host whenever it has enough space.
        let x=match anchor{
            config::Anchor::Left=>(host.left+24).min((host.right-self.width()-8).max(host.left)),
            config::Anchor::Right=>(host.right-self.width()-24).max(host.left),
        };
        let y=(host.top+48).min((host.bottom-self.height()-8).max(host.top));
        (x,y,self.height())
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Painted{page:Page,player:Option<native::Player>,layout:Layout}
thread_local!{
    static PAINTED:Cell<Option<Painted>>=const{Cell::new(None)};
    static FONTS:OnceCell<Fonts>=const{OnceCell::new()};
}
// Accessed only by the UI thread, including its window procedure. A queued
// mouse click must still belong to the exact visible foreground host.
thread_local!{static MOUSE_HOST:Cell<usize>=const{Cell::new(0)};}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Page { Home,Player,Law,HealthEditor,BodyArmor,ArmorParts,ArmorComparison,ArmorInventory,InventoryItems,Consumables,Assists,AssistProfile,AssistSession,VehicleAssistSession,AssistIntervals,VehicleIntervals,Statistics,CapacityTools,Fitness,FitnessProgress,Cash,Vehicle,VehicleMaintenance,VehicleTracker,VehicleAssists,VehicleAssistProfile,VehicleProtection,VehicleSeats,VehicleStatus,Teleport,Locations,Coordinates,WaypointManager,Equipment,AmmoPools,World,Weather,WeatherTest,Experiments,FocusTest,WeaponCatalog,VehicleSpawn,ClipTest }
impl Page {
    fn protection_scope(self)->Option<trainer::ProtectionScope>{
        match self{
            Self::Player=>Some(trainer::ProtectionScope::Player),
            Self::VehicleProtection|Self::VehicleMaintenance=>Some(trainer::ProtectionScope::Vehicle),
            Self::VehicleSeats=>Some(trainer::ProtectionScope::VehicleSeats),
            _=>None,
        }
    }
    fn read_scope(self)->Option<stats::ReadScope>{
        match self{
            Self::Statistics|Self::CapacityTools=>Some(stats::ReadScope::Capacity),
            Self::HealthEditor=>Some(stats::ReadScope::Health),
            Self::VehicleStatus=>Some(stats::ReadScope::VehicleStatus),
            Self::VehicleTracker=>Some(stats::ReadScope::Tracker),
            Self::VehicleSeats=>Some(stats::ReadScope::Seats),
            Self::World=>Some(stats::ReadScope::Clock),
            Self::Weather|Self::WeatherTest=>Some(stats::ReadScope::Weather),
            Self::Cash=>Some(stats::ReadScope::Cash),
            Self::Coordinates=>Some(stats::ReadScope::Position),
            Self::WaypointManager=>Some(stats::ReadScope::Waypoint),
            _=>None,
        }
    }
    fn parent(self)->Option<Self>{
        Some(match self {
            Self::Home=>return None,
            Self::Player|Self::Statistics|Self::Vehicle|Self::Teleport|Self::Equipment|Self::World|Self::Experiments=>Self::Home,
            Self::Assists|Self::Law|Self::HealthEditor|Self::BodyArmor=>Self::Player,
            Self::ArmorParts|Self::ArmorComparison|Self::ArmorInventory|Self::InventoryItems=>Self::BodyArmor,
            Self::Consumables=>Self::InventoryItems,
            Self::AssistProfile|Self::AssistIntervals=>Self::Assists,
            Self::AssistSession=>Self::AssistProfile,
            Self::VehicleAssistSession=>Self::VehicleAssistProfile,
            Self::VehicleIntervals=>Self::AssistIntervals,
            Self::VehicleAssistProfile=>Self::VehicleAssists,
            Self::Cash|Self::CapacityTools|Self::Fitness=>Self::Statistics,
            Self::FitnessProgress=>Self::Fitness,
            Self::VehicleMaintenance|Self::VehicleAssists|Self::VehicleProtection|Self::VehicleSpawn|Self::VehicleStatus=>Self::Vehicle,
            Self::VehicleSeats=>Self::VehicleProtection,
            Self::VehicleTracker=>Self::VehicleMaintenance,
            Self::Locations|Self::Coordinates|Self::WaypointManager=>Self::Teleport,
            Self::FocusTest=>Self::Experiments,
            Self::WeaponCatalog|Self::ClipTest=>Self::Equipment,
            Self::AmmoPools=>Self::Equipment,
            Self::Weather=>Self::World,
            Self::WeatherTest=>Self::Weather,
        })
    }
    fn name(self)->&'static str {
        match self {Self::Home=>"Main menu",Self::Player=>"Player",Self::Law=>"Law / wanted",Self::VehicleTracker=>"Vehicle tracker (test)",Self::Statistics=>"Statistics",Self::CapacityTools=>"Capacity shortcuts",
            Self::HealthEditor=>"Health / appearance",Self::BodyArmor=>"Armor / vitals",Self::ArmorParts=>"Armor / vital parts",Self::ArmorComparison=>"Armor comparison",Self::ArmorInventory=>"Armor inventory (test)",Self::InventoryItems=>"Inventory & tools (test)",Self::Consumables=>"Consumables",Self::Assists=>"Automatic assists",Self::AssistProfile=>"Assist preferences",Self::AssistSession|Self::VehicleAssistSession=>"Session controls",Self::AssistIntervals=>"Loop intervals",Self::VehicleIntervals=>"Vehicle loop intervals",Self::Experiments=>"Experiments / Diagnostics",Self::FocusTest=>"Special ability diagnostics",Self::WeaponCatalog=>"Weapon catalog",Self::VehicleSpawn=>"Spawn vehicle",Self::ClipTest=>"No reload test",
            Self::Fitness=>if config::get().fitness_sync{"Gym levels + caps (test)"}else{"Fitness levels (saved)"},Self::FitnessProgress=>"Fitness progress research",Self::Cash=>"Cash Transaction",Self::Vehicle=>"Vehicle",Self::VehicleMaintenance=>"Maintenance / protection",Self::VehicleAssists=>"Automatic assists",Self::VehicleAssistProfile=>"Vehicle assist preferences",Self::VehicleProtection=>"Vehicle access",Self::VehicleSeats=>"Vehicle seats",Self::VehicleStatus=>"Vehicle status",Self::Teleport=>"Teleport & waypoints",Self::WaypointManager=>"Waypoint manager",Self::Locations=>"Saved locations",Self::Coordinates=>"Coordinates (ground)",Self::Equipment=>"Equipment / Weapons",Self::AmmoPools=>"Ammo types",Self::World=>"World",Self::Weather=>"Weather",Self::WeatherTest=>"Extra weather (test)"}
    }
}
#[derive(Clone,Copy)]
enum Item { Page(Page),Action(Action),Rank(u8),ApplyRanks,RankStep,Level(u8),MaxFitness,FitnessWarning,CashBalance,CashState,CashStep,CashAmount,GrantCashDraft,ClockInfo,ClockHour,ClockMinute,ApplyClock,WeatherInfo,WeatherMetrics,WeatherRaw,HealthInfo,HealthTarget,ApplyHealth,SeatCurrent,SeatChoice,SeatInfo,ApplySeat,VehicleModelInfo,VehicleHealthInfo(u8),VehicleSpeedInfo,VehicleLockInfo,VehicleDamageInfo,TrackerInfo,
    Slot,SlotInfo,StorageInfo,SaveSlot,LoadSlot,ClearSlot,CoordStep,CoordAxis(u8),PositionInfo,GoCoordinates,WaypointInfo,WaypointDistance,GoWaypoint,ClearWaypoint,
    FocusInfo(u8),FocusContext(bool),FirearmCategory,FirearmChoice,FirearmInfo,AmmoPoolChoice,AmmoPoolInfo,ReserveTarget,ApplyReserve,MaxSelectedPool,AcquireWeapon,EquipWeapon,InventoryState,BulkAmmoStatus,CancelBulkAmmo,SpawnState,VehicleCategory,VehicleChoice,SpawnDistance,SpawnVehicle,
    AssistPreference(assist::Mode),AssistInterval(assist::Mode),ArmorStatus,ArmorCount,VitalProfile,VitalPart(u8),ArmorDelta(u8),AssistSessionInfo,AssistTimingInfo,ApplyAssistProfile,ResumeOnSwitch,SaveToggles,AutoSync,ExportLog,Back }
const HOME:&[Item]=&[Item::Page(Page::Player),Item::Page(Page::Statistics),Item::Page(Page::Vehicle),
    Item::Page(Page::Teleport),Item::Page(Page::Equipment),Item::Page(Page::World),Item::Page(Page::Experiments)];
const PLAYER:&[Item]=&[Item::Action(Action::RefillAllVitals),
    Item::Action(Action::TestAllBuffs(true)),Item::Action(Action::TestAllBuffs(false)),
    Item::Action(Action::TogglePlayerDamageProtection),Item::Page(Page::Law),
    Item::Page(Page::BodyArmor),Item::Page(Page::HealthEditor),Item::Page(Page::Assists),Item::Back];
const LAW_ROWS:&[Item]=&[Item::Action(Action::ClearWanted),Item::Action(Action::WipeCriminalId),Item::Back];
const BODY_ARMOR:&[Item]=&[
    Item::Action(Action::Vitals),Item::Page(Page::ArmorParts),Item::Page(Page::ArmorComparison),Item::Page(Page::ArmorInventory),Item::Page(Page::InventoryItems),
    Item::Action(Action::StopAssists),Item::ExportLog,Item::Back];
const INVENTORY_ITEMS:&[Item]=&[Item::Page(Page::Consumables),Item::Action(Action::GrantCatalogItem(8)),Item::ExportLog,Item::Back];
const CONSUMABLES:&[Item]=&[
    Item::Action(Action::GrantCatalogItem(0)),Item::Action(Action::GrantCatalogItem(1)),
    Item::Action(Action::GrantCatalogItem(2)),Item::Action(Action::GrantCatalogItem(3)),
    Item::Action(Action::GrantCatalogItem(4)),Item::Action(Action::GrantCatalogItem(5)),
    Item::Action(Action::GrantCatalogItem(6)),Item::Action(Action::GrantCatalogItem(7)),Item::Back];
const ARMOR_INVENTORY:&[Item]=&[
    Item::Action(Action::GrantBodyArmor),Item::Action(Action::ToggleAssist(assist::Mode::ArmorStock)),
    Item::ArmorCount,Item::Action(Action::InspectBodyArmor),Item::ArmorStatus,Item::Back];
const ARMOR_COMPARISON:&[Item]=&[
    Item::Action(Action::CaptureArmorBaseline),Item::Action(Action::CompareArmorBaseline),
    Item::ArmorDelta(0),Item::ArmorDelta(1),Item::ArmorDelta(2),
    Item::ArmorDelta(3),Item::ArmorDelta(4),Item::ArmorDelta(5),Item::Back];
const ARMOR_PARTS:&[Item]=&[
    Item::Action(Action::InspectVitalParts),Item::VitalProfile,
    Item::VitalPart(0),Item::VitalPart(1),Item::VitalPart(2),Item::VitalPart(3),
    Item::VitalPart(4),Item::VitalPart(5),Item::Back];
const HEALTH_EDITOR:&[Item]=&[Item::Action(Action::Health),Item::Action(Action::Stamina),
    Item::Action(Action::InspectHealth),Item::HealthInfo,Item::HealthTarget,
    Item::ApplyHealth,Item::Action(Action::CleanPlayer),Item::Back];
const ASSISTS:&[Item]=&[Item::Action(Action::EnableSurvivalAssists),Item::Action(Action::ToggleAssist(assist::Mode::Health)),
    Item::Action(Action::ToggleAssist(assist::Mode::Stamina)),Item::Action(Action::ToggleAssist(assist::Mode::Wanted)),
    Item::Action(Action::ToggleAssist(assist::Mode::Vitals)),Item::Action(Action::StopAssists),
    Item::Page(Page::AssistProfile),Item::Page(Page::AssistIntervals),Item::Back];
const ASSIST_INTERVALS:&[Item]=&[
    Item::AssistInterval(assist::Mode::Health),Item::AssistInterval(assist::Mode::Stamina),
    Item::AssistInterval(assist::Mode::Vitals),Item::AssistInterval(assist::Mode::Ammo),
    Item::AssistInterval(assist::Mode::Wanted),Item::AssistInterval(assist::Mode::ArmorStock),
    Item::Page(Page::VehicleIntervals),Item::SaveToggles,Item::Back];
const VEHICLE_INTERVALS:&[Item]=&[
    Item::AssistInterval(assist::Mode::VehicleUnlock),Item::AssistInterval(assist::Mode::VehicleAlarm),
    Item::AssistInterval(assist::Mode::VehicleKeys),Item::AssistInterval(assist::Mode::VehicleHotwire),
    Item::AssistInterval(assist::Mode::VehicleStart),Item::AssistInterval(assist::Mode::VehicleRepair),
    Item::SaveToggles,Item::AutoSync,Item::Back];
const ASSIST_PROFILE:&[Item]=&[
    Item::AssistPreference(assist::Mode::Health),Item::AssistPreference(assist::Mode::Stamina),
    Item::AssistPreference(assist::Mode::Wanted),Item::AssistPreference(assist::Mode::Ammo),
    Item::AssistPreference(assist::Mode::Vitals),Item::Page(Page::AssistSession),
    Item::SaveToggles,Item::AutoSync,Item::Back];
const ASSIST_SESSION:&[Item]=&[
    Item::AssistSessionInfo,Item::ApplyAssistProfile,Item::Action(Action::PauseAssists),
    Item::ResumeOnSwitch,Item::AssistTimingInfo,Item::Action(Action::SaveCurrentAssistPreset),Item::SaveToggles,Item::ExportLog,Item::Back];
const STATS:&[Item]=&[Item::Rank(0),Item::Rank(1),Item::Rank(2),Item::Rank(3),
    Item::ApplyRanks,Item::Page(Page::CapacityTools),Item::Page(Page::Fitness),Item::Page(Page::Cash),Item::Back];
const CAPACITY_TOOLS:&[Item]=&[Item::RankStep,Item::Action(Action::BoostCapacities(false)),Item::Action(Action::BoostCapacities(true)),
    Item::Action(Action::InspectStats),Item::Back];
const EXPERIMENTS:&[Item]=&[Item::Page(Page::FocusTest),Item::ExportLog,Item::Back];
const CLIP_TEST:&[Item]=&[Item::Action(Action::TestInfiniteClip(true)),Item::Action(Action::TestInfiniteClip(false)),Item::ExportLog,Item::Back];
const VEHICLE_SPAWN:&[Item]=&[Item::SpawnState,Item::VehicleCategory,Item::VehicleChoice,Item::SpawnDistance,Item::SpawnVehicle,Item::Action(Action::CancelSpawn),Item::Action(Action::RecheckSpawn),Item::ExportLog,Item::Back];
const WEAPON_CATALOG:&[Item]=&[Item::InventoryState,Item::Action(Action::InspectWeapons),Item::FirearmCategory,Item::FirearmChoice,Item::FirearmInfo,
    Item::AcquireWeapon,Item::EquipWeapon,Item::ExportLog,Item::Back];
const FOCUS_TEST:&[Item]=&[
    Item::Action(Action::RefillFocus),Item::Action(Action::InspectFocus),Item::Action(Action::CaptureFocusBaseline),Item::Action(Action::CompareFocusBaseline),
    Item::FocusInfo(0),Item::FocusInfo(1),Item::FocusContext(true),Item::FocusContext(false),Item::Back];
const FITNESS:&[Item]=&[Item::Action(Action::InspectFitness),Item::Level(0),Item::Level(1),Item::Level(2),
    Item::MaxFitness,Item::FitnessWarning,Item::Page(Page::FitnessProgress),Item::Back];
const FITNESS_PROGRESS:&[Item]=&[Item::Action(Action::CaptureFitnessProgress),Item::Action(Action::CompareFitnessProgress),Item::ExportLog,Item::Back];
const CASH:&[Item]=&[Item::CashBalance,Item::CashState,Item::Action(Action::InspectCash),
    Item::CashStep,Item::CashAmount,Item::GrantCashDraft,Item::Back];
const VEHICLE:&[Item]=&[Item::Action(Action::ServiceVehicle),Item::Page(Page::VehicleMaintenance),
    Item::Action(Action::StartEngine),Item::Action(Action::UprightVehicle),
    Item::Page(Page::VehicleAssists),Item::Page(Page::VehicleProtection),
    Item::Page(Page::VehicleSpawn),Item::Page(Page::VehicleStatus),Item::Back];
const VEHICLE_MAINTENANCE:&[Item]=&[Item::Action(Action::RepairVehicle),Item::Action(Action::CleanVehicle),
    Item::Action(Action::RefillFuel),Item::Action(Action::StopEngine),Item::Action(Action::CloseVehicleDoors),
    Item::Action(Action::ToggleVehicleDamageProtection),Item::Action(Action::ToggleTyreProtection),Item::Page(Page::VehicleTracker),Item::Back];
const VEHICLE_TRACKER:&[Item]=&[Item::Action(Action::InspectTracker),Item::TrackerInfo,Item::Action(Action::RemoveTracker(None)),Item::ExportLog,Item::Back];
const VEHICLE_ASSISTS:&[Item]=&[
    Item::Action(Action::ToggleAssist(assist::Mode::VehicleUnlock)),
    Item::Action(Action::ToggleAssist(assist::Mode::VehicleAlarm)),
    Item::Action(Action::ToggleAssist(assist::Mode::VehicleKeys)),
    Item::Action(Action::ToggleAssist(assist::Mode::VehicleHotwire)),
    Item::Action(Action::ToggleAssist(assist::Mode::VehicleStart)),
    Item::Action(Action::ToggleAssist(assist::Mode::VehicleRepair)),
    Item::Action(Action::StopAssists),Item::Page(Page::VehicleAssistProfile),Item::Back];
const VEHICLE_ASSIST_PROFILE:&[Item]=&[
    Item::AssistPreference(assist::Mode::VehicleUnlock),Item::AssistPreference(assist::Mode::VehicleAlarm),
    Item::AssistPreference(assist::Mode::VehicleStart),Item::Page(Page::VehicleAssistSession),
    Item::SaveToggles,Item::AutoSync,Item::ExportLog,Item::Back];
const VEHICLE_PROTECTION:&[Item]=&[Item::Action(Action::SelectVehicleAhead),Item::Action(Action::ClearVehicleSelection),
    Item::Action(Action::VehicleLock(false,None)),Item::Action(Action::VehicleLock(true,None)),
    Item::Action(Action::SuppressVehicleAlarm(None)),Item::Action(Action::BypassVehicleAccess(false,None)),
    Item::Action(Action::BypassVehicleAccess(true,None)),Item::Page(Page::VehicleSeats),Item::Back];
const VEHICLE_STATUS:&[Item]=&[Item::Action(Action::InspectVehicleStatus),Item::VehicleModelInfo,
    Item::VehicleHealthInfo(0),Item::VehicleHealthInfo(1),Item::VehicleHealthInfo(2),Item::VehicleSpeedInfo,
    Item::VehicleLockInfo,Item::VehicleDamageInfo,Item::Back];
const VEHICLE_SEATS:&[Item]=&[Item::Action(Action::SelectVehicleAhead),Item::Action(Action::ClearVehicleSelection),
    Item::Action(Action::InspectSeats),Item::SeatCurrent,Item::SeatChoice,Item::SeatInfo,Item::ApplySeat,Item::Back];
const TELEPORT:&[Item]=&[Item::Action(Action::Waypoint),Item::Action(Action::ToCompanion),Item::Action(Action::Forward),Item::Page(Page::Locations),Item::Page(Page::Coordinates),
    Item::Action(Action::PreviousPosition),Item::Page(Page::WaypointManager),Item::Action(Action::CancelTeleport),Item::Back];
const WAYPOINT_MANAGER:&[Item]=&[Item::Action(Action::InspectWaypoint),Item::WaypointInfo,Item::WaypointDistance,
    Item::GoWaypoint,Item::ClearWaypoint,Item::Action(Action::CancelTeleport),Item::Back];
const LOCATIONS:&[Item]=&[Item::Slot,Item::SlotInfo,Item::StorageInfo,Item::SaveSlot,Item::LoadSlot,Item::ClearSlot,Item::Back];
const COORDINATES:&[Item]=&[Item::Action(Action::InspectPosition),Item::PositionInfo,Item::CoordStep,
    Item::CoordAxis(0),Item::CoordAxis(1),Item::GoCoordinates,Item::Action(Action::CancelTeleport),Item::Back];
const EQUIPMENT:&[Item]=&[Item::Action(Action::RefillAmmo),Item::Action(Action::MaxOwnedAmmo),
    Item::Action(Action::ToggleAssist(assist::Mode::Ammo)),Item::Page(Page::AmmoPools),Item::Page(Page::WeaponCatalog),Item::Page(Page::ClipTest),
    Item::BulkAmmoStatus,Item::CancelBulkAmmo,Item::Back];
const AMMO_POOLS:&[Item]=&[Item::Action(Action::InspectAmmoPools),Item::AmmoPoolChoice,Item::AmmoPoolInfo,
    Item::ReserveTarget,Item::ApplyReserve,Item::MaxSelectedPool,Item::Back];
const WORLD:&[Item]=&[Item::Action(Action::InspectClock),Item::ClockInfo,Item::ClockHour,Item::ClockMinute,
    Item::ApplyClock,Item::Action(Action::Noon),Item::Action(Action::Midnight),Item::Page(Page::Weather),Item::Back];
const WEATHER:&[Item]=&[Item::Action(Action::InspectWeather),Item::WeatherInfo,Item::WeatherMetrics,
    Item::Action(Action::SetWeather(Weather::Sunny)),Item::Action(Action::SetWeather(Weather::Overcast)),
    Item::Action(Action::SetWeather(Weather::Fog)),Item::Action(Action::ClearWeather),Item::Page(Page::WeatherTest),Item::Back];
const WEATHER_TEST:&[Item]=&[Item::Action(Action::InspectWeather),Item::WeatherInfo,Item::WeatherRaw,Item::WeatherMetrics,
    Item::Action(Action::TestWeather(ExtraWeather::Thunderstorm)),Item::Action(Action::TestWeather(ExtraWeather::Hurricane)),
    Item::Action(Action::ClearWeather),Item::Back];
fn page_allowed(page:Page,cfg:config::Settings)->bool{
    match page {
        Page::Experiments=>cfg.any(),
        Page::Fitness|Page::FitnessProgress=>cfg.fitness_saved,
        Page::FocusTest=>cfg.focus,
        Page::ArmorInventory=>cfg.armor_items,
        Page::InventoryItems|Page::Consumables=>cfg.inventory_items,
        Page::VehicleTracker=>cfg.vehicle_tracker,
        Page::VehicleSpawn=>cfg.vehicle_spawn,
        Page::ClipTest=>cfg.infinite_clip,
        Page::WeatherTest=>cfg.weather_extra,
        _=>true,
    }
}
fn visible(item:Item,cfg:config::Settings)->bool{
    match item {
        Item::Page(p)=>page_allowed(p,cfg),
        Item::Action(a)=>a.allowed(cfg),
        Item::AcquireWeapon=>cfg.weapon_acquisition,
        Item::AssistInterval(assist::Mode::ArmorStock)|Item::ArmorStatus|Item::ArmorCount=>cfg.armor_items,
        _=>true,
    }
}
static EXPERIMENT_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static STAT_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static VEHICLE_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static VEHICLE_ASSIST_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static PLAYER_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static ASSIST_INTERVAL_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static BODY_ARMOR_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static HEALTH_EDITOR_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static LAW_FILTERED:OnceLock<Vec<Item>>=OnceLock::new();
static MAINTENANCE_FILTERED:OnceLock<Vec<Item>>=OnceLock::new();
static EQUIPMENT_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static WEAPON_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static TELEPORT_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
static WEATHER_ROWS:OnceLock<Vec<Item>>=OnceLock::new();
const HIDDEN_PAGE:&[Item]=&[Item::Back];
fn items(p:Page)->&'static [Item] {
    let cfg=config::get();
    if !page_allowed(p,cfg){return HIDDEN_PAGE;}
    match p {
        // Experiments is the last root item. With default settings even its
        // category is absent. The settings cannot change after startup.
        Page::Home=>if cfg.any(){HOME}else{&HOME[..HOME.len()-1]},
        Page::Experiments=>EXPERIMENT_ROWS.get_or_init(||EXPERIMENTS.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),
        Page::Player=>PLAYER_ROWS.get_or_init(||PLAYER.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::HealthEditor=>HEALTH_EDITOR_ROWS.get_or_init(||HEALTH_EDITOR.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::BodyArmor=>BODY_ARMOR_ROWS.get_or_init(||BODY_ARMOR.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::ArmorParts=>ARMOR_PARTS,Page::ArmorComparison=>ARMOR_COMPARISON,Page::ArmorInventory=>ARMOR_INVENTORY,Page::InventoryItems=>INVENTORY_ITEMS,Page::Consumables=>CONSUMABLES,Page::Assists=>ASSISTS,Page::AssistProfile=>ASSIST_PROFILE,Page::AssistSession|Page::VehicleAssistSession=>ASSIST_SESSION,Page::AssistIntervals=>ASSIST_INTERVAL_ROWS.get_or_init(||ASSIST_INTERVALS.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::VehicleIntervals=>VEHICLE_INTERVALS,Page::Statistics=>STAT_ROWS.get_or_init(||STATS.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::CapacityTools=>CAPACITY_TOOLS,Page::Vehicle=>VEHICLE_ROWS.get_or_init(||VEHICLE.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::VehicleMaintenance=>MAINTENANCE_FILTERED.get_or_init(||VEHICLE_MAINTENANCE.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::VehicleTracker=>VEHICLE_TRACKER,Page::Law=>LAW_FILTERED.get_or_init(||LAW_ROWS.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::VehicleAssists=>VEHICLE_ASSIST_ROWS.get_or_init(||VEHICLE_ASSISTS.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::VehicleAssistProfile=>VEHICLE_ASSIST_PROFILE,Page::VehicleProtection=>VEHICLE_PROTECTION,Page::VehicleSeats=>VEHICLE_SEATS,Page::VehicleStatus=>VEHICLE_STATUS,
        Page::FocusTest=>FOCUS_TEST,Page::WeaponCatalog=>WEAPON_ROWS.get_or_init(||WEAPON_CATALOG.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::VehicleSpawn=>VEHICLE_SPAWN,Page::ClipTest=>CLIP_TEST,
        Page::Fitness=>FITNESS,Page::FitnessProgress=>FITNESS_PROGRESS,Page::Cash=>CASH,Page::Teleport=>TELEPORT_ROWS.get_or_init(||TELEPORT.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::Locations=>LOCATIONS,Page::Coordinates=>COORDINATES,Page::WaypointManager=>WAYPOINT_MANAGER,Page::Equipment=>EQUIPMENT_ROWS.get_or_init(||EQUIPMENT.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::AmmoPools=>AMMO_POOLS,Page::World=>WORLD,Page::Weather=>WEATHER_ROWS.get_or_init(||WEATHER.iter().copied().filter(|&i|visible(i,cfg)).collect()).as_slice(),Page::WeatherTest=>WEATHER_TEST
    }
}
// Restore the actual submenu entry, not its index in the unfiltered list.
fn return_selection(rows:&[Item],child:Page)->usize{
    rows.iter().position(|item|matches!(item,Item::Page(p) if *p==child)).unwrap_or(0)
}
// A single pending confirmation binds the exact player and action parameters.
#[derive(Clone,Copy)]
struct PendingConfirmation{player:native::Player,action:Action,at:Instant}
struct Confirmation{pending:Option<PendingConfirmation>}
impl Confirmation{
    const fn new()->Self{Self{pending:None}}
    fn clear(&mut self){self.pending=None;}
    fn matches(&self,player:Option<native::Player>,action:Action,now:Instant,timeout:Duration)->bool{
        self.pending.is_some_and(|p|Some(p.player)==player&&p.action==action
            &&now.saturating_duration_since(p.at)<timeout)
    }
    fn expire(&mut self,now:Instant,timeout:Duration){
        if self.pending.is_some_and(|p|now.saturating_duration_since(p.at)>=timeout){self.clear();}
    }
    fn press(&mut self,player:native::Player,action:Action,now:Instant,timeout:Duration,double:bool)->bool{
        if !double||self.matches(Some(player),action,now,timeout){self.clear();true}
        else{self.pending=Some(PendingConfirmation{player,action,at:now});false}
    }
}
// Seat rows share one painted sample. Changing the nearest GUID/layout or
// losing the sample cancels the explicit choice. Never confirm an unseen
// replacement target, even if it happens to be the same model.
#[derive(Default)]
struct SeatSelection{
    shown:Option<trainer::SeatSample>,slot:u8,chosen:Option<trainer::SeatBinding>,painted:Option<Action>,
}
impl SeatSelection{
    const fn new()->Self{Self{shown:None,slot:0,chosen:None,painted:None}}
    fn show(&mut self,sample:Option<trainer::SeatSample>){
        if self.shown.map(|v|v.binding())!=sample.map(|v|v.binding()){
            self.slot=0;self.chosen=None;
        }
        self.shown=sample;
        self.painted=self.action();
    }
    fn choose(&mut self,d:i32){
        if let Some(sample)=self.shown{
            self.slot=(i32::from(self.slot)+d).rem_euclid(i32::from(sample.count)) as u8;
            self.chosen=Some(sample.binding());
            self.painted=None;
        }
    }
    fn action(&self)->Option<Action>{
        let sample=self.shown?;
        if self.chosen!=Some(sample.binding())||sample.state(self.slot)!=trainer::SeatState::Free{return None;}
        Some(sample.action(self.slot))
    }
    fn confirmed_action(&self)->Option<Action>{
        let action=self.action()?;
        (self.painted==Some(action)).then_some(action)
    }
}
struct Nav { page:Page,selected:usize,draft:stats::RankEdits,rank_step:usize,fitness_draft:[Option<(u8,u8)>;3],player:Option<native::Player>,slot:u8,coord_step:usize,coord_draft:Option<[i32;2]>,weapon_category:u8,weapon_ordinal:usize,confirmation:Confirmation,vehicle_category:u8,vehicle_ordinal:usize,spawn_distance:usize,cash_amount:u32,cash_step:usize,clock_draft:Option<[u8;2]>,health_draft:Option<(u32,u32)>,pool_choice:Option<u32>,reserve_draft:Option<(u32,i32,i32)>,seats:SeatSelection,lock_shown:Option<trainer::ProtectionSample>,tracker_shown:Option<crate::extras::TrackerSample>,waypoint_shown:Option<teleport::WaypointSample> }
static NAV:Mutex<Nav>=Mutex::new(Nav {page:Page::Home,selected:0,draft:[None;4],rank_step:1,fitness_draft:[None;3],player:None,slot:0,coord_step:2,coord_draft:None,weapon_category:0,weapon_ordinal:0,confirmation:Confirmation::new(),vehicle_category:0,vehicle_ordinal:0,spawn_distance:1,cash_amount:1000,cash_step:1,clock_draft:None,health_draft:None,pool_choice:None,reserve_draft:None,seats:SeatSelection::new(),lock_shown:None,tracker_shown:None,waypoint_shown:None});
impl Nav {
    fn sync(&mut self) {
        if !page_allowed(self.page,config::get()){self.page=Page::Home;self.selected=0;self.confirmation.clear();}
        self.selected=self.selected.min(items(self.page).len()-1);
        let p=native::player_snapshot();
        if self.player!=p { self.player=p; self.draft=[None;4]; self.fitness_draft=[None;3]; self.confirmation.clear(); self.coord_draft=None; self.slot=0; self.clock_draft=None; self.health_draft=None; self.pool_choice=None; self.reserve_draft=None; self.seats=SeatSelection::new(); self.lock_shown=None; self.tracker_shown=None; self.waypoint_shown=None; }
        self.confirmation.expire(Instant::now(),config::get().confirmation_timeout());
        if self.confirmation.pending.is_some()&&!self.row(items(self.page)[self.selected]).1{self.confirmation.clear();}
        if self.health_draft.is_some_and(|(_,expected)|trainer::sampled_health(self.player).map(|v|v[1])!=Some(expected)){
            self.health_draft=None;
        }
        if self.reserve_draft.is_some_and(|(ammo,_,max)|self.selected_pool().map(|p|(p.ammo,p.max))!=Some((ammo,max))){
            self.reserve_draft=None;
        }
        let capacity=self.stats();
        for (i,draft) in self.draft.iter_mut().enumerate(){
            if draft.is_some_and(|e|capacity.and_then(|s|s.baseline(i))!=Some(e.expected)){*draft=None;}
        }
        let levels=self.fitness().map_or([None;3],|v|v.levels);
        for (i,draft) in self.fitness_draft.iter_mut().enumerate() {
            if draft.is_some_and(|(_,expected)|levels[i]!=Some(expected)){*draft=None;}
        }
    }
    fn stats(&self)->Option<stats::Snapshot> { stats::snapshot(self.player?) }
    fn fitness(&self)->Option<stats::FitnessSnapshot> {stats::fitness_snapshot(self.player?)}
    fn level(&self,i:u8)->Option<(u8,u8)> {
        let expected=self.fitness()?.levels[i as usize]?;
        Some(self.fitness_draft[i as usize].filter(|&(_,old)|old==expected).unwrap_or((expected,expected)))
    }
    fn all_levels(&self)->Option<[u8;3]> {
        let values=self.fitness()?.levels;
        Some([values[0]?,values[1]?,values[2]?])
    }
    fn rank(&self,i:u8)->Option<stats::RankEdit> {
        let expected=self.stats()?.baseline(usize::from(i))?;
        Some(self.draft[usize::from(i)].filter(|e|e.expected==expected)
            .unwrap_or(stats::RankEdit{value:expected.highest(),expected}))
    }
    fn capacity_drafts(&self)->stats::RankEdits{
        let data=self.stats();
        std::array::from_fn(|i|self.draft[i].filter(|e|data.and_then(|s|s.baseline(i))==Some(e.expected)))
    }
    fn selected_health(&self)->Option<(u32,u32)>{
        let expected=trainer::sampled_health(self.player)?[1];
        Some(self.health_draft.filter(|&(_,old)|old==expected).unwrap_or((expected,expected)))
    }
    fn selected_clock(&self)->Option<[u8;2]>{self.clock_draft.or_else(||trainer::sampled_clock(self.player))}
    fn selected_vehicle(&self)->Option<u16>{vehicle_catalog::index(self.vehicle_category,self.vehicle_ordinal)}
    fn selected_weapon(&self)->Option<u8>{equipment::catalog_index(self.weapon_category,self.weapon_ordinal)}
    fn selected_pool(&self)->Option<equipment::AmmoPool>{
        let pools=equipment::sampled_pools(self.player);
        pools.iter().copied().find(|p|Some(p.ammo)==self.pool_choice).or_else(||pools.first().copied())
    }
    fn selected_reserve(&self)->Option<(u32,i32,i32)>{
        let pool=self.selected_pool()?;
        Some(self.reserve_draft.filter(|&(ammo,_,max)|ammo==pool.ammo&&max==pool.max)
            .unwrap_or((pool.ammo,pool.amount.clamp(0,pool.max),pool.max)))
    }
    fn xy(&self)->Option<[i32;2]> {self.coord_draft.or_else(||teleport::sampled_xy(self.player?))}
    fn move_by(&mut self,d:i32) {
        self.confirmation.clear();
        let n=items(self.page).len();
        self.selected=if d<0 {(self.selected+n-1)%n} else {(self.selected+1)%n};
    }
    fn adjust(&mut self,d:i32) {
        self.sync();self.confirmation.clear();
        match items(self.page)[self.selected] {
            Item::Rank(i)=>{
                if self.row(Item::Rank(i)).1{
                    if let Some(mut edit)=self.rank(i){
                        edit.value=stats::adjust_rank(edit.value,stats::RANK_STEPS[self.rank_step],d);
                        self.draft[usize::from(i)]=Some(edit);
                    }
                }
            },
            Item::AssistInterval(mode)=>config::adjust_assist_interval(mode.index(),d),
            Item::SeatChoice=>self.seats.choose(d),
            Item::RankStep=>self.rank_step=(self.rank_step as i32+d).rem_euclid(stats::RANK_STEPS.len() as i32) as usize,
            Item::Level(i)=>{
                if native::has_all(stats::fitness_editor_required(config::get().fitness_sync)) && !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy() {
                    if let Some((current,expected))=self.level(i) {
                        let max=self.player.map_or(stats::LEVEL_MAX,stats::level_max)[i as usize];
                        let value=(i32::from(current)+d).clamp(0,i32::from(max)) as u8;
                        self.fitness_draft[i as usize]=Some((value,expected));
                    }
                }
            },
            Item::HealthTarget=>{
                if let Some((value,expected))=self.selected_health(){
                    self.health_draft=Some((trainer::adjust_health_target(value,d),expected));
                }
            },
            Item::CashStep=>self.cash_step=(self.cash_step as i32+d).rem_euclid(cash::GRANT_STEPS.len() as i32) as usize,
            Item::CashAmount=>self.cash_amount=cash::adjust_amount(self.cash_amount,cash::GRANT_STEPS[self.cash_step],d),
            Item::ClockHour|Item::ClockMinute=>{
                let Some(mut clock)=self.selected_clock() else{return;};
                let i=if matches!(items(self.page)[self.selected],Item::ClockHour){0}else{1};
                let modulus=if i==0{24}else{60};
                clock[i]=(i32::from(clock[i])+d).rem_euclid(modulus) as u8;
                self.clock_draft=Some(clock);
            },
            Item::VehicleCategory=>{self.vehicle_category=(i32::from(self.vehicle_category)+d).rem_euclid(vehicle_catalog::CATEGORIES.len() as i32) as u8;self.vehicle_ordinal=0;},
            Item::VehicleChoice=>{let n=vehicle_catalog::count(self.vehicle_category);if n!=0{self.vehicle_ordinal=(self.vehicle_ordinal as i32+d).rem_euclid(n as i32) as usize;}},
            Item::SpawnDistance=>self.spawn_distance=(self.spawn_distance as i32+d).rem_euclid(spawn::DISTANCES.len() as i32) as usize,
            Item::AmmoPoolChoice=>{
                let pools=equipment::sampled_pools(self.player);
                if !pools.is_empty(){
                    let i=pools.iter().position(|p|Some(p.ammo)==self.pool_choice).unwrap_or(0);
                    self.pool_choice=Some(pools[(i as i32+d).rem_euclid(pools.len() as i32) as usize].ammo);
                    self.reserve_draft=None;
                }
            },
            Item::ReserveTarget=>{
                if let Some((ammo,value,max))=self.selected_reserve(){
                    self.reserve_draft=Some((ammo,equipment::adjust_reserve(value,max,d),max));
                }
            },
            Item::FirearmCategory=>{self.reserve_draft=None;self.weapon_category=(i32::from(self.weapon_category)+d).rem_euclid(equipment::CATEGORIES.len() as i32) as u8;self.weapon_ordinal=0;},
            Item::FirearmChoice=>{self.reserve_draft=None;let n=equipment::category_len(self.weapon_category);if n!=0{self.weapon_ordinal=(self.weapon_ordinal as i32+d).rem_euclid(n as i32) as usize;}},
            Item::Slot=>self.slot=(i32::from(self.slot)+d).rem_euclid(i32::from(teleport::SLOT_COUNT)) as u8,
            Item::CoordStep=>self.coord_step=(self.coord_step as i32+d).rem_euclid(teleport::STEPS.len() as i32) as usize,
            Item::CoordAxis(i)=>{
                if !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy(){
                    if let Some(mut xy)=self.xy(){
                        let i=usize::from(i);
                        xy[i]=(xy[i]+d*teleport::STEPS[self.coord_step]).clamp(-teleport::XY_LIMIT,teleport::XY_LIMIT);
                        self.coord_draft=Some(xy);
                    }
                }
            },
            _=>{},
        }
    }
    fn back(&mut self) {
        let child=self.page;
        let Some(parent)=child.parent() else{return;};
        self.page=parent;
        self.selected=return_selection(items(parent),child);
        self.draft=[None;4]; self.fitness_draft=[None;3]; self.confirmation.clear(); self.coord_draft=None; self.clock_draft=None; self.health_draft=None; self.reserve_draft=None;
    }
    fn activate(&mut self) {
        let before=(self.page,self.selected,self.player);
        self.sync();
        // Stopping local assists is safe even if the protagonist changed.
        let same_row=(self.page,self.selected)==(before.0,before.1);
        let local=same_row&&matches!(items(self.page)[self.selected],Item::Action(Action::StopAssists|Action::PauseAssists)|Item::CancelBulkAmmo|Item::AssistPreference(_)|Item::AssistInterval(_)|Item::ResumeOnSwitch|Item::SaveToggles|Item::AutoSync);
        if !same_row||(!local&&self.player!=before.2){
            self.confirmation.clear();
            native::status("Menu target changed; confirm again.");
            return;
        }
        if !matches!(items(self.page)[self.selected],Item::AcquireWeapon|Item::SpawnVehicle){self.confirmation.clear();}
        match items(self.page)[self.selected] {
            Item::Page(p)=>{ if !page_allowed(p,config::get()){return;} self.page=p; self.selected=0; self.draft=[None;4]; self.fitness_draft=[None;3];
                self.lock_shown=None;self.tracker_shown=None;self.waypoint_shown=None;
                if p==Page::VehicleSeats {self.seats=SeatSelection::new();}
                if p==Page::AmmoPools {self.reserve_draft=None;}
                if p==Page::HealthEditor {self.health_draft=None;}
                if p==Page::Fitness && self.fitness().is_none() {native::submit(Action::InspectFitness);}
                if p==Page::Coordinates {self.coord_draft=None;}
                if p==Page::World {self.clock_draft=None;}
            },
            Item::Back=>self.back(),
            Item::Action(a @ (Action::StopAssists|Action::PauseAssists))=>{
                if self.row(Item::Action(a)).1{native::submit(a);}
            },
            Item::Action(a @ (Action::WipeCriminalId|Action::RefillFocus|Action::InspectTracker|Action::SaveCurrentAssistPreset|Action::GrantCatalogItem(_)|Action::GrantBodyArmor|Action::InspectBodyArmor|Action::InspectVitalParts|Action::CaptureArmorBaseline|Action::CompareArmorBaseline|Action::InspectFocus|Action::CaptureFocusBaseline|Action::CompareFocusBaseline|Action::ToggleAssist(assist::Mode::ArmorStock)))=>{
                if self.row(Item::Action(a)).1{
                    if let Some(p)=self.player{native::submit_for_player(a,p);}
                }
            },
            Item::Action(Action::RemoveTracker(_))=>{
                if !self.row(Item::Action(Action::RemoveTracker(None))).1{return;}
                if let (Some(p),Some(v))=(self.player,self.tracker_shown){
                    if crate::extras::tracker_can_remove(Some(v),Some(p)){
                        native::submit_for_player(Action::RemoveTracker(Some(v.binding)),p);
                    }
                }
            },
            Item::Action(a @ (Action::SelectVehicleAhead|Action::ClearVehicleSelection))=>{
                if self.row(Item::Action(a)).1{
                    if let Some(p)=self.player{self.lock_shown=None;self.seats=SeatSelection::new();native::submit_for_player(a,p);}
                }
            },
            Item::Action(a @ (Action::VehicleLock(..)|Action::SuppressVehicleAlarm(_)|Action::BypassVehicleAccess(..)))=>{
                if !self.row(Item::Action(a)).1{return;}
                // Only act on the target actually painted, not a new nearest
                // car which may have appeared since the user's last frame.
                let current=trainer::sampled_protection(self.player,trainer::ProtectionScope::Vehicle);
                let Some(shown)=self.lock_shown else{
                    native::status("Waiting for vehicle preview; try again.");return;
                };
                let Some(target)=shown.target else{
                    native::status(shown.target_error.unwrap_or("No confirmed vehicle nearby."));return;
                };
                if current.and_then(|sample|sample.target)!=Some(target){
                    native::status("Vehicle preview changed; confirm again.");return;
                }
                if let Some(p)=self.player{
                    let action=match a{
                        Action::VehicleLock(lock,_)=>Action::VehicleLock(lock,Some(target)),
                        Action::SuppressVehicleAlarm(_)=>Action::SuppressVehicleAlarm(Some(target)),
                        Action::BypassVehicleAccess(hotwire,_)=>Action::BypassVehicleAccess(hotwire,Some(target)),
                        _=>unreachable!(),
                    };
                    native::submit_for_player(action,p);
                }
            },
            Item::Action(a)=>{
                if a==Action::InspectStats || matches!(a,Action::BoostCapacities(_)) { self.draft=[None;4]; }
                if a==Action::InspectFitness { self.fitness_draft=[None;3]; }
                if a==Action::InspectHealth {self.health_draft=None;}
                if a==Action::InspectSeats {self.seats=SeatSelection::new();}
                if matches!(a,Action::InspectWeapons|Action::InspectAmmoPools) {self.reserve_draft=None;}
                if a==Action::InspectPosition {self.coord_draft=None;}
                if matches!(a,Action::InspectClock|Action::Noon|Action::Midnight){self.clock_draft=None;}
                native::submit(a);
            },
            Item::Rank(i)=>{
                if self.row(Item::Rank(i)).1{
                    if let Some(edit)=self.capacity_drafts()[usize::from(i)]{
                        let mut edits=[None;4];edits[usize::from(i)]=Some(edit);
                        native::submit(Action::ApplyRanks(edits));
                        self.draft[usize::from(i)]=None;
                    }
                }
            },
            Item::ApplyRanks=>{
                if self.row(Item::ApplyRanks).1{
                    native::submit(Action::ApplyRanks(self.capacity_drafts()));
                    self.draft=[None;4];
                }
            },
            Item::SeatChoice=>self.seats.choose(0),
            Item::RankStep|Item::SeatInfo|Item::SeatCurrent|Item::VehicleModelInfo|
            Item::VehicleHealthInfo(_)|Item::VehicleSpeedInfo|Item::VehicleLockInfo|Item::VehicleDamageInfo=>{},
            Item::ApplySeat=>{
                if self.row(Item::ApplySeat).1{
                    if let Some((p,action))=self.player.zip(self.seats.confirmed_action()){
                        if trainer::sampled_seats(Some(p)).is_some_and(|v|v.accepts(action)){
                            native::submit_for_player(action,p);
                        }else{
                            self.seats=SeatSelection::new();
                            native::status("Vehicle or seat changed; select again.");
                        }
                    }
                }
            },
            Item::Level(i)=>{
                if self.row(Item::Level(i)).1 {
                    if let Some((value,expected))=self.level(i) {
                        if self.fitness_draft[i as usize].is_some() && value!=expected {
                            native::submit(if config::get().fitness_sync{Action::SetGymLevel(i,value,expected)}else{Action::SetFitness(i,value,expected)});
                            self.fitness_draft[i as usize]=None;
                        }
                    }
                }
            },
            Item::MaxFitness=>{
                if self.row(Item::MaxFitness).1 {
                    if let Some(expected)=self.all_levels(){
                        native::submit(if config::get().fitness_sync{Action::MaxGymLevels(expected)}else{Action::MaxFitness(expected)});
                        self.fitness_draft=[None;3];
                    }
                }
            },
            Item::GoWaypoint|Item::ClearWaypoint=>{
                let item=items(self.page)[self.selected];
                if !self.row(item).1{return;}
                if let Some((p,key))=self.player.zip(self.waypoint_shown.and_then(|v|v.key())){
                    if teleport::sampled_waypoint(Some(p)).and_then(|v|v.key())!=Some(key){
                        native::status("Waypoint preview changed; confirm again.");return;
                    }
                    let action=if matches!(item,Item::GoWaypoint){Action::WaypointAt(key)}else{Action::ClearWaypoint(key)};
                    native::submit_for_player(action,p);
                }
            },
            Item::SaveSlot|Item::LoadSlot|Item::ClearSlot|Item::GoCoordinates=>{
                let item=items(self.page)[self.selected];
                if self.row(item).1 {
                    let action=match item {
                        Item::SaveSlot=>Action::SavePosition(self.slot),
                        Item::LoadSlot=>Action::ReturnPosition(self.slot),
                        Item::ClearSlot=>Action::ClearPosition(self.slot),
                        Item::GoCoordinates=>{let Some([x,y])=self.coord_draft else{return;};Action::Coordinates(x,y)},
                        _=>unreachable!(),
                    };
                    native::submit(action);
                }
            },
            Item::GrantCashDraft=>{if self.row(Item::GrantCashDraft).1{native::submit(Action::GrantCash(self.cash_amount));}},
            Item::ApplyHealth=>{
                if self.row(Item::ApplyHealth).1{
                    if let Some((value,expected))=self.selected_health(){native::submit(Action::SetMaxHealth(value,expected));self.health_draft=None;}
                }
            },
            Item::ApplyClock=>{if self.row(Item::ApplyClock).1{if let Some([h,min])=self.clock_draft{native::submit(Action::SetClock(h,min));self.clock_draft=None;}}},
            Item::CashStep|Item::CashAmount|Item::ClockInfo|Item::ClockHour|Item::ClockMinute|Item::WeatherInfo|Item::WeatherMetrics|Item::WeatherRaw|Item::HealthInfo|Item::HealthTarget=>{},
            Item::SpawnVehicle=>{
                if self.row(Item::SpawnVehicle).1{
                    if let Some((p,i))=self.player.zip(self.selected_vehicle()){
                        let cfg=config::get();
                        let action=Action::SpawnVehicle(i,spawn::DISTANCES[self.spawn_distance]);
                        if self.confirmation.press(p,action,Instant::now(),cfg.confirmation_timeout(),cfg.double_confirm_spawn){
                            native::submit_for_player(action,p);
                        }else{
                            native::status(format!("Spawn selected road vehicle? Confirm within {:.1}s. Risk of crash.",cfg.confirmation_timeout().as_secs_f32()));
                        }
                    }
                }else{self.confirmation.clear();}
            },
            Item::SpawnState|Item::VehicleCategory|Item::VehicleChoice|Item::SpawnDistance=>{},
            Item::AcquireWeapon=>{
                if self.row(Item::AcquireWeapon).1{
                    if let Some((p,i))=self.player.zip(self.selected_weapon()){
                        let cfg=config::get();
                        let action=Action::AcquireWeapon(i);
                        if self.confirmation.press(p,action,Instant::now(),cfg.confirmation_timeout(),cfg.double_confirm_weapon){
                            native::submit_for_player(action,p);
                        }else{
                            native::status(format!("Acquire {}? Confirm within {:.1}s. Risk of crash/save changes.",equipment::weapon_name(i),cfg.confirmation_timeout().as_secs_f32()));
                        }
                    }
                }else{self.confirmation.clear();}
            },
            Item::EquipWeapon=>{
                if self.row(Item::EquipWeapon).1{
                    if let Some((p,i))=self.player.zip(self.selected_weapon()){
                        native::submit_for_player(Action::EquipWeapon(i),p);
                    }
                }
            },
            Item::InventoryState|Item::BulkAmmoStatus=>{},
            Item::CancelBulkAmmo=>{
                if equipment::bulk_cancellable(){native::status(equipment::request_cancel_bulk());}
            },
            Item::ReserveTarget|Item::AmmoPoolChoice|Item::AmmoPoolInfo=>{},
            Item::ApplyReserve|Item::MaxSelectedPool=>{
                let item=items(self.page)[self.selected];
                if self.row(item).1{
                    if let Some((ammo,value,max))=self.selected_reserve(){
                        let amount=if matches!(item,Item::MaxSelectedPool){max}else{value};
                        if let Some(p)=self.player{native::submit_for_player(Action::RaiseAmmoPool(ammo,amount,max),p);}
                        self.reserve_draft=None;
                    }
                }
            },
            Item::Slot|Item::SlotInfo|Item::StorageInfo|Item::CoordStep|Item::CoordAxis(_)|Item::PositionInfo|Item::WaypointInfo|Item::WaypointDistance|
            Item::FocusInfo(_)|Item::FocusContext(_)|Item::FirearmCategory|Item::FirearmChoice|Item::FirearmInfo=>{},
            Item::AssistPreference(mode)=>native::status(assist::edit_preference(mode)),
            Item::AssistInterval(mode)=>{
                config::reset_assist_interval(mode.index());
                native::status("Loop interval reset to default.");
            },
            Item::ApplyAssistProfile=>{
                let action=Action::ApplyAssistProfile(config::selected_assists());
                if self.row(Item::Action(action)).1{
                    if let Some(p)=self.player{native::submit_for_player(action,p);}
                }
            },
            Item::ResumeOnSwitch=>{
                if self.row(Item::ResumeOnSwitch).1{native::status(assist::toggle_switch_resume());}
            },
            Item::SaveToggles=>native::status(config::save_toggles()),
            Item::AutoSync=>native::status(config::toggle_auto_sync()),
            Item::ExportLog=>{
                native::status(match experiments::export(){Ok(p)=>format!("Diagnostics saved: {}",p.display()),Err(e)=>e});
            },
            Item::TrackerInfo|Item::FitnessWarning|Item::CashBalance|Item::CashState|Item::ArmorStatus|Item::ArmorCount|Item::VitalProfile|Item::VitalPart(_)|Item::ArmorDelta(_)|Item::AssistSessionInfo|Item::AssistTimingInfo=>{},
        }
    }
    fn row(&self,item:Item)->(String,bool) {
        match item {
            Item::Page(p)=>(format!("{}  >",p.name()),page_allowed(p,config::get())),
            Item::Back=>("Back".into(),true),
            Item::Action(a)=>{
                let available=if a==Action::StopAssists{
                    native::can_stop_assists()&&!native::assist_stop_pending()
                }else if a==Action::PauseAssists{
                    native::can_pause_assists()&&!native::assist_stop_pending()
                }else{a.allowed(config::get()) && native::has_all(a.required()) && if a==Action::CancelSpawn {
                    spawn::busy()
                } else if a==Action::CancelTeleport {
                    teleport::busy()
                } else {
                    self.player.is_some() && !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy()
                        && (a!=Action::PreviousPosition || self.player.is_some_and(teleport::has_previous))
                        && match a {Action::SelectVehicleAhead|Action::ClearVehicleSelection if self.page==Page::VehicleSeats=>config::get().nearby_vehicle_entry,
                            Action::InspectCash=>cash::available(),Action::GrantCash(amount)=>cash::valid_amount(amount)&&cash::can_grant(),
                            Action::AcquireWeapon(index)=>acquisition::can_acquire(self.player,index),
                            Action::GrantBodyArmor=>acquisition::armor::available(),
                            Action::GrantCatalogItem(index)=>acquisition::armor::catalog_available(index),
                            Action::InspectBodyArmor=>acquisition::armor::can_inspect(),
                            Action::CaptureArmorBaseline=>crate::armor_parts::can_capture(self.player),
                            Action::CompareArmorBaseline=>crate::armor_parts::can_compare(self.player),
                            Action::CompareFocusBaseline=>trainer::focus_compare_ready(self.player),
                            Action::RefillFocus=>trainer::focus_refill_ready(self.player),
                            Action::ToggleAssist(assist::Mode::ArmorStock)=>!native::assist_stop_pending()
                                &&(assist::enabled(self.player,assist::Mode::ArmorStock)||acquisition::armor::stock_available(self.player)),
                            Action::SpawnVehicle(..)=>spawn::available(),
                            Action::RecheckSpawn=>spawn::can_recheck(self.player),
                            Action::CompareFitnessProgress=>stats::progress_ready(self.player),
                            Action::ToggleAssist(_)|Action::EnableSurvivalAssists|Action::ApplyAssistProfile(_)=>!native::assist_stop_pending(),
                            Action::SaveCurrentAssistPreset=>!native::assist_stop_pending()&&config::profile_writable()&&!assist::restore_pending(),
                            Action::RemoveTracker(_)=>crate::extras::tracker_can_remove(self.tracker_shown,self.player),
                            Action::VehicleLock(..)|Action::SuppressVehicleAlarm(_)|Action::BypassVehicleAccess(..)=>self.lock_shown.is_some_and(|s|s.target.is_some()),_=>true}
                }};
                let label=match a {
                    Action::StopAssists|Action::PauseAssists if native::assist_stop_pending()=>"Stopping automatic assists...".into(),
                    Action::CaptureArmorBaseline if self.player.is_some()&&!crate::armor_parts::can_capture(self.player)=>"Capture baseline [regen ON]".into(),
                    Action::CompareArmorBaseline=>format!("Compare baseline [{}]",crate::armor_parts::comparison_status(self.player)),
                    Action::CompareFocusBaseline=>format!("Compare Focus baseline [{}]",trainer::focus_compare_status(self.player)),
                    Action::RefillFocus=>if trainer::focus_refill_ready(self.player){"Refill captured Focus (test)".into()}else{"Refill Focus [capture/compare]".into()},
                    Action::ToggleAssist(mode)=>format!("{}: {}",mode.label(),
                        if assist::verification_pending(self.player,mode){"VERIFY"}
                        else if assist::enabled(self.player,mode){"ON"}
                        else if assist::queued(self.player,mode){"QUEUED"}
                        else if assist::preferred(mode){"OFF / pref ON"}else{"OFF"}),
                    Action::TogglePlayerDamageProtection=>format!("Player damage protection: {}",trainer::protection_label(
                        trainer::sampled_protection(self.player,trainer::ProtectionScope::Player).and_then(|v|v.damage_protected))),
                    Action::ToggleVehicleDamageProtection=>format!("Vehicle damage protection: {}",trainer::protection_label(
                        trainer::sampled_protection(self.player,trainer::ProtectionScope::Vehicle).and_then(|v|v.damage_protected))),
                    Action::ToggleTyreProtection=>format!("Tyre protection: {}",trainer::protection_label(
                        trainer::sampled_protection(self.player,trainer::ProtectionScope::Vehicle).and_then(|v|v.tyres_protected))),
                    Action::VehicleLock(lock,_)=>self.lock_shown.map_or_else(||{
                        let verb=if lock{"Lock"}else{"Unlock"};
                        format!("{verb}: waiting for {}vehicle",if trainer::nearby_lock_available(){"current / nearby "}else{"current "})
                    },|sample|sample.lock_label(lock)),
                    Action::GrantCash(amount)=>format!("Add {} (transaction)",cash::amount_label(amount)),
                    _=>a.label().into(),
                };
                (label,available)
            },
            Item::Rank(i)=>{
                let index=usize::from(i);
                let value=self.stats().map_or("reading...".into(),|data|{
                    let current=stats::capacity_display(data.ranks[index],data.saved_ranks[index]);
                    if let Some(edit)=self.draft[index].filter(|e|data.baseline(index)==Some(e.expected)){
                        format!("{current} -> {}",edit.value)
                    }else{current}
                });
                (format!("{}: {}",stats::NAMES[index],value),
                    native::has_all(stats::WRITE) && self.rank(i).is_some() && !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy())
            },
            Item::ApplyRanks=>{
                let edits=self.capacity_drafts();
                let count=edits.iter().filter(|e|e.is_some()).count();
                (format!("Apply all capacity drafts ({count})"),count>0&&self.row(Item::Action(Action::ApplyRanks(edits))).1)
            },
            Item::TrackerInfo=>(crate::extras::tracker_label(self.tracker_shown),false),
            Item::VehicleModelInfo=>(trainer::sampled_vehicle_status(self.player).map_or("Sample: refresh current vehicle".into(),|v|
                vehicle_catalog::name_for_model(v.model).map_or_else(||format!("Model: {:016X}",v.model),|name|format!("Model: {name}"))),false),
            Item::VehicleHealthInfo(i)=>{
                let name=["Engine health","Body health","Tank health"][usize::from(i)];
                let value=trainer::sampled_vehicle_status(self.player).and_then(|v|v.health[usize::from(i)])
                    .map_or("unavailable".into(),|h|format!("{:.0}%",h.min(1.0)*100.0));
                (format!("{name}: {value}"),false)
            },
            Item::VehicleSpeedInfo=>(trainer::sampled_vehicle_status(self.player).and_then(|v|v.speed_kmh).map_or("Speed: unavailable".into(),|v|format!("Sample speed: {v:.1} km/h")),false),
            Item::VehicleLockInfo=>(trainer::sampled_vehicle_status(self.player).map_or("Doors: unavailable".into(),|v|format!("Doors: {}",trainer::lock_label(v.lock))),false),
            Item::VehicleDamageInfo=>(trainer::sampled_vehicle_status(self.player).map_or("Damage flag: unavailable".into(),|v|format!("Can take damage: {}",if v.can_damage{"Yes"}else{"No"})),false),
            Item::SeatCurrent=>(self.seats.shown.map_or_else(||{
                if let Some(reason)=trainer::manual_vehicle_error(self.player){reason.into()}
                else if trainer::nearby_entry_available(){"Current / nearby: waiting for vehicle".into()}
                else{"Current seat: waiting for vehicle".into()}
            },|v|v.target_label()),false),
            Item::SeatChoice=>(self.seats.shown.map_or("Select seat: waiting for sample".into(),|v|format!("{} / {}: {}  < >{}",self.seats.slot+1,v.count,trainer::seat_label(self.seats.slot),if self.seats.chosen.is_none(){" / OK select"}else{""})),self.seats.shown.is_some()),
            Item::SeatInfo=>(self.seats.shown.map_or("Seat state: unavailable".into(),|v|format!("Sampled state: {}",v.state(self.seats.slot).label())),false),
            Item::ApplySeat=>{
                let label=if self.seats.chosen.is_none(){"Choose seat first (Left/Right or OK)"}
                    else if self.seats.shown.is_some_and(|v|v.nearby()){"Enter selected nearby seat"}else{"Move to selected free seat"};
                (label.into(),self.seats.confirmed_action().is_some_and(|action|
                    self.seats.shown.is_some_and(|v|!v.nearby()||trainer::nearby_entry_available())
                    &&self.row(Item::Action(action)).1))
            },
            Item::RankStep=>(format!("Capacity edit step: {}  < >",stats::RANK_STEPS[self.rank_step]),true),
            Item::Slot=>(format!("Location slot: {} / {}  < >",self.slot+1,teleport::SLOT_COUNT),true),
            Item::SlotInfo=>(teleport::saved_label(self.player,self.slot),false),
            Item::StorageInfo=>(teleport::storage_label().into(),false),
            Item::FocusInfo(i)=>(trainer::focus_label(self.player,usize::from(i)),false),
            Item::FocusContext(level)=>(trainer::focus_context_label(self.player,level),false),
            Item::FirearmCategory=>(format!("Category: {}  < >",equipment::CATEGORIES[usize::from(self.weapon_category)]),true),
            Item::FirearmChoice=>(format!("{} / {}: {}  < >",self.weapon_ordinal+1,equipment::category_len(self.weapon_category),self.selected_weapon().map_or("None",equipment::weapon_name)),true),
            Item::FirearmInfo=>(self.selected_weapon().map_or("No firearm selected".into(),|i|
                if acquisition::unresolved(self.player,i){"Unconfirmed request; checking ownership".into()}
                else{acquisition::weapon_state_label(self.player,i).into()}),false),
            Item::InventoryState=>(equipment::job_status().unwrap_or_else(||acquisition::state_label().into()),false),
            Item::BulkAmmoStatus=>(equipment::job_status().unwrap_or_else(||"Equipment: idle".into()),false),
            Item::CancelBulkAmmo=>("Cancel bulk ammo".into(),equipment::bulk_cancellable()),
            Item::SpawnState=>(spawn::state_label().into(),false),
            Item::VehicleCategory=>(format!("Category: {}  < >",vehicle_catalog::CATEGORIES[usize::from(self.vehicle_category)]),true),
            Item::VehicleChoice=>(format!("{} / {}: {}  < >",self.vehicle_ordinal+1,vehicle_catalog::count(self.vehicle_category),self.selected_vehicle().and_then(vehicle_catalog::get).map_or("None",|p|p.name)),true),
            Item::SpawnDistance=>(format!("Distance: {} m  < >",spawn::DISTANCES[self.spawn_distance]),true),
            Item::SpawnVehicle=>{
                let distance=spawn::DISTANCES[self.spawn_distance];
                let cfg=config::get();
                let armed=cfg.double_confirm_spawn&&self.selected_vehicle().is_some_and(|i|self.confirmation.matches(self.player,Action::SpawnVehicle(i,distance),Instant::now(),cfg.confirmation_timeout()));
                (if armed{"CONFIRM vehicle spawn".into()}else{"Spawn selected vehicle".into()},self.selected_vehicle().is_some_and(|i|self.row(Item::Action(Action::SpawnVehicle(i,distance))).1))
            },
            Item::AcquireWeapon=>{
                let cfg=config::get();
                let armed=cfg.double_confirm_weapon&&self.selected_weapon().is_some_and(|i|self.confirmation.matches(self.player,Action::AcquireWeapon(i),Instant::now(),cfg.confirmation_timeout()));
                (if self.selected_weapon().is_some_and(|i|acquisition::unresolved(self.player,i)){
                    "Acquire blocked: previous request unconfirmed".into()
                }else if armed{"CONFIRM acquire selected firearm".into()}else{"Acquire selected firearm".into()},
                self.selected_weapon().is_some_and(|i|acquisition::sampled_acquirable(self.player,i)&&self.row(Item::Action(Action::AcquireWeapon(i))).1))
            },
            Item::EquipWeapon=>(if equipment::equip_busy(){"Equip pending [VERIFY]".into()}else{"Equip selected firearm".into()},
                self.selected_weapon().is_some_and(|i|acquisition::sampled_owned(self.player,i)&&self.row(Item::Action(Action::EquipWeapon(i))).1)),
            Item::AmmoPoolChoice=>{
                let pools=equipment::sampled_pools(self.player);
                let i=pools.iter().position(|p|Some(p.ammo)==self.pool_choice).unwrap_or(0);
                (pools.get(i).map_or_else(||if equipment::ammo_sample_ready(self.player){"No readable owned ammo types".into()}else{"Checking owned ammo types...".into()},|pool|format!("{} / {}: {}  < >",i+1,pools.len(),equipment::ammo_label(pool.ammo))),!pools.is_empty())
            },
            Item::AmmoPoolInfo=>(self.selected_pool().map_or("No readable owned ammo pool".into(),|p|format!("Sample reserve: {} / {} ({} owned)",p.amount,p.max,p.weapons)),false),
            Item::ReserveTarget=>(self.selected_reserve().map_or("Reserve amount: checking ammo types".into(),|(_,value,max)|format!("Reserve floor: {value} / {max}  < >")),self.selected_reserve().is_some()&&native::has_all(equipment::REQUIRED)),
            Item::ApplyReserve=>(self.selected_reserve().map_or("Apply selected reserve".into(),|(_,value,_)|format!("Raise reserve to at least {value}")),
                self.selected_reserve().is_some_and(|(ammo,value,max)|value>0&&self.selected_pool().is_some_and(|p|value>p.amount)
                    &&self.row(Item::Action(Action::RaiseAmmoPool(ammo,value,max))).1)),
            Item::MaxSelectedPool=>(self.selected_pool().map_or_else(||"Max selected ammo (sampled)".into(),|p|format!("Max selected ammo ({})",p.max)),
                self.selected_pool().is_some_and(|p|self.row(Item::Action(Action::RaiseAmmoPool(p.ammo,p.max,p.max))).1)),
            Item::SaveSlot|Item::LoadSlot|Item::ClearSlot=>{
                let (action,label)=match item {
                    Item::SaveSlot=>(Action::SavePosition(self.slot),"Save current position"),
                    Item::LoadSlot=>(Action::ReturnPosition(self.slot),"Teleport to selected location"),
                    _=>(Action::ClearPosition(self.slot),"Clear selected location"),
                };
                (label.into(),self.row(Item::Action(action)).1 && (matches!(item,Item::SaveSlot)||self.player.is_some_and(|p|teleport::has_saved(p,self.slot))))
            },
            Item::PositionInfo=>(teleport::sample_label(self.player),false),
            Item::WaypointInfo=>(self.waypoint_shown.map_or("Waypoint: waiting for sample".into(),|v|v.label()),false),
            Item::WaypointDistance=>(self.waypoint_shown.map_or("Distance: unavailable".into(),|v|v.distance_label()),false),
            Item::GoWaypoint|Item::ClearWaypoint=>{
                let go=matches!(item,Item::GoWaypoint);
                let label=if go{"Teleport to displayed waypoint"}else{"Clear displayed waypoint"};
                (label.into(),self.waypoint_shown.and_then(|v|v.key()).is_some_and(|key|
                    self.row(Item::Action(if go{Action::WaypointAt(key)}else{Action::ClearWaypoint(key)})).1))
            },
            Item::CoordStep=>(format!("Coordinate step: {} m  < >",teleport::STEPS[self.coord_step]),true),
            Item::CoordAxis(i)=>(format!("{}: {}  < >",if i==0{"X"}else{"Y"},self.xy().map_or("refresh first".into(),|xy|xy[usize::from(i)].to_string())),
                self.xy().is_some() && !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy()),
            Item::GoCoordinates=>self.coord_draft.map_or(("Adjust X/Y first".into(),false),|[x,y]|
                (format!("Teleport to {x}, {y} (ground)"),self.row(Item::Action(Action::Coordinates(x,y))).1)),
            Item::CashBalance=>(cash::balance_label(self.player),false),
            Item::CashState=>(cash::transaction_label(self.player),false),
            Item::CashStep=>(format!("Amount step: {}  < >",cash::amount_label(cash::GRANT_STEPS[self.cash_step])),true),
            Item::CashAmount=>(format!("Selected amount: {}  < >",cash::amount_label(self.cash_amount)),true),
            Item::GrantCashDraft=>self.row(Item::Action(Action::GrantCash(self.cash_amount))),
            Item::HealthInfo=>(trainer::sampled_health(self.player).map_or("Runtime health: refresh first".into(),|[current,max]|format!("Sampled health: {current} / {max}")),false),
            Item::HealthTarget=>(self.selected_health().map_or("Maximum health: refresh first".into(),|(value,_)|format!("Maximum health: {value}  < >")),self.selected_health().is_some()&&native::has_all(Action::SetMaxHealth(200,100).required())),
            Item::ApplyHealth=>(self.selected_health().map_or("Apply max health and refill".into(),|(value,_)|format!("Apply max health {value} and refill")),self.selected_health().is_some_and(|(value,expected)|trainer::valid_health_target(value)&&self.row(Item::Action(Action::SetMaxHealth(value,expected))).1)),
            Item::WeatherInfo=>(trainer::weather_label(self.player),false),
            Item::WeatherMetrics=>(trainer::weather_metrics_label(self.player),false),
            Item::WeatherRaw=>(trainer::weather_raw_label(self.player),false),
            Item::ClockInfo=>(trainer::sampled_clock(self.player).map_or("Game clock: waiting for sample".into(),|[h,min]|format!("Sampled game time: {h:02}:{min:02}")),false),
            Item::ClockHour=>(self.selected_clock().map_or("Selected hour: unavailable".into(),|[h,_]|format!("Selected hour: {h:02}  < >")),self.selected_clock().is_some()),
            Item::ClockMinute=>(self.selected_clock().map_or("Selected minute: unavailable".into(),|[_,min]|format!("Selected minute: {min:02}  < >")),self.selected_clock().is_some()),
            Item::ApplyClock=>self.clock_draft.map_or(("Adjust hour/minute first".into(),false),|[h,min]|(format!("Set game time to {h:02}:{min:02}"),self.row(Item::Action(Action::SetClock(h,min))).1)),
            Item::Level(i)=>{
                let max=self.player.map_or(stats::LEVEL_MAX,stats::level_max)[i as usize]+1;
                let label=self.level(i).map_or("refresh first".into(),|(value,expected)|{
                    if value!=expected {format!("{} -> {} / {max}",expected+1,value+1)}
                    else {format!("{} / {max}",expected+1)}
                });
                (format!("{}: {label}",stats::LEVEL_NAMES[i as usize]),
                    native::has_all(stats::fitness_editor_required(config::get().fitness_sync)) && self.level(i).is_some() && !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy())
            },
            Item::MaxFitness=>((if config::get().fitness_sync{"Max Gym levels + caps (test)"}else{"Max all saved levels (test)"}).into(),
                native::has_all(stats::fitness_editor_required(config::get().fitness_sync)) && self.all_levels().is_some() && !teleport::busy() && !cash::busy() && !acquisition::busy() && !spawn::busy() && !equipment::busy()),
            Item::AssistPreference(mode)=>(format!("{}: {}",mode.label(),if assist::preferred(mode){"ON"}else{"OFF"}),true),
            Item::AssistInterval(mode)=>(format!("{}: {} ms  < >",mode.interval_label(),config::assist_intervals()[mode.index()]),true),
            Item::ArmorStatus=>(acquisition::armor::stock_status(self.player).into(),false),
            Item::ArmorCount=>(acquisition::armor::stock_count_label(self.player),false),
            Item::VitalProfile=>(crate::armor_parts::profile_label().into(),false),
            Item::VitalPart(index)=>(crate::armor_parts::part_label(self.player,usize::from(index)),false),
            Item::ArmorDelta(index)=>(crate::armor_parts::comparison_part_label(self.player,usize::from(index)),false),
            Item::AssistSessionInfo=>(assist::session_label(self.player),false),
            Item::AssistTimingInfo=>(assist::timing_label(),false),
            Item::ApplyAssistProfile=>{
                let mask=config::selected_assists();
                (format!("Apply all preferences [{}/{}]",mask.count_ones(),config::ASSIST_KEYS.len()),
                    self.row(Item::Action(Action::ApplyAssistProfile(mask))).1)
            },
            Item::ResumeOnSwitch=>(format!("Resume on character switch: {}",if config::resume_on_switch(){"ON"}else{"OFF"}),config::profile_writable()),
            Item::SaveToggles=>(format!("Save preferences [{}]",config::profile_label()),config::profile_writable()),
            Item::AutoSync=>(format!("Auto sync: {}",if config::auto_sync(){"ON"}else{"OFF"}),config::profile_writable()),
            Item::ExportLog=>("Export diagnostics log".into(),true),
            Item::FitnessWarning=>((if config::get().fitness_sync{"Levels + caps; progression unverified"}else{"Saved stats only; live levels may differ"}).into(),false),
        }
    }
}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
const fn rgb(r:u32,g:u32,b:u32)->u32{r|(g<<8)|(b<<16)}
const TEXT:u32=rgb(240,242,250);
const MUTED:u32=rgb(153,161,182);
const DISABLED:u32=rgb(112,119,140);
const CYAN:u32=rgb(105,221,214);
const AMBER:u32=rgb(244,192,114);
#[derive(Clone,Copy)]
struct Palette{
    bg:u32,panel:u32,alternate:u32,line:u32,accent:u32,selected:u32,
    header:[[u32;3];2],stripe:[[u32;3];2],subtitle:u32,pill:u32,
}
impl Palette{
    fn for_theme(theme:config::Theme)->Self{
        match theme{
            config::Theme::Vice=>Self{
                bg:rgb(15,17,26),panel:rgb(24,27,40),alternate:rgb(27,30,44),
                line:rgb(44,48,64),accent:rgb(245,105,182),selected:rgb(59,34,65),
                header:[[60,30,61],[25,32,55]],stripe:[[249,117,185],[139,121,246]],
                subtitle:rgb(210,186,222),pill:rgb(29,34,48),
            },
            config::Theme::Midnight=>Self{
                bg:rgb(13,15,20),panel:rgb(23,25,32),alternate:rgb(28,30,38),
                line:rgb(44,47,58),accent:rgb(174,157,255),selected:rgb(49,43,78),
                header:[[35,33,50],[21,23,31]],stripe:[[174,157,255],[102,121,207]],
                subtitle:rgb(202,199,223),pill:rgb(29,32,43),
            },
            config::Theme::Classic=>Self{
                bg:rgb(16,21,30),panel:rgb(23,32,45),alternate:rgb(27,37,51),
                line:rgb(42,57,75),accent:rgb(106,185,244),selected:rgb(34,59,86),
                header:[[22,55,83],[19,32,52]],stripe:[[89,179,247],[103,211,219]],
                subtitle:rgb(183,209,234),pill:rgb(25,41,57),
            },
        }
    }
}
#[derive(Clone,Copy)]
struct Canvas{dc:HDC,scale:Scale}
fn rect(left:i32,top:i32,right:i32,bottom:i32)->RECT{RECT{left,top,right,bottom}}
fn paint_rect(canvas:Canvas,r:RECT,color:u32){
    let r=canvas.scale.bounds(r);
    let brush=unsafe{CreateSolidBrush(color)};
    if !brush.is_null(){unsafe{FillRect(canvas.dc,&r,brush);DeleteObject(brush as _);}}
}
fn text_in(canvas:Canvas,r:RECT,s:&str,color:u32,flags:u32){
    let mut r=canvas.scale.bounds(r);
    let mut v=wide(s);
    unsafe{SetTextColor(canvas.dc,color);DrawTextW(canvas.dc,v.as_mut_ptr(),(v.len()-1) as i32,&mut r,
        flags|DT_NOPREFIX|DT_END_ELLIPSIS);}
}
fn single(canvas:Canvas,r:RECT,s:&str,color:u32,align:u32){
    text_in(canvas,r,s,color,align|DT_SINGLELINE|DT_VCENTER);
}
struct Fonts{body:HFONT,strong:HFONT,title:HFONT,small:HFONT}
impl Fonts{
    fn new(scale:Scale)->Self{
        fn make(height:i32,weight:i32)->HFONT{
            let face=wide("Segoe UI");
            // DEFAULT_CHARSET, default precision, CLEARTYPE_QUALITY.
            unsafe{CreateFontW(-height,0,0,0,weight,0,0,0,1,0,0,5,0,face.as_ptr())}
        }
        Self{body:make(scale.px(15),400),strong:make(scale.px(15),600),
            title:make(scale.px(28),700),small:make(scale.px(12),500)}
    }
    fn select(dc:HDC,font:HFONT){
        let font=if font.is_null(){unsafe{GetStockObject(DEFAULT_GUI_FONT)}}else{font as _};
        if !font.is_null(){unsafe{SelectObject(dc,font);}}
    }
}
impl Drop for Fonts{
    fn drop(&mut self){
        for font in [self.body,self.strong,self.title,self.small]{
            if !font.is_null(){unsafe{DeleteObject(font as _);}}
        }
    }
}
// Off-screen frame, with direct-paint fallback and balanced GDI lifetimes.
fn buffered(dc:HDC,layout:Layout,draw:impl FnOnce(HDC)){
    let (width,height)=(layout.width(),layout.height());
    let memory=unsafe{CreateCompatibleDC(dc)};
    if memory.is_null(){draw(dc);return;}
    let bitmap=unsafe{CreateCompatibleBitmap(dc,width,height)};
    if bitmap.is_null(){unsafe{DeleteDC(memory);}draw(dc);return;}
    let old=unsafe{SelectObject(memory,bitmap as _)};
    if old.is_null()||old as isize == -1{
        unsafe{DeleteObject(bitmap as _);DeleteDC(memory);}
        draw(dc);return;
    }
    draw(memory);
    unsafe{
        BitBlt(dc,0,0,width,height,memory,0,0,SRCCOPY);
        SelectObject(memory,old);
        DeleteObject(bitmap as _);
        DeleteDC(memory);
    }
}
fn gradient(canvas:Canvas,r:RECT,a:[u32;3],b:[u32;3]){
    for i in 0..24{
        let color=[0,1,2].map(|c|(a[c]*(23-i)+b[c]*i)/23);
        let x=r.left+(r.right-r.left)*i as i32/24;
        let next=r.left+(r.right-r.left)*(i+1) as i32/24;
        paint_rect(canvas,rect(x,r.top,next,r.bottom),rgb(color[0],color[1],color[2]));
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum RowKind{Page,Back,Action,Adjust,Toggle,Info}
fn row_kind(item:Item)->RowKind{
    match item{
        Item::Page(_)=>RowKind::Page,
        Item::Back=>RowKind::Back,
        Item::AutoSync|Item::ResumeOnSwitch|Item::AssistPreference(_)|Item::Action(Action::ToggleAssist(_)|Action::TogglePlayerDamageProtection|
            Action::ToggleVehicleDamageProtection|Action::ToggleTyreProtection)=>RowKind::Toggle,
        Item::AssistInterval(_)|Item::Rank(_)|Item::RankStep|Item::Level(_)|Item::HealthTarget|Item::CashStep|Item::CashAmount|
        Item::ClockHour|Item::ClockMinute|Item::SeatChoice|Item::VehicleCategory|Item::VehicleChoice|
        Item::SpawnDistance|Item::AmmoPoolChoice|Item::ReserveTarget|Item::FirearmCategory|
        Item::FirearmChoice|Item::Slot|Item::CoordStep|Item::CoordAxis(_)=>RowKind::Adjust,
        Item::TrackerInfo|Item::FitnessWarning|Item::CashBalance|Item::CashState|Item::ClockInfo|Item::WeatherInfo|
        Item::WeatherMetrics|Item::WeatherRaw|Item::HealthInfo|Item::SeatCurrent|Item::SeatInfo|
        Item::VehicleModelInfo|Item::VehicleHealthInfo(_)|Item::VehicleSpeedInfo|Item::VehicleLockInfo|
        Item::VehicleDamageInfo|Item::SlotInfo|Item::StorageInfo|Item::PositionInfo|
        Item::WaypointInfo|Item::WaypointDistance|Item::FocusInfo(_)|Item::FocusContext(_)|Item::FirearmInfo|
        Item::AmmoPoolInfo|Item::InventoryState|Item::BulkAmmoStatus|Item::SpawnState|Item::ArmorStatus|Item::ArmorCount|Item::VitalProfile|Item::VitalPart(_)|Item::ArmorDelta(_)|Item::AssistSessionInfo|Item::AssistTimingInfo=>RowKind::Info,
        _=>RowKind::Action,
    }
}
fn row_parts(kind:RowKind,label:&str)->(String,Option<String>){
    let clean=label.replace("  < >","");
    if kind==RowKind::Page{return (clean.trim_end_matches('>').trim_end().to_owned(),None);}
    if matches!(kind,RowKind::Adjust|RowKind::Toggle|RowKind::Info){
        if let Some((name,value))=clean.split_once(": "){
            if !name.is_empty()&&!value.is_empty(){return (name.to_owned(),Some(value.to_owned()));}
        }
    }
    if let Some((name,state))=clean.rsplit_once(" ["){
        if let Some(state)=state.strip_suffix(']'){
            return (name.to_owned(),Some(state.to_owned()));
        }
    }
    (clean,None)
}
fn adjust_click(x:i32,scale:Scale)->Option<i32>{
    let right=WIDTH-INSET-9;
    if (scale.px(right-45)..scale.px(right)).contains(&x){
        Some(if x<scale.px(right-23){-1}else{1})
    }else{None}
}
fn paint_row(canvas:Canvas,fonts:&Fonts,palette:Palette,item:Item,label:&str,available:bool,selected:bool,r:RECT,index:usize){
    let dc=canvas.dc;
    let kind=row_kind(item);
    let r=rect(r.left,r.top+1,r.right,r.bottom-1);
    let base=if selected{palette.selected}else if index%2==0{palette.panel}else{palette.alternate};
    paint_rect(canvas,r,base);
    if selected{paint_rect(canvas,rect(r.left,r.top,r.left+3,r.bottom),palette.accent);}
    let (name,value)=row_parts(kind,label);
    let color=if kind==RowKind::Info{MUTED}else if !available{DISABLED}
        else if label.starts_with("CONFIRM "){AMBER}else{TEXT};
    let marker=match kind{RowKind::Info=>"•",RowKind::Page=>"›",RowKind::Back=>"‹",_=>"·"};
    Fonts::select(dc,fonts.strong);
    single(canvas,rect(r.left+5,r.top,r.left+22,r.bottom),marker,
        if selected{palette.accent}else if available{MUTED}else{DISABLED},DT_CENTER);
    let left=r.left+25;
    let right=r.right-9;
    let is_adjust=kind==RowKind::Adjust;
    let end=if is_adjust{right-49}else if matches!(kind,RowKind::Page|RowKind::Back){right-22}else{right};
    Fonts::select(dc,if selected{fonts.strong}else{fonts.body});
    if kind==RowKind::Toggle&&value.as_deref().is_some_and(|v|matches!(v,"ON"|"OFF"|"?")){
        let state=value.as_deref().unwrap_or("?");
        let badge=rect(end-58,r.top+5,end,r.bottom-5);
        let bg=if !available{palette.line}else if state=="ON"{rgb(30,75,73)}else{rgb(45,48,63)};
        paint_rect(canvas,badge,bg);
        single(canvas,rect(left,r.top,badge.left-9,r.bottom),&name,color,0);
        Fonts::select(dc,fonts.small);
        single(canvas,badge,state,if available&&state=="ON"{CYAN}else{MUTED},DT_CENTER);
    }else if let Some(value)=value{
        // Non-overlapping columns, with ellipsis for unusually long values.
        let value_w=(value.chars().count() as i32*8+12).clamp(64,(end-left-100).max(64));
        let split=end-value_w;
        single(canvas,rect(left,r.top,split-9,r.bottom),&name,color,0);
        let vcolor=if !available&&kind!=RowKind::Info{DISABLED}
            else if kind==RowKind::Info{TEXT}else if selected{palette.accent}else{CYAN};
        single(canvas,rect(split,r.top,end,r.bottom),&value,vcolor,DT_RIGHT);
    }else{single(canvas,rect(left,r.top,end,r.bottom),&name,color,0);}
    if is_adjust{
        let c=if available{if selected{palette.accent}else{MUTED}}else{DISABLED};
        single(canvas,rect(right-45,r.top,right-23,r.bottom),"‹",c,DT_CENTER);
        single(canvas,rect(right-23,r.top,right,r.bottom),"›",c,DT_CENTER);
    }else if matches!(kind,RowKind::Page|RowKind::Back){
        single(canvas,rect(right-19,r.top,right,r.bottom),if kind==RowKind::Back{"‹"}else{"›"},
            if selected{palette.accent}else{MUTED},DT_CENTER);
    }
}
fn paint_menu(dc:HDC,n:&Nav,layout:Layout,fonts:&Fonts){
    let canvas=Canvas{dc,scale:layout.scale};
    let palette=Palette::for_theme(config::get().theme);
    let stock=unsafe{GetStockObject(DEFAULT_GUI_FONT)};
    let previous=if stock.is_null(){stock}else{unsafe{SelectObject(dc,stock)}};
    unsafe{SetBkMode(dc,TRANSPARENT as i32);}
    paint_rect(canvas,rect(0,0,WIDTH,layout.logical_height()),palette.bg);
    gradient(canvas,rect(0,0,WIDTH,64),palette.header[0],palette.header[1]);
    gradient(canvas,rect(0,0,WIDTH,4),palette.stripe[0],palette.stripe[1]);
    Fonts::select(dc,fonts.title);
    single(canvas,rect(16,7,WIDTH-128,44),"VC MENU VI",TEXT,0);
    Fonts::select(dc,fonts.small);
    single(canvas,rect(17,42,WIDTH-130,63),"STORY MODE  /  NATIVE TRAINER",palette.subtitle,0);
    let player=n.player.map_or("WAITING",native::Player::name);
    let pill=rect(WIDTH-112,17,WIDTH-15,44);
    paint_rect(canvas,pill,palette.pill);
    paint_rect(canvas,rect(pill.left+8,pill.top+11,pill.left+13,pill.top+16),if n.player.is_some(){CYAN}else{AMBER});
    single(canvas,rect(pill.left+17,pill.top,pill.right-4,pill.bottom),&player.to_uppercase(),if n.player.is_some(){CYAN}else{MUTED},DT_CENTER);
    single(canvas,rect(16,65,WIDTH-16,86),&native::state(),MUTED,0);
    paint_rect(canvas,rect(INSET,88,WIDTH-INSET,112),palette.panel);
    Fonts::select(dc,fonts.strong);
    single(canvas,rect(17,88,WIDTH-86,112),n.page.name(),TEXT,0);
    Fonts::select(dc,fonts.small);
    single(canvas,rect(WIDTH-83,88,WIDTH-17,112),&format!("{:02} / {:02}",n.selected+1,layout.rows),palette.accent,DT_RIGHT);
    let context=if n.page==Page::Home{config::warning().map(str::to_owned)}
        else if n.page==Page::VehicleProtection{n.lock_shown.map(|v|v.target_label())}
        else{None};
    let context=context.unwrap_or_else(||n.page.parent().map_or("MAIN MENU  /  SELECT CATEGORY".into(),
        |parent|format!("{}  /  {}",parent.name(),n.page.name())));
    single(canvas,rect(17,112,WIDTH-17,FIRST),&context,MUTED,0);
    for (i,item) in items(n.page).iter().copied().enumerate(){
        let (label,available)=n.row(item);
        paint_row(canvas,fonts,palette,item,&label,available,i==n.selected,layout.row(i),i);
    }
    let bottom=layout.bottom();
    paint_rect(canvas,rect(INSET,bottom+7,WIDTH-INSET,bottom+62),palette.panel);
    paint_rect(canvas,rect(INSET,bottom+7,WIDTH-INSET,bottom+8),palette.line);
    Fonts::select(dc,fonts.small);
    single(canvas,rect(18,bottom+9,WIDTH-18,bottom+25),"STATUS",palette.accent,0);
    text_in(canvas,rect(18,bottom+26,WIDTH-18,bottom+61),&native::message(),TEXT,DT_WORDBREAK);
    let [toggle,up,down,left,right,confirm,back]=config::get().keys.map(config::key_label);
    single(canvas,rect(16,bottom+65,WIDTH-16,bottom+81),
        &format!("{up}/{down} Navigate    {left}/{right} Adjust    {confirm} Select"),MUTED,DT_CENTER);
    single(canvas,rect(16,bottom+81,WIDTH-16,bottom+98),&format!("{back} Back    {toggle} Close"),MUTED,DT_CENTER);
    if !previous.is_null()&&previous as isize != -1{unsafe{SelectObject(dc,previous);}}
}
unsafe extern "system" fn wndproc(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM)->LRESULT {
    match msg {
        WM_MOUSEACTIVATE=>MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND=>1,
        WM_LBUTTONDOWN=>{
            let host=MOUSE_HOST.with(Cell::get);
            let current=foreground_game(hwnd).map_or(0,|(window,_)|window as usize);
            let mut n=NAV.lock().unwrap_or_else(|e|e.into_inner());
            if host==0||current!=host||unsafe{IsWindowVisible(hwnd)}==0{
                n.confirmation.clear();
                return 0;
            }
            let x=(l as u32 as u16 as i16) as i32;
            let y=((l as u32>>16) as u16 as i16) as i32;
            let page=n.page;
            let player=n.player;
            n.sync();
            if n.page!=page||n.player!=player{
                // Do not apply a click drawn for a different page/player.
                n.confirmation.clear();
                unsafe{InvalidateRect(hwnd,std::ptr::null(),0);}
                return 0;
            }
            let layout=Layout::configured(items(n.page).len());
            // Refuse a click queued for a page/player not actually painted.
            if PAINTED.with(Cell::get)!=Some(Painted{page:n.page,player:n.player,layout}){
                n.confirmation.clear();
                unsafe{InvalidateRect(hwnd,std::ptr::null(),0);}
                return 0;
            }
            if let Some(selected)=layout.hit(x,y){
                if selected!=n.selected{n.confirmation.clear();}
                n.selected=selected;
                let item=items(n.page)[selected];
                if let Some(d)=adjust_click(x,layout.scale).filter(|_|row_kind(item)==RowKind::Adjust){
                    if n.row(item).1{n.adjust(d);}
                }else{n.activate();}
                unsafe{InvalidateRect(hwnd,std::ptr::null(),0);}
            }
            0
        },
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default();
            let dc=unsafe { BeginPaint(hwnd,&mut ps) };
            if !dc.is_null() {
                let mut n=NAV.lock().unwrap_or_else(|e|e.into_inner());
                n.sync();
                if n.page==Page::VehicleSeats{
                    let sample=trainer::sampled_seats(n.player);
                    n.seats.show(sample);
                }
                n.lock_shown=if n.page==Page::VehicleProtection{
                    trainer::sampled_protection(n.player,trainer::ProtectionScope::Vehicle)
                }else{None};
                n.tracker_shown=if n.page==Page::VehicleTracker{crate::extras::sampled_tracker(n.player)}else{None};
                n.waypoint_shown=if n.page==Page::WaypointManager{teleport::sampled_waypoint(n.player)}else{None};
                let layout=Layout::configured(items(n.page).len());
                FONTS.with(|fonts|{
                    let fonts=fonts.get_or_init(||Fonts::new(layout.scale));
                    buffered(dc,layout,|surface|paint_menu(surface,&n,layout,fonts));
                });
                PAINTED.with(|p|p.set(Some(Painted{page:n.page,player:n.player,layout})));
            }
            unsafe { EndPaint(hwnd,&ps); }
            0
        },
        _=>unsafe { DefWindowProcW(hwnd,msg,w,l) },
    }
}
fn foreground_game(menu:HWND)->Option<(HWND,RECT)> {
    let hwnd=unsafe { GetForegroundWindow() };
    if hwnd.is_null() || hwnd==menu { return None; }
    let mut pid=0;
    unsafe { GetWindowThreadProcessId(hwnd,&mut pid); }
    if pid!=unsafe { GetCurrentProcessId() } || unsafe { IsIconic(hwnd) }!=0 { return None; }
    let mut r=RECT::default();
    // Keep the host identity/foreground checks; permit the smaller
    // configured menu in a smaller window without changing the game DPI.
    if unsafe { GetWindowRect(hwnd,&mut r) }==0
        || r.right-r.left<420.min(Scale(config::get().scale_percent).px(WIDTH))
        || r.bottom-r.top<200 { return None; }
    Some((hwnd,r))
}
// Repeat directional navigation only, never confirmation, back or toggle.
#[derive(Clone,Copy)]
struct RepeatSettings{enabled:bool,delay:Duration,interval:Duration}
impl From<config::Settings> for RepeatSettings{
    fn from(cfg:config::Settings)->Self{
        Self{enabled:cfg.repeat_navigation,delay:Duration::from_millis(u64::from(cfg.repeat_delay_ms)),
            interval:Duration::from_millis(u64::from(cfg.repeat_interval_ms))}
    }
}
#[derive(Default)]
struct KeyRepeat { next:Option<Instant> }
impl KeyRepeat{
    fn update(&mut self,now:Instant,held:bool,pressed:bool,active:bool,settings:RepeatSettings)->bool{
        if !active{self.next=None;return false;}
        // A quick tap can arrive complete between ticks. Disabled repeat
        // still permits one navigation step for each fresh press.
        if pressed{self.next=(held&&settings.enabled).then_some(now+settings.delay);return true;}
        if !held||!settings.enabled{self.next=None;return false;}
        if self.next.is_some_and(|next|now>=next){
            self.next=Some(now+settings.interval);
            return true;
        }
        false
    }
}
pub(crate) fn run(module:usize) {
    let cfg=config::get();
    let repeat_settings=RepeatSettings::from(cfg);
    let class=wide("VCMenuVI.Trainer");
    let title=wide("VC Menu VI");
    let wc=WNDCLASSW {
        lpfnWndProc:Some(wndproc),hInstance:module as _,
        hCursor:unsafe { LoadCursorW(std::ptr::null_mut(),IDC_ARROW) },
        lpszClassName:class.as_ptr(),..Default::default()
    };
    if unsafe { RegisterClassW(&wc) }==0 { return; }
    let initial=Layout::configured(MAX_ROWS);
    let hwnd=unsafe { CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE,
        class.as_ptr(),title.as_ptr(),WS_POPUP,30,30,initial.width(),initial.height(),
        std::ptr::null_mut(),std::ptr::null_mut(),module as _,std::ptr::null()) };
    if hwnd.is_null() { return; }
    let mut location_file=teleport::LocationFile::load();
    let mut profile_file=config::ProfileFile::load();
    let capture=input::KeyboardCapture::start(module);
    let mut using_capture=capture.as_ref().is_some_and(|c|c.available());
    let mut down=[false;7];
    let mut repeat:[KeyRepeat;4]=std::array::from_fn(|_|KeyRepeat::default());
    let mut was_active=false;
    let mut previous_host=None;
    let mut open=false;
    let mut shown=false;
    let mut location=None;
    let mut refresh=std::time::Instant::now();
    // Only report hosted startup complete once the window and its UI
    // state exist. No native discovery has been requested here.
    #[cfg(feature="hosted-mod")]
    crate::dxgi::hosted_ui_ready();
    loop {
        let mut msg=MSG::default();
        while unsafe { PeekMessageW(&mut msg,std::ptr::null_mut(),0,0,PM_REMOVE) }!=0 {
            if msg.message==WM_QUIT { MOUSE_HOST.with(|v|v.set(0));trainer::protection_interest(None);acquisition::browser_interest(None);equipment::ammo_interest(None);stats::read_interest(None);if let Some(file)=location_file.as_mut(){file.flush();} if let Some(file)=profile_file.as_mut(){file.flush();} return; }
            unsafe { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
        let foreground=foreground_game(hwnd);
        let host=foreground.map(|(window,_)|window);
        let mut edges=[false;7];
        let same_host=host.is_some()&&host==previous_host;
        if !same_host{
            MOUSE_HOST.with(|v|v.set(0));
            PAINTED.with(|p|p.set(None));
            let mut n=NAV.lock().unwrap_or_else(|e|e.into_inner());
            n.confirmation.clear();n.seats=SeatSelection::new();n.lock_shown=None;n.tracker_shown=None;n.waypoint_shown=None;
        }
        let mut poll_modified=false;
        if let Some(capture)=capture.as_ref().filter(|c|c.available()){
            capture.context(host,open);
            (edges,down)=capture.take();
            using_capture=true;
        }else{
            // Preserve the old polling path if hook installation failed or
            // capture was explicitly disabled before launch. Rebase the held
            // states on focus changes or modifiers; no shortcut activation.
            poll_modified=input::modified();
            for (i,k) in cfg.keys.into_iter().enumerate(){
                let held=(unsafe{GetAsyncKeyState(i32::from(k))} as u16&0x8000)!=0;
                edges[i]=same_host&&!poll_modified&&!using_capture&&held&&!down[i];
                down[i]=held;
            }
            using_capture=false;
        }
        let active=foreground.is_some()&&open;
        let now=Instant::now();
        // A held arrow from outside the menu must be released before it
        // can navigate. No accumulated repeats after a stalled UI tick.
        for (i,key) in repeat.iter_mut().enumerate(){
            edges[i+1]=key.update(now,down[i+1],edges[i+1],active&&was_active&&same_host&&!poll_modified&&!edges[0]&&!edges[5]&&!edges[6],repeat_settings);
        }
        if foreground.is_some() {
            if edges[0] {
                open=!open;
                PAINTED.with(|p|p.set(None));
                {let mut n=NAV.lock().unwrap_or_else(|e|e.into_inner());n.confirmation.clear();n.seats=SeatSelection::new();n.lock_shown=None;n.tracker_shown=None;n.waypoint_shown=None;}
                if open { native::request_init(); }
            }
            if open {
                let mut n=NAV.lock().unwrap_or_else(|e|e.into_inner());
                n.sync();
                // Process one intent per tick: Back and confirm take priority.
                if edges[0] {
                    // Opening the menu must not also execute a selected action.
                } else if !was_active||!same_host {
                    // Ignore an action edge arriving on the focus transition.
                } else if edges[6] { if n.page==Page::Home {open=false;n.confirmation.clear();} else {n.back();} }
                else if edges[5] {
                    if foreground_game(hwnd).map(|(window,_)|window)==host{n.activate();}
                    else{n.confirmation.clear();}
                }
                else if edges[1] { n.move_by(-1); }
                else if edges[2] { n.move_by(1); }
                else if edges[3] { n.adjust(-1); }
                else if edges[4] { n.adjust(1); }
            }
        }
        was_active=foreground.is_some()&&open;
        previous_host=host;
        if let Some(capture)=capture.as_ref(){capture.context(host,open);}
        // Lease read-only native sampling only while the matching page is
        // visible. The script thread expires interest if the UI stalls.
        let (scope,weapon,ammo,read)=if foreground.is_some()&&open{
            let n=NAV.lock().unwrap_or_else(|e|e.into_inner());
            let weapon=if n.page==Page::WeaponCatalog{n.player.zip(n.selected_weapon())}else{None};
            let ammo=if n.page==Page::AmmoPools{n.player}else{None};
            (n.page.protection_scope(),weapon,ammo,n.player.zip(n.page.read_scope()))
        }else{(None,None,None,None)};
        trainer::protection_interest(scope);
        acquisition::browser_interest(weapon);
        equipment::ammo_interest(ammo);
        stats::read_interest(read);
        MOUSE_HOST.with(|v|v.set(if open{host.map_or(0,|window|window as usize)}else{0}));
        if let Some((_,r))=foreground.filter(|_|open) {
            let layout={let n=NAV.lock().unwrap_or_else(|e|e.into_inner());Layout::configured(items(n.page).len())};
            let pos=layout.position(r,cfg.anchor);
            let changed=!shown||location!=Some(pos);
            if changed{
                PAINTED.with(|p|p.set(None));
                if unsafe{SetWindowPos(hwnd,HWND_TOPMOST,pos.0,pos.1,layout.width(),pos.2,SWP_NOACTIVATE|SWP_SHOWWINDOW)}!=0{
                    shown=true;location=Some(pos);
                }
            }
            if changed||edges.iter().any(|e|*e)||refresh.elapsed()>=Duration::from_millis(200){
                unsafe { InvalidateRect(hwnd,std::ptr::null(),0); }
                refresh=std::time::Instant::now();
            }
        } else if shown {
            PAINTED.with(|p|p.set(None));
            {let mut n=NAV.lock().unwrap_or_else(|e|e.into_inner());n.confirmation.clear();}
            unsafe { ShowWindow(hwnd,SW_HIDE); } shown=false;
        }
        if let Some(file)=location_file.as_mut(){file.flush();}
        if let Some(file)=profile_file.as_mut(){file.flush();}
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod config_menu_tests{
    use super::*;
    fn confirmation_player(character:u32)->native::Player{
        native::Player{ped:native::Guid([u64::from(character),1]),index:0,character}
    }
    #[test] fn confirmation_requires_same_action_player_and_unexpired_window(){
        let now=Instant::now();
        let timeout=Duration::from_secs(5);
        let p=confirmation_player(1);
        let other=confirmation_player(2);
        let a=Action::SpawnVehicle(0,10);
        let b=Action::SpawnVehicle(0,15);
        let w=Action::AcquireWeapon(0);
        let mut gate=Confirmation::new();
        assert!(!gate.press(p,a,now,timeout,true));
        assert!(gate.matches(Some(p),a,now,timeout));
        assert!(!gate.matches(Some(p),b,now,timeout));
        assert!(!gate.matches(Some(other),a,now,timeout));
        assert!(!gate.matches(Some(p),w,now,timeout));
        assert!(!gate.press(p,b,now+Duration::from_secs(1),timeout,true));
        assert!(gate.press(p,b,now+Duration::from_secs(2),timeout,true));
        assert!(gate.pending.is_none());
        assert!(!gate.press(p,w,now,timeout,true));
        assert!(!gate.press(other,w,now+Duration::from_secs(1),timeout,true));
        assert!(!gate.press(other,w,now+Duration::from_secs(6),timeout,true));
        gate.expire(now+Duration::from_secs(11),timeout);
        assert!(gate.pending.is_none());
    }
    #[test] fn single_confirmation_and_explicit_cancel_never_reuse_old_arm(){
        let now=Instant::now();
        let timeout=Duration::from_secs(2);
        let p=confirmation_player(1);
        let a=Action::AcquireWeapon(1);
        let mut gate=Confirmation::new();
        assert!(!gate.press(p,a,now,timeout,true));
        gate.clear();
        assert!(!gate.press(p,a,now,timeout,true));
        assert!(gate.press(p,a,now,timeout,false));
        assert!(gate.pending.is_none());
        assert!(gate.press(p,a,now,timeout,false));
        assert!(!gate.press(p,a,now,timeout,true));
    }
    #[test] fn arrow_repeat_is_delayed_bounded_and_requires_new_press(){
        let mut key=KeyRepeat::default();
        let start=Instant::now();
        let settings=RepeatSettings::from(config::Settings::default());
        assert!(key.update(start,false,true,true,settings));
        assert!(!key.update(start,true,false,true,settings));
        assert!(key.update(start,true,true,true,settings));
        assert!(!key.update(start+Duration::from_millis(349),true,false,true,settings));
        assert!(key.update(start+settings.delay,true,false,true,settings));
        assert!(!key.update(start+settings.delay,true,false,true,settings));
        assert!(key.update(start+Duration::from_secs(2),true,false,true,settings));
        assert!(!key.update(start+Duration::from_secs(2),true,false,true,settings));
        assert!(!key.update(start+Duration::from_secs(3),true,false,false,settings));
        assert!(!key.update(start+Duration::from_secs(4),true,false,true,settings));
        assert!(!key.update(start+Duration::from_secs(5),false,false,true,settings));
        assert!(key.update(start+Duration::from_secs(6),true,true,true,settings));
    }
    #[test] fn custom_repeat_timing_and_single_step_mode(){
        let mut key=KeyRepeat::default();
        let start=Instant::now();
        let ms=Duration::from_millis;
        let settings=RepeatSettings::from(config::Settings{repeat_delay_ms:500,repeat_interval_ms:120,..config::Settings::default()});
        assert!(key.update(start,true,true,true,settings));
        assert!(!key.update(start+ms(499),true,false,true,settings));
        assert!(key.update(start+ms(500),true,false,true,settings));
        assert!(!key.update(start+ms(619),true,false,true,settings));
        assert!(key.update(start+ms(620),true,false,true,settings));
        let off=RepeatSettings{enabled:false,..settings};
        assert!(key.update(start+ms(800),true,true,true,off));
        assert!(!key.update(start+ms(2000),true,false,true,off));
        assert!(key.update(start+ms(2100),false,true,true,off));
    }
    #[test] fn back_restores_submenu_entry_at_every_depth(){
        for (parent,rows) in [
            (Page::Home,HOME),(Page::Player,PLAYER),(Page::Law,LAW_ROWS),(Page::VehicleTracker,VEHICLE_TRACKER),(Page::BodyArmor,BODY_ARMOR),(Page::ArmorParts,ARMOR_PARTS),(Page::ArmorComparison,ARMOR_COMPARISON),(Page::ArmorInventory,ARMOR_INVENTORY),(Page::InventoryItems,INVENTORY_ITEMS),(Page::Consumables,CONSUMABLES),(Page::Assists,ASSISTS),(Page::AssistProfile,ASSIST_PROFILE),(Page::AssistSession,ASSIST_SESSION),(Page::VehicleAssistSession,ASSIST_SESSION),(Page::AssistIntervals,ASSIST_INTERVALS),(Page::VehicleIntervals,VEHICLE_INTERVALS),(Page::Statistics,STATS),(Page::Fitness,FITNESS),
            (Page::Vehicle,VEHICLE),(Page::VehicleMaintenance,VEHICLE_MAINTENANCE),(Page::VehicleAssists,VEHICLE_ASSISTS),(Page::VehicleAssistProfile,VEHICLE_ASSIST_PROFILE),(Page::VehicleProtection,VEHICLE_PROTECTION),(Page::VehicleSpawn,VEHICLE_SPAWN),
            (Page::Teleport,TELEPORT),(Page::Equipment,EQUIPMENT),
            (Page::World,WORLD),(Page::Weather,WEATHER),(Page::Experiments,EXPERIMENTS),
        ]{
            for (index,item) in rows.iter().enumerate(){
                if let Item::Page(child)=*item{
                    assert_eq!(child.parent(),Some(parent));
                    assert_eq!(return_selection(rows,child),index);
                }
            }
        }
        assert_eq!(Page::Home.parent(),None);
        assert_eq!(return_selection(VEHICLE,Page::VehicleStatus),7);
        assert_eq!(return_selection(VEHICLE_PROTECTION,Page::VehicleSeats),7);
        assert!(matches!(VEHICLE_PROTECTION[4],Item::Action(Action::SuppressVehicleAlarm(None))));
        assert!(matches!(VEHICLE_PROTECTION[5],Item::Action(Action::BypassVehicleAccess(false,None))));
        assert!(matches!(VEHICLE_PROTECTION[6],Item::Action(Action::BypassVehicleAccess(true,None))));
        assert!(VEHICLE_MAINTENANCE.iter().any(|i|matches!(i,Item::Action(Action::ToggleVehicleDamageProtection))));
        assert!(VEHICLE_MAINTENANCE.iter().any(|i|matches!(i,Item::Action(Action::ToggleTyreProtection))));
        assert_eq!(Page::VehicleMaintenance.protection_scope(),Some(trainer::ProtectionScope::Vehicle));
        assert_eq!(VEHICLE.len(),MAX_ROWS);
        assert_eq!(return_selection(VEHICLE,Page::VehicleAssists),4);
        assert!(VEHICLE_ASSISTS.iter().any(|i|matches!(i,Item::Action(Action::StopAssists))));
        assert!(VEHICLE_ASSISTS.iter().any(|i|matches!(i,Item::Page(Page::VehicleAssistProfile))));
        assert!(VEHICLE_ASSIST_PROFILE.iter().any(|i|matches!(i,Item::ExportLog)));
        assert_eq!(VEHICLE_ASSISTS.len(),MAX_ROWS);
        for mode in [assist::Mode::VehicleUnlock,assist::Mode::VehicleAlarm,assist::Mode::VehicleKeys,assist::Mode::VehicleHotwire,assist::Mode::VehicleStart,assist::Mode::VehicleRepair]{
            assert_eq!(VEHICLE_ASSISTS.iter().filter(|i|matches!(i,Item::Action(Action::ToggleAssist(m)) if *m==mode)).count(),1);
            assert!(!VEHICLE.iter().chain(VEHICLE_MAINTENANCE).any(|i|matches!(i,Item::Action(Action::ToggleAssist(m)) if *m==mode)));
        }
        assert_eq!(VEHICLE_PROTECTION.len(),MAX_ROWS);
        assert!(VEHICLE_MAINTENANCE.iter().any(|i|matches!(i,Item::Action(Action::StopEngine))));
        assert!(VEHICLE_MAINTENANCE.iter().any(|i|matches!(i,Item::Action(Action::CloseVehicleDoors))));
        assert_eq!(return_selection(VEHICLE,Page::VehicleProtection),5);
        assert_eq!(return_selection(VEHICLE,Page::VehicleSpawn),6);
        assert_eq!(return_selection(HOME,Page::Vehicle),2);
    }
    #[test] fn back_uses_filtered_experiment_indices(){
        let cfg=config::Settings{focus:true,weapon_acquisition:true,..config::Settings::experiments_off()};
        let rows:Vec<_>=EXPERIMENTS.iter().copied().filter(|&i|visible(i,cfg)).collect();
        assert_eq!(return_selection(&rows,Page::FocusTest),0);
        assert_eq!(return_selection(EQUIPMENT,Page::WeaponCatalog),4);
        let stats_on=config::Settings{fitness_saved:true,..cfg};
        let stat_rows:Vec<_>=STATS.iter().copied().filter(|&i|visible(i,stats_on)).collect();
        assert_eq!(return_selection(&stat_rows,Page::Fitness),6);
        assert!(stat_rows.iter().any(|i|matches!(i,Item::Page(Page::Fitness))));
        assert!(!rows.iter().any(|i|matches!(i,Item::Page(Page::Fitness))));
    }
    #[test] fn live_read_scope_matches_only_relevant_pages(){
        for (page,scope) in [
            (Page::Statistics,stats::ReadScope::Capacity),
            (Page::CapacityTools,stats::ReadScope::Capacity),
            (Page::VehicleStatus,stats::ReadScope::VehicleStatus),
            (Page::VehicleSeats,stats::ReadScope::Seats),
            (Page::World,stats::ReadScope::Clock),
            (Page::Weather,stats::ReadScope::Weather),
            (Page::WeatherTest,stats::ReadScope::Weather),
            (Page::Cash,stats::ReadScope::Cash),
            (Page::Coordinates,stats::ReadScope::Position),
            (Page::WaypointManager,stats::ReadScope::Waypoint),
        ]{assert_eq!(page.read_scope(),Some(scope));}
        for page in [Page::Home,Page::Vehicle,Page::VehicleSpawn,Page::Fitness,Page::Equipment]{
            assert_eq!(page.read_scope(),None);
        }
    }
    #[test] fn empty_seat_selection_cannot_confirm(){
        let mut selection=SeatSelection::new();
        selection.choose(1);
        selection.show(None);
        assert!(selection.confirmed_action().is_none());
        assert_eq!(selection.slot,0);
    }
    #[test] fn layout_resizes_and_hit_tests_only_visible_rows(){
        let short=Layout::new(4,Scale(100));
        let full=Layout::new(MAX_ROWS,Scale(100));
        assert_eq!(full.height(),MAX_HEIGHT);
        assert_eq!(full.height()-short.height(),5*ROW);
        assert_eq!(short.hit(INSET,FIRST),Some(0));
        assert_eq!(short.hit(WIDTH-INSET-1,FIRST+ROW-1),Some(0));
        assert_eq!(short.hit(INSET,FIRST+ROW),Some(1));
        assert_eq!(short.hit(INSET,short.bottom()-1),Some(3));
        assert_eq!(short.hit(INSET-1,FIRST),None);
        assert_eq!(short.hit(WIDTH-INSET,FIRST),None);
        assert_eq!(short.hit(INSET,FIRST-1),None);
        assert_eq!(short.hit(INSET,short.bottom()),None);
        let host=rect(100,50,1000,900);
        let (x,y,h)=full.position(host,config::Anchor::Left);
        assert!(x>=host.left&&x+WIDTH<=host.right&&y>=host.top&&y+h<=host.bottom);
        let small=rect(100,50,520,250);
        assert_eq!(full.position(small,config::Anchor::Left),(100,50,MAX_HEIGHT));
        assert_eq!(full.position(small,config::Anchor::Right),(100,50,MAX_HEIGHT));
    }
    #[test] fn scaled_boundaries_and_arrow_cells_match_paint(){
        // All 76 permitted integer scales, including fractional row heights.
        for percent in 75..=150{
            let scale=Scale(percent);
            let layout=Layout::new(MAX_ROWS,scale);
            assert_eq!(layout.width(),scale.px(WIDTH));
            assert_eq!(layout.height(),scale.px(MAX_HEIGHT));
            for i in 0..MAX_ROWS{
                let r=scale.bounds(layout.row(i));
                assert_eq!(layout.hit(r.left,r.top),Some(i));
                assert_eq!(layout.hit(r.right-1,r.bottom-1),Some(i));
                assert_eq!(layout.hit(r.left-1,r.top),None);
                assert_eq!(layout.hit(r.right,r.top),None);
                if i+1<MAX_ROWS{assert_eq!(layout.hit(r.left,r.bottom),Some(i+1));}
                else{assert_eq!(layout.hit(r.left,r.bottom),None);}
            }
            let right=WIDTH-INSET-9;
            let l=scale.px(right-45);
            let mid=scale.px(right-23);
            let r=scale.px(right);
            assert_eq!(adjust_click(l-1,scale),None);
            assert_eq!(adjust_click(l,scale),Some(-1));
            assert_eq!(adjust_click(mid-1,scale),Some(-1));
            assert_eq!(adjust_click(mid,scale),Some(1));
            assert_eq!(adjust_click(r-1,scale),Some(1));
            assert_eq!(adjust_click(r,scale),None);
            let host=rect(-1800,20,0,1000);
            let (left,y,h)=layout.position(host,config::Anchor::Left);
            let (right,_,_)=layout.position(host,config::Anchor::Right);
            assert!(left>=host.left&&right>left&&right+layout.width()<=host.right);
            assert!(y>=host.top&&y+h<=host.bottom);
        }
    }
    #[test] fn themes_have_distinct_accents_and_legible_state_colors(){
        let palettes=[config::Theme::Vice,config::Theme::Midnight,config::Theme::Classic].map(Palette::for_theme);
        for p in palettes{
            assert_ne!(p.bg,p.panel);
            assert_ne!(p.panel,p.selected);
            assert_ne!(p.accent,p.selected);
            assert_ne!(p.accent,TEXT);
        }
        assert_ne!(palettes[0].accent,palettes[1].accent);
        assert_ne!(palettes[0].accent,palettes[2].accent);
        assert_ne!(palettes[1].accent,palettes[2].accent);
    }
    #[test] fn row_presentation_distinguishes_controls_and_readouts(){
        assert_eq!(row_kind(Item::Page(Page::Player)),RowKind::Page);
        assert_eq!(row_kind(Item::Rank(0)),RowKind::Adjust);
        assert_eq!(row_kind(Item::WeatherInfo),RowKind::Info);
        assert_eq!(row_kind(Item::Action(Action::ToggleAssist(assist::Mode::Ammo))),RowKind::Toggle);
        assert_eq!(row_kind(Item::AutoSync),RowKind::Toggle);
        assert_eq!(row_kind(Item::SaveToggles),RowKind::Action);
        assert!(ASSIST_PROFILE.iter().any(|i|matches!(i,Item::SaveToggles)));
        assert!(ASSIST_PROFILE.iter().any(|i|matches!(i,Item::AutoSync)));
        assert_eq!(row_kind(Item::AssistPreference(assist::Mode::Ammo)),RowKind::Toggle);
        assert_eq!(row_kind(Item::ApplyAssistProfile),RowKind::Action);
        assert_eq!(row_parts(RowKind::Page,"Player  >"),("Player".into(),None));
        assert_eq!(row_parts(RowKind::Adjust,"Amount step: $100  < >"),("Amount step".into(),Some("$100".into())));
        assert_eq!(row_parts(RowKind::Adjust,"1 / 4: Driver  < > / OK select"),("1 / 4".into(),Some("Driver / OK select".into())));
        assert_eq!(row_parts(RowKind::Toggle,"Auto refill ammo: ON"),("Auto refill ammo".into(),Some("ON".into())));
        assert_eq!(row_parts(RowKind::Action,"Unlock nearby vehicle [locked]"),("Unlock nearby vehicle".into(),Some("locked".into())));
        assert_eq!(row_parts(RowKind::Info,"No active map waypoint"),("No active map waypoint".into(),None));
    }
    #[test] fn preferences_page_has_exactly_the_five_resource_modes(){
        use assist::Mode;
        assert_eq!(Page::AssistProfile.parent(),Some(Page::Assists));
        assert!(ASSISTS.iter().any(|i|matches!(i,Item::Page(Page::AssistProfile))));
        let modes:Vec<_>=ASSIST_PROFILE.iter().filter_map(|item|match item{
            Item::AssistPreference(mode)=>Some(*mode),_=>None,
        }).collect();
        assert_eq!(modes,vec![Mode::Health,Mode::Stamina,Mode::Wanted,Mode::Ammo,Mode::Vitals]);
        assert_eq!(ASSIST_PROFILE.iter().filter(|i|matches!(i,Item::Page(Page::AssistSession))).count(),1);
        assert_eq!(ASSIST_PROFILE.len(),MAX_ROWS);
        assert!(matches!(ASSIST_PROFILE.last(),Some(Item::Back)));
    }
    #[test] fn vehicle_preferences_only_include_restorable_modes(){
        use assist::Mode;
        assert_eq!(Page::VehicleAssistProfile.parent(),Some(Page::VehicleAssists));
        let modes:Vec<_>=VEHICLE_ASSIST_PROFILE.iter().filter_map(|item|match item{
            Item::AssistPreference(mode)=>Some(*mode),_=>None,
        }).collect();
        assert_eq!(modes,vec![Mode::VehicleUnlock,Mode::VehicleAlarm,Mode::VehicleStart]);
        assert!(VEHICLE_ASSIST_PROFILE.iter().any(|i|matches!(i,Item::Page(Page::VehicleAssistSession))));
        assert!(VEHICLE_ASSIST_PROFILE.iter().any(|i|matches!(i,Item::SaveToggles)));
        assert!(VEHICLE_ASSIST_PROFILE.iter().any(|i|matches!(i,Item::AutoSync)));
    }
    #[test] fn both_profile_pages_share_session_controls(){
        assert_eq!(Page::AssistSession.parent(),Some(Page::AssistProfile));
        assert_eq!(Page::VehicleAssistSession.parent(),Some(Page::VehicleAssistProfile));
        assert_eq!(ASSIST_SESSION.iter().filter(|i|matches!(i,Item::ApplyAssistProfile)).count(),1);
        assert_eq!(ASSIST_SESSION.iter().filter(|i|matches!(i,Item::Action(Action::SaveCurrentAssistPreset))).count(),1);
        assert_eq!(ASSIST_SESSION.len(),MAX_ROWS);
        assert_eq!(ASSIST_SESSION.iter().filter(|i|matches!(i,Item::Action(Action::PauseAssists))).count(),1);
        assert_eq!(ASSIST_SESSION.iter().filter(|i|matches!(i,Item::ResumeOnSwitch)).count(),1);
        assert_eq!(row_kind(Item::ResumeOnSwitch),RowKind::Toggle);
        assert_eq!(row_kind(Item::AssistSessionInfo),RowKind::Info);
        assert_eq!(row_kind(Item::AssistTimingInfo),RowKind::Info);
        assert_eq!(ASSIST_SESSION.iter().filter(|i|matches!(i,Item::AssistTimingInfo)).count(),1);
        assert!(!ASSIST_SESSION.iter().any(|i|matches!(i,Item::Action(Action::StopAssists))));
        assert!(ASSISTS.iter().any(|i|matches!(i,Item::Action(Action::StopAssists))));
        assert!(VEHICLE_ASSISTS.iter().any(|i|matches!(i,Item::Action(Action::StopAssists))));
        assert!(Action::PauseAssists.required().is_empty());
    }
    #[test] fn interval_menu_covers_each_loop_once(){
        let mut indices:Vec<_>=ASSIST_INTERVALS.iter().chain(VEHICLE_INTERVALS).filter_map(|item|match item{
            Item::AssistInterval(mode)=>Some(mode.index()),_=>None,
        }).collect();
        indices.sort_unstable();
        assert_eq!(indices,(0..config::INTERVAL_KEYS.len()).collect::<Vec<_>>());
        assert_eq!(Page::AssistIntervals.parent(),Some(Page::Assists));
        assert_eq!(Page::VehicleIntervals.parent(),Some(Page::AssistIntervals));
        assert_eq!(row_kind(Item::AssistInterval(assist::Mode::Health)),RowKind::Adjust);
    }
    #[test] fn basic_pages_fit_window(){
        for page in [PLAYER,LAW_ROWS,VEHICLE_TRACKER,HEALTH_EDITOR,BODY_ARMOR,ARMOR_PARTS,ARMOR_COMPARISON,ARMOR_INVENTORY,INVENTORY_ITEMS,CONSUMABLES,ASSISTS,ASSIST_PROFILE,ASSIST_SESSION,ASSIST_INTERVALS,VEHICLE_INTERVALS,VEHICLE,VEHICLE_MAINTENANCE,VEHICLE_ASSISTS,VEHICLE_ASSIST_PROFILE,VEHICLE_SPAWN,VEHICLE_PROTECTION,VEHICLE_SEATS,VEHICLE_STATUS,WEAPON_CATALOG,AMMO_POOLS,STATS,CAPACITY_TOOLS,FITNESS,FITNESS_PROGRESS,FOCUS_TEST,TELEPORT,WAYPOINT_MANAGER,WORLD,WEATHER,WEATHER_TEST]{
            assert!(page.len()<=MAX_ROWS);
        }
        assert!(page_allowed(Page::HealthEditor,config::Settings::default()));
    }
    #[test] fn extra_weather_hidden_unless_explicitly_enabled(){
        let off=config::Settings::default();
        let on=config::Settings{weather_extra:true,..off};
        assert!(!page_allowed(Page::WeatherTest,off));
        assert!(page_allowed(Page::WeatherTest,on));
        assert_eq!(WEATHER.iter().filter(|&&item|visible(item,off)).count(),8);
        assert_eq!(WEATHER.iter().filter(|&&item|visible(item,on)).count(),9);
        assert_eq!(Page::WeatherTest.parent(),Some(Page::Weather));
        for weather in [ExtraWeather::Thunderstorm,ExtraWeather::Hurricane]{
            let action=Item::Action(Action::TestWeather(weather));
            assert!(!visible(action,off));
            assert!(visible(action,on));
        }
    }
    #[test] fn hidden_by_default_and_independent_menu_groups(){
        let off=config::Settings::experiments_off();
        assert_eq!(HOME.iter().filter(|&&i|visible(i,off)).count(),6);
        assert!(!page_allowed(Page::Experiments,off));
        for p in [Page::Fitness,Page::FitnessProgress,Page::FocusTest,Page::ClipTest]{
            assert!(!page_allowed(p,off));
        }
        let focus=config::Settings{focus:true,..off};
        let entries:Vec<_>=EXPERIMENTS.iter().copied().filter(|&i|visible(i,focus)).collect();
        assert_eq!(entries.len(),3);
        assert!(matches!(entries[0],Item::Page(Page::FocusTest)));
        assert!(matches!(entries[1],Item::ExportLog));
        assert!(matches!(entries[2],Item::Back));
        let diag=config::Settings{diagnostics:true,..off};
        assert!(page_allowed(Page::Experiments,diag));
        assert_eq!(EXPERIMENTS.iter().filter(|&&i|visible(i,diag)).count(),2);
        let all=config::Settings{fitness_saved:true,focus:true,infinite_clip:true,weapon_acquisition:true,diagnostics:true,..off};
        assert_eq!(EXPERIMENTS.iter().filter(|&&i|visible(i,all)).count(),3);
    }
    #[test] fn bulk_ammo_progress_and_cancel_are_separate_menu_rows(){
        assert_eq!(EQUIPMENT.iter().filter(|i|matches!(i,Item::BulkAmmoStatus)).count(),1);
        assert_eq!(EQUIPMENT.iter().filter(|i|matches!(i,Item::CancelBulkAmmo)).count(),1);
        assert_eq!(row_kind(Item::BulkAmmoStatus),RowKind::Info);
        assert_eq!(row_kind(Item::CancelBulkAmmo),RowKind::Action);
        assert!(EQUIPMENT.iter().any(|i|matches!(i,Item::Action(Action::MaxOwnedAmmo))));
    }
    #[test] fn regular_weapon_catalog_retains_equip_when_acquisition_disabled(){
        let on=config::Settings::experiments_off();
        let off=config::Settings{weapon_acquisition:false,..on};
        assert!(page_allowed(Page::WeaponCatalog,on)&&page_allowed(Page::WeaponCatalog,off));
        assert!(visible(Item::AcquireWeapon,on)&&!visible(Item::AcquireWeapon,off));
        assert!(visible(Item::EquipWeapon,on)&&visible(Item::EquipWeapon,off));
        assert!(visible(Item::Page(Page::WeaponCatalog),off));
    }
    #[test] fn focus_diagnostics_and_fitness_have_single_config_gated_locations(){
        let off=config::Settings::experiments_off();
        let focus=config::Settings{focus:true,..off};
        assert!(!config::Settings::default().focus);
        assert!(!page_allowed(Page::FocusTest,off)&&page_allowed(Page::FocusTest,focus));
        for action in [Action::InspectFocus,Action::CaptureFocusBaseline,Action::CompareFocusBaseline]{
            assert_eq!(FOCUS_TEST.iter().filter(|i|matches!(i,Item::Action(a) if *a==action)).count(),1);
        }
        assert_eq!(FOCUS_TEST.iter().filter(|i|matches!(i,Item::FocusContext(_))).count(),2);
        assert_eq!(row_kind(Item::FocusContext(true)),RowKind::Info);
        assert!(!PLAYER.iter().any(|i|matches!(i,Item::Action(Action::InspectFocus))));
        assert!(!HEALTH_EDITOR.iter().any(|i|matches!(i,Item::Action(Action::Vitals))));
        assert_eq!(BODY_ARMOR.iter().filter(|i|matches!(i,Item::Action(Action::Vitals))).count(),1);
        assert!(visible(Item::Action(Action::Vitals),off));
        let rows:Vec<_>=PLAYER.iter().copied().filter(|&i|visible(i,off)).collect();
        // Armor/vitals is now a normal page even without inventory experiments.
        assert_eq!(return_selection(&rows,Page::BodyArmor),3);
        assert_eq!(return_selection(&rows,Page::HealthEditor),4);
        assert!(matches!(rows[return_selection(&rows,Page::HealthEditor)],Item::Page(Page::HealthEditor)));
        assert!(matches!(rows.last(),Some(Item::Back)));
        let fitness=config::Settings{fitness_saved:true,..off};
        assert!(!page_allowed(Page::Experiments,fitness));
        assert_eq!(Page::Fitness.parent(),Some(Page::Statistics));
        assert_eq!(Page::FitnessProgress.parent(),Some(Page::Fitness));
        assert!(page_allowed(Page::FitnessProgress,fitness));
        assert!(!page_allowed(Page::FitnessProgress,off));
        assert!(FITNESS_PROGRESS.iter().any(|i|matches!(i,Item::ExportLog)));
        assert_eq!(Page::FitnessProgress.read_scope(),None);
        assert_eq!(STATS.iter().filter(|&&i|visible(i,fitness)).count(),MAX_ROWS);
        assert_eq!(STATS.iter().filter(|&&i|visible(i,off)).count(),MAX_ROWS-1);
        assert_eq!(STATS.iter().filter(|i|matches!(i,Item::Page(Page::Fitness))).count(),1);
        assert_eq!(STATS.iter().filter(|i|matches!(i,Item::Rank(_))).count(),4);
        assert!(!EXPERIMENTS.iter().any(|i|matches!(i,Item::Page(Page::Fitness))));
        assert!(CAPACITY_TOOLS.iter().any(|i|matches!(i,Item::Action(Action::InspectStats))));
    }
    #[test] fn buffs_are_hidden_until_enabled_in_ini(){
        let defaults=config::Settings::experiments_off();
        let apply=Item::Action(Action::TestAllBuffs(true));
        let remove=Item::Action(Action::TestAllBuffs(false));
        assert!(!visible(apply,defaults)&&!visible(remove,defaults));
        let cfg=config::Settings{buffs:true,..defaults};
        assert!(visible(apply,cfg)&&visible(remove,cfg));
        assert!(page_allowed(Page::Experiments,cfg));
        assert_eq!(PLAYER.iter().filter(|&&i|visible(i,cfg)).count(),
            PLAYER.iter().filter(|&&i|visible(i,defaults)).count()+2);
        assert_eq!(PLAYER.iter().filter(|i|matches!(i,Item::Action(Action::TestAllBuffs(_)))).count(),2);
        assert!(!HEALTH_EDITOR.iter().any(|i|matches!(i,Item::Action(Action::TestAllBuffs(_)))));
        assert_eq!(PLAYER.len(),MAX_ROWS);
        assert!(HEALTH_EDITOR.len()<=MAX_ROWS);
        assert!(BODY_ARMOR.len()<=MAX_ROWS);
        for action in [Action::Health,Action::Stamina]{
            assert_eq!(HEALTH_EDITOR.iter().filter(|i|matches!(i,Item::Action(a) if *a==action)).count(),1);
            assert!(!PLAYER.iter().any(|i|matches!(i,Item::Action(a) if *a==action)));
        }
    }
    #[test] fn consumable_catalog_is_separate_and_fits_the_menu(){
        let off=config::Settings::experiments_off();
        let on=config::Settings{inventory_items:true,..off};
        assert_eq!(Page::InventoryItems.parent(),Some(Page::BodyArmor));
        assert_eq!(Page::Consumables.parent(),Some(Page::InventoryItems));
        assert!(!page_allowed(Page::InventoryItems,off)&&page_allowed(Page::InventoryItems,on));
        assert!(!page_allowed(Page::ArmorInventory,on));
        assert_eq!(CONSUMABLES.len(),MAX_ROWS);
        for i in 0..8{
            assert_eq!(CONSUMABLES.iter().filter(|row|matches!(row,Item::Action(Action::GrantCatalogItem(n)) if *n==i)).count(),1);
            assert!(!visible(Item::Action(Action::GrantCatalogItem(i)),off));
            assert!(visible(Item::Action(Action::GrantCatalogItem(i)),on));
        }
        assert!(INVENTORY_ITEMS.iter().any(|row|matches!(row,Item::Action(Action::GrantCatalogItem(8)))));
    }
    #[test] fn new_optional_tools_have_single_menu_locations(){
        let off=config::Settings::experiments_off();
        let on=config::Settings{crime_wipe:true,vehicle_tracker:true,focus:true,..off};
        assert_eq!(Page::Law.parent(),Some(Page::Player));
        assert_eq!(Page::VehicleTracker.parent(),Some(Page::VehicleMaintenance));
        assert_eq!(Page::VehicleTracker.read_scope(),Some(stats::ReadScope::Tracker));
        assert!(visible(Item::Action(Action::ClearWanted),off));
        assert!(!visible(Item::Action(Action::WipeCriminalId),off));
        assert!(visible(Item::Action(Action::WipeCriminalId),on));
        assert!(!visible(Item::Page(Page::VehicleTracker),off));
        assert!(visible(Item::Page(Page::VehicleTracker),on));
        assert!(!visible(Item::Action(Action::RefillFocus),off));
        assert!(visible(Item::Action(Action::RefillFocus),on));
        assert_eq!(row_kind(Item::TrackerInfo),RowKind::Info);
        assert_eq!(FOCUS_TEST.len(),MAX_ROWS);
    }
    #[test] fn armor_item_is_only_visible_with_explicit_opt_in(){
        let off=config::Settings::experiments_off();
        let on=config::Settings{armor_items:true,..off};
        for row in [Item::Page(Page::ArmorInventory),Item::ArmorStatus,Item::ArmorCount,Item::Action(Action::GrantBodyArmor),Item::Action(Action::InspectBodyArmor),
            Item::Action(Action::ToggleAssist(assist::Mode::ArmorStock)),Item::AssistInterval(assist::Mode::ArmorStock)]{
            assert!(!visible(row,off));
            assert!(visible(row,on));
        }
        assert!(visible(Item::Page(Page::BodyArmor),off));
        assert!(visible(Item::Page(Page::ArmorParts),off));
        assert!(visible(Item::Action(Action::InspectVitalParts),off));
        assert_eq!(ARMOR_PARTS.iter().filter(|i|matches!(i,Item::VitalPart(_))).count(),6);
        assert_eq!(PLAYER.iter().filter(|i|matches!(i,Item::Page(Page::BodyArmor))).count(),1);
        assert_eq!(ARMOR_INVENTORY.iter().filter(|i|matches!(i,Item::Action(Action::GrantBodyArmor))).count(),1);
        assert_eq!(ARMOR_INVENTORY.iter().filter(|i|matches!(i,Item::Action(Action::InspectBodyArmor))).count(),1);
        assert_eq!(row_kind(Item::ArmorCount),RowKind::Info);
        assert_eq!(ARMOR_INVENTORY.iter().filter(|i|matches!(i,Item::Action(Action::ToggleAssist(assist::Mode::ArmorStock)))).count(),1);
    }
    #[test] fn armor_comparison_is_separate_from_inventory_experiments(){
        let off=config::Settings::experiments_off();
        assert!(visible(Item::Page(Page::ArmorComparison),off));
        assert_eq!(Page::ArmorComparison.parent(),Some(Page::BodyArmor));
        assert_eq!(Page::ArmorInventory.parent(),Some(Page::BodyArmor));
        for action in [Action::CaptureArmorBaseline,Action::CompareArmorBaseline]{
            assert!(action.allowed(off));
            assert_eq!(action.required(),Action::InspectVitalParts.required());
            assert_eq!(ARMOR_COMPARISON.iter().filter(|i|matches!(i,Item::Action(a) if *a==action)).count(),1);
        }
        assert_eq!(ARMOR_COMPARISON.iter().filter(|i|matches!(i,Item::ArmorDelta(_))).count(),6);
        assert_eq!(row_kind(Item::ArmorDelta(0)),RowKind::Info);
    }
    #[test] fn user_tested_features_are_normal_and_independently_configurable(){
        let defaults=config::Settings::experiments_off();
        assert!(page_allowed(Page::VehicleSpawn,defaults));
        assert!(visible(Item::Action(Action::Forward),defaults));
        assert!(!page_allowed(Page::Experiments,defaults));
        let off=config::Settings{vehicle_spawn:false,forward_teleport:false,..defaults};
        assert!(!page_allowed(Page::VehicleSpawn,off));
        assert!(!visible(Item::Action(Action::Forward),off));
        let vehicle:Vec<_>=VEHICLE.iter().copied().filter(|&i|visible(i,off)).collect();
        let teleport:Vec<_>=TELEPORT.iter().copied().filter(|&i|visible(i,off)).collect();
        assert_eq!(vehicle.len()+1,VEHICLE.len());
        assert_eq!(teleport.len()+1,TELEPORT.len());
        assert_eq!(return_selection(&vehicle,Page::VehicleProtection),5);
        assert_eq!(return_selection(&teleport,Page::Locations),2);
        assert!(matches!(vehicle.last(),Some(Item::Back)));
        assert!(matches!(teleport.last(),Some(Item::Back)));
    }
}
