use crate::keyboard::{KEY_A, KEY_D, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_S, KEY_UP, KEY_W, Ps2Kbd};
// use core;

pub struct Player {
    pub x: isize,
    pub y: isize,
    pub speed: isize,
    pub hitbox_left: isize,
    pub hitbox_right: isize,
    pub hitbox_bottom: isize,
    pub hitbox_top: isize,
    pub hitpoints: usize,
}

pub struct Rect {
    pub left: isize,
    pub right: isize,
    pub bottom: isize,
    pub top: isize,
}

pub struct Target {
    pub rect: Rect,
    vx: isize,
    vy: isize,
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

pub const TARGET: Rect = Rect {
    left: 345,
    right: 365,
    top: 230,
    bottom: 250,
};

impl Player {
    pub const fn new(x: isize, y: isize) -> Self {
        Self {
            x,
            y,
            speed: 3,
            hitbox_left: 5,
            hitbox_right: 5,
            hitbox_bottom: 5,
            hitbox_top: 5,
            hitpoints: 24,
        }
    }

    fn hitbox_at(&self, x: isize, y: isize) -> Rect {
        Rect {
            left: x - self.hitbox_left,
            right: x + self.hitbox_right,
            bottom: y + self.hitbox_bottom,
            top: y - self.hitbox_top,
        }
    }

    pub fn overlaps(&self, target: &Rect) -> bool {
        self.hitbox_at(self.x, self.y).overlaps(target)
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

impl Target {
    pub fn new(rect: Rect, vx: isize, vy: isize) -> Self {
        Self { rect, vx, vy }
    }
    pub fn position_update(&mut self) {
        self.rect.left += self.vx;
        self.rect.right += self.vx;
        self.rect.top += self.vy;
        self.rect.bottom += self.vy;
    }
}
