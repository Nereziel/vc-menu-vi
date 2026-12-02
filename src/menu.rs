//! Small in-process Win32 tool window. No DirectX renderer or external loader.
use crate::{native,trainer::ACTIONS};
use std::sync::atomic::{AtomicUsize,Ordering};
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{HWND,LPARAM,LRESULT,RECT,WPARAM},
    Graphics::Gdi::{BeginPaint,EndPaint,CreateSolidBrush,DeleteObject,FillRect,GetStockObject,
        SelectObject,SetBkMode,SetTextColor,TextOutW,DEFAULT_GUI_FONT,PAINTSTRUCT,TRANSPARENT,
        HDC,InvalidateRect},
    System::Threading::GetCurrentProcessId,
    UI::{Input::KeyboardAndMouse::{GetAsyncKeyState,VK_INSERT,VK_UP,VK_DOWN,VK_RETURN,VK_BACK},
        WindowsAndMessaging::*},
};

const WIDTH:i32=390;
const ROW:i32=27;
const FIRST:i32=80;
const HEIGHT:i32=FIRST+ROW*ACTIONS.len() as i32+85;
static SELECTED:AtomicUsize=AtomicUsize::new(0);
fn wide(s:&str)->Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
fn rgb(r:u32,g:u32,b:u32)->u32 { r|(g<<8)|(b<<16) }

fn paint_rect(dc:HDC,r:RECT,color:u32) {
    let brush=unsafe { CreateSolidBrush(color) };
    if !brush.is_null() {
        unsafe { FillRect(dc,&r,brush); DeleteObject(brush as _); }
    }
}
fn text(dc:HDC,x:i32,y:i32,s:&str,color:u32) {
    let v:Vec<u16>=s.encode_utf16().collect();
    unsafe { SetTextColor(dc,color); TextOutW(dc,x,y,v.as_ptr(),v.len() as i32); }
}
fn wrapped(dc:HDC,x:i32,y:i32,s:&str) {
    let mut line=String::new();
    let mut y=y;
    for word in s.split_whitespace() {
        if line.len()+word.len()+1>55 && !line.is_empty() {
            text(dc,x,y,&line,rgb(202,211,224)); y+=17; line.clear();
        }
        if y>HEIGHT-26 { break; }
        if !line.is_empty() { line.push(' '); } line.push_str(word);
    }
    if !line.is_empty() && y<=HEIGHT-26 { text(dc,x,y,&line,rgb(202,211,224)); }
}
unsafe extern "system" fn wndproc(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM)->LRESULT {
    match msg {
        WM_MOUSEACTIVATE=>MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND=>1,
        WM_LBUTTONDOWN=>{
            let y=((l as u32>>16) as u16 as i16) as i32;
            if y>=FIRST && y<FIRST+ROW*ACTIONS.len() as i32 {
                let i=((y-FIRST)/ROW) as usize;
                SELECTED.store(i,Ordering::Relaxed);
                native::submit(ACTIONS[i]);
                unsafe { InvalidateRect(hwnd,std::ptr::null(),0); }
            }
            0
        },
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default();
            let dc=unsafe { BeginPaint(hwnd,&mut ps) };
            if !dc.is_null() {
                paint_rect(dc,RECT {left:0,top:0,right:WIDTH,bottom:HEIGHT},rgb(22,25,32));
                paint_rect(dc,RECT {left:0,top:0,right:WIDTH,bottom:4},rgb(74,164,217));
                let font=unsafe { GetStockObject(DEFAULT_GUI_FONT) };
                let previous=unsafe { SelectObject(dc,font) };
                unsafe { SetBkMode(dc,TRANSPARENT as i32); }
                text(dc,14,13,"VC MENU VI   /   NATIVE TRAINER",rgb(239,244,251));
                text(dc,14,39,&native::state(),rgb(151,187,209));
                text(dc,14,59,"Story Mode only",rgb(151,187,209));
                let selection=SELECTED.load(Ordering::Relaxed).min(ACTIONS.len()-1);
                for (i,action) in ACTIONS.iter().copied().enumerate() {
                    let y=FIRST+i as i32*ROW;
                    if i==selection {
                        paint_rect(dc,RECT {left:6,top:y,right:WIDTH-6,bottom:y+ROW-1},rgb(44,79,103));
                    }
                    let color=if native::has_all(action.required()) && native::player_snapshot().is_some() {
                        rgb(239,244,251)
                    } else { rgb(125,132,147) };
                    text(dc,14,y+6,action.label(),color);
                }
                let bottom=FIRST+ROW*ACTIONS.len() as i32;
                paint_rect(dc,RECT {left:8,top:bottom+6,right:WIDTH-8,bottom:bottom+7},rgb(75,85,98));
                wrapped(dc,14,bottom+12,&native::message());
                text(dc,14,HEIGHT-20,"Insert / Back: close    Up / Down    Enter",rgb(151,187,209));
                if !previous.is_null() { unsafe { SelectObject(dc,previous); } }
            }
            unsafe { EndPaint(hwnd,&ps); }
            0
        },
        _=>unsafe { DefWindowProcW(hwnd,msg,w,l) },
    }
}

