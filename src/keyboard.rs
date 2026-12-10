//! Polled i8042 keyboard driver. Ported from the standalone `ps2kbd.c`.

use core::arch::asm;
use core::hint::spin_loop;

const DATA: u16 = 0x60;
const CONTROL: u16 = 0x64; // Reads return status; writes send controller commands.
const OUTPUT_FULL: u8 = 1 << 0;
const INPUT_FULL: u8 = 1 << 1;
const AUX: u8 = 1 << 5;
const BAD_DATA: u8 = (1 << 6) | (1 << 7); // Receive timeout or parity error.

const ACK: u8 = 0xFA;
const RESEND: u8 = 0xFE;
const BAT_OK: u8 = 0xAA;
const BAT_FAILED: u8 = 0xFC;
const DIAGNOSTIC_FAILED: u8 = 0xFD;
const TIMEOUT: usize = 100_000; // Number of status reads, not elapsed time.
const BAT_TIMEOUT: usize = 500_000;
const EXTENDED: u16 = 0x100;
const PAUSE_TAIL: [u8; 7] = [0x14, 0x77, 0xE1, 0xF0, 0x14, 0xF0, 0x77];

pub const KEY_W: u16 = 0x1D;
pub const KEY_A: u16 = 0x1C;
pub const KEY_S: u16 = 0x1B;
pub const KEY_D: u16 = 0x23;
pub const KEY_UP: u16 = EXTENDED | 0x75;
pub const KEY_LEFT: u16 = EXTENDED | 0x6B;
pub const KEY_DOWN: u16 = EXTENDED | 0x72;
pub const KEY_RIGHT: u16 = EXTENDED | 0x74;

#[derive(Debug)]
pub enum InitError {
    ControllerTimeout,
    CommandTimeout(u8),
    CommandRetriesExhausted(u8),
    SelfTestTimeout,
    SelfTestFailed,
}

pub struct Ps2Kbd {
    // The upper half is for E0-prefixed keys, so Enter and keypad Enter differ.
    pressed: [bool; 512],
    extended: bool,
    release: bool,
    pause_next: Option<usize>,
}

impl Ps2Kbd {
    const fn new() -> Self {
        Self {
            pressed: [false; 512],
            extended: false,
            release: false,
            pause_next: None,
        }
    }

    /// Configure polling and raw Set 2. Call once from the UEFI entry point.
    ///
    /// # Safety
    /// Requires privileged x86 port I/O and exclusive use of the keyboard
    /// controller while initializing and polling; no competing IRQ handler.
    pub unsafe fn init() -> Result<Self, InitError> {
        write_when_ready(CONTROL, 0xAD)?; // Disable the first port before reconfiguring.
        drain();
        write_when_ready(CONTROL, 0x20)?; // Read the controller configuration byte.
        let config = wait_byte(TIMEOUT).ok_or(InitError::ControllerTimeout)?;
        // Disable IRQ1 and translation, but otherwise preserve firmware settings.
        // Keep the first port disabled until the explicit enable command.
        let config = config & !((1 << 0) | (1 << 6));
        write_when_ready(CONTROL, 0x60)?;
        write_when_ready(DATA, config)?;
        write_when_ready(CONTROL, 0xAE)?;

        // Reset selects Set 2. Its ACK is separate from the self-test result;
        // don't proceed on reset failure, since scanning alone doesn't select Set 2.
        send_command(0xFF)?;
        wait_bat()?;
        drain();
        send_command(0xF4)?; // Enable scanning and consume its ACK.
        Ok(Self::new())
    }

    pub fn poll(&mut self) {
        // Bound each frame's work even if bytes are arriving continuously.
        for _ in 0..64 {
            let Some((status, byte)) = read_pending() else {
                break;
            };
            if status & AUX != 0 {
                continue; // Mouse bytes must be consumed but aren't keyboard input.
            }
            if status & BAD_DATA != 0 {
                self.release_all();
                continue;
            }
            self.feed(byte);
        }
    }

    pub fn is_pressed(&self, key: u16) -> bool {
        self.pressed.get(usize::from(key)).copied().unwrap_or(false)
    }

    fn release_all(&mut self) {
        // A dropped byte could have been a release. Forget held keys and
        // partial input rather than letting a key get stuck down.
        *self = Self::new();
    }

    fn feed(&mut self, byte: u8) {
        match byte {
            0x00 | 0xFF => return self.release_all(),
            ACK | RESEND | BAT_OK | 0xEE | BAT_FAILED | DIAGNOSTIC_FAILED => return,
            _ => {}
        }

        // Pause has no ordinary release. Consume its raw Set 2 sequence
        // without reporting the embedded bytes as other keys.
        if let Some(next) = self.pause_next.take() {
            if byte == PAUSE_TAIL[next] {
                if next + 1 < PAUSE_TAIL.len() {
                    self.pause_next = Some(next + 1);
                }
                return;
            }
            // A mismatch exits Pause and lets this byte start a new sequence.
        }

        match byte {
            0xE0 => self.extended = true,
            0xF0 => self.release = true,
            0xE1 => {
                self.extended = false;
                self.release = false;
                self.pause_next = Some(0);
            }
            _ => {
                // F7 (83) is a real high-bit Set 2 code; unlike the C
                // reference, don't discard it. Repeats simply keep a key down.
                if byte < 0x80 || byte == 0x83 {
                    let prefix = if self.extended { EXTENDED } else { 0 };
                    self.pressed[usize::from(prefix | u16::from(byte))] = !self.release;
                }
                self.extended = false;
                self.release = false;
            }
        }
    }
}

