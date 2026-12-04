//! Process-lifetime System32 DXGI forwarding. The default proxy starts
//! only after a successful factory call. The opt-in hosted build queues
//! one bootstrap thread at attach; all initialization remains outside
//! DllMain and game discovery still requires explicit menu opening.
//! Based on joeplenty/menyoo-dx12 (MIT), via Nereziel/menyoo-dx12.
//! See LICENSE and THIRD_PARTY.md.
use std::ffi::c_void;
use std::sync::Once;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::System::LibraryLoader::{
    DisableThreadLibraryCalls, GetModuleHandleExW, GetProcAddress, LoadLibraryW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

static MODULE: AtomicUsize=AtomicUsize::new(0);
static EXPORTS: Once=Once::new();
static START: Once=Once::new();

// Hosted-only, read-only startup diagnostics. These values report UI
// initialization, not native readiness or in-game compatibility.
#[cfg(feature="hosted-mod")]
const HOSTED_PENDING:u32=0;
#[cfg(feature="hosted-mod")]
const HOSTED_DISABLED:u32=1;
#[cfg(feature="hosted-mod")]
const HOSTED_READY:u32=2;
#[cfg(feature="hosted-mod")]
const HOSTED_FAILED:u32=3;
#[cfg(feature="hosted-mod")]
static HOSTED_STATE:std::sync::atomic::AtomicU32=std::sync::atomic::AtomicU32::new(HOSTED_PENDING);
#[cfg(feature="hosted-mod")]
#[unsafe(no_mangle)]
pub extern "system" fn VCMenuHostedState()->u32{
    HOSTED_STATE.load(Ordering::Acquire)
}
#[cfg(feature="hosted-mod")]
pub(crate) fn hosted_ui_ready(){
    HOSTED_STATE.store(HOSTED_READY,Ordering::Release);
}

#[cfg(feature="hosted-mod")]
unsafe extern "system" fn hosted_bootstrap(_context:*mut c_void)->u32{
    // Windows serializes thread entry with DLL process attach. The host
    // must keep its LoadLibrary reference until process exit, as Darner does.
    // No native calls or hook installation on this bootstrap thread.
    start_menu();
    0
}

macro_rules! exports {
    ($($name:ident => $slot:ident),* $(,)?) => {
        $(static $slot:AtomicUsize=AtomicUsize::new(0);)*
        extern "system" fn init_exports() {
            EXPORTS.call_once(|| {
                let mut buf=[0u16;32768];
                let n=unsafe { GetSystemDirectoryW(buf.as_mut_ptr(),buf.len() as u32) } as usize;
                if n==0 || n>=buf.len()-10 { return; }
                let mut path=buf[..n].to_vec();
                path.extend("\\dxgi.dll\0".encode_utf16());
                let real=unsafe { LoadLibraryW(path.as_ptr()) };
                if real.is_null() || real as usize==MODULE.load(Ordering::Acquire) { return; }
                $(
                    let symbol=concat!(stringify!($name),"\0");
                    let address=unsafe { GetProcAddress(real,symbol.as_ptr()) }.map_or(0,|p| p as usize);
                    $slot.store(address,Ordering::Release);
                )*
            });
        }
    };
}

exports!(
    CreateDXGIFactory=>FACTORY, CreateDXGIFactory1=>FACTORY1, CreateDXGIFactory2=>FACTORY2,
    ApplyCompatResolutionQuirking=>COMPAT_QUIRK, CompatString=>COMPAT_STRING,
    CompatValue=>COMPAT_VALUE, DXGID3D10CreateDevice=>D3D10_DEVICE,
    DXGID3D10CreateLayeredDevice=>D3D10_LAYERED, DXGID3D10GetLayeredDeviceSize=>D3D10_SIZE,
    DXGID3D10RegisterLayers=>D3D10_REGISTER, DXGIDeclareAdapterRemovalSupport=>ADAPTER_REMOVAL,
    DXGIDumpJournal=>JOURNAL, DXGIGetDebugInterface1=>DEBUG_INTERFACE,
    DXGIReportAdapterConfiguration=>ADAPTER_REPORT, PIXBeginCapture=>PIX_BEGIN,
    PIXEndCapture=>PIX_END, PIXGetCaptureState=>PIX_STATE,
    SetAppCompatStringPointer=>APP_COMPAT, UpdateHMDEmulationStatus=>HMD_STATUS,
);

// Undocumented exports retain their Win64 argument registers and stack.
// Unlike an invented Rust signature, a tail jump preserves the original ABI.
macro_rules! forward {
    ($name:ident,$slot:ident) => {
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        pub unsafe extern "system" fn $name() {
            core::arch::naked_asm!(
                "mov rax, qword ptr [rip + {slot}]",
                "test rax, rax", "jnz 2f",
                "sub rsp, 0x88",
                "mov [rsp+0x20], rcx", "mov [rsp+0x28], rdx",
                "mov [rsp+0x30], r8", "mov [rsp+0x38], r9",
                "movdqu [rsp+0x40], xmm0", "movdqu [rsp+0x50], xmm1",
                "movdqu [rsp+0x60], xmm2", "movdqu [rsp+0x70], xmm3",
                "call {init}",
                "mov rcx, [rsp+0x20]", "mov rdx, [rsp+0x28]",
                "mov r8, [rsp+0x30]", "mov r9, [rsp+0x38]",
                "movdqu xmm0, [rsp+0x40]", "movdqu xmm1, [rsp+0x50]",
                "movdqu xmm2, [rsp+0x60]", "movdqu xmm3, [rsp+0x70]",
                "add rsp, 0x88",
                "mov rax, qword ptr [rip + {slot}]",
                "test rax, rax", "jz 3f",
                "2:", "jmp rax",
                "3:", "mov eax, 0x80004001", "ret",
                slot=sym $slot, init=sym init_exports,
            );
        }
    }
}
forward!(ApplyCompatResolutionQuirking,COMPAT_QUIRK);
forward!(CompatString,COMPAT_STRING);
forward!(CompatValue,COMPAT_VALUE);
forward!(DXGID3D10CreateDevice,D3D10_DEVICE);
forward!(DXGID3D10CreateLayeredDevice,D3D10_LAYERED);
forward!(DXGID3D10GetLayeredDeviceSize,D3D10_SIZE);
forward!(DXGID3D10RegisterLayers,D3D10_REGISTER);
forward!(DXGIDeclareAdapterRemovalSupport,ADAPTER_REMOVAL);
forward!(DXGIDumpJournal,JOURNAL);
forward!(DXGIGetDebugInterface1,DEBUG_INTERFACE);
forward!(DXGIReportAdapterConfiguration,ADAPTER_REPORT);
forward!(PIXBeginCapture,PIX_BEGIN);
forward!(PIXEndCapture,PIX_END);
forward!(PIXGetCaptureState,PIX_STATE);
forward!(SetAppCompatStringPointer,APP_COMPAT);
forward!(UpdateHMDEmulationStatus,HMD_STATUS);

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module:*mut c_void,reason:u32,_reserved:*mut c_void)->i32 {
    if reason==1 {
        MODULE.store(module as usize,Ordering::Release);
        unsafe { DisableThreadLibraryCalls(module); }
        #[cfg(feature="hosted-mod")]
        {
            // LoadLibrary-only hosts have no DXGI factory callback into this
            // DLL. Queue the worker without waiting for it under loader lock.
            // No Rust allocation, config I/O, loading or hook setup here.
            let thread=unsafe{windows_sys::Win32::System::Threading::CreateThread(
                std::ptr::null(),0,Some(hosted_bootstrap),std::ptr::null_mut(),0,std::ptr::null_mut())};
            if thread.is_null(){return 0;}
            unsafe{windows_sys::Win32::Foundation::CloseHandle(thread);}
        }
    }
    1
}

