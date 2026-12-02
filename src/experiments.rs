//! Bounded diagnostic event logging only. The Fitness native observer and
//! replay were removed following a reported system crash during capture.
use crate::native;
use std::{collections::VecDeque,io::Write,path::PathBuf,sync::Mutex,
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
pub(crate) fn export()->Result<PathBuf,String>{
    // UI thread only; no native handler patching, replay or disk IO in hooks.
    let notes=LOG.lock().unwrap_or_else(|e|e.into_inner()).iter().cloned().collect::<Vec<_>>();
    let mut report=format!("VC Menu VI diagnostics\nUnix milliseconds: {}\n{}\nBuild: Scarlett 1.0.2.1 / 6AF783D4\nFitness native capture/replay: REMOVED\n\nRecent experiment events (saved levels are zero-based):\n",
        stamp(),native::state());
    for n in notes{report.push_str(&n);report.push('\n');}
    let base=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.to_owned()))
        .unwrap_or_else(std::env::temp_dir);
    let path=base.join(format!("vc-menu-vi-diagnostics-{}.log",stamp()));
    let mut out=std::fs::OpenOptions::new().create_new(true).write(true).open(&path)
        .map_err(|e|format!("Could not create diagnostics log: {e}"))?;
    out.write_all(report.as_bytes()).map_err(|e|format!("Could not write diagnostics log: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn diagnostic_log_retains_only_recent_events(){
        let mut log=VecDeque::new();
        for i in 0..(LOG_LIMIT+5){push_bounded(&mut log,i.to_string());}
        assert_eq!(log.len(),LOG_LIMIT);
        assert_eq!(log.front().map(String::as_str),Some("5"));
        assert_eq!(log.back().map(String::as_str),Some("132"));
    }
}
