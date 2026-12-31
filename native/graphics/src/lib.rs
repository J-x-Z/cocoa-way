//! Damage is always relative to a particular texture image, not a wl_buffer ID.
//! A batch describes regions of the current client buffer, never a retained pointer.
//! Without `std`, planning uses the fixed-size Rust path and conversion stays with the caller.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "std")]
use std::sync::OnceLock;

pub const REGIONS: usize = 8;
pub const MAX_INPUTS: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferDamage {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[cfg(feature = "std")]
thread_local! {
    static CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(feature = "std")]
pub fn damage_calls() -> u64 {
    CALLS.get()
}

/// No native calls or counter storage in the Rust-only build.
#[cfg(not(feature = "std"))]
pub fn damage_calls() -> u64 {
    0
}

#[cfg(all(feature = "std", cw_aether_surface))]
unsafe extern "C" {
    fn cw_damage_v1(
        src: *const BufferDamage,
        count: u32,
        width: i32,
        height: i32,
        out: *mut BufferDamage,
    ) -> u32;
    fn cw_bgra_v1(pixels: *mut u32, count: u32, channels: u32, fill: u32);
    fn cw_display_budget_v1(rate: *mut u64, now: u64, offers: u64, nominal: u64) -> u32;
    fn cw_shared_budget_v1(rate: *mut u64, now: u64, offers: u64, nominal: u64) -> u32;
}

#[cfg(not(feature = "std"))]
pub fn engine() -> &'static str {
    "rust"
}

#[cfg(feature = "std")]
pub fn engine() -> &'static str {
    static ENGINE: OnceLock<&'static str> = OnceLock::new();
    ENGINE.get_or_init(|| {
        if std::env::var_os("COCOA_WAY_SURFACE_BACKEND").as_deref()
            == Some(std::ffi::OsStr::new("rust"))
        {
            "rust"
        } else {
            option_env!("CW_SURFACE_ENGINE").unwrap_or("rust")
        }
    })
}

/// Display-only admission. The owner resets this state on a new display
/// epoch. A smaller limit never retires an existing GPU or display ticket.
#[repr(C)]
#[derive(Default)]
pub struct DisplayBudget([u64; 7]);

impl DisplayBudget {
    /// Observe ordered drawable feedback (zero if unconfirmed). The offer
    /// counter belongs to the submitted sample, not to the callback time.
    pub fn observe(&mut self, presented_ns: u64, offered: u64, nominal_ns: u64) -> u32 {
        self.observe_stream::<false>(presented_ns, offered, nominal_ns)
    }

    /// The policy is fixed for the lifetime of the negotiated transport.
    pub fn observe_stream<const SHARED: bool>(
        &mut self,
        presented_ns: u64,
        offered: u64,
        nominal_ns: u64,
    ) -> u32 {
        #[cfg(all(feature = "std", cw_aether_surface))]
        if engine() != "rust" {
            // SAFETY: Rate is seven contiguous u64s, exclusively owned by
            // this call. The integer kernel retains no reference to them.
            return unsafe {
                if SHARED {
                    cw_shared_budget_v1(self.0.as_mut_ptr(), presented_ns, offered, nominal_ns)
                } else {
                    cw_display_budget_v1(self.0.as_mut_ptr(), presented_ns, offered, nominal_ns)
                }
            };
        }
        let _ = (presented_ns, offered, nominal_ns);
        2
    }
}

#[cfg(all(test, feature = "std", cw_aether_surface))]
#[test]
fn display_budget_requires_stable_surplus_and_valid_feedback() {
    const T: u64 = 13_333_333;
    let mut gate = DisplayBudget::default();
    let limit = if engine() == "rust" { 2 } else { 1 };
    for i in 1..=17 {
        assert_eq!(
            gate.observe(i * T, 3 * i, T),
            if i == 17 { limit } else { 2 }
        );
    }
    assert_eq!(gate.observe(19 * T, 54, T), limit);
    assert_eq!(gate.observe(21 * T, 57, T), 2);
    // Distinct offer count remains high but the output is now at half rate.
    for i in 1..=24 {
        assert_eq!(gate.observe((21 + i * 2) * T, 57 + 5 * i, T), 2);
    }
    assert_eq!(gate.observe(0, 0, T), 2);
    for i in 1..=17 {
        gate.observe(i * T, 2 * i, T);
    }
    // Sparse producers revert, without a timer or recapturing the images.
    for i in 18..25 {
        assert_eq!(gate.observe(i * T, 17 + i, T), limit);
    }
    assert_eq!(gate.observe(25 * T, 42, T), 2);
    assert_eq!(gate.observe(26 * T, 1, T), 2);
}

