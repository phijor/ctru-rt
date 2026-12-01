// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![no_std]
#![no_main]

use core::{panic::PanicInfo, time::Duration};

use ctru_rt::{entry, ports::srv::Srv, result::Result, services::hid::Hid, svc};
use log::{error, info};

#[panic_handler]
fn panic_handler(info: &PanicInfo) -> ! {
    ctru_rt::panic::user_break(info)
}

fn run() -> Result<()> {
    let srv = Srv::init()?;
    info!("Initialized `srv`: {:#0x?}", srv);

    let hid = Hid::init(&srv)?;

    // Slower than a frame, but well within the ~8 samples HID keeps, so short taps between two
    // reads still show up in both `pressed` and `released`.
    const POLL_INTERVAL: Duration = Duration::from_millis(30);

    info!("Press keys to log changes, press START to exit");
    let mut keypad = hid.keypad();
    loop {
        let state = keypad.read();

        if !state.pressed.is_empty() || !state.released.is_empty() {
            info!(
                "held: {:?}, pressed: {:?}, released: {:?}",
                state.held, state.pressed, state.released
            );
        }

        if state.pressed.start() {
            break;
        }

        svc::sleep_thread(POLL_INTERVAL);
    }

    info!("Exiting...");

    Ok(())
}

#[entry]
fn main() {
    let _ = ctru_rt::debug::init_log();

    match run() {
        Ok(_) => {}
        Err(e) => {
            error!("Failed to run: {:?}", e);
            svc::exit_process()
        }
    }
}
