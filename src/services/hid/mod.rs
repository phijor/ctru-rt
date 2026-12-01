// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Read the state of human interface devices (HID).
//!
//! The HID service gives access to a number of input devices:
//!
//! 1. The physical buttons on the key pad ([`KeyPad`]), which reports the set of [`Keys`] held,
//!    pressed and released since the last read ([`KeyState`]).
//! 2. The circle pad ([`CirclePad`]) reports its x- and y-position as [`CirclePosition`].
//! 3. The touchscreen ([`Touchscreen`]), which reports coordinates on touch ([`Touch`]).
//! 4. The accelerometer ([`Accelerometer`]), which reports a 3D acceleration vector,
//!    [`Acceleration`].
//! 5. The gyroscope ([`Gyroscope`]), which reports the rate of angular velocity as
//!    (roll, pitch, yaw) ([`AngularRate`]).
//! 6. The debug pad, which reports events from an external gamepad-like device
//!    _(Not implemented; this hardware is absent on retail devices.)_
//!
//! In order to use the accelerometer and gyroscope, these devices must be explicitly enabled.
//! This is handled by [`Accelerometer`] and [`Gyroscope`]:
//! they enable their respective device on construction, and disable it again on drop.
//! The HID sysmodule reference-counts enable requests, so several of these may exist at once:
//! the sensor is turned off only once all of them are dropped (or the HID session is closed).

use crate::{ipc::IpcRequest, os::OwnedHandle, ports::srv::Srv, result::Result};

use log::debug;

mod devices;
mod shared_memory;

use self::shared_memory::SharedMemory;

pub use self::devices::{
    Acceleration, Accelerometer, AngularRate, CirclePad, CirclePosition, Gyroscope, KeyPad,
    KeyState, Keys, Touch, Touchscreen,
};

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

    /// Start sampling the accelerometer; until then, [`Accelerometer::read`] returns stale data.
    fn enable_accelerometer(&self) -> Result<()> {
        self.simple_command(0x11)
    }

    fn disable_accelerometer(&self) -> Result<()> {
        self.simple_command(0x12)
    }

    /// Start sampling the gyroscope; until then, [`Gyroscope::read`] returns stale data.
    fn enable_gyroscope(&self) -> Result<()> {
        self.simple_command(0x13)
    }

    fn disable_gyroscope(&self) -> Result<()> {
        self.simple_command(0x14)
    }

    pub fn keypad(&self) -> KeyPad<'_> {
        KeyPad::new(self)
    }

    pub fn circle_pad(&self) -> CirclePad<'_> {
        CirclePad::new(self)
    }

    pub fn touchscreen(&self) -> Touchscreen<'_> {
        Touchscreen::new(self)
    }

    pub fn accelerometer(&self) -> Result<Accelerometer<'_>> {
        Accelerometer::init(self)
    }

    pub fn gyroscope(&self) -> Result<Gyroscope<'_>> {
        Gyroscope::init(self)
    }
}
