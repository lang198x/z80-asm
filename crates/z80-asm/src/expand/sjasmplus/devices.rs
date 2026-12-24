//! The devices SjASMPlus 1.24.0 emulates, as `devices.cpp` builds them:
//! each a memory of pages, mapped into slots that cover the address space.

use std::borrow::Cow;
use std::rc::Rc;

/// A device `DEVICE` may name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    /// Its name, as SjASMPlus or its `DEFDEVICE` spells it.
    pub(crate) name: Cow<'static, str>,
    /// How many pages of memory it has.
    pub(crate) pages: u32,
    /// How many slots its address space is split into.
    pub(crate) slots: u32,
    /// How many bytes a page and a slot hold.
    pub(crate) slot_size: u32,
    /// The page each slot starts with, for a device `DEFDEVICE` made. One
    /// built in starts as its assembler knows.
    pub(crate) first: Option<Vec<usize>>,
}

impl Device {
    /// The device `DEFDEVICE` makes, or its error. `first` is the page asked
    /// for in each slot, or -1 for the one after the slot before's, up to the
    /// last page there is.
    pub(crate) fn defined(
        name: &str,
        slot_size: i64,
        pages: i64,
        first: &[i64],
    ) -> Result<Self, String> {
        if !(0x100..=0x1_0000).contains(&slot_size) || !(1..=30_000).contains(&pages) {
            return Err("[DEFDEVICE] valid slot_size: 256..64ki, page_count: 1..30000".to_owned());
        }
        let slots = (0xFFFF + slot_size) / slot_size;
        let mut asked = first.iter().copied();
        let mut last = -1;
        let mut mapped = Vec::new();
        for _ in 0..slots {
            last = match asked.next().unwrap_or(-1) {
                -1 => (last + 1).min(pages - 1),
                page if (0..pages).contains(&page) => page,
                page => return Err(format!("[DEFDEVICE] invalid initial page: {page}")),
            };
            mapped.push(last as usize);
        }
        Ok(Self {
            name: Cow::Owned(name.to_owned()),
            pages: pages as u32,
            slots: slots as u32,
            slot_size: slot_size as u32,
            first: Some(mapped),
        })
    }

    /// Whether it is a ZX Spectrum before the Next, whose memory SjASMPlus
    /// sets up.
    pub(crate) fn is_spectrum(&self) -> bool {
        self.first.is_none() && self.name.starts_with("ZXSPECTRUM") && !self.is_next()
    }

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
        self.first.is_none() && self.name == "ZXSPECTRUMNEXT"
    }
}

const fn device(name: &'static str, pages: u32, slots: u32, slot_size: u32) -> Device {
    Device {
        name: Cow::Borrowed(name),
        pages,
        slots,
        slot_size,
        first: None,
    }
}

/// The devices built in, as `SetDevice` tries them.
static DEVICES: [Device; 13] = [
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Named {
    /// `NONE`: no device.
    None,
    /// A device, and which it is.
    Device(Rc<Device>, Key),
    /// A name SjASMPlus does not know, or not yet.
    Unknown,
}

/// Which device one is, among those built in or those a program defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    BuiltIn(usize),
    Defined(usize),
}

/// The devices a program defines with `DEFDEVICE`, in order.
pub(crate) type Defined = Rc<Vec<Rc<Device>>>;

/// The device `key` stands for.
pub(crate) fn keyed(key: Key, defined: &Defined) -> Option<Rc<Device>> {
    match key {
        Key::BuiltIn(index) => DEVICES.get(index).cloned().map(Rc::new),
        Key::Defined(index) => defined.get(index).cloned(),
    }
}

/// The device `word` names. SjASMPlus compares one built in with `cmphstr`,
/// so its name is all lower case or all upper case: `ZxSpectrum48` is none,
/// but one of those `defined`, which are named in any case, may be.
pub(crate) fn named(word: &str, defined: &Defined) -> Named {
    let spelled = |name: &str| word == name || word == name.to_ascii_lowercase();
    if spelled("NONE") {
        return Named::None;
    }
    let built_in = DEVICES.iter().position(|device| spelled(&device.name));
    let key = built_in.map(Key::BuiltIn).or_else(|| {
        let same = |device: &Rc<Device>| device.name.eq_ignore_ascii_case(word);
        defined.iter().position(same).map(Key::Defined)
    });
    match key.and_then(|key| Some((keyed(key, defined)?, key))) {
        Some((device, key)) => Named::Device(device, key),
        None => Named::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(word: &str) -> Named {
        named(word, &Defined::default())
    }

    #[test]
    fn a_device_is_named_in_one_case_or_the_other() {
        assert_eq!(known("NONE"), Named::None);
        assert_eq!(known("none"), Named::None);
        let Named::Device(next, _) = known("zxspectrumnext") else {
            panic!("the Next");
        };
        assert_eq!((next.pages, next.slots, next.slot_size), (224, 8, 0x2000));
        assert!(next.is_next());
        assert_eq!(known("ZxSpectrum48"), Named::Unknown);
        assert_eq!(known("ZXSPECTRUM16"), Named::Unknown);
    }

    #[test]
    fn a_slot_is_its_number_or_its_exact_start_address() {
        let Named::Device(zx, _) = known("ZXSPECTRUM128") else {
            panic!("the 128");
        };
        assert_eq!(zx.slot(3), 3);
        assert_eq!(zx.slot(0xC000), 3);
        assert_eq!(zx.slot(0x4000), 1);
        assert_eq!(zx.slot(0xC001), 0xC001);
        assert_eq!(zx.slot(4), 4);
        assert_eq!(zx.slot(0x10000), 0x10000);
    }

    #[test]
    fn a_defined_device_fills_the_slots_not_given_a_page() {
        let first = |size, pages, asked: &[i64]| {
            Device::defined("a", size, pages, asked).map(|device| device.first.unwrap_or_default())
        };
        assert_eq!(first(0x4000, 4, &[]), Ok(vec![0, 1, 2, 3]));
        assert_eq!(first(0x4000, 2, &[-1, 1]), Ok(vec![0, 1, 1, 1]));
        assert_eq!(first(0x3000, 9, &[5]), Ok(vec![5, 6, 7, 8, 8, 8]));
        assert_eq!(first(0x1_0000, 1, &[]), Ok(vec![0]));
        assert_eq!(
            first(0x4000, 4, &[4]),
            Err("[DEFDEVICE] invalid initial page: 4".to_owned())
        );
        for (size, pages) in [(0xFF, 1), (0x1_0001, 1), (0x100, 0), (0x100, 30_001)] {
            assert!(first(size, pages, &[]).is_err(), "{size} {pages}");
        }
    }
}
