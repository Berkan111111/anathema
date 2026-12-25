//! Makes Apple's bluetoothd take a third-party (MediaTek) controller: the patches of acidanthera's BlueToolFixup
//! (BSD), applied to the file at install time, followed by an ad-hoc signature that keeps identifier and entitlements
//! so that the trust cache lists it as a patched Apple program. Anything unexpected gives None, and the caller keeps
//! bluetoothd off as before.

use sha2::{Digest, Sha256, Sha384};

struct Patch {
    find: &'static [u8],
    /// bytes written over the start of the match
    put: &'static [u8],
    /// exactly one match in the file, or (false) the first match of every 4 KiB page, as the kext patches pages
    once: bool,
    /// more bytes that must match, at this offset from the start
    then: (usize, &'static [u8]),
}

const PATCHES: [Patch; 4] = [
    // vendor check: jump as if the controller were Broadcom's
    Patch { find: &[0x81, 0xfa, 0x5c, 0x0a, 0, 0, 0x74], put: &[0x81, 0xfa, 0x5c, 0x0a, 0, 0, 0xeb], once: true, then: (0, &[]) },
    // chipset range checks: 0 (THIRD_PARTY_DONGLE) is valid
    Patch { find: &[0x81, 0xf9, 0xcf, 0x07, 0, 0, 0x72], put: &[0x81, 0xf9, 0xcf, 0x07, 0, 0, 0xeb], once: false, then: (0, &[]) },
    Patch { find: &[0x81, 0xf9, 0x6f, 0x17, 0, 0, 0x77, 0x30], put: &[0x90; 8], once: true, then: (0, &[]) },
    // A2DP: don't depend on HCI Read Clock in the fast-connect path (xor r14d, r14d; jmp)
    Patch { find: &[0x45, 0x85, 0xf6, 0x74, 0x25, 0x48, 0x8d, 0x05], put: &[0x45, 0x31, 0xf6, 0xeb, 0x25], once: true, then: (12, &[0x48, 0x8b, 0x18]) },
];

const LC_CODE_SIGNATURE: u32 = 0x1d;
const SUPERBLOB: u32 = 0xfade0cc0;
const CODEDIRECTORY: u32 = 0xfade0c02;
const BLOBWRAPPER: u32 = 0xfade0b01;
const CS_ADHOC: u32 = 2;

fn be(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

fn le(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// The patched and re-signed file, or None: not a thin x86_64 Mach-O, a site is missing or ambiguous, or a signature
/// layout this does not know.
pub fn patch(file: &[u8]) -> Option<Vec<u8>> {
    let mut d = file.to_vec();
    if d.get(..8)? != [0xcf, 0xfa, 0xed, 0xfe, 0x07, 0, 0, 0x01] {
        return None;
    }
    let mut at = 32;
    let mut sig = None;
    for _ in 0..le(&d, 16)? {
        if le(&d, at)? as u32 == LC_CODE_SIGNATURE {
            sig = Some((le(&d, at + 8)?, le(&d, at + 12)?));
        }
        let size = le(&d, at + 4)?;
        if size < 8 {
            return None;
        }
        at += size;
    }
    let (sigoff, siglen) = sig?;
    if sigoff.checked_add(siglen)? > d.len() {
        return None;
    }
    for p in &PATCHES {
        let hits: Vec<usize> = d[..sigoff].windows(p.find.len()).enumerate().filter(|(i, w)| *w == p.find && d[i + p.then.0..].starts_with(p.then.1)).map(|(i, _)| i).collect();
        if hits.is_empty() || (p.once && hits.len() != 1) {
            return None;
        }
        let mut page = usize::MAX;
        for h in hits {
            if h / 4096 != page {
                page = h / 4096;
                d[h..h + p.put.len()].copy_from_slice(p.put);
            }
        }
    }
    resign(&mut d, sigoff)?;
    Some(d)
}

/// New page hashes in every CodeDirectory, the ad-hoc flag, and no CMS signature.
fn resign(d: &mut [u8], sb: usize) -> Option<()> {
    if be(d, sb)? as u32 != SUPERBLOB {
        return None;
    }
    let mut dirs = 0;
    for i in 0..be(d, sb + 8)? {
        let slot = be(d, sb + 12 + i * 8)?;
        let blob = sb + be(d, sb + 16 + i * 8)?;
        match be(d, blob)? as u32 {
            CODEDIRECTORY => {
                let flags = be(d, blob + 12)? as u32 | CS_ADHOC;
                d.get_mut(blob + 12..blob + 16)?.copy_from_slice(&flags.to_be_bytes());
                let hashes = blob + be(d, blob + 16)?;
                let (count, limit) = (be(d, blob + 28)?, be(d, blob + 32)?);
                let (size, kind, shift) = (*d.get(blob + 36)? as usize, *d.get(blob + 37)?, *d.get(blob + 39)?);
                if shift == 0 || shift > 16 || limit > sb || count != limit.div_ceil(1 << shift) {
                    return None;
                }
                for n in 0..count {
                    let page = &d[n << shift..limit.min((n + 1) << shift)];
                    let h = match kind {
                        1 => sha1::Sha1::digest(page).to_vec(),
                        2 | 3 => Sha256::digest(page).to_vec(),
                        4 => Sha384::digest(page).to_vec(),
                        _ => return None,
                    };
                    d.get_mut(hashes + n * size..hashes + (n + 1) * size)?.copy_from_slice(h.get(..size)?);
                }
                dirs += 1;
            }
            // the CMS wrapper becomes an empty one, as in an ad-hoc signature
            BLOBWRAPPER if slot == 0x10000 => {
                d.get_mut(blob + 4..blob + 8)?.copy_from_slice(&8u32.to_be_bytes());
            }
            _ => {}
        }
    }
    (dirs > 0).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_bluetoothd() {
        let Ok(p) = std::env::var("BLUETOOTHD") else { return };
        let out = patch(&std::fs::read(p).unwrap()).expect("patterns");
        std::fs::write(std::env::var("BLUETOOTHD_OUT").unwrap(), out).unwrap();
    }
}
