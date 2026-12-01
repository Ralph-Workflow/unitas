use std::fmt;
use std::path::{Path, PathBuf};

use libloading::Library;

type NewHandleFn = extern "C" fn() -> u64;
type CountFn = extern "C" fn(u64) -> i32;
type DestroyFn = extern "C" fn(u64) -> i32;
type CaptureSceneFn = extern "C" fn(u64, u32, u32) -> i32;
type RenderBufferWordFn = extern "C" fn(u64, u64) -> u64;
type PathBufferFn = extern "C" fn(u64, u64) -> u64;
type ToolInvokeFn = extern "C" fn(u64, u64, u64, u64, u64, i32) -> i32;
type AudioSetU32Fn = extern "C" fn(u64, u32) -> i32;
type AudioMixFn = extern "C" fn(u64, u64, u64) -> u64;
type ProfilerStartCaptureFn = extern "C" fn() -> i32;
type ProfilerStopCaptureFn = extern "C" fn() -> i32;
type ProfilerCaptureSizeFn = extern "C" fn() -> u64;
type ProfilerCaptureBufferFn = extern "C" fn(u64) -> usize;

#[derive(Debug)]
pub enum RuntimeDylibError {
    LoadFailed { path: PathBuf, message: String },
    SymbolMissing { path: PathBuf, symbol: String },
    OperationFailed { operation: &'static str, code: i32 },
}

impl fmt::Display for RuntimeDylibError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LoadFailed { path, message } => {
                write!(
                    formatter,
                    "failed to load the runtime library '{}': {message}",
                    path.display()
                )
            }
            Self::SymbolMissing { path, symbol } => {
                write!(
                    formatter,
                    "the runtime library '{}' does not export '{symbol}'",
                    path.display()
                )
            }
            Self::OperationFailed { operation, code } => {
                write!(
                    formatter,
                    "the runtime library call '{operation}' failed with code {code}"
                )
            }
        }
    }
}

impl std::error::Error for RuntimeDylibError {}

pub struct RuntimeDylib {
    _library: Library,
    new_handle: NewHandleFn,
    scene_count: CountFn,
    root_count: CountFn,
    destroy: DestroyFn,
    capture_scene: CaptureSceneFn,
    render_buffer_word: RenderBufferWordFn,
    path_buffer: PathBufferFn,
    tool_arguments_buffer: PathBufferFn,
    tool_invoke: ToolInvokeFn,
    audio_set_device_sample_rate: AudioSetU32Fn,
    audio_set_deferred: AudioSetU32Fn,
    audio_mix: AudioMixFn,
    profiler_start_capture: ProfilerStartCaptureFn,
    profiler_stop_capture: ProfilerStopCaptureFn,
    profiler_capture_size: ProfilerCaptureSizeFn,
    profiler_capture_buffer: ProfilerCaptureBufferFn,
}