fn inb(port: u16) -> u8 {
    let value: u8;
    // The hardware path is entered only through the UEFI driver's init contract.
    unsafe {
        asm!("in al, dx", in("dx") port, out("al") value,
            options(nomem, nostack, preserves_flags));
    }
    value
}

fn outb(port: u16, value: u8) {
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") value,
            options(nomem, nostack, preserves_flags));
    }
}

fn write_when_ready(port: u16, byte: u8) -> Result<(), InitError> {
    for _ in 0..TIMEOUT {
        if inb(CONTROL) & INPUT_FULL == 0 {
            outb(port, byte);
            return Ok(());
        }
        spin_loop();
    }
    Err(InitError::ControllerTimeout)
}

fn read_pending() -> Option<(u8, u8)> {
    let status = inb(CONTROL);
    // Sample status before consuming data so the flags describe this byte.
    (status & OUTPUT_FULL != 0).then(|| (status, inb(DATA)))
}

fn drain() {
    for _ in 0..256 {
        if read_pending().is_none() {
            break;
        }
    }
}

fn wait_byte(budget: usize) -> Option<u8> {
    for _ in 0..budget {
        if let Some((status, byte)) = read_pending() {
            if status & (AUX | BAD_DATA) == 0 {
                return Some(byte);
            }
        }
        spin_loop();
    }
    None
}

fn send_command(command: u8) -> Result<(), InitError> {
    for _ in 0..3 {
        write_when_ready(DATA, command)?;
        // A held key can produce a stray scan code before the command reply.
        for _ in 0..16 {
            match wait_byte(TIMEOUT).ok_or(InitError::CommandTimeout(command))? {
                ACK => return Ok(()),
                RESEND => break,
                _ => {}
            }
        }
    }
    Err(InitError::CommandRetriesExhausted(command))
}

fn wait_bat() -> Result<(), InitError> {
    // Use one budget for the entire reset self-test, even with stray input.
    for _ in 0..BAT_TIMEOUT {
        match wait_byte(1) {
            Some(BAT_OK) => return Ok(()),
            Some(BAT_FAILED | DIAGNOSTIC_FAILED) => return Err(InitError::SelfTestFailed),
            _ => {}
        }
    }
    Err(InitError::SelfTestTimeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(kbd: &mut Ps2Kbd, bytes: &[u8]) {
        for &byte in bytes {
            kbd.feed(byte);
        }
    }

    #[test]
    fn normal_and_extended_keys_are_independent() {
        let mut kbd = Ps2Kbd::new();
        feed(&mut kbd, &[0x5A, 0xE0, 0x5A, 0xE0, 0x75]);
        assert!(kbd.is_pressed(0x5A) && kbd.is_pressed(0x15A));
        assert!(kbd.is_pressed(KEY_UP) && !kbd.is_pressed(0x75));
        feed(&mut kbd, &[0xF0, 0x5A, 0xE0, 0xF0, 0x75]);
        assert!(!kbd.is_pressed(0x5A) && kbd.is_pressed(0x15A));
        assert!(!kbd.is_pressed(KEY_UP));
        feed(&mut kbd, &[0xE0, 0xF0, 0x5A]);
        assert!(!kbd.is_pressed(0x15A));
    }

    #[test]
    fn repeats_and_command_replies_do_not_toggle_keys() {
        let mut kbd = Ps2Kbd::new();
        feed(&mut kbd, &[KEY_W as u8, KEY_W as u8, 0xF0, ACK]);
        assert!(kbd.is_pressed(KEY_W));
        kbd.feed(KEY_W as u8);
        assert!(!kbd.is_pressed(KEY_W));
        kbd.feed(0x83);
        assert!(kbd.is_pressed(0x83));
        feed(&mut kbd, &[0xF0, 0x83]);
        assert!(!kbd.is_pressed(0x83));
    }

    #[test]
    fn pause_does_not_change_held_state() {
        let mut kbd = Ps2Kbd::new();
        feed(&mut kbd, &[KEY_W as u8, 0xE1]);
        feed(&mut kbd, &PAUSE_TAIL);
        kbd.feed(KEY_D as u8);
        assert!(kbd.is_pressed(KEY_W) && kbd.is_pressed(KEY_D));
        assert!(!kbd.is_pressed(0x14) && !kbd.is_pressed(0x77));
    }

    #[test]
    fn input_errors_clear_keys_and_prefixes() {
        for error in [0x00, 0xFF] {
            let mut kbd = Ps2Kbd::new();
            feed(&mut kbd, &[KEY_W as u8, 0xE0, 0xF0, error, KEY_D as u8]);
            assert!(!kbd.is_pressed(KEY_W) && kbd.is_pressed(KEY_D));
            assert!(!kbd.is_pressed(u16::MAX));
        }
    }
}
