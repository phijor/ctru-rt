// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

use ctru_rt::{
    entry,
    graphics::Graphics,
    ports::srv::Srv,
    result::Result,
    services::{
        gsp::gpu::{Gpu, Screen},
        hid::{Hid, KeyPad},
    },
    svc,
};
use log::{error, info};

#[panic_handler]
fn panic_handler(info: &PanicInfo) -> ! {
    ctru_rt::panic::user_break(info)
}

fn run() -> Result<()> {
    let srv = Srv::init()?;
    info!("Initialized `srv`: {:#0x?}", srv);

    let mut gpu = Gpu::init(&srv)?;
    info!("Initialized `gsp::Gpu`: {:#0x?}", gpu);

    let mut gfx = Graphics::init_default(&mut gpu)?;
    info!("Initialized graphics: {:#0x?}", gfx);

    let hid = Hid::init(&srv)?;

    // Framebuffers are stored as `height` lines of `width` pixels each, rotated: `x` picks
    // the line, `y` the pixel within it.
    let top = *gfx.dimensions(Screen::Top);
    let (top_right_x, top_right_y) = ((top.height - 1) as usize, (top.width - 1) as usize);

    let mut color: u8 = 0;
    let mut rng = 0x1234_5678u32;
    info!("Press START to exit");
    let mut keys = KeyPad::default();
    while !keys.read(&hid).down.start() {
        // Draw into the off-screen buffer, publish it, then wait for the scanout to pick it
        // up.  `swap_buffers` flushes the data cache, so the GPU sees what we just wrote.
        gfx.fill_screen_rgb(Screen::Top, [color, color + 0x50, color + 0xa0]);
        // Mark the bottom-left (black) and top-right (white) corners of the top screen.
        gfx.set_pixel_rgb(Screen::Top, 0, 0, [0x00, 0x00, 0x00]);
        gfx.set_pixel_rgb(Screen::Top, top_right_x, top_right_y, [0xff, 0xff, 0xff]);
        gfx.with_pixels_rgb_mut(Screen::Bottom, |pixels| {
            for pixel in pixels {
                rng = rng.wrapping_mul(0x41C64E6D).wrapping_add(0x00006073);
                *pixel = if rng & (1 << 16) == 0 {
                    [0, 0, 0]
                } else {
                    [0xff, 0xff, 0xff]
                };
            }
        });
        gfx.swap_buffers()?;
        gfx.wait_vblank0()?;

        color = color.wrapping_add(0x01);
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
