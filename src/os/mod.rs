// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{result::Result, svc};

use core::{fmt, marker::PhantomData, num::NonZeroU32, time::Duration};

pub mod cfgmem;
pub mod mem;
pub mod reslimit;
pub mod sharedmem;

pub type RawHandle = u32;
pub type ValidRawHandle = NonZeroU32;

#[derive(Debug, Copy, Clone)]
#[repr(transparent)]
pub struct BorrowedHandle<'handle> {
    pub(crate) handle: RawHandle,
    _owner: PhantomData<&'handle OwnedHandle>,
}

pub(crate) const CLOSED_HANDLE: RawHandle = 0;

impl BorrowedHandle<'_> {
    pub(crate) const fn new(raw_handle: RawHandle) -> Self {
        Self {
            handle: raw_handle,
            _owner: PhantomData,
        }
    }
}

#[repr(transparent)]
pub struct OwnedHandle {
    handle: ValidRawHandle,
    // _unsend_marker: PhantomData<*const u32>,
}

impl OwnedHandle {
    pub unsafe fn new(raw_handle: RawHandle) -> Option<Self> {
        let handle = ValidRawHandle::new(raw_handle)?;
        Some(Self { handle })
    }

    pub fn close(&mut self) -> Result<()> {
        let raw_handle: RawHandle = self.handle.get();
        debug_assert_ne!(
            raw_handle, CLOSED_HANDLE,
            "Calling OwnedHandle::close() on an invalid Handle!"
        );
        unsafe { svc::close_handle(raw_handle) }
    }

    fn handle(&self) -> BorrowedHandle<'_> {
        BorrowedHandle::new(self.handle.get())
    }

    pub fn try_duplicate(&self) -> Result<Self> {
        svc::duplicate_handle(self.handle())
    }

    pub const fn leak(self) -> RawHandle {
        let raw_handle = self.handle.get();

        // Do not run the destructor for this handle.
        // This way, svc::close_handle() is *not* called on the contained RawHandle.
        core::mem::forget(self);

        raw_handle
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        crate::early_debug!("Dropping handle {:08x?}", self);
        let _ = self.close();
    }
}

impl fmt::Debug for OwnedHandle {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("Handle").field(&self.handle).finish()
    }
}

#[derive(Debug, Clone, Copy)]
#[repr(u32)]
pub enum PseudoHandle {
    ActiveThread = 0xFFFF_8000,
    ActiveProcess = 0xFFFF_8001,
}

impl super::svc::FromRegister for OwnedHandle {
    unsafe fn from_register(reg: u32) -> Self {
        unsafe { OwnedHandle::new(reg).expect("Register contained an invalid Handle") }
    }
}

impl super::svc::IntoRegister for OwnedHandle {
    type Register = u32;
    unsafe fn into_register(self) -> u32 {
        self.leak()
    }
}

impl super::svc::IntoRegister for BorrowedHandle<'_> {
    type Register = u32;
    unsafe fn into_register(self) -> u32 {
        self.handle
    }
}

#[derive(Debug, Copy, Clone)]
pub enum MemoryRegion {
    All = 0,
    Application = 1,
    System = 2,
    Base = 3,
}

impl MemoryRegion {
    pub fn size(&self) -> usize {
        let cfgmem_ptr = match self {
            MemoryRegion::All => {
                return MemoryRegion::Application.size()
                    + MemoryRegion::System.size()
                    + MemoryRegion::Base.size();
            }
            MemoryRegion::Application => cfgmem::APPMEMALLOC,
            MemoryRegion::System => cfgmem::SYSMEMALLOC,
            MemoryRegion::Base => cfgmem::BASEMEMALLOC,
        };

        cfgmem_ptr.read()
    }

    pub fn used(&self) -> Result<u64> {
        const MEM_USED: u32 = 0;
        unsafe { svc::get_system_info(MEM_USED, *self as i32).map(|val| val as u64) }
    }
}