fn foreground_game(menu:HWND)->Option<RECT> {
    let hwnd=unsafe { GetForegroundWindow() };
    if hwnd.is_null() || hwnd==menu { return None; }
    let mut pid=0;
    unsafe { GetWindowThreadProcessId(hwnd,&mut pid); }
    if pid!=unsafe { GetCurrentProcessId() } || unsafe { IsIconic(hwnd) }!=0 { return None; }
    let mut r=RECT::default();
    if unsafe { GetWindowRect(hwnd,&mut r) }==0 || r.right-r.left<WIDTH || r.bottom-r.top<200 {
        return None;
    }
    Some(r)
}

pub(crate) fn run(module:usize) {
    let class=wide("VCMenuVI.Trainer");
    let title=wide("VC Menu VI");
    let wc=WNDCLASSW {
        lpfnWndProc:Some(wndproc),
        hInstance:module as _,
        hCursor:unsafe { LoadCursorW(std::ptr::null_mut(),IDC_ARROW) },
        lpszClassName:class.as_ptr(),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) }==0 { return; }
    let hwnd=unsafe { CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE,
        class.as_ptr(),title.as_ptr(),WS_POPUP,30,30,WIDTH,HEIGHT,
        std::ptr::null_mut(),std::ptr::null_mut(),module as _,std::ptr::null()) };
    if hwnd.is_null() { return; }
    let keys=[VK_INSERT,VK_UP,VK_DOWN,VK_RETURN,VK_BACK];
    let mut down=[false;5];
    let mut open=false;
    let mut shown=false;
    let mut location=None;
    let mut refresh=std::time::Instant::now();
    loop {
        let mut msg=MSG::default();
        while unsafe { PeekMessageW(&mut msg,std::ptr::null_mut(),0,0,PM_REMOVE) }!=0 {
            if msg.message==WM_QUIT { return; }
            unsafe { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
        let mut edges=[false;5];
        for (i,k) in keys.into_iter().enumerate() {
            let held=(unsafe { GetAsyncKeyState(k as i32) } as u16&0x8000)!=0;
            edges[i]=held && !down[i]; down[i]=held;
        }
        let foreground=foreground_game(hwnd);
        if foreground.is_some() {
            if edges[0] { open=!open; if open { native::request_init(); } }
            if open {
                if edges[4] { open=false; }
                if edges[1] {
                    let i=SELECTED.load(Ordering::Relaxed);
                    SELECTED.store((i+ACTIONS.len()-1)%ACTIONS.len(),Ordering::Relaxed);
                }
                if edges[2] {
                    let i=SELECTED.load(Ordering::Relaxed);
                    SELECTED.store((i+1)%ACTIONS.len(),Ordering::Relaxed);
                }
                if edges[3] { native::submit(ACTIONS[SELECTED.load(Ordering::Relaxed)]); }
            }
        }
        if let Some(r)=foreground.filter(|_|open) {
            let pos=(r.left+24,r.top+48);
            if !shown || location!=Some(pos) {
                unsafe { SetWindowPos(hwnd,HWND_TOPMOST,pos.0,pos.1,WIDTH,HEIGHT,SWP_NOACTIVATE|SWP_SHOWWINDOW); }
                shown=true; location=Some(pos);
            }
            if edges.iter().any(|e|*e) || refresh.elapsed()>=Duration::from_millis(200) {
                unsafe { InvalidateRect(hwnd,std::ptr::null(),0); }
                refresh=std::time::Instant::now();
            }
        } else if shown {
            unsafe { ShowWindow(hwnd,SW_HIDE); } shown=false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