impl RuntimeDylib {
    pub fn load(path: &Path) -> Result<Self, RuntimeDylibError> {
        // SAFETY: the caller resolves the path to the project's own runtime library artifact.
        let opened = unsafe { Library::new(path) };
        let library = opened.map_err(|error| RuntimeDylibError::LoadFailed {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        let new_handle = symbol::<NewHandleFn>(&library, path, "unitas_runtime_new")?;
        let scene_count = symbol::<CountFn>(&library, path, "unitas_runtime_scene_count")?;
        let root_count = symbol::<CountFn>(&library, path, "unitas_runtime_root_count")?;
        let destroy = symbol::<DestroyFn>(&library, path, "unitas_runtime_destroy")?;
        let capture_scene =
            symbol::<CaptureSceneFn>(&library, path, "unitas_runtime_capture_scene")?;
        let render_buffer_word =
            symbol::<RenderBufferWordFn>(&library, path, "unitas_runtime_render_buffer_word")?;
        let path_buffer = symbol::<PathBufferFn>(&library, path, "unitas_runtime_path_buffer")?;
        let tool_arguments_buffer =
            symbol::<PathBufferFn>(&library, path, "unitas_runtime_tool_arguments_buffer")?;
        let tool_invoke = symbol::<ToolInvokeFn>(&library, path, "unitas_runtime_tool_invoke")?;
        let audio_set_device_sample_rate = symbol::<AudioSetU32Fn>(
            &library,
            path,
            "unitas_runtime_audio_set_device_sample_rate",
        )?;
        let audio_set_deferred =
            symbol::<AudioSetU32Fn>(&library, path, "unitas_runtime_audio_set_deferred")?;
        let audio_mix = symbol::<AudioMixFn>(&library, path, "unitas_runtime_audio_mix")?;
        let profiler_start_capture = symbol::<ProfilerStartCaptureFn>(
            &library,
            path,
            "unitas_runtime_profiler_start_capture",
        )?;
        let profiler_stop_capture = symbol::<ProfilerStopCaptureFn>(
            &library,
            path,
            "unitas_runtime_profiler_stop_capture",
        )?;
        let profiler_capture_size = symbol::<ProfilerCaptureSizeFn>(
            &library,
            path,
            "unitas_runtime_profiler_capture_size",
        )?;
        let profiler_capture_buffer = symbol::<ProfilerCaptureBufferFn>(
            &library,
            path,
            "unitas_runtime_profiler_capture_buffer",
        )?;
        Ok(Self {
            _library: library,
            new_handle,
            scene_count,
            root_count,
            destroy,
            capture_scene,
            render_buffer_word,
            path_buffer,
            tool_arguments_buffer,
            tool_invoke,
            audio_set_device_sample_rate,
            audio_set_deferred,
            audio_mix,
            profiler_start_capture,
            profiler_stop_capture,
            profiler_capture_size,
            profiler_capture_buffer,
        })
    }

    pub fn new_handle(&self) -> u64 {
        (self.new_handle)()
    }

    /// Starts a frame-profiler capture in the runtime image this library
    /// holds. The capture keeps the markers of the frames that follow until
    /// it is stopped.
    pub fn profiler_start_capture(&self) {
        (self.profiler_start_capture)();
    }

    /// Stops the frame-profiler capture and keeps its markers readable.
    pub fn profiler_stop_capture(&self) {
        (self.profiler_stop_capture)();
    }

    /// The captured marker tree of the runtime image this library holds, in
    /// the byte form the managed bridge reads.
    pub fn profiler_capture_bytes(&self) -> Vec<u8> {
        let size = (self.profiler_capture_size)();
        let Ok(size) = usize::try_from(size) else {
            return Vec::new();
        };
        if size == 0 {
            return Vec::new();
        }
        let address = (self.profiler_capture_buffer)(size as u64);
        if address == 0 {
            return Vec::new();
        }
        // SAFETY: the address comes from the runtime library's own capture
        // buffer export, which holds the byte count the capture size export
        // reported for this capture.
        unsafe { std::slice::from_raw_parts(address as *const u8, size).to_vec() }
    }

    pub fn scene_count(&self, handle: u64) -> Result<usize, RuntimeDylibError> {
        let code = (self.scene_count)(handle);
        if code < 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_scene_count",
                code,
            });
        }
        Ok(code as usize)
    }

    pub fn root_count(&self, handle: u64) -> Result<usize, RuntimeDylibError> {
        let code = (self.root_count)(handle);
        if code < 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_root_count",
                code,
            });
        }
        Ok(code as usize)
    }

    pub fn destroy(&self, handle: u64) -> Result<(), RuntimeDylibError> {
        let code = (self.destroy)(handle);
        if code != 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_destroy",
                code,
            });
        }
        Ok(())
    }

    pub fn path_buffer(&self, handle: u64, capacity: usize) -> Result<u64, RuntimeDylibError> {
        self.buffer_address(
            "unitas_runtime_path_buffer",
            self.path_buffer,
            handle,
            capacity,
        )
    }

    pub fn tool_arguments_buffer(
        &self,
        handle: u64,
        capacity: usize,
    ) -> Result<u64, RuntimeDylibError> {
        self.buffer_address(
            "unitas_runtime_tool_arguments_buffer",
            self.tool_arguments_buffer,
            handle,
            capacity,
        )
    }

    fn buffer_address(
        &self,
        operation: &'static str,
        export: PathBufferFn,
        handle: u64,
        capacity: usize,
    ) -> Result<u64, RuntimeDylibError> {
        buffer_address(operation, export, handle, capacity)
    }

    pub fn invoke_tool(
        &self,
        handle: u64,
        name: &str,
        arguments: &str,
        frames: u64,
        delta_seconds: f64,
        state_code: i32,
    ) -> Result<String, RuntimeDylibError> {
        let name_address = self.path_buffer(handle, name.len())?;
        write_buffer(name_address, name.as_bytes());
        let arguments_address = self.tool_arguments_buffer(handle, arguments.len())?;
        write_buffer(arguments_address, arguments.as_bytes());
        let code = (self.tool_invoke)(
            handle,
            name.len() as u64,
            arguments.len() as u64,
            frames,
            delta_seconds.to_bits(),
            state_code,
        );
        if code < 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_tool_invoke",
                code,
            });
        }
        let byte_len = code as usize;
        let mut bytes = Vec::with_capacity(byte_len.div_ceil(8) * 8);
        let mut offset = 0usize;
        while offset < byte_len {
            let word = (self.render_buffer_word)(handle, offset as u64);
            bytes.extend_from_slice(&word.to_le_bytes());
            offset += 8;
        }
        bytes.truncate(byte_len);
        String::from_utf8(bytes).map_err(|_| RuntimeDylibError::OperationFailed {
            operation: "unitas_runtime_tool_invoke",
            code: -3,
        })
    }

    pub fn capture_scene(
        &self,
        handle: u64,
        width: u32,
        height: u32,
    ) -> Result<unitas_render::CaptureFrame, RuntimeDylibError> {
        let code = (self.capture_scene)(handle, width, height);
        if code < 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_capture_scene",
                code,
            });
        }
        let byte_len = code as usize;
        let mut bytes = Vec::with_capacity(byte_len.div_ceil(8) * 8);
        let mut offset = 0usize;
        while offset < byte_len {
            let word = (self.render_buffer_word)(handle, offset as u64);
            bytes.extend_from_slice(&word.to_le_bytes());
            offset += 8;
        }
        bytes.truncate(byte_len);
        decode_capture_frame(&bytes).ok_or(RuntimeDylibError::OperationFailed {
            operation: "unitas_runtime_capture_scene",
            code: -2,
        })
    }

    pub fn audio_set_device_sample_rate(
        &self,
        handle: u64,
        sample_rate: u32,
    ) -> Result<(), RuntimeDylibError> {
        let code = (self.audio_set_device_sample_rate)(handle, sample_rate);
        if code != 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_audio_set_device_sample_rate",
                code,
            });
        }
        Ok(())
    }

    pub fn audio_set_deferred(&self, handle: u64, deferred: bool) -> Result<(), RuntimeDylibError> {
        let code = (self.audio_set_deferred)(handle, u32::from(deferred));
        if code != 0 {
            return Err(RuntimeDylibError::OperationFailed {
                operation: "unitas_runtime_audio_set_deferred",
                code,
            });
        }
        Ok(())
    }

    pub fn audio_mix_into(
        &self,
        handle: u64,
        frames: usize,
        output: &mut [f32],
    ) -> Result<(), RuntimeDylibError> {
        audio_mix_into_with(self.path_buffer, self.audio_mix, handle, frames, output)
    }
}