#[cfg(all(test, feature = "std", cw_aether_surface))]
#[test]
fn shared_admission_has_hysteresis_and_reopens_after_one_miss() {
    const T: u64 = 13_333_333;
    let mut shared = DisplayBudget::default();
    let mut inline = DisplayBudget::default();
    let limit = if engine() == "rust" { 2 } else { 1 };
    let mut next = |tick, n| {
        assert_eq!(inline.observe(tick * T, n, T), 2);
        shared.observe_stream::<true>(tick * T, n, T)
    };
    for i in 0..=16 {
        assert_eq!(next(i + 1, 3 * i / 2), if i == 16 { limit } else { 2 });
    }
    for i in 1..=8 {
        assert_eq!(next(17 + i, 24 + 5 * i / 4), limit);
    }
    assert_eq!(next(27, 37), 2);
    for i in 1..=16 {
        assert_eq!(
            next(27 + i, 37 + 3 * i / 2),
            if i == 16 { limit } else { 2 }
        );
    }
    for i in 1..=8 {
        assert_eq!(next(43 + i, 61 + i), if i == 8 { 2 } else { limit });
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DamagePlan {
    rects: [BufferDamage; REGIONS],
    len: usize,
}

impl DamagePlan {
    fn one(region: BufferDamage) -> Self {
        let mut result = Self::default();
        result.rects[0] = region;
        result.len = 1;
        result
    }

    pub fn full(width: i32, height: i32) -> Self {
        Self::one(BufferDamage {
            x: 0,
            y: 0,
            width,
            height,
        })
    }

    pub fn regions(&self) -> &[BufferDamage] {
        &self.rects[..self.len]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self, width: i32, height: i32) -> bool {
        self.len == 1
            && self.rects[0]
                == BufferDamage {
                    x: 0,
                    y: 0,
                    width,
                    height,
                }
    }

    pub fn build(damage: &[BufferDamage], width: i32, height: i32) -> Self {
        if damage.is_empty() || width <= 0 || height <= 0 {
            return Self::default();
        }
        #[cfg(all(feature = "std", cw_aether_surface))]
        if engine() != "rust" && damage.len() <= MAX_INPUTS {
            return Self::aether(damage, width, height);
        }
        coalesce_damage(damage, width, height)
            .map(Self::one)
            .unwrap_or_default()
    }

    #[cfg(all(feature = "std", cw_aether_surface))]
    fn aether(damage: &[BufferDamage], width: i32, height: i32) -> Self {
        let mut plan = Self::default();
        // SAFETY: repr(C) Rect is four i32s. The kernel borrows these disjoint
        // arrays for one call, never retains pointers and emits at most 8 regions.
        plan.len = unsafe {
            cw_damage_v1(
                damage.as_ptr(),
                damage.len() as u32,
                width,
                height,
                plan.rects.as_mut_ptr(),
            )
        } as usize;
        CALLS.set(CALLS.get().saturating_add(1));
        if plan.packed_len(width, height).is_none() {
            return Self::full(width, height);
        }
        plan
    }

    /// Merge history only when reusing older storage. An unchanged current
    /// texture pays no additional planning or allocation cost.
    pub fn plus(self, newer: Self, width: i32, height: i32) -> Self {
        if self.is_empty() || newer.is_full(width, height) {
            return newer;
        }
        if newer.is_empty() || self.is_full(width, height) {
            return self;
        }
        let mut all = [BufferDamage::default(); REGIONS * 2];
        all[..self.len].copy_from_slice(self.regions());
        let n = self.len + newer.len;
        all[self.len..n].copy_from_slice(newer.regions());
        Self::build(&all[..n], width, height)
    }

    /// Never permit a list of overlapping rectangles to exceed a full snapshot.
    pub fn packed_len(&self, width: i32, height: i32) -> Option<usize> {
        let mut bytes = 0usize;
        for r in self.rects.get(..self.len)? {
            if r.x < 0
                || r.y < 0
                || r.width <= 0
                || r.height <= 0
                || r.x.checked_add(r.width)? > width
                || r.y.checked_add(r.height)? > height
            {
                return None;
            }
            let row = (r.width as usize).checked_mul(4)?;
            bytes = bytes.checked_add(row.checked_mul(r.height as usize)?)?;
        }
        let full = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (bytes <= full).then_some(bytes)
    }
}

pub fn coalesce_damage(damage: &[BufferDamage], width: i32, height: i32) -> Option<BufferDamage> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut bounds: Option<(i32, i32, i32, i32)> = None;
    for rect in damage {
        let x1 = rect.x.clamp(0, width);
        let y1 = rect.y.clamp(0, height);
        let x2 = rect.x.saturating_add(rect.width).clamp(0, width);
        let y2 = rect.y.saturating_add(rect.height).clamp(0, height);
        if x2 <= x1 || y2 <= y1 {
            continue;
        }
        bounds = Some(match bounds {
            Some((left, top, right, bottom)) => {
                (left.min(x1), top.min(y1), right.max(x2), bottom.max(y2))
            }
            None => (x1, y1, x2, y2),
        });
    }
    bounds.map(|(x1, y1, x2, y2)| BufferDamage {
        x: x1,
        y: y1,
        width: x2 - x1,
        height: y2 - y1,
    })
}

#[repr(u32)]
#[derive(Clone, Copy)]
pub enum Channels {
    SwapRB = 0,
    Rotate = 1,
    Reverse = 2,
}

/// Only the caller's private snapshot may be borrowed. A false result means
/// the original bytes are intact; run the native fallback.
pub fn convert(pixels: &mut [u8], channels: Channels, opaque: bool) -> bool {
    #[cfg(all(feature = "std", cw_aether_surface))]
    if engine() != "rust"
        && pixels.as_ptr().cast::<u32>().is_aligned()
        && pixels.len().is_multiple_of(4)
        && let Ok(count) = u32::try_from(pixels.len() / 4)
    {
        let fill = if opaque { 0xff00_0000 } else { 0 };
        // SAFETY: aligned, unique, exactly count initialized words. No pointers escape.
        unsafe { cw_bgra_v1(pixels.as_mut_ptr().cast(), count, channels as u32, fill) };
        return true;
    }
    #[cfg(not(all(feature = "std", cw_aether_surface)))]
    let _ = (pixels, channels, opaque);
    false
}
