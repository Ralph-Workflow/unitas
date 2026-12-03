use std::ffi::{CString, c_char, c_double, c_int, c_uint, c_void};
use std::path::Path;
use std::sync::OnceLock;

use libloading::Library;
use unitas_asset::video_import::CookedVideo;

use super::{DecodedAudioTrack, DecodedVideoClip, DecodedVideoFrames, VideoDecodeError};

#[cfg(not(target_arch = "wasm32"))]
const AVMEDIA_TYPE_VIDEO: c_int = 0;
#[cfg(not(target_arch = "wasm32"))]
const AVMEDIA_TYPE_AUDIO: c_int = 1;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_U8: c_int = 0;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_S16: c_int = 1;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_S32: c_int = 2;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_FLT: c_int = 3;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_DBL: c_int = 4;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_U8P: c_int = 5;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_S16P: c_int = 6;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_S32P: c_int = 7;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_FLTP: c_int = 8;
#[cfg(not(target_arch = "wasm32"))]
const AV_SAMPLE_FMT_DBLP: c_int = 9;
#[cfg(not(target_arch = "wasm32"))]
const AV_PIX_FMT_RGBA: c_int = 26;
#[cfg(not(target_arch = "wasm32"))]
const SWS_BILINEAR: c_int = 2;

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
#[derive(Clone, Copy)]
struct AvRational {
    num: c_int,
    den: c_int,
}

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
struct AvFormatContextPrefix {
    av_class: *const c_void,
    iformat: *const c_void,
    oformat: *const c_void,
    priv_data: *mut c_void,
    pb: *mut c_void,
    ctx_flags: c_int,
    nb_streams: c_uint,
    streams: *mut *mut AvStreamPrefix,
}

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
struct AvStreamPrefix {
    av_class: *const c_void,
    index: c_int,
    id: c_int,
    codecpar: *mut AvCodecParametersPrefix,
    priv_data: *mut c_void,
    time_base: AvRational,
}

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
struct AvChannelLayoutPrefix {
    order: c_int,
    nb_channels: c_int,
    u_mask: u64,
    opaque: *mut c_void,
}

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
struct AvCodecParametersPrefix {
    codec_type: c_int,
    codec_id: c_int,
    codec_tag: u32,
    extradata: *mut u8,
    extradata_size: c_int,
    coded_side_data: *mut c_void,
    nb_coded_side_data: c_int,
    format: c_int,
    bit_rate: i64,
    bits_per_coded_sample: c_int,
    bits_per_raw_sample: c_int,
    profile: c_int,
    level: c_int,
    width: c_int,
    height: c_int,
    // Audio fields; offsets follow the libavcodec AVCodecParameters layout used by
    // FFmpeg 6/7/8 (sample_aspect_ratio through block_align).
    sample_aspect_ratio: AvRational,
    framerate: AvRational,
    field_order: c_int,
    color_range: c_int,
    color_primaries: c_int,
    color_trc: c_int,
    color_space: c_int,
    chroma_location: c_int,
    video_delay: c_int,
    ch_layout: AvChannelLayoutPrefix,
    sample_rate: c_int,
    block_align: c_int,
}

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
struct AvPacketPrefix {
    buf: *mut c_void,
    pts: i64,
    dts: i64,
    data: *mut u8,
    size: c_int,
    stream_index: c_int,
    flags: c_int,
}

#[cfg(not(target_arch = "wasm32"))]
struct AudioDecodeContext {
    codec_ctx: *mut c_void,
    stream_index: c_int,
    channels: usize,
    sample_rate: u32,
}