fn start_menu() {
    START.call_once(|| {
        if !crate::config::init(MODULE.load(Ordering::Acquire)).enabled {
            #[cfg(feature="hosted-mod")]
            HOSTED_STATE.store(HOSTED_DISABLED,Ordering::Release);
            return;
        }
        let mut module=std::ptr::null_mut();
        // Pin before spawning a long-lived UI thread or installing detours.
        if unsafe { GetModuleHandleExW(0x4|0x1,start_menu as *const () as *const u16,&mut module) }==0 {
            #[cfg(feature="hosted-mod")]
            HOSTED_STATE.store(HOSTED_FAILED,Ordering::Release);
            return;
        }
        let module=module as usize;
        let worker=std::thread::Builder::new().name("vc-menu-ui".into()).spawn(move || {
            crate::menu::run(module);
            #[cfg(feature="hosted-mod")]
            HOSTED_STATE.store(HOSTED_FAILED,Ordering::Release);
        });
        if worker.is_err(){
            #[cfg(feature="hosted-mod")]
            HOSTED_STATE.store(HOSTED_FAILED,Ordering::Release);
        }
    });
}

type Factory=unsafe extern "system" fn(*const c_void,*mut *mut c_void)->i32;
type Factory2=unsafe extern "system" fn(u32,*const c_void,*mut *mut c_void)->i32;

unsafe fn factory(slot:&AtomicUsize,iid:*const c_void,out:*mut *mut c_void)->i32 {
    init_exports();
    let p=slot.load(Ordering::Acquire);
    if p==0 { return 0x80004005u32 as i32; }
    let original:Factory=unsafe { std::mem::transmute(p) };
    let hr=unsafe { original(iid,out) };
    if hr>=0 { start_menu(); }
    hr
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateDXGIFactory(iid:*const c_void,out:*mut *mut c_void)->i32 {
    unsafe { factory(&FACTORY,iid,out) }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateDXGIFactory1(iid:*const c_void,out:*mut *mut c_void)->i32 {
    unsafe { factory(&FACTORY1,iid,out) }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateDXGIFactory2(flags:u32,iid:*const c_void,out:*mut *mut c_void)->i32 {
    init_exports();
    let p=FACTORY2.load(Ordering::Acquire);
    if p==0 { return 0x80004005u32 as i32; }
    let original:Factory2=unsafe { std::mem::transmute(p) };
    let hr=unsafe { original(flags,iid,out) };
    if hr>=0 { start_menu(); }
    hr
}
