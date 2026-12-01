// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{
    os::{
        OwnedHandle,
        mem::MemoryPermission,
        sharedmem::{MappedBlock, SharedMemoryMapper},
    },
    result::Result,
};

use core::mem::ManuallyDrop;
use core::sync::atomic::Ordering::{Acquire, Relaxed};

pub(super) use raw::PAD_SAMPLES;

#[derive(Debug)]
pub(super) struct SharedMemory {
    sharedmem: ManuallyDrop<MappedBlock>,
}

impl SharedMemory {
    pub fn new(memory_handle: OwnedHandle) -> Result<Self> {
        const SIZE: usize = 0x2b0;
        const { assert!(size_of::<raw::SharedMemory>() <= SIZE) };

        const SELF_PERM: MemoryPermission = MemoryPermission::R;
        const HID_PERM: MemoryPermission = MemoryPermission::DontCare;
        let sharedmem =
            SharedMemoryMapper::global().map(memory_handle, SIZE, SELF_PERM, HID_PERM)?;

        let sharedmem = ManuallyDrop::new(sharedmem);

        Ok(Self { sharedmem })
    }

    fn raw_ptr(&self) -> *const raw::SharedMemory {
        self.sharedmem.as_ptr().cast()
    }

    fn raw_pad(&self) -> &raw::Pad {
        unsafe { &(*self.raw_ptr()).pad }
    }

    /// Index of the pad sample that HID updated last.
    pub fn pad_index(&self) -> usize {
        // Acquire: samples up to this index must be visible once we observe it.
        let idx: u32 = self.raw_pad().header.current_sample.load(Acquire);
        idx as usize % raw::PAD_SAMPLES
    }

    pub fn pad_sample(&self, index: usize) -> &raw::PadSample {
        &self.raw_pad().samples[index % raw::PAD_SAMPLES]
    }

    pub fn pad(&self) -> &raw::PadSample {
        self.pad_sample(self.pad_index())
    }

    pub fn touch(&self) -> &raw::TouchSample {
        let touch = unsafe { &(*self.raw_ptr()).touch };
        let idx: u32 = touch.header.current_sample.load(Relaxed);
        &touch.samples[(idx & 0b111) as usize]
    }

    pub fn accel(&self) -> &raw::AccelSample {
        let accel = unsafe { &(*self.raw_ptr()).accel };
        let idx: u32 = accel.header.current_sample.load(Relaxed);
        &accel.samples[(idx & 0b111) as usize]
    }

    pub fn gyro(&self) -> &raw::GyroSample {
        let gyro = unsafe { &(*self.raw_ptr()).gyro };
        let idx: u32 = gyro.header.current_sample.load(Relaxed);
        &gyro.samples[(idx & 0b11111) as usize]
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        let sharedmem = unsafe { ManuallyDrop::take(&mut self.sharedmem) };

        let _mem_handle = SharedMemoryMapper::global().unmap(sharedmem).ok();
    }
}

mod raw {
    use core::sync::atomic::{AtomicI16, AtomicU16, AtomicU32, Ordering::Relaxed};

    /// Length of the pad ring buffer.
    pub const PAD_SAMPLES: usize = 8;

    mod opaque {
        use core::{cell::UnsafeCell, mem::MaybeUninit};

        #[repr(transparent)]
        pub struct Opaque<T>(UnsafeCell<MaybeUninit<T>>);

        /// Safety: Nothing outside of this module can ever access
        /// the contents of an Opaque<T>.
        unsafe impl<T> Sync for Opaque<T> {}
    }

    type Opaque<T> = opaque::Opaque<T>;
    pub type Padding<const N: usize> = opaque::Opaque<[u8; N]>;

