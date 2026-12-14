#![no_std]
#![no_main]

mod battle;
mod keyboard;
mod ps2_claim;

use battle::{Player, TARGET};
use core::panic::PanicInfo;
use core::time::Duration;
use keyboard::{KEY_A, KEY_D, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_S, KEY_UP, KEY_W, Ps2Kbd};
use uefi::boot;
use uefi::prelude::*;
use uefi::proto::console::gop::GraphicsOutput;
use uefi::proto::console::gop::ModeInfo;

static mut FRENDER: [u32; 640 * 480] = [0; 640 * 480]; // TODO rewrite to use heap allo later if implemented or use spin::Mutex

fn render(fbf_pt: *mut u32) {
    unsafe {
        core::ptr::copy_nonoverlapping(core::ptr::addr_of!(FRENDER[0]), fbf_pt, 640 * 480);
    }
}

fn reset_canvas(frame_pt: *mut u32, bgr: (u8, u8, u8)) {
    let color = u32::from_ne_bytes([bgr.0, bgr.1, bgr.2, 0]);
    unsafe {
        let screen_slice = core::slice::from_raw_parts_mut(frame_pt, 640 * 480);
        screen_slice.fill(color);
    }
}

unsafe fn draw_pixel(
    frame_pt: *mut u32,
    mode_info: &ModeInfo,
    x: usize,
    y: usize,
    bgr: (u8, u8, u8),
) {
    let stride = mode_info.stride();
    let width = mode_info.resolution().0;
    let heigth = mode_info.resolution().1;

    if x >= width || y >= heigth {
        return;
    }

    let offset = (y * stride + x) as usize;
    let color = u32::from_ne_bytes([bgr.0, bgr.1, bgr.2, 0]);
    unsafe {
        frame_pt.add(offset).write_volatile(color);
    }
}