#[cfg(not(target_arch = "wasm32"))]
fn read_audio_sample(format: c_int, plane: *const u8, index: usize) -> f32 {
    match format {
        AV_SAMPLE_FMT_U8 | AV_SAMPLE_FMT_U8P => {
            // SAFETY: plane points to decoded audio data holding at least `index + 1` samples
            // of the format's sample size, which the caller validated.
            let sample = unsafe { *plane.wrapping_add(index) };
            (f32::from(sample) - 128.0) / 128.0
        }
        AV_SAMPLE_FMT_S16 | AV_SAMPLE_FMT_S16P => {
            // SAFETY: plane points to decoded audio data holding at least `index + 1` samples
            // of the format's sample size, which the caller validated.
            let sample =
                unsafe { std::ptr::read_unaligned(plane.wrapping_add(index).cast::<i16>()) };
            f32::from(sample) / 32768.0
        }
        AV_SAMPLE_FMT_S32 | AV_SAMPLE_FMT_S32P => {
            // SAFETY: plane points to decoded audio data holding at least `index + 1` samples
            // of the format's sample size, which the caller validated.
            let sample =
                unsafe { std::ptr::read_unaligned(plane.wrapping_add(index).cast::<i32>()) };
            sample as f32 / 2147483648.0
        }
        AV_SAMPLE_FMT_FLT | AV_SAMPLE_FMT_FLTP => {
            // SAFETY: plane points to decoded audio data holding at least `index + 1` samples
            // of the format's sample size, which the caller validated.
            unsafe { std::ptr::read_unaligned(plane.wrapping_add(index).cast::<f32>()) }
        }
        AV_SAMPLE_FMT_DBL | AV_SAMPLE_FMT_DBLP => {
            // SAFETY: plane points to decoded audio data holding at least `index + 1` samples
            // of the format's sample size, which the caller validated.
            let sample =
                unsafe { std::ptr::read_unaligned(plane.wrapping_add(index).cast::<f64>()) };
            sample as f32
        }
        // Unreachable: the caller rejects formats outside the list above.
        _ => 0.0,
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
struct AvFramePrefix {
    data: [*mut u8; 8],
    linesize: [c_int; 8],
    extended_data: *mut *mut u8,
    width: c_int,
    height: c_int,
    nb_samples: c_int,
    format: c_int,
}

#[cfg(not(target_arch = "wasm32"))]
type AvFormatOpenInputFn = unsafe extern "C" fn(
    *mut *mut AvFormatContextPrefix,
    *const c_char,
    *const c_void,
    *mut *mut c_void,
) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvFormatFindStreamInfoFn =
    unsafe extern "C" fn(*mut AvFormatContextPrefix, *mut *mut c_void) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvFindBestStreamFn = unsafe extern "C" fn(
    *mut AvFormatContextPrefix,
    c_int,
    c_int,
    c_int,
    *mut *const c_void,
    c_int,
) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvReadFrameFn = unsafe extern "C" fn(*mut AvFormatContextPrefix, *mut AvPacketPrefix) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvFormatCloseInputFn = unsafe extern "C" fn(*mut *mut AvFormatContextPrefix);
#[cfg(not(target_arch = "wasm32"))]
type AvCodecFindDecoderFn = unsafe extern "C" fn(c_int) -> *const c_void;
#[cfg(not(target_arch = "wasm32"))]
type AvCodecAllocContext3Fn = unsafe extern "C" fn(*const c_void) -> *mut c_void;
#[cfg(not(target_arch = "wasm32"))]
type AvCodecParametersToContextFn =
    unsafe extern "C" fn(*mut c_void, *const AvCodecParametersPrefix) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvCodecOpen2Fn = unsafe extern "C" fn(*mut c_void, *const c_void, *mut *mut c_void) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvCodecSendPacketFn = unsafe extern "C" fn(*mut c_void, *const AvPacketPrefix) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvCodecReceiveFrameFn = unsafe extern "C" fn(*mut c_void, *mut AvFramePrefix) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type AvCodecFreeContextFn = unsafe extern "C" fn(*mut *mut c_void);
#[cfg(not(target_arch = "wasm32"))]
type AvPacketAllocFn = unsafe extern "C" fn() -> *mut AvPacketPrefix;
#[cfg(not(target_arch = "wasm32"))]
type AvPacketUnrefFn = unsafe extern "C" fn(*mut AvPacketPrefix);
#[cfg(not(target_arch = "wasm32"))]
type AvPacketFreeFn = unsafe extern "C" fn(*mut *mut AvPacketPrefix);
#[cfg(not(target_arch = "wasm32"))]
type AvFrameAllocFn = unsafe extern "C" fn() -> *mut AvFramePrefix;
#[cfg(not(target_arch = "wasm32"))]
type AvFrameUnrefFn = unsafe extern "C" fn(*mut AvFramePrefix);
#[cfg(not(target_arch = "wasm32"))]
type AvFrameFreeFn = unsafe extern "C" fn(*mut *mut AvFramePrefix);
#[cfg(not(target_arch = "wasm32"))]
type SwsGetContextFn = unsafe extern "C" fn(
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    *mut c_void,
    *mut c_void,
    *const c_double,
) -> *mut c_void;
#[cfg(not(target_arch = "wasm32"))]
type SwsScaleFn = unsafe extern "C" fn(
    *mut c_void,
    *const *const u8,
    *const c_int,
    c_int,
    c_int,
    *const *mut u8,
    *const c_int,
) -> c_int;
#[cfg(not(target_arch = "wasm32"))]
type SwsFreeContextFn = unsafe extern "C" fn(*mut c_void);

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct FfmpegApi {
    _avutil: Library,
    _swscale: Library,
    _avcodec: Library,
    _avformat: Library,
    avformat_open_input: AvFormatOpenInputFn,
    avformat_find_stream_info: AvFormatFindStreamInfoFn,
    av_find_best_stream: AvFindBestStreamFn,
    av_read_frame: AvReadFrameFn,
    avformat_close_input: AvFormatCloseInputFn,
    avcodec_find_decoder: AvCodecFindDecoderFn,
    avcodec_alloc_context3: AvCodecAllocContext3Fn,
    avcodec_parameters_to_context: AvCodecParametersToContextFn,
    avcodec_open2: AvCodecOpen2Fn,
    avcodec_send_packet: AvCodecSendPacketFn,
    avcodec_receive_frame: AvCodecReceiveFrameFn,
    avcodec_free_context: AvCodecFreeContextFn,
    av_packet_alloc: AvPacketAllocFn,
    av_packet_unref: AvPacketUnrefFn,
    av_packet_free: AvPacketFreeFn,
    av_frame_alloc: AvFrameAllocFn,
    av_frame_unref: AvFrameUnrefFn,
    av_frame_free: AvFrameFreeFn,
    sws_get_context: SwsGetContextFn,
    sws_scale: SwsScaleFn,
    sws_free_context: SwsFreeContextFn,
}

#[cfg(not(target_arch = "wasm32"))]
static FFMPEG_API: OnceLock<Result<FfmpegApi, VideoDecodeError>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
impl FfmpegApi {
    pub(super) fn get() -> Result<&'static Self, VideoDecodeError> {
        match FFMPEG_API.get_or_init(Self::load) {
            Ok(api) => Ok(api),
            Err(err) => Err(err.clone()),
        }
    }

    fn load_libraries() -> Result<(Library, Library, Library, Library), VideoDecodeError> {
        let avutil = load_ffmpeg_library(&[
            "/opt/homebrew/lib/libavutil.dylib",
            "/opt/homebrew/lib/libavutil.60.dylib",
            "/usr/local/lib/libavutil.dylib",
            "libavutil.dylib",
            "libavutil.so.60",
            "libavutil.so.59",
            "libavutil.so.58",
            "libavutil.so",
            "avutil-60.dll",
            "avutil-59.dll",
            "avutil-58.dll",
        ])?;
        let swscale = load_ffmpeg_library(&[
            "/opt/homebrew/lib/libswscale.dylib",
            "/opt/homebrew/lib/libswscale.9.dylib",
            "/usr/local/lib/libswscale.dylib",
            "libswscale.dylib",
            "libswscale.so.9",
            "libswscale.so.8",
            "libswscale.so.7",
            "libswscale.so",
            "swscale-9.dll",
            "swscale-8.dll",
            "swscale-7.dll",
        ])?;
        let avcodec = load_ffmpeg_library(&[
            "/opt/homebrew/lib/libavcodec.dylib",
            "/opt/homebrew/lib/libavcodec.62.dylib",
            "/usr/local/lib/libavcodec.dylib",
            "libavcodec.dylib",
            "libavcodec.so.62",
            "libavcodec.so.61",
            "libavcodec.so.60",
            "libavcodec.so",
            "avcodec-62.dll",
            "avcodec-61.dll",
            "avcodec-60.dll",
        ])?;
        let avformat = load_ffmpeg_library(&[
            "/opt/homebrew/lib/libavformat.dylib",
            "/opt/homebrew/lib/libavformat.62.dylib",
            "/usr/local/lib/libavformat.dylib",
            "libavformat.dylib",
            "libavformat.so.62",
            "libavformat.so.61",
            "libavformat.so.60",
            "libavformat.so",
            "avformat-62.dll",
            "avformat-61.dll",
            "avformat-60.dll",
        ])?;
        Ok((avutil, swscale, avcodec, avformat))
    }

    fn load() -> Result<Self, VideoDecodeError> {
        let (avutil, swscale, avcodec, avformat) = Self::load_libraries()?;

        let avformat_open_input = load_symbol(&avformat, b"avformat_open_input\0")?;
        let avformat_find_stream_info = load_symbol(&avformat, b"avformat_find_stream_info\0")?;
        let av_find_best_stream = load_symbol(&avformat, b"av_find_best_stream\0")?;
        let av_read_frame = load_symbol(&avformat, b"av_read_frame\0")?;
        let avformat_close_input = load_symbol(&avformat, b"avformat_close_input\0")?;

        let avcodec_find_decoder = load_symbol(&avcodec, b"avcodec_find_decoder\0")?;
        let avcodec_alloc_context3 = load_symbol(&avcodec, b"avcodec_alloc_context3\0")?;
        let avcodec_parameters_to_context =
            load_symbol(&avcodec, b"avcodec_parameters_to_context\0")?;
        let avcodec_open2 = load_symbol(&avcodec, b"avcodec_open2\0")?;
        let avcodec_send_packet = load_symbol(&avcodec, b"avcodec_send_packet\0")?;
        let avcodec_receive_frame = load_symbol(&avcodec, b"avcodec_receive_frame\0")?;
        let avcodec_free_context = load_symbol(&avcodec, b"avcodec_free_context\0")?;
        let av_packet_alloc = load_symbol(&avcodec, b"av_packet_alloc\0")?;
        let av_packet_unref = load_symbol(&avcodec, b"av_packet_unref\0")?;
        let av_packet_free = load_symbol(&avcodec, b"av_packet_free\0")?;

        let av_frame_alloc = load_symbol(&avutil, b"av_frame_alloc\0")?;
        let av_frame_unref = load_symbol(&avutil, b"av_frame_unref\0")?;
        let av_frame_free = load_symbol(&avutil, b"av_frame_free\0")?;

        let sws_get_context = load_symbol(&swscale, b"sws_getContext\0")?;
        let sws_scale = load_symbol(&swscale, b"sws_scale\0")?;
        let sws_free_context = load_symbol(&swscale, b"sws_freeContext\0")?;

        Ok(Self {
            _avutil: avutil,
            _swscale: swscale,
            _avcodec: avcodec,
            _avformat: avformat,
            avformat_open_input,
            avformat_find_stream_info,
            av_find_best_stream,
            av_read_frame,
            avformat_close_input,
            avcodec_find_decoder,
            avcodec_alloc_context3,
            avcodec_parameters_to_context,
            avcodec_open2,
            avcodec_send_packet,
            avcodec_receive_frame,
            avcodec_free_context,
            av_packet_alloc,
            av_packet_unref,
            av_packet_free,
            av_frame_alloc,
            av_frame_unref,
            av_frame_free,
            sws_get_context,
            sws_scale,
            sws_free_context,
        })
    }

    pub(super) fn decode_container_file(
        &self,
        path: &Path,
        cooked: &CookedVideo,
    ) -> Result<DecodedVideoClip, VideoDecodeError> {
        let path_str = path.to_string_lossy();
        let c_url = CString::new(path_str.as_bytes())
            .map_err(|_| VideoDecodeError::IoError("invalid NUL in video path".to_string()))?;
        let mut fmt_ctx: *mut AvFormatContextPrefix = std::ptr::null_mut();
        // SAFETY: fmt_ctx is a valid local pointer and c_url is a NUL-terminated path string.
        let open_rc = unsafe {
            (self.avformat_open_input)(
                std::ptr::from_mut(&mut fmt_ctx),
                c_url.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        if open_rc < 0 || fmt_ctx.is_null() {
            return Err(VideoDecodeError::CorruptStream(format!(
                "avformat_open_input failed with code {open_rc} for container {}",
                cooked.container
            )));
        }
        let decode_res = self.decode_opened_format(fmt_ctx, cooked);
        // SAFETY: fmt_ctx was allocated by avformat_open_input and is closed once here.
        unsafe { (self.avformat_close_input)(std::ptr::from_mut(&mut fmt_ctx)) };
        decode_res
    }

    fn decode_opened_format(
        &self,
        fmt_ctx: *mut AvFormatContextPrefix,
        cooked: &CookedVideo,
    ) -> Result<DecodedVideoClip, VideoDecodeError> {
        // SAFETY: fmt_ctx is an open AVFormatContext returned by avformat_open_input.
        let info_rc = unsafe { (self.avformat_find_stream_info)(fmt_ctx, std::ptr::null_mut()) };
        if info_rc < 0 {
            return Err(VideoDecodeError::CorruptStream(format!(
                "avformat_find_stream_info failed with code {info_rc}"
            )));
        }
        let mut decoder: *const c_void = std::ptr::null();
        // SAFETY: fmt_ctx is valid and decoder is a valid local out-pointer.
        let stream_index = unsafe {
            (self.av_find_best_stream)(
                fmt_ctx,
                AVMEDIA_TYPE_VIDEO,
                -1,
                -1,
                std::ptr::from_mut(&mut decoder),
                0,
            )
        };
        if stream_index < 0 {
            return Err(VideoDecodeError::CorruptStream(format!(
                "no decodable video stream found (code {stream_index})"
            )));
        }
        let codecpar = self.extract_stream_codecpar(fmt_ctx, stream_index)?;
        if decoder.is_null() {
            // SAFETY: codecpar points to a valid AVCodecParameters owned by the stream.
            let codec_id = unsafe { (*codecpar).codec_id };
            // SAFETY: avcodec_find_decoder is safe to call with any integer codec ID.
            decoder = unsafe { (self.avcodec_find_decoder)(codec_id) };
        }
        if decoder.is_null() {
            return Err(VideoDecodeError::UnsupportedCodec(format!(
                "no FFmpeg decoder found for codec {}",
                cooked.codec_name()
            )));
        }
        // SAFETY: decoder is a valid AVCodec pointer returned by libavformat/libavcodec.
        let mut codec_ctx = unsafe { (self.avcodec_alloc_context3)(decoder) };
        if codec_ctx.is_null() {
            return Err(VideoDecodeError::LibraryUnavailable(
                "avcodec_alloc_context3 returned null".to_string(),
            ));
        }
        let audio = self.open_audio_decoder(fmt_ctx, stream_index);
        let result = self.run_codec_decode_loop(
            fmt_ctx,
            codec_ctx,
            codecpar,
            stream_index,
            audio.as_ref(),
            cooked,
        );
        // SAFETY: codec_ctx was allocated by avcodec_alloc_context3 and is freed once here.
        unsafe { (self.avcodec_free_context)(std::ptr::from_mut(&mut codec_ctx)) };
        if let Some(audio) = audio {
            let mut audio_ctx = audio.codec_ctx;
            // SAFETY: the audio codec context was allocated by avcodec_alloc_context3 above.
            unsafe { (self.avcodec_free_context)(std::ptr::from_mut(&mut audio_ctx)) };
        }
        result
    }

    /// Opens the container's best audio stream decoder, if one exists. Audio is
    /// optional: any failure keeps playback on the existing silent path instead
    /// of failing the whole video decode.
    fn open_audio_decoder(
        &self,
        fmt_ctx: *mut AvFormatContextPrefix,
        related_stream: c_int,
    ) -> Option<AudioDecodeContext> {
        let mut decoder: *const c_void = std::ptr::null();
        // SAFETY: fmt_ctx is valid and decoder is a valid local out-pointer.
        let stream_index = unsafe {
            (self.av_find_best_stream)(
                fmt_ctx,
                AVMEDIA_TYPE_AUDIO,
                -1,
                related_stream,
                std::ptr::from_mut(&mut decoder),
                0,
            )
        };
        if stream_index < 0 {
            return None;
        }
        let codecpar = self.extract_stream_codecpar(fmt_ctx, stream_index).ok()?;
        // SAFETY: codecpar points to valid AVCodecParameters owned by the stream.
        let (sample_rate, channels) = unsafe {
            let params = &*codecpar;
            (params.sample_rate, params.ch_layout.nb_channels)
        };
        if sample_rate <= 0 || channels <= 0 {
            return None;
        }
        if decoder.is_null() {
            // SAFETY: codecpar points to a valid AVCodecParameters owned by the stream.
            let codec_id = unsafe { (*codecpar).codec_id };
            // SAFETY: avcodec_find_decoder is safe to call with any integer codec ID.
            decoder = unsafe { (self.avcodec_find_decoder)(codec_id) };
        }
        if decoder.is_null() {
            return None;
        }
        // SAFETY: decoder is a valid AVCodec pointer returned by libavformat/libavcodec.
        let codec_ctx = unsafe { (self.avcodec_alloc_context3)(decoder) };
        if codec_ctx.is_null() {
            return None;
        }
        if self.open_codec_context(codec_ctx, codecpar).is_err() {
            let mut failed_ctx = codec_ctx;
            // SAFETY: codec_ctx was allocated by avcodec_alloc_context3.
            unsafe { (self.avcodec_free_context)(std::ptr::from_mut(&mut failed_ctx)) };
            return None;
        }
        Some(AudioDecodeContext {
            codec_ctx,
            stream_index,
            channels: channels.clamp(1, 8) as usize,
            sample_rate: sample_rate as u32,
        })
    }

    fn extract_stream_codecpar(
        &self,
        fmt_ctx: *mut AvFormatContextPrefix,
        stream_index: c_int,
    ) -> Result<*const AvCodecParametersPrefix, VideoDecodeError> {
        let _ = self;
        // SAFETY: fmt_ctx is a valid pointer to AVFormatContextPrefix.
        let nb_streams = unsafe { (*fmt_ctx).nb_streams } as usize;
        // SAFETY: fmt_ctx is a valid pointer to AVFormatContextPrefix.
        let streams_ptr = unsafe { (*fmt_ctx).streams };
        let idx = usize::try_from(stream_index).unwrap_or(usize::MAX);
        if idx >= nb_streams || streams_ptr.is_null() {
            return Err(VideoDecodeError::CorruptStream(
                "video stream index out of bounds".to_string(),
            ));
        }
        // SAFETY: idx < nb_streams and streams_ptr is the libavformat stream pointer array.
        let stream_slot = unsafe { streams_ptr.add(idx) };
        // SAFETY: stream_slot points to a valid entry in the libavformat stream pointer array.
        let stream_ptr = unsafe { *stream_slot };
        if stream_ptr.is_null() {
            return Err(VideoDecodeError::CorruptStream(
                "stream pointer is null".to_string(),
            ));
        }
        // SAFETY: stream_ptr is a valid AVStream pointer from fmt_ctx->streams.
        let codecpar = unsafe { (*stream_ptr).codecpar };
        if codecpar.is_null() {
            return Err(VideoDecodeError::CorruptStream(
                "stream codecpar is null".to_string(),
            ));
        }
        Ok(codecpar.cast_const())
    }

    fn open_codec_context(
        &self,
        codec_ctx: *mut c_void,
        codecpar: *const AvCodecParametersPrefix,
    ) -> Result<(), VideoDecodeError> {
        // SAFETY: codec_ctx and codecpar are valid pointers from libavcodec/libavformat.
        let par_rc = unsafe { (self.avcodec_parameters_to_context)(codec_ctx, codecpar) };
        if par_rc < 0 {
            return Err(VideoDecodeError::CorruptStream(format!(
                "avcodec_parameters_to_context failed with code {par_rc}"
            )));
        }
        // SAFETY: codec_ctx was configured with parameters and is opened with its bound codec.
        let open_rc =
            unsafe { (self.avcodec_open2)(codec_ctx, std::ptr::null(), std::ptr::null_mut()) };
        if open_rc < 0 {
            return Err(VideoDecodeError::UnsupportedCodec(format!(
                "avcodec_open2 failed with code {open_rc}"
            )));
        }
        Ok(())
    }

    fn run_codec_decode_loop(
        &self,
        fmt_ctx: *mut AvFormatContextPrefix,
        codec_ctx: *mut c_void,
        codecpar: *const AvCodecParametersPrefix,
        stream_index: c_int,
        audio: Option<&AudioDecodeContext>,
        cooked: &CookedVideo,
    ) -> Result<DecodedVideoClip, VideoDecodeError> {
        self.open_codec_context(codec_ctx, codecpar)?;
        // SAFETY: av_packet_alloc takes no arguments and returns a new AVPacket or null.
        let mut packet = unsafe { (self.av_packet_alloc)() };
        if packet.is_null() {
            return Err(VideoDecodeError::LibraryUnavailable(
                "av_packet_alloc returned null".to_string(),
            ));
        }
        // SAFETY: av_frame_alloc takes no arguments and returns a new AVFrame or null.
        let mut frame = unsafe { (self.av_frame_alloc)() };
        if frame.is_null() {
            // SAFETY: packet was allocated by av_packet_alloc.
            unsafe { (self.av_packet_free)(std::ptr::from_mut(&mut packet)) };
            return Err(VideoDecodeError::LibraryUnavailable(
                "av_frame_alloc returned null".to_string(),
            ));
        }
        let frames_res = self.read_all_packets_and_frames(
            fmt_ctx,
            codec_ctx,
            packet,
            frame,
            stream_index,
            audio,
        );
        // SAFETY: frame was allocated by av_frame_alloc.
        unsafe { (self.av_frame_free)(std::ptr::from_mut(&mut frame)) };
        // SAFETY: packet was allocated by av_packet_alloc.
        unsafe { (self.av_packet_free)(std::ptr::from_mut(&mut packet)) };
        let (frames_rgba, decoded_w, decoded_h, audio_track) = frames_res?;
        if frames_rgba.is_empty() {
            return Err(VideoDecodeError::CorruptStream(
                "video stream produced zero decoded frames".to_string(),
            ));
        }
        Ok(DecodedVideoClip {
            width: if decoded_w > 0 {
                decoded_w
            } else {
                cooked.width
            },
            height: if decoded_h > 0 {
                decoded_h
            } else {
                cooked.height
            },
            fps_num: cooked.fps_num.max(1),
            fps_den: cooked.fps_den.max(1),
            duration_micros: cooked.duration_micros,
            frames_rgba,
            audio: audio_track,
        })
    }

    fn read_all_packets_and_frames(
        &self,
        fmt_ctx: *mut AvFormatContextPrefix,
        codec_ctx: *mut c_void,
        packet: *mut AvPacketPrefix,
        frame: *mut AvFramePrefix,
        stream_index: c_int,
        audio: Option<&AudioDecodeContext>,
    ) -> Result<DecodedVideoFrames, VideoDecodeError> {
        let mut frames = Vec::new();
        let mut out_w = 0u32;
        let mut out_h = 0u32;
        let mut audio_samples: Vec<f32> = Vec::new();
        let mut audio_failed = false;
        loop {
            // SAFETY: fmt_ctx and packet are valid allocated FFmpeg structs.
            let read_rc = unsafe { (self.av_read_frame)(fmt_ctx, packet) };
            if read_rc < 0 {
                break;
            }
            // SAFETY: packet was populated by av_read_frame.
            let pkt_stream = unsafe { (*packet).stream_index };
            if pkt_stream == stream_index {
                // SAFETY: codec_ctx is open and packet contains a demuxed packet.
                let send_rc = unsafe { (self.avcodec_send_packet)(codec_ctx, packet.cast_const()) };
                // SAFETY: packet references are released before the next read.
                unsafe { (self.av_packet_unref)(packet) };
                if send_rc < 0 {
                    return Err(VideoDecodeError::CorruptStream(format!(
                        "avcodec_send_packet failed with code {send_rc}"
                    )));
                }
                self.drain_decoded_frames(codec_ctx, frame, &mut frames, &mut out_w, &mut out_h)?;
            } else if !audio_failed && audio.is_some_and(|a| pkt_stream == a.stream_index) {
                let Some(audio_ctx) = audio else {
                    continue;
                };
                // SAFETY: the audio codec_ctx is open and packet contains a demuxed packet.
                let send_rc =
                    unsafe { (self.avcodec_send_packet)(audio_ctx.codec_ctx, packet.cast_const()) };
                // SAFETY: packet references are released before the next read.
                unsafe { (self.av_packet_unref)(packet) };
                if send_rc < 0 {
                    audio_failed = true;
                    audio_samples.clear();
                    continue;
                }
                self.drain_audio_frames(audio_ctx, frame, &mut audio_samples, &mut audio_failed);
            } else {
                // SAFETY: packet was populated by av_read_frame and must be unreferenced.
                unsafe { (self.av_packet_unref)(packet) };
            }
        }
        // SAFETY: sending a null packet flushes delayed frames from the decoder.
        let _ = unsafe { (self.avcodec_send_packet)(codec_ctx, std::ptr::null()) };
        self.drain_decoded_frames(codec_ctx, frame, &mut frames, &mut out_w, &mut out_h)?;
        if let Some(audio_ctx) = audio {
            // SAFETY: sending a null packet flushes delayed frames from the decoder.
            let _ = unsafe { (self.avcodec_send_packet)(audio_ctx.codec_ctx, std::ptr::null()) };
            self.drain_audio_frames(audio_ctx, frame, &mut audio_samples, &mut audio_failed);
        }
        let audio_track = if !audio_failed && !audio_samples.is_empty() {
            audio.map(|audio_ctx| DecodedAudioTrack {
                channels: audio_ctx.channels as u16,
                sample_rate: audio_ctx.sample_rate,
                samples: std::mem::take(&mut audio_samples),
            })
        } else {
            None
        };
        Ok((frames, out_w, out_h, audio_track))
    }

    fn drain_audio_frames(
        &self,
        audio: &AudioDecodeContext,
        frame: *mut AvFramePrefix,
        samples: &mut Vec<f32>,
        failed: &mut bool,
    ) {
        loop {
            // SAFETY: the audio codec_ctx is open and frame is an allocated AVFrame.
            let recv_rc = unsafe { (self.avcodec_receive_frame)(audio.codec_ctx, frame) };
            if recv_rc < 0 {
                break;
            }
            if !*failed
                && self
                    .convert_audio_frame(frame, audio.channels, samples)
                    .is_err()
            {
                *failed = true;
                samples.clear();
            }
            // SAFETY: frame was populated by avcodec_receive_frame and is unreferenced after copy.
            unsafe { (self.av_frame_unref)(frame) };
        }
    }

    fn convert_audio_frame(
        &self,
        frame: *mut AvFramePrefix,
        channels: usize,
        samples: &mut Vec<f32>,
    ) -> Result<(), VideoDecodeError> {
        let _ = self;
        // SAFETY: frame points to a decoded AVFrame from avcodec_receive_frame.
        let nb_samples = unsafe { (*frame).nb_samples };
        // SAFETY: frame points to a decoded AVFrame from avcodec_receive_frame.
        let format = unsafe { (*frame).format };
        // SAFETY: frame points to a decoded AVFrame from avcodec_receive_frame.
        let data = unsafe { (*frame).data };
        if nb_samples <= 0 {
            return Ok(());
        }
        let supported = matches!(
            format,
            AV_SAMPLE_FMT_U8
                | AV_SAMPLE_FMT_S16
                | AV_SAMPLE_FMT_S32
                | AV_SAMPLE_FMT_FLT
                | AV_SAMPLE_FMT_DBL
                | AV_SAMPLE_FMT_U8P
                | AV_SAMPLE_FMT_S16P
                | AV_SAMPLE_FMT_S32P
                | AV_SAMPLE_FMT_FLTP
                | AV_SAMPLE_FMT_DBLP
        );
        if !supported {
            return Err(VideoDecodeError::UnsupportedCodec(format!(
                "unsupported decoded audio sample format {format}"
            )));
        }
        let planar = matches!(
            format,
            AV_SAMPLE_FMT_U8P
                | AV_SAMPLE_FMT_S16P
                | AV_SAMPLE_FMT_S32P
                | AV_SAMPLE_FMT_FLTP
                | AV_SAMPLE_FMT_DBLP
        );
        samples.reserve(
            usize::try_from(nb_samples)
                .unwrap_or(0)
                .saturating_mul(channels),
        );
        for index in 0..nb_samples as usize {
            for channel in 0..channels {
                let plane = if planar { channel } else { 0 };
                let base = data[plane];
                if base.is_null() {
                    return Err(VideoDecodeError::CorruptStream(
                        "decoded audio frame has a null data plane".to_string(),
                    ));
                }
                let sample_index = if planar {
                    index
                } else {
                    index.saturating_mul(channels).saturating_add(channel)
                };
                samples.push(read_audio_sample(format, base.cast_const(), sample_index));
            }
        }
        Ok(())
    }

    fn drain_decoded_frames(
        &self,
        codec_ctx: *mut c_void,
        frame: *mut AvFramePrefix,
        frames: &mut Vec<Vec<u8>>,
        out_w: &mut u32,
        out_h: &mut u32,
    ) -> Result<(), VideoDecodeError> {
        loop {
            // SAFETY: codec_ctx is open and frame is an allocated AVFrame.
            let recv_rc = unsafe { (self.avcodec_receive_frame)(codec_ctx, frame) };
            if recv_rc < 0 {
                break;
            }
            let (rgba, width, height) = self.convert_frame_to_rgba(frame)?;
            *out_w = width;
            *out_h = height;
            frames.push(rgba);
            // SAFETY: frame was populated by avcodec_receive_frame and is unreferenced after copy.
            unsafe { (self.av_frame_unref)(frame) };
        }
        Ok(())
    }

    fn read_frame_header(
        frame: *mut AvFramePrefix,
    ) -> Result<(c_int, c_int, c_int), VideoDecodeError> {
        // SAFETY: frame points to a decoded AVFrame from avcodec_receive_frame.
        let width = unsafe { (*frame).width };
        // SAFETY: frame points to a decoded AVFrame from avcodec_receive_frame.
        let height = unsafe { (*frame).height };
        // SAFETY: frame points to a decoded AVFrame from avcodec_receive_frame.
        let pix_fmt = unsafe { (*frame).format };
        if width <= 0 || height <= 0 || pix_fmt < 0 {
            return Err(VideoDecodeError::CorruptStream(format!(
                "invalid decoded frame dimensions {width}x{height} format {pix_fmt}"
            )));
        }
        Ok((width, height, pix_fmt))
    }

    fn convert_frame_to_rgba(
        &self,
        frame: *mut AvFramePrefix,
    ) -> Result<(Vec<u8>, u32, u32), VideoDecodeError> {
        let (width, height, pix_fmt) = Self::read_frame_header(frame)?;
        // SAFETY: sws_getContext allocates a scaler context for valid dimensions and pixel formats.
        let sws = unsafe {
            (self.sws_get_context)(
                width,
                height,
                pix_fmt,
                width,
                height,
                AV_PIX_FMT_RGBA,
                SWS_BILINEAR,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if sws.is_null() {
            return Err(VideoDecodeError::UnsupportedCodec(
                "sws_getContext returned null".to_string(),
            ));
        }
        let w_usize = usize::try_from(width).unwrap_or(0);
        let h_usize = usize::try_from(height).unwrap_or(0);
        let mut rgba = vec![0u8; w_usize * h_usize * 4];
        let dst_data: [*mut u8; 4] = [
            rgba.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ];
        let dst_linesize: [c_int; 4] = [width * 4, 0, 0, 0];
        // SAFETY: frame is valid; data array is at offset 0 of AVFrame.
        let src_data = unsafe { (*frame).data };
        // SAFETY: frame is valid; linesize array is at offset 64 of AVFrame.
        let src_linesize = unsafe { (*frame).linesize };
        let src_data_const: [*const u8; 8] = src_data.map(|ptr| ptr.cast_const());
        // SAFETY: sws is valid, src_data_const comes from the decoded AVFrame, and dst_data points to rgba.
        let scaled_h = unsafe {
            (self.sws_scale)(
                sws,
                src_data_const.as_ptr(),
                src_linesize.as_ptr(),
                0,
                height,
                dst_data.as_ptr(),
                dst_linesize.as_ptr(),
            )
        };
        // SAFETY: sws was allocated by sws_getContext and is freed once here.
        unsafe { (self.sws_free_context)(sws) };
        if scaled_h <= 0 {
            return Err(VideoDecodeError::CorruptStream(
                "sws_scale failed to convert frame to RGBA".to_string(),
            ));
        }
        Ok((rgba, w_usize as u32, h_usize as u32))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_ffmpeg_library(candidates: &[&str]) -> Result<Library, VideoDecodeError> {
    let mut errors = Vec::new();
    for candidate in candidates {
        // SAFETY: loading one of the standard FFmpeg dynamic libraries by candidate path/soname.
        let opened = unsafe { Library::new(candidate) };
        match opened {
            Ok(lib) => return Ok(lib),
            Err(err) => errors.push(format!("{candidate}: {err}")),
        }
    }
    Err(VideoDecodeError::LibraryUnavailable(errors.join("; ")))
}

#[cfg(not(target_arch = "wasm32"))]
fn load_symbol<T: Copy>(library: &Library, symbol: &[u8]) -> Result<T, VideoDecodeError> {
    // SAFETY: symbol is a NUL-terminated ASCII name matching the C signature T in the loaded FFmpeg library.
    let resolved = unsafe { library.get::<T>(symbol) };
    let sym = resolved.map_err(|err| {
        VideoDecodeError::LibraryUnavailable(format!(
            "missing symbol {}: {err}",
            String::from_utf8_lossy(symbol).trim_end_matches('\0')
        ))
    })?;
    Ok(*sym)
}