    /// Declare `#[repr(C)]` structs and check their layout at compile time:
    ///
    ///     layout! {
    ///         struct Foo[0x8] {
    ///             _padding: Padding<4>,
    ///             bar @ 0x4: Bar,
    ///         }
    ///
    ///         struct Bar {
    ///             x: u32,
    ///         }
    ///     }
    ///
    /// A field written as `bar @ 0x4: Bar` asserts that the field `bar` lives at offset `0x4`;
    /// fields without `@` (e.g. padding) are not checked. `struct Foo[0x8]` asserts the total
    /// size. Every struct must consist of its fields alone: implicit padding inserted by the
    /// compiler is rejected, so gaps have to be declared explicitly.
    macro_rules! layout {
        ($(
            $(#[$attr:meta])*
            $vis:vis struct $name:ident $([$size:expr])? {
                $(
                    $(#[$field_attr:meta])*
                    $field_vis:vis $field:ident $(@ $offset:literal)?: $ty:ty
                ),* $(,)?
            }
        )*) => {$(
            $(#[$attr])*
            #[repr(C)]
            $vis struct $name {
                $($(#[$field_attr])* $field_vis $field: $ty,)*
            }

            const _: () = {
                assert!(
                    ::core::mem::size_of::<$name>() == 0 $(+ ::core::mem::size_of::<$ty>())*,
                    concat!("`", stringify!($name), "` contains implicit padding"),
                );
                $($(
                    assert!(
                        ::core::mem::offset_of!($name, $field) == $offset,
                        concat!(
                            "offset of `", stringify!($name), "::", stringify!($field),
                            "` is not ", stringify!($offset),
                        ),
                    );
                )?)*
                $(
                    assert!(
                        ::core::mem::size_of::<$name>() == $size,
                        concat!("size of `", stringify!($name), "` is not ", stringify!($size)),
                    );
                )?
            };
        )*};
    }

    layout! {
        pub struct Header[0x18] {
            _current_update @ 0x00: Opaque<u64>,
            _previous_update @ 0x08: Opaque<u64>,
            pub current_sample @ 0x10: AtomicU32,
            _padding: Padding<4>,
        }
    }

    layout! {
        pub struct SharedMemory {
            pub pad @ 0x0: Pad,
            pub touch @ 0xa8: Touch,
            pub accel @ 0x108: Accel,
            pub gyro @ 0x158: Gyro,
        }

        pub struct Pad[0xa8] {
            pub header @ 0x00: Header,
            pub slider_3d_state @ 0x18: Opaque<f32>,
            pub _raw_pad @ 0x1c: AtomicU32,
            pub circle_pad @ 0x20: AtomicU32,
            _padding: Padding<4>,
            pub samples @ 0x28: [PadSample; PAD_SAMPLES],
        }

        pub struct PadSample[0x10] {
            held @ 0x0: AtomicU32,
            pressed @ 0x4: AtomicU32,
            released @ 0x8: AtomicU32,
            circle_pad_x @ 0xc: AtomicI16,
            circle_pad_y @ 0xe: AtomicI16,
        }
    }

    macro_rules! load {
        ($($field: ident: $ty: ty),*) => {
            $(pub fn $field(&self) -> $ty {
                self.$field.load(Relaxed)
            })*
        };
    }

    impl PadSample {
        load![held: u32, pressed: u32, released: u32];

        pub fn circle_pad(&self) -> (i16, i16) {
            let x = self.circle_pad_x.load(Relaxed);
            let y = self.circle_pad_y.load(Relaxed);
            (x, y)
        }
    }

    layout! {
        pub struct Touch[0x60] {
            pub header @ 0x00: Header,
            pub _raw_touch @ 0x18: Opaque<u32>,
            _padding: Padding<4>,
            pub samples @ 0x20: [TouchSample; 8],
        }

        pub struct TouchSample[0x8] {
            pub x @ 0x0: AtomicU16,
            pub y @ 0x2: AtomicU16,
            pub is_active @ 0x4: AtomicU32,
        }
    }

    impl TouchSample {
        load![x: u16, y: u16];

        pub fn is_active(&self) -> bool {
            self.is_active.load(Relaxed) != 0
        }
    }

    layout! {
        pub struct Accel[0x50] {
            pub header @ 0x00: Header,
            _raw_accel @ 0x18: Opaque<[u16; 3]>,
            _padding: Padding<2>,
            pub samples @ 0x20: [AccelSample; 8],
        }

        pub struct AccelSample[0x6] {
            x @ 0x0: AtomicI16,
            y @ 0x2: AtomicI16,
            z @ 0x4: AtomicI16,
        }
    }

    impl AccelSample {
        load![x: i16, y: i16, z: i16];
    }

    layout! {
        pub struct Gyro[0xe0] {
            pub header @ 0x00: Header,
            /// Raw values, ordered (x, y, z), unlike the samples below.
            _raw_gyro @ 0x18: Opaque<[i16; 3]>,
            _padding: Padding<2>,
            pub samples @ 0x20: [GyroSample; 32],
        }

        /// Angular rate; note that the samples store yaw (z) before pitch (y).
        pub struct GyroSample[0x6] {
            x @ 0x0: AtomicI16,
            z @ 0x2: AtomicI16,
            y @ 0x4: AtomicI16,
        }
    }

    impl GyroSample {
        load![x: i16, y: i16, z: i16];
    }
}
