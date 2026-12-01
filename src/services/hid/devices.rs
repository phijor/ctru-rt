// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::{fmt, mem::ManuallyDrop};

use super::Hid;
use crate::result::Result;

/// The physical buttons (A, B, X, Y, UP, DOWN, ...).
///
/// Each call to [`read`](KeyPad::read) returns not just the set of currently held keys, but rather
/// a [`KeyState`] which also contains the keys that have changed since the last call.
pub struct KeyPad<'hid> {
    hid: &'hid Hid,
    held: Keys,
}

impl<'hid> KeyPad<'hid> {
    pub(super) fn new(hid: &'hid Hid) -> Self {
        // Keys held at construction count as already held, so they are not reported as
        // [`pressed`](KeyState::pressed) by the first read.
        let held = Self::read_held(hid);
        Self { hid, held }
    }
}

impl KeyPad<'_> {
    fn read_held(hid: &Hid) -> Keys {
        Keys(hid.sharedmem.pad().held())
    }

    /// Read the currently held keys, and which keys changed since the last call.
    pub fn read(&mut self) -> KeyState {
        // The sysmodule's own pressed/released fields are relative to its previous sample,
        // not to our previous read, so diff against the state we saw last.
        let held = Self::read_held(self.hid);
        let previous = core::mem::replace(&mut self.held, held);
        KeyState {
            held,
            pressed: Keys(held.0 & !previous.0),
            released: Keys(previous.0 & !held.0),
        }
    }
}

/// The keys as of one [`KeyPad::read`].
#[derive(Clone, Copy, Debug)]
pub struct KeyState {
    /// Keys that are currently down.
    pub held: Keys,
    /// Keys that went down since the last read.
    pub pressed: Keys,
    /// Keys that went up since the last read.
    pub released: Keys,
}

/// A set of keys.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Keys(u32);

#[doc(hidden)]
macro_rules! _keys_key {
    ($name: ident, $index: expr) => {
        #[inline]
        pub const fn $name(&self) -> bool {
            self.0 & (1 << $index) != 0
        }
    };
}

impl Keys {
    pub const fn new(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(&self) -> u32 {
        self.0
    }

    pub const fn is_empty(&self) -> bool {
        self.0 == 0
    }

    _keys_key! {a, 0}
    _keys_key! {b, 1}
    _keys_key! {select, 2}
    _keys_key! {start, 3}
    _keys_key! {right, 4}
    _keys_key! {left, 5}
    _keys_key! {up, 6}
    _keys_key! {down, 7}
    _keys_key! {r, 8}
    _keys_key! {l, 9}
    _keys_key! {x, 10}
    _keys_key! {y, 11}
    _keys_key! {cpad_right, 28}
    _keys_key! {cpad_left, 29}
    _keys_key! {cpad_up, 30}
    _keys_key! {cpad_down, 31}
}

struct DebugLiteral(&'static str);

impl fmt::Debug for DebugLiteral {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut keys = f.debug_set();

        let mut fmt_key = |name: &'static str, pressed: bool| {
            if pressed {
                keys.entry(&DebugLiteral(name));
            }
        };

        fmt_key("A", self.a());
        fmt_key("B", self.b());
        fmt_key("SELECT", self.select());
        fmt_key("START", self.start());
        fmt_key("RIGHT", self.right());
        fmt_key("LEFT", self.left());
        fmt_key("UP", self.up());
        fmt_key("DOWN", self.down());
        fmt_key("R", self.r());
        fmt_key("L", self.l());
        fmt_key("X", self.x());
        fmt_key("Y", self.y());
        fmt_key("CPAD_RIGHT", self.cpad_right());
        fmt_key("CPAD_LEFT", self.cpad_left());
        fmt_key("CPAD_UP", self.cpad_up());
        fmt_key("CPAD_DOWN", self.cpad_down());

        keys.finish()
    }
}

pub struct CirclePad<'hid> {
    hid: &'hid Hid,
}

impl<'hid> CirclePad<'hid> {
    pub(super) fn new(hid: &'hid Hid) -> Self {
        Self { hid }
    }
}

impl CirclePad<'_> {
    pub fn read(&self) -> CirclePosition {
        let (x, y) = self.hid.sharedmem.pad().circle_pad();
        CirclePosition { x, y }
    }
}

/// Position of the circle pad, in raw sensor units.
#[derive(Clone, Copy, Debug)]
pub struct CirclePosition {
    pub x: i16,
    pub y: i16,
}

pub struct Touchscreen<'hid> {
    hid: &'hid Hid,
}

impl<'hid> Touchscreen<'hid> {
    pub(super) fn new(hid: &'hid Hid) -> Self {
        Self { hid }
    }
}

impl Touchscreen<'_> {
    pub fn read(&self) -> Option<Touch> {
        let touch = self.hid.sharedmem.touch();
        if touch.is_active() {
            Some(Touch {
                x: touch.x(),
                y: touch.y(),
            })
        } else {
            None
        }
    }
}

pub struct Touch {
    pub x: u16,
    pub y: u16,
}

pub struct Accelerometer<'hid> {
    hid: &'hid Hid,
}

impl<'hid> Accelerometer<'hid> {
    pub(super) fn init(hid: &'hid Hid) -> Result<Self> {
        hid.enable_accelerometer()?;
        Ok(Self { hid })
    }
}

impl Accelerometer<'_> {
    pub(super) fn disable(self) -> Result<()> {
        let accel = ManuallyDrop::new(self);
        accel.hid.disable_accelerometer()
    }

    pub fn read(&self) -> Acceleration {
        let accel = self.hid.sharedmem.accel();
        Acceleration {
            x: accel.x(),
            y: accel.y(),
            z: accel.z(),
        }
    }
}

impl Drop for Accelerometer<'_> {
    fn drop(&mut self) {
        let _ = self.hid.disable_accelerometer();
    }
}

pub struct Acceleration {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

pub struct Gyroscope<'hid> {
    hid: &'hid Hid,
}

impl<'hid> Gyroscope<'hid> {
    pub(super) fn init(hid: &'hid Hid) -> Result<Self> {
        hid.enable_gyroscope()?;
        Ok(Self { hid })
    }
}

impl Gyroscope<'_> {
    pub(super) fn disable(self) -> Result<()> {
        let gyro = ManuallyDrop::new(self);
        gyro.hid.disable_gyroscope()
    }

    pub fn read(&self) -> AngularRate {
        let gyro = self.hid.sharedmem.gyro();
        AngularRate {
            roll: gyro.x(),
            pitch: gyro.y(),
            yaw: gyro.z(),
        }
    }
}

impl Drop for Gyroscope<'_> {
    fn drop(&mut self) {
        let _ = self.hid.disable_gyroscope();
    }
}

/// Angular rate as reported by the gyroscope, in raw sensor units.
pub struct AngularRate {
    pub roll: i16,
    pub pitch: i16,
    pub yaw: i16,
}
