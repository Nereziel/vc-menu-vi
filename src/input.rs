//! Restrict the trainer's seven configured keys to its own foreground host.
//! The low-level keyboard hook runs on a dedicated message-pump thread.
//! No text, other keys, external-window input history, or disk logs are kept.
use std::{cell::Cell,sync::{mpsc,atomic::{AtomicBool,AtomicU32,AtomicUsize,Ordering}},time::Duration};
use windows_sys::Win32::{
    Foundation::{HWND,LPARAM,LRESULT,WPARAM},
    System::Threading::{GetCurrentProcessId,GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::{GetAsyncKeyState,VK_SHIFT,VK_CONTROL,VK_MENU,VK_LWIN,VK_RWIN},
        WindowsAndMessaging::*},
};

static TARGET:AtomicUsize=AtomicUsize::new(0);
static OPEN:AtomicBool=AtomicBool::new(false);
static ALIVE:AtomicBool=AtomicBool::new(false);
// High 16 bits: foreground generation. Next 8: captured held keys.
// Low 8: first-down edges, consumed by the UI. Never queue arbitrary key data.
static EVENTS:AtomicU32=AtomicU32::new(0);
const GENERATION_MASK:u32=0xffff_0000;
const HELD_MASK:u32=0x0000_ff00;
const EDGE_MASK:u32=0x0000_00ff;

#[derive(Clone,Copy,Default)]
struct KeyGate {window:usize,generation:u32,down:u8,owned:u8}
impl KeyGate{
    fn reconcile(&mut self,window:usize,generation:u32){
        if self.window!=window||self.generation!=generation{
            self.window=window;self.generation=generation;
            // Do not steal a repeat of a key that began outside the menu.
            // No pending capture survives a foreground-window change.
            self.owned=0;
        }
    }
    fn event(&mut self,index:usize,down:bool,eligible:bool)->(bool,bool){
        let bit=1u8<<index;
        if down{
            if self.down&bit!=0{return (self.owned&bit!=0,false);}
            self.down|=bit;
            if eligible{self.owned|=bit;return (true,true);}
            (false,false)
        }else{
            let captured=self.owned&bit!=0;
            self.down&=!bit;self.owned&=!bit;
            (captured,false)
        }
    }
}
thread_local!{static GATE:Cell<KeyGate>=const{Cell::new(KeyGate{window:0,generation:0,down:0,owned:0})};}