fn buffer_address(
    operation: &'static str,
    export: PathBufferFn,
    handle: u64,
    capacity: usize,
) -> Result<u64, RuntimeDylibError> {
    let Ok(cap) = u64::try_from(capacity) else {
        return Err(RuntimeDylibError::OperationFailed {
            operation,
            code: -1,
        });
    };
    let address = export(handle, cap);
    if address == 0 {
        return Err(RuntimeDylibError::OperationFailed {
            operation,
            code: -1,
        });
    }
    Ok(address)
}

fn audio_mix_into_with(
    path_buffer: PathBufferFn,
    audio_mix: AudioMixFn,
    handle: u64,
    frames: usize,
    output: &mut [f32],
) -> Result<(), RuntimeDylibError> {
    let sample_count = frames.checked_mul(unitas_audio::OUTPUT_CHANNELS).ok_or(
        RuntimeDylibError::OperationFailed {
            operation: "unitas_runtime_audio_mix",
            code: -1,
        },
    )?;
    if output.len() < sample_count {
        return Err(RuntimeDylibError::OperationFailed {
            operation: "unitas_runtime_audio_mix",
            code: -1,
        });
    }
    if sample_count == 0 {
        // A zero-frame mix is a no-op, and the path buffer export hands out
        // no buffer for a zero capacity, so mixing nothing must not ask
        // the runtime for one.
        return Ok(());
    }
    let byte_len = sample_count.checked_mul(std::mem::size_of::<f32>()).ok_or(
        RuntimeDylibError::OperationFailed {
            operation: "unitas_runtime_audio_mix",
            code: -1,
        },
    )?;
    let address = buffer_address("unitas_runtime_path_buffer", path_buffer, handle, byte_len)?;
    let mixed = audio_mix(handle, frames as u64, address);
    if mixed != frames as u64 {
        return Err(RuntimeDylibError::OperationFailed {
            operation: "unitas_runtime_audio_mix",
            code: -1,
        });
    }
    // SAFETY: address is the path_buffer export for this handle, sized to
    // hold `sample_count` little-endian f32 samples that audio_mix just wrote.
    unsafe {
        let src = std::slice::from_raw_parts(address as *const u8, byte_len);
        for (index, sample) in output[..sample_count].iter_mut().enumerate() {
            let start = index * 4;
            let mut raw = [0u8; 4];
            raw.copy_from_slice(&src[start..start + 4]);
            *sample = f32::from_le_bytes(raw);
        }
    }
    Ok(())
}