fn draw_line(
    mut x0: isize,
    mut y0: isize,
    x1: isize,
    y1: isize,
    bgr: (u8, u8, u8),
    frame_pt: *mut u32,
    mode_info: &ModeInfo,
) {
    let dx = (x0 - x1).abs();
    let dy = (y0 - y1).abs();

    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };

    let mut err = dx - dy;

    loop {
        unsafe {
            draw_pixel(frame_pt, mode_info, x0 as usize, y0 as usize, bgr);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x0 += sx;
        }
        if e2 < dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn draw_rectangle(
    x1: isize,
    y1: isize,
    x2: isize,
    y2: isize,
    frame_pt: *mut u32,
    mode_info: &ModeInfo,
    bgr: (u8, u8, u8),
) {
    if x1 == x2 && y1 == y2 {
        unsafe {
            draw_pixel(frame_pt, mode_info, x1 as usize, y1 as usize, bgr);
        }
    } else {
        let xsize = (x1 - x2).abs();
        let ysize = (y1 - y2).abs();
        let startx = if x1 < x2 { x1 } else { x2 };
        let starty = if y1 < y2 { y1 } else { y2 };
        for x in startx..(startx + xsize) {
            for y in starty..(starty + ysize) {
                unsafe {
                    draw_pixel(frame_pt, mode_info, x as usize, y as usize, bgr);
                }
            }
        }
    }
}

fn draw_soul(
    frame_pt: *mut u32,
    mode_info: &ModeInfo,
    centerx: isize,
    centery: isize,
    bgr: (u8, u8, u8),
) {
    let heart_offsets = [
        (-1, -2),
        (1, -2),
        (-2, -1),
        (-1, -1),
        (0, -1),
        (1, -1),
        (2, -1),
        (-2, 0),
        (-1, 0),
        (0, 0),
        (1, 0),
        (2, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
        (0, 2),
    ];

    let scale = 3isize;

    for &(ox, oy) in &heart_offsets {
        let basex = centerx as isize + (ox * scale);
        let basey = centery as isize + (oy * scale);

        for sx in 0..scale {
            for sy in 0..scale {
                let px = basex + sx;
                let py = basey + sy;

                if px >= 0 && py >= 0 {
                    unsafe {
                        draw_pixel(frame_pt, mode_info, px as usize, py as usize, bgr);
                    }
                }
            }
        }
    }
}

#[entry]

fn main() -> Status {
    uefi::helpers::init().unwrap();

    let handle = boot::get_handle_for_protocol::<GraphicsOutput>().unwrap();
    let mut gop = boot::open_protocol_exclusive::<GraphicsOutput>(handle).unwrap();

    // let handle = boot::get_handle_for_protocol::<Input>().unwrap();
    // let mut txt_in = boot::open_protocol_exclusive::<Input>(handle).unwrap();

    let mut target_mode = None;
    for mode in gop.modes() {
        if mode.info().resolution() == (640, 480) {
            target_mode = Some(mode);
            break;
        }
    }
    gop.set_mode(&target_mode.unwrap());

    let mode_info = gop.current_mode_info();
    let mut frame_buffer = gop.frame_buffer();
    let fbf_pt = frame_buffer.as_mut_ptr() as *mut u32;
    let frender_pt = unsafe { core::ptr::addr_of_mut!(FRENDER[0]) };

    // Keep this claim alive for the whole loop. Otherwise OVMF's timer can
    // consume bytes from port 0x60 before our poll sees them.
    let _ps2_claim = match ps2_claim::Ps2Claim::acquire() {
        Ok(claim) => claim,
        Err(error) => {
            uefi::println!("Could not claim firmware PS/2 handle: {:?}", error);
            return error.status();
        }
    };

    // The firmware keyboard driver is now detached, and we install no IRQ1 handler.
    let mut keyboard = match unsafe { Ps2Kbd::init() } {
        Ok(keyboard) => keyboard,
        Err(error) => {
            uefi::println!("PS/2 keyboard initialization failed: {:?}", error);
            return Status::DEVICE_ERROR;
        }
    };

    let mut player = Player::new(320, 240);

    let mut hp = player.hitpoints;

    let target = TARGET;
    let mut was_touching = false;

    loop {
        // Poll once per frame. Prefixes and held keys survive between frames.
        keyboard.poll();

        player.player_update(&keyboard);

        let touching = player.overlaps(&TARGET);
        let soul_color = if touching {
            (0, 0, 255) // in BGR format
        } else {
            (255, 255, 255) // White
        };

        hp = if touching && !was_touching {
            hp.saturating_sub(1)
        } else {
            hp
        };

        was_touching = touching;

        reset_canvas(frender_pt, (0, 0, 0));

        // draw primitive pipis
        draw_rectangle(
            target.left,
            target.top,
            target.right,
            target.bottom,
            frender_pt,
            &mode_info,
            (255, 183, 0),
        );

        draw_rectangle(
            248,
            296,
            (248 + 6 * hp) as isize,
            308,
            frender_pt,
            &mode_info,
            (0, 255, 255),
        );

        draw_line(248, 296, 392, 296, (0, 255, 255), frender_pt, &mode_info);
        draw_line(248, 308, 392, 308, (0, 255, 255), frender_pt, &mode_info);
        draw_line(248, 296, 248, 308, (0, 255, 255), frender_pt, &mode_info);
        draw_line(392, 296, 392, 308, (0, 255, 255), frender_pt, &mode_info);

        draw_soul(frender_pt, &mode_info, player.x, player.y, soul_color);

        // draw arena
        draw_line(
            player.x - player.hitbox_left,
            player.y - player.hitbox_top,
            player.x + player.hitbox_right,
            player.y - player.hitbox_top,
            (0, 0, 255),
            frender_pt,
            &mode_info,
        );
        draw_line(
            player.x - player.hitbox_left,
            player.y + player.hitbox_bottom,
            player.x + player.hitbox_right,
            player.y + player.hitbox_bottom,
            (0, 0, 255),
            frender_pt,
            &mode_info,
        );
        draw_line(
            player.x - player.hitbox_left,
            player.y - player.hitbox_top,
            player.x - player.hitbox_left,
            player.y + player.hitbox_bottom,
            (0, 0, 255),
            frender_pt,
            &mode_info,
        );
        draw_line(
            player.x + player.hitbox_right,
            player.y - player.hitbox_top,
            player.x + player.hitbox_right,
            player.y + player.hitbox_bottom,
            (0, 0, 255),
            frender_pt,
            &mode_info,
        );

        // draw the arena bounds
        draw_line(248, 138, 392, 138, (255, 255, 255), frender_pt, &mode_info);
        draw_line(248, 138, 248, 282, (255, 255, 255), frender_pt, &mode_info);
        draw_line(392, 282, 248, 282, (255, 255, 255), frender_pt, &mode_info);
        draw_line(392, 282, 392, 138, (255, 255, 255), frender_pt, &mode_info);

        // draw_soul(frender_pt, &mode_info, player.x, player.y, (0, 0, 255));

        render(fbf_pt);

        //     while let Ok(Some(key)) = txt_in.read_key() {
        //         match key {
        //             Key::Printable(c) => {
        //                 if c == char16!('w') || c == char16!('W') {
        //                     y = y.saturating_sub(1);
        //                 }
        //                 if c == char16!('a') || c == char16!('A') {
        //                     x = x.saturating_sub(1);
        //                 }
        //                 if c == char16!('s') || c == char16!('S') {
        //                     y += 1;
        //                 }
        //                 if c == char16!('d') || c == char16!('D') {
        //                     x += 1;
        //                 }
        //             }
        //             Key::Special(_) => {}
        //         }
        //     }
        if hp == 0 {
            return Status::SUCCESS;
        };

        uefi::boot::stall(Duration::from_micros(16_666));
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    uefi::println!("hello panic!");
    loop {}
}