// Equivalent conditional atomic update using the project's Rust 1.88
// compatible API. Re-evaluate the closure after any concurrent change.
fn update_word(word:&AtomicU32,mut f:impl FnMut(u32)->Option<u32>)->bool{
    let mut current=word.load(Ordering::Acquire);
    loop{
        let Some(next)=f(current) else{return false;};
        match word.compare_exchange_weak(current,next,Ordering::AcqRel,Ordering::Acquire){
            Ok(_)=>return true,
            Err(actual)=>current=actual,
        }
    }
}
fn clear_events(){
    // A generation change prevents an old hook callback from publishing
    // an edge after the UI has already switched foreground windows.
    let _=update_word(&EVENTS,|v|Some(v.wrapping_add(1<<16)&GENERATION_MASK));
}
fn publish(window:usize,open:bool){
    if TARGET.load(Ordering::Acquire)!=window{
        TARGET.store(0,Ordering::Release);
        OPEN.store(false,Ordering::Release);
        clear_events();
        TARGET.store(window,Ordering::Release);
    }
    OPEN.store(window!=0&&open,Ordering::Release);
}
fn host_window()->usize{
    let target=TARGET.load(Ordering::Acquire);
    if target==0||unsafe{GetForegroundWindow()} as usize!=target{return 0;}
    let hwnd=target as HWND;
    let mut pid=0;
    unsafe{GetWindowThreadProcessId(hwnd,&mut pid);}
    if pid!=unsafe{GetCurrentProcessId()}||unsafe{IsIconic(hwnd)}!=0{return 0;}
    target
}
pub(crate) fn modified()->bool{
    [VK_SHIFT,VK_CONTROL,VK_MENU,VK_LWIN,VK_RWIN].into_iter()
        .any(|k|unsafe{GetAsyncKeyState(i32::from(k))} as u16&0x8000!=0)
}
fn unmodified_down(msg:u32,flags:u32,modified:bool)->bool{
    // F10 can arrive as WM_SYSKEYDOWN even without Alt.
    matches!(msg,WM_KEYDOWN|WM_SYSKEYDOWN)&&flags&LLKHF_ALTDOWN==0&&!modified
}
fn update_events(generation:u32,index:usize,down:bool,first:bool)->bool{
    let bit=1u32<<index;
    update_word(&EVENTS,|v|{
        if v&GENERATION_MASK!=generation{return None;}
        Some(if down{v|(bit<<8)|if first{bit}else{0}}else{v&!(bit<<8)})
    })
}
unsafe extern "system" fn keyboard_proc(code:i32,w:WPARAM,l:LPARAM)->LRESULT{
    // Negative hook codes and unrecognized events must pass through.
    if code==0&&l!=0{
        let msg=w as u32;
        if matches!(msg,WM_KEYDOWN|WM_KEYUP|WM_SYSKEYDOWN|WM_SYSKEYUP){
            let data=unsafe{&*(l as *const KBDLLHOOKSTRUCT)};
            // Do not consume injected/accessibility events.
            if data.flags&LLKHF_INJECTED==0{
                if let Some(index)=crate::config::get().keys.iter().position(|&k|u32::from(k)==data.vkCode){
                    let down=matches!(msg,WM_KEYDOWN|WM_SYSKEYDOWN);
                    let window=host_window();
                    let generation=EVENTS.load(Ordering::Acquire)&GENERATION_MASK;
                    let eligible=window!=0&&(index==0||OPEN.load(Ordering::Acquire))
                        &&unmodified_down(msg,data.flags,modified());
                    let suppressed=GATE.with(|cell|{
                        let mut gate=cell.get();
                        gate.reconcile(window,generation);
                        let (owned,first)=gate.event(index,down,eligible);
                        cell.set(gate);
                        // Owned key-up is swallowed in the same window even
                        // after closing the menu, matching its swallowed down.
                        owned&&window!=0&&host_window()==window&&update_events(generation,index,down,first)
                    });
                    if suppressed{return 1;}
                }
            }
        }
    }
    unsafe{CallNextHookEx(std::ptr::null_mut(),code,w,l)}
}

