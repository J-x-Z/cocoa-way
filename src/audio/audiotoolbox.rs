//! AudioQueue storage and its completion callback stay on this side of the boundary.

use super::pcm::{
    BITS_PER_CHANNEL, BUFFER_BYTES, BUFFER_COUNT, BYTES_PER_FRAME, CHANNELS, SAMPLE_RATE,
};
use core::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

type OSStatus = i32;
type AudioQueueRef = *mut c_void;
type AudioQueueBufferRef = *mut AudioQueueBuffer;

#[repr(C)]
struct AudioStreamBasicDescription {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
struct AudioQueueBuffer {
    audio_data_bytes_capacity: u32,
    audio_data: *mut c_void,
    audio_data_byte_size: u32,
    user_data: *mut c_void,
    packet_description_capacity: u32,
    packet_descriptions: *mut c_void,
    packet_description_count: u32,
}

struct AudioCallbackContext {
    completed: mpsc::Sender<usize>,
}

unsafe extern "C" fn audio_queue_callback(
    user_data: *mut c_void,
    _queue: AudioQueueRef,
    buffer: AudioQueueBufferRef,
) {
    if user_data.is_null() || buffer.is_null() {
        return;
    }
    let context = unsafe { &*(user_data.cast::<AudioCallbackContext>()) };
    let _ = context.completed.send(buffer as usize);
}

pub(super) struct AudioOutput {
    queue: AudioQueueRef,
    initial: core::array::IntoIter<AudioQueueBufferRef, BUFFER_COUNT>,
    current: AudioQueueBufferRef,
    completed: mpsc::Receiver<usize>,
    callback_context: *mut AudioCallbackContext,
    pending: usize,
    started: bool,
}

impl AudioOutput {
    pub(super) fn new() -> Result<Self, String> {
        let (completed, receiver) = mpsc::channel();
        let format = AudioStreamBasicDescription {
            sample_rate: SAMPLE_RATE,
            format_id: u32::from_be_bytes(*b"lpcm"),
            format_flags: (1 << 2) | (1 << 3),
            bytes_per_packet: BYTES_PER_FRAME as u32,
            frames_per_packet: 1,
            bytes_per_frame: BYTES_PER_FRAME as u32,
            channels_per_frame: CHANNELS,
            bits_per_channel: BITS_PER_CHANNEL,
            reserved: 0,
        };
        let callback_context = Box::into_raw(Box::new(AudioCallbackContext { completed }));
        let mut queue = std::ptr::null_mut();
        let status = unsafe {
            AudioQueueNewOutput(
                &format,
                Some(audio_queue_callback),
                callback_context.cast(),
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
                &mut queue,
            )
        };
        if status != 0 {
            unsafe { drop(Box::from_raw(callback_context)) };
            return Err(format!(
                "AudioQueueNewOutput failed with OSStatus {}",
                status
            ));
        }

        let mut output = Self {
            queue,
            initial: [std::ptr::null_mut(); BUFFER_COUNT].into_iter(),
            current: std::ptr::null_mut(),
            completed: receiver,
            callback_context,
            pending: 0,
            started: false,
        };
        for slot in output.initial.as_mut_slice() {
            let mut buffer = std::ptr::null_mut();
            let status =
                unsafe { AudioQueueAllocateBuffer(output.queue, BUFFER_BYTES as u32, &mut buffer) };
            if status != 0 {
                return Err(format!(
                    "AudioQueueAllocateBuffer failed with OSStatus {}",
                    status
                ));
            }
            // Read::read takes an initialized slice. Do this once per allocation,
            // not on refills; only the bytes actually read are ever enqueued.
            unsafe {
                std::ptr::write_bytes((*buffer).audio_data.cast::<u8>(), 0, BUFFER_BYTES);
            }
            *slot = buffer;
        }
        Ok(output)
    }

    pub(super) fn started(&self) -> bool {
        self.started
    }

    pub(super) fn pending(&self) -> usize {
        self.pending
    }

    /// A gap without a whole frame keeps the same writable buffer for the next read.
    pub(super) fn buffer(&mut self) -> Result<Option<&mut [u8; BUFFER_BYTES]>, String> {
        if self.current.is_null() {
            self.current = if let Some(buffer) = self.initial.next() {
                buffer
            } else {
                match self.completed.recv_timeout(Duration::from_millis(100)) {
                    Ok(buffer) => {
                        self.pending -= 1;
                        buffer as AudioQueueBufferRef
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => return Ok(None),
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("CoreAudio buffer callback stopped".into());
                    }
                }
            };
        }
        // SAFETY: Only freshly allocated or returned buffers are writable. The
        // exclusive borrow ends before enqueue can transfer ownership to AudioQueue.
        let data = unsafe { (*self.current).audio_data };
        Ok(Some(unsafe { &mut *data.cast::<[u8; BUFFER_BYTES]>() }))
    }

