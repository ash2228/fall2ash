//! fall2ash: push to talk from the default microphone with the WinMM waveIn
//! API. Windows' wave mapper converts the device to PCM16 24 kHz mono, the
//! format the brain's audio_in frames carry, so no resampling happens here.

use std::io::BufRead;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, waveInAddBuffer, waveInClose,
    waveInOpen, waveInPrepareHeader, waveInReset, waveInStart, waveInStop, waveInUnprepareHeader,
};

const RATE: u32 = 24_000;
const BUFFERS: usize = 8;
const BUFFER_BYTES: usize = (RATE as usize * 2) / 10; // 100 ms
/// The brain refuses longer recordings; stop a little before.
const MAX_TALK: Duration = Duration::from_secs(55);
const WHDR_DONE: u32 = 0x1;

/// One push to talk: Enter starts it, Enter sends it, `q` then Enter quits.
pub fn push_to_talk() -> Result<Option<Vec<u8>>, String> {
    let stdin = std::io::stdin();
    println!();
    println!("[voice] Press Enter and speak (type q and Enter to quit).");
    let mut line = String::new();
    if stdin.lock().read_line(&mut line).map_err(|e| e.to_string())? == 0 {
        return Ok(None);
    }
    if line.trim().eq_ignore_ascii_case("q") {
        return Ok(None);
    }
    println!("[voice] Listening... press Enter to send.");
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        let mut l = String::new();
        let _ = std::io::stdin().lock().read_line(&mut l);
        flag.store(true, Ordering::SeqCst);
    });
    let pcm = record_until(&stop)?;
    println!("[voice] Recorded {:.1} s.", pcm.len() as f64 / (RATE as f64 * 2.0));
    Ok(Some(pcm))
}

fn record_until(stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut hwi = HWAVEIN::default();
    let rc = unsafe { waveInOpen(Some(&mut hwi), WAVE_MAPPER, &fmt, None, None, CALLBACK_NULL) };
    if rc != 0 {
        return Err(format!(
            "no microphone (waveInOpen error {rc}): check Settings > Privacy > Microphone allows desktop apps"
        ));
    }
    let mut data: Vec<Vec<u8>> = (0..BUFFERS).map(|_| vec![0u8; BUFFER_BYTES]).collect();
    let mut hdrs: Vec<WAVEHDR> = (0..BUFFERS).map(|_| WAVEHDR::default()).collect();
    let hsize = std::mem::size_of::<WAVEHDR>() as u32;
    let mut out = Vec::new();
    let mut next = 0;
    let result = (|| -> Result<(), String> {
        for (h, d) in hdrs.iter_mut().zip(data.iter_mut()) {
            h.lpData = windows::core::PSTR(d.as_mut_ptr());
            h.dwBufferLength = BUFFER_BYTES as u32;
            unsafe {
                check(waveInPrepareHeader(hwi, h, hsize), "prepare")?;
                check(waveInAddBuffer(hwi, h, hsize), "add")?;
            }
        }
        unsafe { check(waveInStart(hwi), "start")? };
        let started = Instant::now();
        loop {
            let h = &mut hdrs[next];
            if h.dwFlags & WHDR_DONE != 0 {
                out.extend_from_slice(&data[next][..h.dwBytesRecorded as usize]);
                let h = &mut hdrs[next];
                h.dwFlags &= !WHDR_DONE;
                h.dwBytesRecorded = 0;
                unsafe { check(waveInAddBuffer(hwi, h, hsize), "add")? };
                next = (next + 1) % BUFFERS;
                continue;
            }
            if stop.load(Ordering::SeqCst) {
                break;
            }
            if started.elapsed() >= MAX_TALK {
                println!("[voice] {} s reached: sending.", MAX_TALK.as_secs());
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    })();
    unsafe {
        let _ = waveInStop(hwi);
        let _ = waveInReset(hwi);
        // Reset returns every queued buffer; the oldest is `next`, so keep
        // what they hold in that order.
        for i in 0..BUFFERS {
            let k = (next + i) % BUFFERS;
            let h = &mut hdrs[k];
            if result.is_ok() && h.dwFlags & WHDR_DONE != 0 && h.dwBytesRecorded > 0 {
                out.extend_from_slice(&data[k][..h.dwBytesRecorded as usize]);
            }
            let _ = waveInUnprepareHeader(hwi, h, hsize);
        }
        let _ = waveInClose(hwi);
    }
    result.map(|_| out)
}

fn check(rc: u32, what: &str) -> Result<(), String> {
    if rc == 0 { Ok(()) } else { Err(format!("microphone {what} failed (error {rc})")) }
}
