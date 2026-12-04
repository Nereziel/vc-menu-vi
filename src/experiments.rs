//! Bounded diagnostic event logging only. The Fitness native observer and
//! replay were removed following a reported system crash during capture.
use crate::native;
use std::{collections::VecDeque,io::{self,Write},path::{Path,PathBuf},sync::Mutex,
    time::{SystemTime,UNIX_EPOCH}};

const LOG_LIMIT:usize=128;
static LOG:Mutex<VecDeque<String>>=Mutex::new(VecDeque::new());

fn stamp()->u128{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis()}
fn push_bounded(log:&mut VecDeque<String>,entry:String){
    if log.len()>=LOG_LIMIT{log.pop_front();}
    log.push_back(entry);
}
pub(crate) fn note(msg:impl AsRef<str>){
    let mut log=LOG.lock().unwrap_or_else(|e|e.into_inner());
    push_bounded(&mut log,format!("{} {}",stamp(),msg.as_ref()));
}
// Unique filenames even for successive exports within the same millisecond.
// Never truncate an existing log, and never silently switch to the host EXE
// directory or the system temp directory.
fn write_report(base:&Path,report:&str,at:u128)->io::Result<PathBuf>{
    for sequence in 0..16{
        let path=base.join(format!("vc-menu-vi-diagnostics-{at}-{}-{sequence}.log",std::process::id()));
        match std::fs::OpenOptions::new().create_new(true).write(true).open(&path){
            Ok(mut out)=>{
                let result=out.write_all(report.as_bytes()).and_then(|_|out.flush());
                drop(out);
                if let Err(e)=result{let _=std::fs::remove_file(&path);return Err(e);}
                return Ok(path);
            },
            Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists,"All diagnostic filenames occupied"))
}
pub(crate) fn export()->Result<PathBuf,String>{
    // UI thread only; no native handler patching, replay or disk IO in hooks.
    let notes=LOG.lock().unwrap_or_else(|e|e.into_inner()).iter().cloned().collect::<Vec<_>>();
    let mut report=format!("VC Menu VI diagnostics\nUnix milliseconds: {}\n{}\nBuild: Scarlett 1.0.2.1 / 6AF783D4\nFitness native capture/replay: REMOVED\n\nRecent experiment events (saved levels are zero-based):\n",
        stamp(),native::state());
    let base=crate::config::data_directory().ok_or("Trainer DLL directory unavailable; no diagnostics file written.")?;
    // Startup details precede the event list; none of these reads call a native.
    let header=format!("Loader: {}\nTrainer directory: {}\nLast status: {}\nINI warning: {}\nLocation storage: {}\n\n",
        if cfg!(feature="hosted-mod"){"hosted"}else{"DXGI proxy"},
        base.display(),native::message(),crate::config::warning().unwrap_or("none"),crate::teleport::storage_label());
    let marker="Recent experiment events (saved levels are zero-based):\n";
    let timing=crate::assist::timing_report();
    report=report.replacen(marker,&format!("{header}{timing}\n{marker}"),1);
    for n in notes{report.push_str(&n);report.push('\n');}
    write_report(base,&report,stamp()).map_err(|e|format!("Could not save diagnostics in {}: {e}",base.display()))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn exports_do_not_overwrite_logs_with_same_timestamp(){
        let nonce=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("vc-menu-vi-log-test-{}-{nonce}",std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let first=write_report(&dir,"first",123).unwrap();
        let second=write_report(&dir,"second",123).unwrap();
        assert_ne!(first,second);
        assert_eq!(first.parent(),Some(dir.as_path()));
        assert_eq!(second.parent(),Some(dir.as_path()));
        assert_eq!(std::fs::read_to_string(first).unwrap(),"first");
        assert_eq!(std::fs::read_to_string(second).unwrap(),"second");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn diagnostic_log_retains_only_recent_events(){
        let mut log=VecDeque::new();
        for i in 0..(LOG_LIMIT+5){push_bounded(&mut log,i.to_string());}
        assert_eq!(log.len(),LOG_LIMIT);
        assert_eq!(log.front().map(String::as_str),Some("5"));
        assert_eq!(log.back().map(String::as_str),Some("132"));
    }
}