pub trait AsHandle {
    fn as_handle<'h>(&'h self) -> BorrowedHandle<'h>;

    fn as_raw_handle(&self) -> RawHandle {
        self.as_handle().handle
    }

    fn is_closed(&self) -> bool {
        self.as_raw_handle() == CLOSED_HANDLE
    }

    fn is_open(&self) -> bool {
        !self.is_closed()
    }
}

impl AsHandle for BorrowedHandle<'_> {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        Self::new(self.handle)
    }
}

impl AsHandle for PseudoHandle {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        BorrowedHandle::new(*self as u32)
    }
}

impl AsHandle for OwnedHandle {
    #[inline]
    fn as_handle(&self) -> BorrowedHandle<'_> {
        self.handle()
    }
}

impl<T: AsHandle> AsHandle for &T {
    #[inline]
    fn as_handle(&self) -> BorrowedHandle<'_> {
        T::as_handle(self)
    }
}

impl<T: AsHandle> AsHandle for &mut T {
    #[inline]
    fn as_handle(&self) -> BorrowedHandle<'_> {
        T::as_handle(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SystemTick(u64);

impl SystemTick {
    pub fn new(ticks: u64) -> Self {
        Self(ticks)
    }

    pub fn now() -> Self {
        Self(svc::get_system_tick_count())
    }

    pub const fn count(&self) -> u64 {
        self.0
    }

    /// The ticks elapsed between `earlier` and `later`.
    ///
    /// Returns zero if `earlier > later`.
    pub const fn between(earlier: Self, later: Self) -> SystemDuration {
        SystemDuration(later.0.saturating_sub(earlier.0))
    }

    /// The duration from `earlier` until [`Self::now()`], in ticks.
    ///
    /// Returns zero if `earlier` is in the future.
    pub fn since(earlier: Self) -> SystemDuration {
        Self::between(earlier, Self::now())
    }

    /// The duration from system boot to this instant.
    pub fn since_boot(self) -> SystemDuration {
        SystemDuration(self.0)
    }

    /// The duration from [`Self::now()`] until `later`, in ticks.
    ///
    /// Returns zero if `later` is in the past.
    pub fn until(later: Self) -> SystemDuration {
        Self::between(Self::now(), later)
    }
}

/// A duration, measured in system ticks.
///
/// Saturates at `u64::MAX` ticks (~584 years).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SystemDuration(u64);

impl SystemDuration {
    const SYSCLOCK_SOC_HZ: u64 = 16_756_991;
    const TICK_HZ: u64 = Self::SYSCLOCK_SOC_HZ * 16;

    /// Create a duration from a number of seconds.
    pub const fn from_secs(seconds: u64) -> Self {
        Self(seconds.saturating_mul(Self::TICK_HZ))
    }

    /// The number of ticks spanned by this duration.
    pub const fn count(&self) -> u64 {
        self.0
    }

    /// Convert the tick count to a number of seconds and sub-second nanoseconds.
    const fn as_secs_and_nanos(&self) -> (u64, u64) {
        let count = self.count();
        let secs = count / Self::TICK_HZ;
        let frac = count % Self::TICK_HZ;
        // `frac < TICK_HZ`, so `frac * 1_000_000_000` fits in a `u64`.
        let subsec_nanos = (frac * 1_000_000_000) / Self::TICK_HZ;
        (secs, subsec_nanos)
    }

    /// The number of nanoseconds spanned by this duration.
    pub const fn as_nanoseconds(&self) -> u64 {
        let (secs, nanos) = self.as_secs_and_nanos();
        secs.saturating_mul(1_000_000_000).saturating_add(nanos)
    }

    /// Convert to a [`core::time::Duration`].
    pub const fn to_duration(&self) -> Duration {
        let (secs, nanos) = self.as_secs_and_nanos();
        Duration::new(secs, nanos as u32)
    }
}
