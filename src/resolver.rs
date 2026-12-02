//! Pure native-stub and script-tick resolver for Scarlett 1.0.2.1.
//! Algorithm based on oakboat/gta6master c274e4d0 (MIT); see THIRD_PARTY.md.
use std::collections::{HashMap, HashSet};

pub(crate) const UPDATE_ALL: [u8; 19] = [
    0x41,0x57,0x41,0x56,0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x28,
    0x48,0x8D,0xB1,0x10,0x07,0,0,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Handler {
    pub rva: u32,
    pub fingerprint: [u8; 16],
}

pub(crate) struct Resolved {
    pub handlers: HashMap<u64, Handler>,
    pub update: Handler,
    pub ambiguous: usize,
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

// The native wrapper has a negative argument-count branch which loads its
// own 64-bit identifier. Do not select arbitrary mov-immediates in .text.
fn stub_hash(text: &[u8], start: usize, len: usize) -> Option<u64> {
    let code = text.get(start..start.checked_add(len.min(64))?)?;
    let mut found = None;
    for i in 0..code.len().saturating_sub(3) {
        if code.get(i..i+4) != Some(&[0x83,0x79,0x10,0x00]) { continue; }
        let mut branch = None;
        for j in i+4..(i+16).min(code.len()) {
            let (width, displacement) = match code.get(j..j+2)? {
                [0x78, rel] => (2, *rel as i8 as isize),
                [0x0F, 0x88] => (6, u32_at(code,j+2)? as i32 as isize),
                _ => continue,
            };
            let target = start.checked_add(j)?.checked_add(width)?.checked_add_signed(displacement)?;
            if target <= start || target-start > 4096 { return None; }
            branch = Some(target);
            break;
        }
        let target = branch?;
        let mut literal = None;
        for j in 0..16 {
            let p = target.checked_add(j)?;
            let bytes = text.get(p..p.checked_add(10)?)?;
            if bytes[0] == 0x48 && (0xB8..=0xBF).contains(&bytes[1]) {
                let hash = u64::from_le_bytes(bytes[2..10].try_into().ok()?);
                if hash == 0 || hash == u64::MAX { return None; }
                literal = Some(hash);
                break;
            }
        }
        let hash = literal?;
        if found.is_some_and(|other| other != hash) { return None; }
        found = Some(hash);
    }
    found
}

pub(crate) fn resolve(text_rva: u32, text: &[u8], pdata: &[u8])
    -> Result<Resolved, &'static str>
{
    if pdata.is_empty() || pdata.len()%12 != 0 || pdata.len()/12 > 2_000_000 {
        return Err("Invalid PE exception directory.");
    }
    let mut handlers = HashMap::new();
    let mut ambiguous = HashSet::new();
    let mut update: Option<Handler> = None;
    for rec in pdata.chunks_exact(12) {
        let start = u32_at(rec,0).unwrap();
        let end = u32_at(rec,4).unwrap();
        let Some(len) = end.checked_sub(start).map(|v| v as usize) else { continue; };
        let Some(offset) = start.checked_sub(text_rva).map(|v| v as usize) else { continue; };
        if len < 16 || offset.checked_add(len).is_none_or(|v| v > text.len()) { continue; }
        let fingerprint = text[offset..offset+16].try_into().unwrap();
        let handler = Handler { rva:start, fingerprint };
        if len >= UPDATE_ALL.len() && text[offset..offset+UPDATE_ALL.len()] == UPDATE_ALL {
            if update.is_some_and(|h| h.rva != start) { return Err("Script UpdateAll signature is ambiguous."); }
            update = Some(handler);
        }
        if let Some(hash) = stub_hash(text,offset,len) {
            if ambiguous.contains(&hash) { continue; }
            match handlers.get(&hash) {
                Some(old) if *old != handler => {
                    handlers.remove(&hash);
                    ambiguous.insert(hash);
                }
                Some(_) => {},
                None => { handlers.insert(hash,handler); },
            }
        }
    }
    Ok(Resolved { handlers, update:update.ok_or("Script UpdateAll signature missing.")?,
        ambiguous:ambiguous.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stub(text: &mut [u8], at: usize, hash: u64) {
        text[at..at+6].copy_from_slice(&[0x83,0x79,0x10,0,0x78,0x16]);
        text[at+28..at+30].copy_from_slice(&[0x48,0xB8]);
        text[at+30..at+38].copy_from_slice(&hash.to_le_bytes());
    }
    fn entry(pdata: &mut Vec<u8>, at: u32, len: u32) {
        for v in [0x1000+at,0x1000+at+len,0] { pdata.extend(v.to_le_bytes()); }
    }
    #[test]
    fn resolves_hash_and_unique_update() {
        let mut text=vec![0x90;256];
        stub(&mut text,0,0x123456789abcdef0);
        text[128..147].copy_from_slice(&UPDATE_ALL);
        let mut p=Vec::new(); entry(&mut p,0,64); entry(&mut p,128,64);
        let r=resolve(0x1000,&text,&p).unwrap();
        assert_eq!(r.handlers[&0x123456789abcdef0].rva,0x1000);
        assert_eq!(r.update.rva,0x1080);
    }
    #[test]
    fn refuses_ambiguous_hash_and_tick() {
        let mut text=vec![0x90;256];
        stub(&mut text,0,42); stub(&mut text,64,42);
        text[128..147].copy_from_slice(&UPDATE_ALL);
        let mut p=Vec::new(); entry(&mut p,0,64); entry(&mut p,64,64); entry(&mut p,128,64);
        let r=resolve(0x1000,&text,&p).unwrap();
        assert_eq!(r.ambiguous,1); assert!(!r.handlers.contains_key(&42));
        text[192..211].copy_from_slice(&UPDATE_ALL); entry(&mut p,192,64);
        assert!(resolve(0x1000,&text,&p).is_err());
    }
    #[test]
    fn rejects_bad_branches_and_truncated_tables() {
        let mut text=vec![0x90;64]; stub(&mut text,0,42);
        text[5]=0x80; assert!(stub_hash(&text,0,64).is_none());
        assert!(resolve(0x1000,&text,&[0;11]).is_err());
    }
}
