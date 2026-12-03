//! The devices SjASMPlus 1.24.0 emulates, as `devices.cpp` builds them:
//! each a memory of pages, mapped into slots that cover the address space.

/// A device `DEVICE` may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Device {
    /// Its name, as SjASMPlus spells it.
    pub(crate) name: &'static str,
    /// How many pages of memory it has.
    pub(crate) pages: u32,
    /// How many slots its address space is split into.
    pub(crate) slots: u32,
    /// How many bytes a page and a slot hold.
    pub(crate) slot_size: u32,
}

impl Device {
    /// The slot `value` names: a slot number, or a slot's exact start
    /// address, as `CDevice::SlotNumberFromPreciseAddress` reads it. Any
    /// other value is returned as it is, for the caller to refuse.
    #[cfg(any(feature = "ir", test))]
    pub(crate) fn slot(&self, value: i64) -> i64 {
        if value < i64::from(self.slots) {
            return value;
        }
        let size = i64::from(self.slot_size);
        let slot = value / size;
        if value % size == 0 && slot < i64::from(self.slots) {
            slot
        } else {
            value
        }
    }

    /// Whether it is the ZX Spectrum Next, which turns on the Next's
    /// instructions.
    pub(crate) fn is_next(&self) -> bool {
        self.name == "ZXSPECTRUMNEXT"
    }
}

const fn device(name: &'static str, pages: u32, slots: u32, slot_size: u32) -> Device {
    Device {
        name,
        pages,
        slots,
        slot_size,
    }
}

/// The devices built in, as `SetDevice` tries them.
const DEVICES: [Device; 13] = [
    device("ZXSPECTRUM48", 4, 4, 0x4000),
    device("ZXSPECTRUM128", 8, 4, 0x4000),
    device("ZXSPECTRUM256", 16, 4, 0x4000),
    device("ZXSPECTRUM512", 32, 4, 0x4000),
    device("ZXSPECTRUM1024", 64, 4, 0x4000),
    device("ZXSPECTRUM2048", 128, 4, 0x4000),
    device("ZXSPECTRUM4096", 256, 4, 0x4000),
    device("ZXSPECTRUM8192", 512, 4, 0x4000),
    device("ZXSPECTRUMNEXT", 224, 8, 0x2000),
    device("NOSLOT64K", 32, 1, 0x10000),
    device("AMSTRADCPC464", 4, 4, 0x4000),
    device("AMSTRADCPC6128", 8, 4, 0x4000),
    device("AMSTRADCPCPLUS", 32, 4, 0x4000),
];

/// What `DEVICE word` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    /// `NONE`: no device.
    None,
    /// A device built in.
    Device(&'static Device),
    /// A name SjASMPlus does not know. `DEFDEVICE`, which defines one, is
    /// not read yet.
    Unknown,
}

/// The device `word` names. SjASMPlus compares with `cmphstr`, so a name is
/// all lower case or all upper case: `ZxSpectrum48` is no built-in device.
pub(crate) fn named(word: &str) -> Named {
    let spelled = |name: &str| word == name || word == name.to_ascii_lowercase();
    if spelled("NONE") {
        return Named::None;
    }
    DEVICES
        .iter()
        .find(|device| spelled(device.name))
        .map_or(Named::Unknown, Named::Device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_named_in_one_case_or_the_other() {
        assert_eq!(named("NONE"), Named::None);
        assert_eq!(named("none"), Named::None);
        let Named::Device(next) = named("zxspectrumnext") else {
            panic!("the Next");
        };
        assert_eq!((next.pages, next.slots, next.slot_size), (224, 8, 0x2000));
        assert!(next.is_next());
        assert_eq!(named("ZxSpectrum48"), Named::Unknown);
        assert_eq!(named("ZXSPECTRUM16"), Named::Unknown);
    }

    #[test]
    fn a_slot_is_its_number_or_its_exact_start_address() {
        let Named::Device(zx) = named("ZXSPECTRUM128") else {
            panic!("the 128");
        };
        assert_eq!(zx.slot(3), 3);
        assert_eq!(zx.slot(0xC000), 3);
        assert_eq!(zx.slot(0x4000), 1);
        assert_eq!(zx.slot(0xC001), 0xC001);
        assert_eq!(zx.slot(4), 4);
        assert_eq!(zx.slot(0x10000), 0x10000);
    }
}
