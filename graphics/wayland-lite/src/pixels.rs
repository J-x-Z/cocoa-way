//! Only a layer-aware game bridge shares its private, already captured
//! snapshot. Normal clients retain the existing Vec API and allocation path.
#[cfg(not(feature = "layer-lease"))]
pub type FramePixels = Vec<u8>;

#[cfg(not(feature = "layer-lease"))]
pub fn reclaim(bytes: FramePixels) -> Option<Vec<u8>> {
    Some(bytes)
}

#[cfg(feature = "layer-lease")]
pub use leased::*;

#[cfg(feature = "layer-lease")]
mod leased {
    use std::ops::{Deref, DerefMut};
    use std::sync::Arc;

    /// A tight snapshot, never a view into the producer's SHM. A partial
    /// update must not mutate an earlier frame waiting for an acknowledgement.
    #[derive(Debug, Clone, Default)]
    pub struct FramePixels {
        bytes: Arc<Vec<u8>>,
        opaque: bool,
    }

    impl FramePixels {
        pub(crate) fn normalize_xrgb(&mut self) {
            if !self.opaque
                && let Some(unique) = Arc::get_mut(&mut self.bytes)
            {
                self.opaque = cocoa_way_kernels::coverage::normalize_xrgb(unique);
            }
        }

        pub(crate) fn opaque(&self) -> bool {
            self.opaque || cocoa_way_kernels::coverage::opaque(&self.bytes)
        }

        pub fn shared(&self) -> bool {
            Arc::strong_count(&self.bytes) > 1
        }
    }

    impl From<Vec<u8>> for FramePixels {
        fn from(v: Vec<u8>) -> Self {
            Self {
                bytes: Arc::new(v),
                opaque: false,
            }
        }
    }

    impl FromIterator<u8> for FramePixels {
        fn from_iter<T: IntoIterator<Item = u8>>(iter: T) -> Self {
            Self::from(Vec::from_iter(iter))
        }
    }

    impl Deref for FramePixels {
        type Target = Vec<u8>;
        fn deref(&self) -> &Vec<u8> {
            &self.bytes
        }
    }

    impl DerefMut for FramePixels {
        fn deref_mut(&mut self) -> &mut Vec<u8> {
            self.opaque = false;
            Arc::make_mut(&mut self.bytes)
        }
    }

    impl AsRef<[u8]> for FramePixels {
        fn as_ref(&self) -> &[u8] {
            self.as_slice()
        }
    }

    impl<T: AsRef<[u8]> + ?Sized> PartialEq<T> for FramePixels {
        fn eq(&self, other: &T) -> bool {
            self.as_slice() == other.as_ref()
        }
    }

    pub fn reclaim(bytes: FramePixels) -> Option<Vec<u8>> {
        // Never duplicate a live frame just to put it into a spare pool.
        Arc::try_unwrap(bytes.bytes).ok()
    }
}
