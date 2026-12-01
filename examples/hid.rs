// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![no_std]
#![no_main]

extern crate alloc;

use core::panic::PanicInfo;

use ctru_rt::{
    entry,
    graphics::Graphics,
    os::{SystemDuration, SystemTick},
    ports::srv::Srv,
    result::Result,
    services::{
        apt::AptLock,
        gsp::gpu::{Gpu, Screen},
        hid::Hid,
    },
    svc,
};
use log::{LevelFilter, error, info};

#[panic_handler]
fn panic_handler(info: &PanicInfo) -> ! {
    ctru_rt::panic::exit_process(info)
}

fn run() -> Result<()> {
    let console = ctru_console::init_log(Screen::Top, LevelFilter::Trace)
        .expect("Failed to initialize console logger");

    let srv = Srv::init()?;
    let mut gpu = Gpu::init(&srv)?;
    let mut gfx = Graphics::init_default(&mut gpu)?;
    let hid = Hid::init(&srv)?;
    let apt = AptLock::init(srv)?;

    gfx.clear_screen(Screen::Top);
    gfx.clear_screen(Screen::Bottom);

    info!("Press keys to log changes, hold START for 2s to exit");

    // One read per frame: the ~8 samples HID keeps outlast a frame, so taps shorter than a frame
    // still show up in both `pressed` and `released`.
    let mut keypad = hid.keypad();

    #[derive(PartialEq, Eq)]
    enum AppState {
        Running,
        StartPressed(SystemTick),
        Exiting,
    }
    use AppState::*;

    let mut state = Running;
    while state != Exiting {
        let keys = keypad.read();

        if !keys.pressed.is_empty() || !keys.released.is_empty() {
            info!(
                "held: {:?}, pressed: {:?}, released: {:?}",
                keys.held, keys.pressed, keys.released
            );
        }

        if keys.released.start() {
            state = Running;
        }

        if keys.pressed.start() {
            state = StartPressed(SystemTick::now());
        }

        if keys.held.start()
            && let StartPressed(earlier) = state
            && SystemTick::since(earlier) >= SystemDuration::from_secs(2)
        {
            info!("Exiting...");
            state = Exiting;
        }

        console.with_console(|console| console.render(&mut gfx));

        gfx.swap_buffers()?;
        gfx.wait_vblank0()?;
    }

    apt.exit()
}

#[entry]
fn main() -> ! {
    if let Err(e) = run() {
        error!("Failed to run: {:?}", e);
    }

    svc::sleep_thread_forever()
}
