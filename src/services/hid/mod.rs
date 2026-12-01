// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{ipc::IpcRequest, os::OwnedHandle, ports::srv::Srv, result::Result};

use log::debug;

use core::fmt;

mod shared_memory;

use self::shared_memory::SharedMemory;

#[derive(Debug)]
pub struct Hid {
    service_handle: OwnedHandle,
    sharedmem: SharedMemory,
    pads: (OwnedHandle, OwnedHandle),
    accelerometer: OwnedHandle,
    gyroscope: OwnedHandle,
    debugpad: OwnedHandle,
}

impl Hid {
    pub fn init(srv: &Srv) -> Result<Self> {
        let service_handle = srv
            .get_service_handle("hid:USER")
            .or_else(|_| srv.get_service_handle("hid:SPVR"))?;

        // Get IPC handles, map memory
        debug!("Acquiring IPC handles for HID module...");
        let reply = IpcRequest::command(0xa).dispatch(&service_handle)?;

        let [
            memory_handle,
            pad0,
            pad1,
            accelerometer,
            gyroscope,
            debugpad,
        ]: [OwnedHandle; 6] = unsafe { reply.finish_results().read_translate_result() };

        debug!("Mapping HID shared memory...");
        // It's important to map memory last: if this fails, all handles above are dropped properly
        let sharedmem = SharedMemory::new(memory_handle)?;

        debug!("HID initialized!");
        Ok(Self {
            service_handle,
            sharedmem,
            pads: (pad0, pad1),
            accelerometer,
            gyroscope,
            debugpad,
        })
    }

    fn simple_command(&self, id: u16) -> Result<()> {
        IpcRequest::command(id)
            .dispatch(&self.service_handle)
            .map(drop)
    }

    /// Start sampling the accelerometer; until then, [`Hid::accel`] returns stale data.
    pub fn enable_accelerometer(&self) -> Result<()> {
        self.simple_command(0x11)
    }

    pub fn disable_accelerometer(&self) -> Result<()> {
        self.simple_command(0x12)
    }

    /// Start sampling the gyroscope; until then, [`Hid::gyro`] returns stale data.
    pub fn enable_gyroscope(&self) -> Result<()> {
        self.simple_command(0x13)
    }

    pub fn disable_gyroscope(&self) -> Result<()> {
        self.simple_command(0x14)
    }

    pub fn pad_state(&self) -> PadState {
        let state = self.sharedmem.pad();

        PadState {
            held: KeyPad(state.held()),
            pressed: KeyPad(state.pressed()),
            released: KeyPad(state.released()),
            circle_pad: CirclePad::from(state.circle_pad()),
        }
    }

    pub fn touch(&self) -> Option<Touch> {
        let touch = self.sharedmem.touch();
        if touch.is_active() {
            Some(Touch {
                x: touch.x(),
                y: touch.y(),
            })
        } else {
            None
        }
    }

    pub fn accel(&self) -> Accel {
        let accel = self.sharedmem.accel();
        Accel {
            x: accel.x(),
            y: accel.y(),
            z: accel.z(),
        }
    }

    pub fn gyro(&self) -> Gyro {
        let gyro = self.sharedmem.gyro();
        Gyro {
            roll: gyro.x(),
            pitch: gyro.y(),
            yaw: gyro.z(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct KeyPad(u32);

#[doc(hidden)]
macro_rules! _keypad_key {
    ($name: ident, $index: expr) => {
        #[inline]
        pub const fn $name(&self) -> bool {
            self.0 & (1 << $index) != 0
        }
    };
}

#[allow(clippy::derivable_impls)]
impl Default for KeyPad {
    fn default() -> Self {
        Self(0)
    }
}

impl KeyPad {
    pub const fn new(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(&self) -> u32 {
        self.0
    }

    pub const fn update(&mut self, new: Self) -> KeyPadChanged {
        let down = Self::new(!self.0 & new.0);
        let up = Self::new(self.0 & !new.0);

        *self = new;
        KeyPadChanged { down, up }
    }

    pub fn read(&mut self, hid: &Hid) -> KeyPadChanged {
        self.update(hid.pad_state().held)
    }

    _keypad_key! {a, 0}
    _keypad_key! {b, 1}
    _keypad_key! {select, 2}
    _keypad_key! {start, 3}
    _keypad_key! {right, 4}
    _keypad_key! {left, 5}
    _keypad_key! {up, 6}
    _keypad_key! {down, 7}
    _keypad_key! {r, 8}
    _keypad_key! {l, 9}
    _keypad_key! {x, 10}
    _keypad_key! {y, 11}
    _keypad_key! {cpad_right, 28}
    _keypad_key! {cpad_left, 29}
    _keypad_key! {cpad_up, 30}
    _keypad_key! {cpad_down, 31}
}

#[derive(Clone, Copy)]
pub struct KeyPadChanged {
    pub down: KeyPad,
    pub up: KeyPad,
}

struct DebugLiteral(&'static str);

impl fmt::Debug for DebugLiteral {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Debug for KeyPad {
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

pub struct CirclePad {
    x: i16,
    y: i16,
}

impl From<(i16, i16)> for CirclePad {
    fn from((x, y): (i16, i16)) -> Self {
        Self { x, y }
    }
}

pub struct PadState {
    pub held: KeyPad,
    pub pressed: KeyPad,
    pub released: KeyPad,
    pub circle_pad: CirclePad,
}

pub struct Touch {
    pub x: u16,
    pub y: u16,
}

pub struct Accel {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

/// Angular rate as reported by the gyroscope, in raw sensor units.
pub struct Gyro {
    pub roll: i16,
    pub pitch: i16,
    pub yaw: i16,
}
