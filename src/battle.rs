//! To include this module, add `mod battle;` in `main.rs`.
//! `#![no_std]` and `#![no_main]` apply to the whole crate. The UEFI entry
//! point and panic handler already live in `main.rs`; don't duplicate them.
//! Use `core` for standard types and functions as needed.
use crate::keyboard::{KEY_A, KEY_D, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_S, KEY_UP, KEY_W, Ps2Kbd};
// use core;

pub struct Player {
    pub x: usize,
    pub y: usize,
    pub speed: usize,
    pub hitbox_left: usize,
    pub hitbox_right: usize,
    pub hitbox_bottom: usize,
    pub hitbox_top: usize,
}

struct Rect {
    left: usize,
    right: usize,
    bottom: usize,
    top: usize,
}

impl Rect {
    fn overlaps(&self, other: &Self) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }
    fn contains(&self, other: &Self) -> bool {
        self.left <= other.left
            && self.right >= other.right
            && self.top <= other.top
            && self.bottom >= other.bottom
    }
}

const ARENA: Rect = Rect {
    left: 248,
    right: 392,
    bottom: 282,
    top: 138,
};

impl Player {
    pub const fn new(x: usize, y: usize) -> Self {
        Self {
            x,
            y,
            speed: 3,
            hitbox_left: 7,
            hitbox_right: 7,
            hitbox_bottom: 7,
            hitbox_top: 7,
        }
    }

    fn hitbox_at(&self, x: usize, y: usize) -> Rect {
        Rect {
            left: x - self.hitbox_left,
            right: x + self.hitbox_right,
            bottom: y - self.hitbox_bottom,
            top: y + self.hitbox_top,
        }
    }

    pub fn player_update(&mut self, keyboard: &Ps2Kbd) {
        if keyboard.is_pressed(KEY_D) || keyboard.is_pressed(KEY_RIGHT) {
            let next_x = self.x + self.speed;
            let candidate = self.hitbox_at(next_x, self.y);

            if ARENA.contains(&candidate) {
                self.x = next_x;
            }
        }
        if keyboard.is_pressed(KEY_A) || keyboard.is_pressed(KEY_LEFT) {
            let next_x = self.x - self.speed;
            let candidate = self.hitbox_at(next_x, self.y);

            if ARENA.contains(&candidate) {
                self.x = next_x;
            }
        }
        if keyboard.is_pressed(KEY_S) || keyboard.is_pressed(KEY_DOWN) {
            let next_y = self.y + self.speed;
            let candidate = self.hitbox_at(self.x, next_y);

            if ARENA.contains(&candidate) {
                self.y = next_y;
            }
        }
        if keyboard.is_pressed(KEY_W) || keyboard.is_pressed(KEY_UP) {
            let next_y = self.y - self.speed;
            let candidate = self.hitbox_at(self.x, next_y);

            if ARENA.contains(&candidate) {
                self.y = next_y;
            }
        }
    }
}
