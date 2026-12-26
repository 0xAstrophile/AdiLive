// ---------------------------------------------------------------------
// Windows Media Foundation backend: IMFSourceReader decoding via
// system codecs (MP4/MOV/MKV/WebM/AVI/WMV/MP3/... as installed).
// Video is converted to RGB32, audio to 48 kHz stereo PCM16 by MF.
// ---------------------------------------------------------------------

// Extracted from media.rs; only compiled on Windows.

use crate::compose::Frame;
use crate::media::MediaInfo;
use std::ffi::c_void;
use windows::core::{Interface, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const FIRST_VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const MEDIA_SOURCE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;

/// PROPVARIANT layout (24 bytes on x64). The typed
/// SetCurrentPosition/GetPresentationAttribute bindings need the
/// `Win32_System_Com_StructuredStorage` + `Win32_System_Variant`
/// windows-crate features, which are not enabled in Cargo.toml,
/// so those two calls go through the vtable directly (indices
/// verified against the generated IMFSourceReader_Vtbl).
#[repr(C)]
struct PropVariant {
    vt: u16,
    _reserved: [u16; 3],
    value: u64,
    _pad: u64,
}
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;

fn vtable_fn<T>(reader: &IMFSourceReader, index: usize) -> T {
    unsafe {
        let vtbl = *(reader.as_raw() as *const *const usize);
        std::mem::transmute_copy(&*vtbl.add(index))
    }
}

fn set_current_position(reader: &IMFSourceReader, seconds: f64) -> Result<(), String> {
    type Fn = unsafe extern "system" fn(*mut c_void, *const GUID, *const PropVariant) -> HRESULT;
    let f: Fn = vtable_fn(reader, 8); // SetCurrentPosition
    let var = PropVariant {
        vt: VT_I8,
        _reserved: [0; 3],
        value: (seconds * 10_000_000.0) as i64 as u64,
        _pad: 0,
    };
    unsafe { f(reader.as_raw(), std::ptr::null(), &var) }
        .ok()
        .map_err(|e| format!("Media Foundation seek failed: {e}"))
}

fn presentation_duration(reader: &IMFSourceReader) -> Option<f64> {
    type Fn = unsafe extern "system" fn(*mut c_void, u32, *const GUID, *mut PropVariant) -> HRESULT;
    let f: Fn = vtable_fn(reader, 12); // GetPresentationAttribute
    let mut var = PropVariant {
        vt: 0,
        _reserved: [0; 3],
        value: 0,
        _pad: 0,
    };
    let hr = unsafe { f(reader.as_raw(), MEDIA_SOURCE, &MF_PD_DURATION, &mut var) };
    if hr.is_ok() && var.vt == VT_UI8 {
        Some(var.value as f64 / 10_000_000.0)
    } else {
        None
    }
}

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

fn codec_name(subtype: &GUID, video: bool) -> String {
    let known: &[(&GUID, &str)] = if video {
        &[
            (&MFVideoFormat_H264, "H.264"),
            (&MFVideoFormat_HEVC, "HEVC (H.265)"),
            (&MFVideoFormat_VP90, "VP9"),
            (&MFVideoFormat_AV1, "AV1"),
            (&MFVideoFormat_MP4V, "MPEG-4 Part 2"),
            (&MFVideoFormat_MJPG, "MJPEG"),
            (&MFVideoFormat_WMV3, "WMV3"),
            (&MFVideoFormat_RGB32, "RGB32"),
        ]
    } else {
        &[
            (&MFAudioFormat_AAC, "AAC"),
            (&MFAudioFormat_MP3, "MP3"),
            (&MFAudioFormat_Dolby_AC3, "AC-3"),
            (&MFAudioFormat_Opus, "Opus"),
            (&MFAudioFormat_PCM, "PCM"),
            (&MFAudioFormat_Float, "PCM float"),
        ]
    };
    for (g, name) in known {
        if guid_eq(subtype, g) {
            return name.to_string();
        }
    }
    // Many MF subtypes embed a FourCC in data1.
    let fourcc = subtype.data1.to_le_bytes();
    if fourcc.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
        return String::from_utf8_lossy(&fourcc).trim().to_string();
    }
    format!("codec {:08x}", subtype.data1)
}

