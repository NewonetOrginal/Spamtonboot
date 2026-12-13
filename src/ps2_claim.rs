// QEMU already has its own ps/2 driver that was conflicting and making the program miss the release codes
// this program aims to take full ownership over port 0x60 by disabling the built-in driver

use uefi::boot::{self, OpenProtocolAttributes, OpenProtocolParams, ScopedProtocol, SearchType};
use uefi::proto::device_path::{DevicePath, DevicePathNodeEnum};
use uefi::proto::unsafe_protocol;
use uefi::{Handle, Result, Status};

// We only hold EFI_SIO_PROTOCOL open; we never call its Super I/O methods.
#[unsafe_protocol("215fdd18-bd50-4feb-890b-58ca0b4739e9")]
#[repr(C)]
struct SuperIo([u8; 0]);

pub struct Ps2Claim {
    handle: Handle,
    lease: Option<ScopedProtocol<SuperIo>>,
}

impl Ps2Claim {
    pub fn acquire() -> Result<Self> {
        let handles = boot::locate_handle_buffer(SearchType::from_proto::<SuperIo>())?;
        let mut candidates = handles
            .iter()
            .copied()
            .filter(|&handle| is_ps2_keyboard(handle));
        let handle = candidates.next().ok_or(Status::NOT_FOUND)?;
        if candidates.next().is_some() {
            return Err(Status::UNSUPPORTED.into());
        }

        // An exclusive open disconnects firmware drivers that opened this
        // protocol ByDriver. Keeping it open prevents them from rebinding.
        let lease = boot::open_protocol_exclusive::<SuperIo>(handle)?;
        Ok(Self {
            handle,
            lease: Some(lease),
        })
    }
}

impl Drop for Ps2Claim {
    fn drop(&mut self) {
        // If we return to UEFI (for example after failed keyboard init),
        // release the exclusive open before asking firmware to reconnect.
        drop(self.lease.take());
        if let Err(error) = boot::connect_controller(self.handle, &[], None, false) {
            uefi::println!("Could not reconnect firmware PS/2 driver: {:?}", error);
        }
    }
}

fn is_ps2_keyboard(handle: Handle) -> bool {
    // OVMF's PS/2 driver binds to the PNP0303 child with UID 0.
    const PNP0303: u32 = 0x0303_41D0;
    // Safety: inspect the path immediately without calling other firmware
    // routines that could remove the controller while the path is borrowed.
    let path = unsafe {
        boot::open_protocol::<DevicePath>(
            OpenProtocolParams {
                handle,
                agent: boot::image_handle(),
                controller: None,
            },
            OpenProtocolAttributes::GetProtocol,
        )
    };
    let Ok(path) = path else { return false };
    match path.node_iter().last().map(|node| node.as_enum()) {
        Some(Ok(DevicePathNodeEnum::AcpiAcpi(node))) => node.hid() == PNP0303 && node.uid() == 0,
        Some(Ok(DevicePathNodeEnum::AcpiExpanded(node))) => {
            node.hid() == PNP0303 && node.uid() == 0
        }
        _ => false,
    }
}
