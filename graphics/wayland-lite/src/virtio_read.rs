//! VZ virtio-console can return an empty read in the middle of a frame.
//! Only use this on guest ports. The second read either makes progress,
//! yields WouldBlock (normal readiness handling), or confirms EOF.
use std::io::{self, Read};

pub(super) struct VirtioRead<R>(pub R);

impl<R: Read> Read for VirtioRead<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buf) {
            Ok(0) if !buf.is_empty() => self.0.read(buf),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_packet_inside_length_and_payload_does_not_drop_bytes() {
        struct Packets<'a>(std::collections::VecDeque<&'a [u8]>);
        impl Read for Packets<'_> {
            fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
                self.0.pop_front().expect("unbounded retry").read(dst)
            }
        }
        let mut port = VirtioRead(Packets(
            [&[3, 0][..], &[], &[0, 0], b"a", &[], b"bc", &[], &[]].into(),
        ));
        let mut len = [0; 4];
        port.read_exact(&mut len).unwrap();
        assert_eq!(u32::from_le_bytes(len), 3);
        let mut payload = [0; 3];
        port.read_exact(&mut payload).unwrap();
        assert_eq!(&payload, b"abc");
        assert_eq!(port.read(&mut payload).unwrap(), 0);
    }
}