pub struct MfPlayer {
    reader: IMFSourceReader,
    pub info: MediaInfo,
    width: u32,
    height: u32,
    stride: i32,
    has_video: bool,
    has_audio: bool,
    video_eos: bool,
    audio_eos: bool,
    pending_frame: Option<(f64, Frame)>,
    pending_audio: Option<(f64, Vec<f32>)>,
    last_position: f64,
    com_initialized: bool,
}

// The reader is only ever used from the media source thread that
// owns this player; COM was initialized MTA on that thread.
unsafe impl Send for MfPlayer {}

impl Drop for MfPlayer {
    fn drop(&mut self) {
        // Release the reader before MFShutdown/CoUninitialize:
        // swap in a leaked clone is not possible, so drop order
        // is: fields drop after this body. MFShutdown is
        // refcounted and tolerant of live objects; the reader's
        // own Release happens right after.
        unsafe {
            let _ = MFShutdown();
            if self.com_initialized {
                CoUninitialize();
            }
        }
    }
}

impl MfPlayer {
    pub fn open(path: &str) -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            // S_OK / S_FALSE both need CoUninitialize;
            // RPC_E_CHANGED_MODE (0x80010106) means the thread is
            // already STA — MF still works, just don't uninit.
            let com_initialized = hr.is_ok();
            if hr.is_err() && hr.0 != 0x8001_0106u32 as i32 {
                return Err(format!("COM initialization failed: {hr:?}"));
            }
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
                if com_initialized {
                    CoUninitialize();
                }
                return Err(format!("Media Foundation startup failed: {e}"));
            }
            match Self::open_inner(path, com_initialized) {
                Ok(p) => Ok(p),
                Err(e) => {
                    let _ = MFShutdown();
                    if com_initialized {
                        CoUninitialize();
                    }
                    Err(e)
                }
            }
        }
    }

    unsafe fn open_inner(path: &str, com_initialized: bool) -> Result<Self, String> {
        // Enable the video processor so any codec can convert to RGB32.
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1)
            .map_err(|e| format!("Media Foundation attributes failed: {e}"))?;
        let attrs = attrs.ok_or("Media Foundation attributes missing")?;
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

        let wide = HSTRING::from(path);
        let reader = MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), &attrs).map_err(|e| {
            format!(
                "Windows could not open this file with Media Foundation \
                     (unsupported container/codec, or a missing codec extension): {e}"
            )
        })?;

        let _ = reader.SetStreamSelection(ALL_STREAMS, false);

        // Probe first video / first audio stream.
        let mut video_codec = String::new();
        let mut audio_codec = String::new();
        let mut width = 0u32;
        let mut height = 0u32;
        let mut has_video = false;
        let mut has_audio = false;

        if let Ok(native) = reader.GetNativeMediaType(FIRST_VIDEO, 0) {
            if let Ok(sub) = native.GetGUID(&MF_MT_SUBTYPE) {
                video_codec = codec_name(&sub, true);
            }
            if let Ok(size) = native.GetUINT64(&MF_MT_FRAME_SIZE) {
                width = (size >> 32) as u32;
                height = (size & 0xffff_ffff) as u32;
            }
            has_video = true;
        }
        if let Ok(native) = reader.GetNativeMediaType(FIRST_AUDIO, 0) {
            if let Ok(sub) = native.GetGUID(&MF_MT_SUBTYPE) {
                audio_codec = codec_name(&sub, false);
            }
            has_audio = true;
        }
        if !has_video && !has_audio {
            return Err("Media Foundation found no video or audio stream in this file.".into());
        }

        let mut stride: i32 = 0;
        if has_video {
            reader
                .SetStreamSelection(FIRST_VIDEO, true)
                .map_err(|e| format!("Media Foundation video stream select failed: {e}"))?;
            let out_type = MFCreateMediaType()
                .map_err(|e| format!("Media Foundation media type failed: {e}"))?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("Media Foundation video type failed: {e}"))?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|e| format!("Media Foundation video type failed: {e}"))?;
            reader
                .SetCurrentMediaType(FIRST_VIDEO, None, &out_type)
                .map_err(|e| {
                    format!(
                        "Media Foundation cannot decode the {video_codec} video \
                         in this file (a codec extension may be missing): {e}"
                    )
                })?;
            if let Ok(current) = reader.GetCurrentMediaType(FIRST_VIDEO) {
                if let Ok(size) = current.GetUINT64(&MF_MT_FRAME_SIZE) {
                    width = (size >> 32) as u32;
                    height = (size & 0xffff_ffff) as u32;
                }
                if let Ok(s) = current.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                    stride = s as i32;
                }
            }
            if stride == 0 {
                stride = width as i32 * 4;
            }
        }
        if has_audio {
            reader
                .SetStreamSelection(FIRST_AUDIO, true)
                .map_err(|e| format!("Media Foundation audio stream select failed: {e}"))?;
            let out_type = MFCreateMediaType()
                .map_err(|e| format!("Media Foundation media type failed: {e}"))?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| format!("Media Foundation audio type failed: {e}"))?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|e| format!("Media Foundation audio type failed: {e}"))?;
            let _ = out_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48000);
            let _ = out_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2);
            let _ = out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
            reader
                .SetCurrentMediaType(FIRST_AUDIO, None, &out_type)
                .map_err(|e| {
                    format!(
                        "Media Foundation cannot decode the {audio_codec} audio \
                         in this file (a codec extension may be missing): {e}"
                    )
                })?;
        }

        let duration = presentation_duration(&reader).unwrap_or(0.0);
        let format = std::path::Path::new(path)
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| "Media".into());
        let info = MediaInfo {
            duration,
            width,
            height,
            has_video,
            has_audio,
            format,
            video_codec,
            audio_codec,
            backend: "media-foundation".into(),
            has_b_frames: false,
        };
        Ok(Self {
            reader,
            info,
            width,
            height,
            stride,
            has_video,
            has_audio,
            video_eos: false,
            audio_eos: false,
            pending_frame: None,
            pending_audio: None,
            last_position: 0.0,
            com_initialized,
        })
    }

    pub fn seek(&mut self, target: f64) -> Option<Frame> {
        self.pending_frame = None;
        self.pending_audio = None;
        self.video_eos = false;
        self.audio_eos = false;
        self.last_position = target;
        if set_current_position(&self.reader, target).is_err() {
            return None;
        }
        // Read forward to the first frame at/after the target so a
        // paused preview updates; discard audio before the target.
        let (frame, _pcm) = self.advance(target, 0.0);
        if frame.is_some() {
            return frame;
        }
        // No frame exactly due (e.g. sparse keyframes): pull one
        // more video sample regardless of timestamp.
        if self.has_video && !self.video_eos {
            if let Some((_, f)) = self.read_video_sample() {
                return Some(f);
            }
        }
        None
    }

    pub fn advance(&mut self, position: f64, volume: f32) -> (Option<Frame>, Vec<f32>) {
        if position + 0.5 < self.last_position {
            let frame = self.seek(position);
            return (frame, Vec::new());
        }
        self.last_position = position;
        let mut shown = None;
        if self.has_video {
            loop {
                if let Some((ts, _)) = &self.pending_frame {
                    if *ts <= position {
                        shown = self.pending_frame.take().map(|(_, f)| f);
                        continue;
                    }
                    break;
                }
                if self.video_eos {
                    break;
                }
                match self.read_video_sample() {
                    Some((ts, frame)) => {
                        if ts <= position {
                            shown = Some(frame);
                        } else {
                            self.pending_frame = Some((ts, frame));
                            break;
                        }
                    }
                    None => break,
                }
            }
        }
        let mut pcm = Vec::new();
        if self.has_audio {
            loop {
                if let Some((ts, _)) = &self.pending_audio {
                    if *ts <= position {
                        if let Some((_, chunk)) = self.pending_audio.take() {
                            pcm.extend(chunk.iter().map(|s| s * volume));
                        }
                        continue;
                    }
                    break;
                }
                if self.audio_eos {
                    break;
                }
                match self.read_audio_sample() {
                    Some((ts, chunk)) => {
                        if ts <= position {
                            pcm.extend(chunk.iter().map(|s| s * volume));
                        } else {
                            self.pending_audio = Some((ts, chunk));
                            break;
                        }
                    }
                    None => break,
                }
            }
        }
        (shown, pcm)
    }

    /// Read one video sample -> (timestamp secs, RGBA frame).
    fn read_video_sample(&mut self) -> Option<(f64, Frame)> {
        loop {
            let mut flags: u32 = 0;
            let mut timestamp: i64 = 0;
            let mut sample: Option<IMFSample> = None;
            let result = unsafe {
                self.reader.ReadSample(
                    FIRST_VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
            };
            if result.is_err() {
                self.video_eos = true;
                return None;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.video_eos = true;
            }
            let Some(sample) = sample else {
                if self.video_eos {
                    return None;
                }
                continue; // stream tick / type change: read again
            };
            let buffer = unsafe { sample.ConvertToContiguousBuffer() }.ok()?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut len: u32 = 0;
            unsafe {
                buffer.Lock(&mut ptr, None, Some(&mut len)).ok()?;
            }
            let frame = self.rgb32_to_rgba(ptr, len as usize);
            unsafe {
                let _ = buffer.Unlock();
            }
            return frame.map(|f| (timestamp as f64 / 10_000_000.0, f));
        }
    }

    fn rgb32_to_rgba(&self, ptr: *const u8, len: usize) -> Option<Frame> {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 || ptr.is_null() {
            return None;
        }
        let stride = self.stride;
        let row_bytes = stride.unsigned_abs() as usize;
        if row_bytes < w * 4 || len < row_bytes * (h - 1) + w * 4 {
            return None;
        }
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            // Negative stride = bottom-up image.
            let src_y = if stride < 0 { h - 1 - y } else { y };
            let row = unsafe { std::slice::from_raw_parts(ptr.add(src_y * row_bytes), w * 4) };
            let dst = &mut rgba[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                // RGB32 in memory is BGRA; alpha is undefined.
                dst[x * 4] = row[x * 4 + 2];
                dst[x * 4 + 1] = row[x * 4 + 1];
                dst[x * 4 + 2] = row[x * 4];
                dst[x * 4 + 3] = 255;
            }
        }
        Some(Frame {
            width: self.width,
            height: self.height,
            rgba,
        })
    }

    /// Read one audio sample -> (timestamp secs, stereo f32 @48k,
    /// volume not yet applied so pending chunks stay reusable).
    fn read_audio_sample(&mut self) -> Option<(f64, Vec<f32>)> {
        loop {
            let mut flags: u32 = 0;
            let mut timestamp: i64 = 0;
            let mut sample: Option<IMFSample> = None;
            let result = unsafe {
                self.reader.ReadSample(
                    FIRST_AUDIO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
            };
            if result.is_err() {
                self.audio_eos = true;
                return None;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.audio_eos = true;
            }
            let Some(sample) = sample else {
                if self.audio_eos {
                    return None;
                }
                continue;
            };
            let buffer = unsafe { sample.ConvertToContiguousBuffer() }.ok()?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let mut len: u32 = 0;
            unsafe {
                buffer.Lock(&mut ptr, None, Some(&mut len)).ok()?;
            }
            let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
            let pcm: Vec<f32> = bytes
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
                .collect();
            unsafe {
                let _ = buffer.Unlock();
            }
            return Some((timestamp as f64 / 10_000_000.0, pcm));
        }
    }
}