    pub(super) fn enqueue(&mut self, length: usize) -> Result<(), String> {
        let buffer = self.current;
        assert!(!buffer.is_null() && length <= BUFFER_BYTES);
        unsafe {
            (*buffer).audio_data_byte_size = length as u32;
        }
        let status = unsafe { AudioQueueEnqueueBuffer(self.queue, buffer, 0, std::ptr::null()) };
        if status == 0 {
            self.current = std::ptr::null_mut();
            self.pending += 1;
            Ok(())
        } else {
            Err(format!(
                "AudioQueueEnqueueBuffer failed with OSStatus {}",
                status
            ))
        }
    }

    pub(super) fn start(&mut self) -> Result<(), String> {
        let status = unsafe { AudioQueueStart(self.queue, std::ptr::null()) };
        if status == 0 {
            self.started = true;
            Ok(())
        } else {
            Err(format!("AudioQueueStart failed with OSStatus {}", status))
        }
    }

    pub(super) fn drain(&mut self, stop: &AtomicBool) -> Result<(), String> {
        if !self.started || stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let status = unsafe { AudioQueueStop(self.queue, 0) };
        if status != 0 {
            return Err(format!("AudioQueueStop failed with OSStatus {status}"));
        }
        // IsRunning may still be false immediately after a short start.
        // First account for every buffer, then wait for the async stop.
        let deadline = Instant::now() + Duration::from_millis(500);
        let interval = Duration::from_millis(10);
        while !stop.load(Ordering::Relaxed) {
            if Instant::now() >= deadline {
                log::warn!("CoreAudio drain timed out; discarding the remaining audio");
                break;
            }
            if self.pending != 0 {
                match self.completed.recv_timeout(interval) {
                    Ok(_) => self.pending -= 1,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("CoreAudio buffer callback stopped during drain".into());
                    }
                }
                continue;
            }
            let mut running = 0u32;
            let mut size = size_of::<u32>() as u32;
            let status = unsafe {
                AudioQueueGetProperty(
                    self.queue,
                    u32::from_be_bytes(*b"aqrn"),
                    (&mut running as *mut u32).cast(),
                    &mut size,
                )
            };
            if status != 0 || size != size_of::<u32>() as u32 {
                return Err(format!("CoreAudio running state unavailable: {status}"));
            }
            if running == 0 {
                self.started = false;
                break;
            }
            thread::sleep(interval);
        }
        Ok(())
    }

    fn stop(&mut self) {
        if self.started {
            unsafe {
                AudioQueueStop(self.queue, 1);
            }
            self.started = false;
        }
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        self.stop();
        if !self.queue.is_null() {
            unsafe {
                AudioQueueDispose(self.queue, 1);
            }
            self.queue = std::ptr::null_mut();
        }
        if !self.callback_context.is_null() {
            unsafe {
                drop(Box::from_raw(self.callback_context));
            }
            self.callback_context = std::ptr::null_mut();
        }
    }
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(
        format: *const AudioStreamBasicDescription,
        callback: Option<unsafe extern "C" fn(*mut c_void, AudioQueueRef, AudioQueueBufferRef)>,
        user_data: *mut c_void,
        callback_run_loop: *mut c_void,
        callback_run_loop_mode: *const c_void,
        flags: u32,
        queue: *mut AudioQueueRef,
    ) -> OSStatus;
    fn AudioQueueDispose(queue: AudioQueueRef, immediate: u8) -> OSStatus;
    fn AudioQueueAllocateBuffer(
        queue: AudioQueueRef,
        capacity: u32,
        buffer: *mut AudioQueueBufferRef,
    ) -> OSStatus;
    fn AudioQueueEnqueueBuffer(
        queue: AudioQueueRef,
        buffer: AudioQueueBufferRef,
        packet_description_count: u32,
        packet_descriptions: *const c_void,
    ) -> OSStatus;
    fn AudioQueueStart(queue: AudioQueueRef, start_time: *const c_void) -> OSStatus;
    fn AudioQueueStop(queue: AudioQueueRef, immediate: u8) -> OSStatus;
    fn AudioQueueGetProperty(
        queue: AudioQueueRef,
        property: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> OSStatus;
}