pub(crate) struct KeyboardCapture{thread:u32}
impl KeyboardCapture{
    pub(crate) fn start(module:usize)->Option<Self>{
        let cfg=crate::config::get();
        if !cfg.capture_keys{return None;}
        let keys=cfg.keys;
        let (tx,rx)=mpsc::sync_channel(1);
        std::thread::Builder::new().name("vc-menu-keyboard".into()).spawn(move||{
            let mut msg=MSG::default();
            // Create the thread message queue before publishing its ID.
            unsafe{PeekMessageW(&mut msg,std::ptr::null_mut(),0,0,PM_NOREMOVE);}
            GATE.with(|cell|{
                let mut gate=cell.get();
                for (i,key) in keys.into_iter().enumerate(){
                    if unsafe{GetAsyncKeyState(i32::from(key))} as u16&0x8000!=0{gate.down|=1u8<<i;}
                }
                cell.set(gate);
            });
            let hook=unsafe{SetWindowsHookExW(WH_KEYBOARD_LL,Some(keyboard_proc),module as _,0)};
            if hook.is_null(){let _=tx.send(0);return;}
            ALIVE.store(true,Ordering::Release);
            if tx.send(unsafe{GetCurrentThreadId()}).is_ok(){
                while unsafe{GetMessageW(&mut msg,std::ptr::null_mut(),0,0)}>0{
                    unsafe{TranslateMessage(&msg);DispatchMessageW(&msg);}
                }
            }
            ALIVE.store(false,Ordering::Release);
            unsafe{UnhookWindowsHookEx(hook);}
        }).ok()?;
        let thread=rx.recv_timeout(Duration::from_secs(2)).ok()?;
        (thread!=0).then_some(Self{thread})
    }
    pub(crate) fn available(&self)->bool{ALIVE.load(Ordering::Acquire)}
    pub(crate) fn context(&self,window:Option<HWND>,open:bool){
        publish(window.map_or(0,|h|h as usize),open);
    }
    pub(crate) fn take(&self)->([bool;7],[bool;7]){
        let snapshot=EVENTS.fetch_and(!EDGE_MASK,Ordering::AcqRel);
        let edges=std::array::from_fn(|i|snapshot&(1u32<<i)!=0);
        let held=std::array::from_fn(|i|snapshot&HELD_MASK&(1u32<<(i+8))!=0);
        (edges,held)
    }
}
impl Drop for KeyboardCapture{
    fn drop(&mut self){
        publish(0,false);
        unsafe{PostThreadMessageW(self.thread,WM_QUIT,0,0);}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn atomic_word_update_preserves_concurrent_bits_and_refuses_stale_generation(){
        let word=AtomicU32::new(0x0001_0101);
        let mut raced=false;
        assert!(update_word(&word,|v|{
            if !raced{word.fetch_or(2,Ordering::AcqRel);raced=true;}
            Some(v|4)
        }));
        assert_eq!(word.load(Ordering::Acquire),0x0001_0107);
        assert!(!update_word(&word,|v|(v&GENERATION_MASK==0).then_some(0)));
        assert_eq!(word.load(Ordering::Acquire),0x0001_0107);
        assert!(update_word(&word,|v|Some(v.wrapping_add(1<<16)&GENERATION_MASK)));
        assert_eq!(word.load(Ordering::Acquire),0x0002_0000);
    }
    #[test] fn plain_system_key_is_allowed_but_alt_shortcuts_are_not(){
        assert!(unmodified_down(WM_KEYDOWN,0,false));
        assert!(unmodified_down(WM_SYSKEYDOWN,0,false));
        assert!(!unmodified_down(WM_SYSKEYDOWN,LLKHF_ALTDOWN,false));
        assert!(!unmodified_down(WM_KEYDOWN,0,true));
        assert!(!unmodified_down(WM_KEYUP,0,false));
        assert!(!unmodified_down(WM_SYSKEYUP,0,false));
    }
    #[test] fn only_fresh_eligible_downs_are_owned(){
        let mut gate=KeyGate::default();
        gate.reconcile(10,0);
        assert_eq!(gate.event(1,true,false),(false,false));
        assert_eq!(gate.event(1,true,true),(false,false));
        assert_eq!(gate.event(1,false,true),(false,false));
        assert_eq!(gate.event(1,true,true),(true,true));
        assert_eq!(gate.event(1,true,true),(true,false));
        // Closing the menu does not leak the matching release to the game.
        assert_eq!(gate.event(1,false,false),(true,false));
        assert_eq!(gate.event(1,true,false),(false,false));
        assert_eq!(gate.event(1,false,false),(false,false));
    }
    #[test] fn changing_foreground_drops_ownership_not_physical_down(){
        let mut gate=KeyGate::default();
        gate.reconcile(10,0);
        assert_eq!(gate.event(0,true,true),(true,true));
        gate.reconcile(0,1<<16);
        assert_eq!(gate.event(0,true,false),(false,false));
        gate.reconcile(10,2<<16);
        assert_eq!(gate.event(0,true,true),(false,false));
        assert_eq!(gate.event(0,false,true),(false,false));
        assert_eq!(gate.event(0,true,true),(true,true));
    }
}