fn decode_capture_objects(
    bytes: &[u8],
    mut cursor: usize,
    object_count: usize,
) -> Option<Vec<unitas_render::CaptureObject>> {
    let mut objects = Vec::with_capacity(object_count);
    for _ in 0..object_count {
        let id = read_u32(bytes, cursor)?;
        let x = read_u32(bytes, cursor.checked_add(4)?)?;
        let y = read_u32(bytes, cursor.checked_add(8)?)?;
        let obj_width = read_u32(bytes, cursor.checked_add(12)?)?;
        let obj_height = read_u32(bytes, cursor.checked_add(16)?)?;
        let name_len = read_u32(bytes, cursor.checked_add(20)?)? as usize;
        cursor = cursor.checked_add(24)?;
        let name_end = cursor.checked_add(name_len)?;
        if name_end > bytes.len() {
            return None;
        }
        let name = std::str::from_utf8(&bytes[cursor..name_end])
            .ok()?
            .to_string();
        cursor = name_end;
        objects.push(unitas_render::CaptureObject {
            id,
            name,
            bounds: unitas_render::ScreenBounds {
                x,
                y,
                width: obj_width,
                height: obj_height,
            },
        });
    }
    Some(objects)
}

fn decode_capture_frame(bytes: &[u8]) -> Option<unitas_render::CaptureFrame> {
    if bytes.len() < 16 {
        return None;
    }
    let width = read_u32(bytes, 0)?;
    let height = read_u32(bytes, 4)?;
    let id_count = read_u32(bytes, 8)? as usize;
    let object_count = read_u32(bytes, 12)? as usize;
    let image_len = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    let mut cursor = 16usize;
    let image_end = cursor.checked_add(image_len)?;
    if image_end > bytes.len() {
        return None;
    }
    let image = unitas_render::Rgba8 {
        width,
        height,
        pixels: bytes[cursor..image_end].to_vec(),
    };
    cursor = image_end;
    let mut id_map = Vec::with_capacity(id_count);
    for _ in 0..id_count {
        let id = read_u32(bytes, cursor)?;
        id_map.push(id);
        cursor = cursor.checked_add(4)?;
    }
    let objects = decode_capture_objects(bytes, cursor, object_count)?;
    Some(unitas_render::CaptureFrame {
        image,
        id_map,
        objects,
    })
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    if end > bytes.len() {
        return None;
    }
    let mut raw = [0u8; 4];
    raw.copy_from_slice(&bytes[offset..end]);
    Some(u32::from_le_bytes(raw))
}

fn write_buffer(address: u64, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    // SAFETY: the address comes from the runtime library's own buffer export
    // for this handle, sized to fit the bytes written.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len());
    }
}

fn symbol<T: Copy>(library: &Library, path: &Path, name: &str) -> Result<T, RuntimeDylibError> {
    let mut terminated = name.as_bytes().to_vec();
    terminated.push(0);
    // SAFETY: the symbol name is a NUL terminated string naming an exported function of the loaded runtime library.
    let found = unsafe { library.get::<T>(&terminated) };
    let symbol = found.map_err(|_| RuntimeDylibError::SymbolMissing {
        path: path.to_path_buf(),
        symbol: name.to_string(),
    })?;
    Ok(*symbol)
}

#[cfg(test)]
mod tests {
    use super::audio_mix_into_with;

    extern "C" fn hands_out_no_buffer(_handle: u64, _capacity: u64) -> u64 {
        // The runtime's path buffer export hands out no buffer for a zero
        // capacity, so a mix that asks for one never gets one.
        0
    }

    extern "C" fn mixes_nothing(_handle: u64, frames: u64, _buffer: u64) -> u64 {
        frames
    }

    #[test]
    fn a_zero_frame_mix_asks_the_runtime_for_no_buffer() {
        // Mixing nothing is a no-op, and asking the runtime for a zero
        // capacity buffer would fail, so a zero-frame mix must not ask.
        assert!(audio_mix_into_with(hands_out_no_buffer, mixes_nothing, 1, 0, &mut [],).is_ok());
    }
}
