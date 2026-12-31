//! Dedicated CWNC port. Only the control queue can append the final FF.
use super::*;
use crate::fwcfg::GuestMemoryMut;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

// Optional READY, then exactly one STOP. A final ACK has no reply.
const REPLIES: u8 = 1 + option_env!("CW_NPT_START_GATE").is_some() as u8;

pub static GPU_INPUT_FAILED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub static GPU_INBOUND_HOOK: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> =
    std::sync::OnceLock::new();

#[derive(Default, Debug)]
pub(crate) struct GpuPort {
    pub(crate) enabled: bool,
    pub(crate) inbound: Vec<u8>,
    outbound: VecDeque<u8>,
    turn: usize,
    symbols: usize,
    replies: u8,
    started: bool,
    closed: bool,
    failed: bool,
    retry: Option<(Instant, u8)>,
}

impl GpuPort {
    pub(crate) fn reset(&mut self) {
        // A reset is not proof that the application closed the device.
        if self.started && !self.closed {
            self.reject();
        }
        self.retry = None;
        self.outbound.clear();
    }

    pub(crate) fn reject(&mut self) {
        if !self.failed {
            self.failed = true;
            self.inbound.clear();
            self.outbound.clear();
            GPU_INPUT_FAILED.store(true, std::sync::atomic::Ordering::Release);
            self.notify();
            eprintln!("CWNC_DEVICE_REJECT");
        }
    }

    pub(crate) fn write(&mut self, data: &[u8]) {
        // Only the control plane can signal a close; FF is escaped on TX.
        if self.closed
            || self.failed
            || data.is_empty()
            || data.contains(&0xff)
            || !self.outbound.is_empty()
            || data.len() > 64 - self.turn
        {
            return self.reject();
        }
        // A drain can precede RX posting in the same vCPU exchange. Keep
        // credit on the device until send, then gate on outbound delivery.
        // Each stuffed symbol ends in exactly one non-FE byte.
        if self.symbols == 32 {
            return self.reject();
        }
        self.symbols += data.iter().filter(|&&b| b != 0xfe).count();
        if self.symbols > 32 || (self.symbols == 32 && data.last() == Some(&0xfe)) {
            return self.reject();
        }
        self.turn += data.len();
        self.started = true;
        self.retry = None;
        self.inbound.extend_from_slice(data);
    }

    fn can_close(&self) -> bool {
        !self.failed
            && !self.closed
            && self.replies == REPLIES
            && self.symbols == 32
            && self.inbound.len() <= 64
            && self.outbound.is_empty()
    }

    pub(crate) fn closed(&mut self) {
        if !self.can_close() {
            return self.reject();
        }
        self.closed = true;
        self.inbound.push(0xff);
        self.notify();
    }

    pub(crate) fn drain(&mut self, out: &mut Vec<u8>) {
        if self.inbound.len() > 65usize.saturating_sub(out.len()) {
            return self.reject();
        }
        out.append(&mut self.inbound);
    }

    pub(crate) fn notify(&self) {
        if let Some(wake) = GPU_INBOUND_HOOK.get() {
            wake();
        }
    }

    fn can_reply(&self) -> bool {
        self.started
            && !self.failed
            && !self.closed
            && self.replies < REPLIES
            && self.symbols == 32
            && self.inbound.is_empty()
            && self.outbound.is_empty()
    }

    pub(crate) fn send(&mut self, data: &[u8]) {
        if data.len() != 32 || !self.can_reply() {
            return self.reject();
        }
        self.replies += 1;
        self.turn = 0;
        self.symbols = 0;
        self.outbound.extend(data);
    }
}

impl VirtioConsole {
    pub(crate) fn gpu_ready(&mut self) {
        if GPU_INPUT_FAILED.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        if self.gpu.started {
            if !self.gpu.closed {
                self.gpu.reject();
            }
            return;
        }
        self.ports[GPU_PORT_ID as usize].host_open = true;
        self.gpu.retry = Some((Instant::now(), 81));
        self.gpu_retry();
    }

    pub(crate) fn gpu_retry(&mut self) {
        if GPU_INPUT_FAILED.load(std::sync::atomic::Ordering::Acquire) {
            self.gpu.reject();
            self.gpu.retry = None;
            let port = &mut self.ports[GPU_PORT_ID as usize];
            if port.host_open {
                port.host_open = false;
                let open = Control::new(GPU_PORT_ID, VIRTIO_CONSOLE_PORT_OPEN, 1);
                self.pending_control
                    .retain(|m| m.as_slice() != open.bytes());
                self.enqueue_control(Control::new(GPU_PORT_ID, VIRTIO_CONSOLE_PORT_OPEN, 0));
            }
            return;
        }
        // vioser can drop early NAME/OPEN during PnP. Retry on ordinary
        // device polls only, never in response to a control-RX repost.
        let Some((due, left)) = self.gpu.retry else {
            return;
        };
        if left == 0 || Instant::now() < due || self.gpu.failed {
            return;
        }
        let open = Control::new(GPU_PORT_ID, VIRTIO_CONSOLE_PORT_OPEN, 1);
        if self
            .pending_control
            .iter()
            .any(|m| m.as_slice() == open.bytes())
        {
            return;
        }
        self.enqueue_control(PendingControlMessage::port_name(GPU_PORT_ID, GPU_PORT_NAME));
        self.enqueue_control(open);
        self.gpu.retry = Some((Instant::now() + Duration::from_millis(250), left - 1));
    }

    pub(crate) fn gpu_deliver(&mut self, mem: &mut dyn GuestMemoryMut) -> bool {
        if GPU_INPUT_FAILED.load(std::sync::atomic::Ordering::Acquire) {
            return false;
        }
        // Windows may post buffers without first reporting guest-open.
        let mut bytes = std::mem::take(&mut self.gpu.outbound);
        let progress = self.deliver_port_rx(QUEUE_GPU_RX, &mut bytes, mem);
        self.gpu.outbound = bytes;
        progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_credit_only_after_a_full_drained_request() {
        let mut port = GpuPort::default();
        let mut rx = Vec::new();
        for _ in 0..REPLIES {
            port.write(&[0xfe, 1].repeat(31));
            port.drain(&mut rx);
            assert!(!port.can_reply());
            port.write(&[0xfe, 0]);
            assert!(!port.can_reply());
            assert!(!port.can_close());
            port.drain(&mut rx);
            assert_eq!(rx.len(), 64);
            rx.clear();
            assert!(port.can_reply());
            port.send(&[0xff; 32]);
            assert_eq!(port.outbound.len(), 32);
            assert!(!port.can_reply());
            assert!(!port.can_close());
            port.outbound.clear();
        }
        port.write(&[1; 31]);
        assert!(!port.can_close());
        port.write(&[1]);
        assert!(port.can_close());
        port.drain(&mut rx);
        assert!(!port.can_reply());
        assert!(port.can_close());
    }
}
