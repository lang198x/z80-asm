//! The `SAVENEX` commands that fill in a program, against what SjASMPlus
//! 1.24.0 accepted and refused. The file itself is Asm198x's to write.

use super::snapshot::{lowers, lowers_with};
use super::*;
use crate::lower::{FileCommand, IncludedFile, NexPalette, NexPixels, NexScreen, NexStep, Warning};

const NEXT: &str = " device zxspectrumnext\n savenex";

fn step(words: &str) -> Result<NexStep, String> {
    let mut files = |name: &str| (name != "nope").then(|| name.as_bytes().to_vec());
    let line = lowers_with(&format!("{NEXT} {words}\n"), &mut files)?;
    match line.file {
        Some(FileCommand::Nex(step)) => Ok(step),
        _ => Err(format!("{words}: no step")),
    }
}

fn nums<const N: usize>(values: [i64; N]) -> [Ir; N] {
    values.map(Ir::Num)
}

fn file(name: &str) -> IncludedFile {
    IncludedFile {
        name: name.to_owned(),
        data: name.as_bytes().to_vec(),
    }
}

#[test]
fn settings_and_banks_carry_their_values() {
    for (words, expected) in [
        ("cfg 4", NexStep::Config(nums([4]).into())),
        ("CFG 4,1, 0,1", NexStep::Config(nums([4, 1, 0, 1]).into())),
        ("cfg3 1", NexStep::Config3(nums([1]).into())),
        ("cfg3 1,0", NexStep::Config3(nums([1, 0]).into())),
        (
            "cfg3 1,0,$8000,9",
            NexStep::Config3(nums([1, 0, 0x8000, 9]).into()),
        ),
        ("bar 1,2", NexStep::Bar(nums([1, 2]).into())),
        ("bar 1,2,3,4,5", NexStep::Bar(nums([1, 2, 3, 4, 5]).into())),
        ("bank 5", NexStep::Banks(nums([5]).into())),
        ("bank 5, 2 ,0", NexStep::Banks(nums([5, 2, 0]).into())),
        ("copper 4,16", NexStep::Copper(nums([4, 16]))),
        ("palette none", NexStep::Palette(NexPalette::None)),
        ("palette DEFAULT", NexStep::Palette(NexPalette::Default)),
        (
            "palette mem 4,0",
            NexStep::Palette(NexPalette::Memory(nums([4, 0]))),
        ),
        (
            "palette bmp \"a.bmp\"",
            NexStep::Palette(NexPalette::Bmp(file("a.bmp"))),
        ),
        ("close \"a\"", NexStep::Close(vec![file("a")])),
        (
            "close \"a\" , <b c>",
            NexStep::Close(vec![file("a"), file("b c")]),
        ),
    ] {
        assert_eq!(step(words), Ok(expected), "{words}");
    }
}

#[test]
fn each_screen_has_its_own_values() {
    let memory = |pixels, data, palette| NexScreen::Memory {
        pixels,
        data,
        palette,
    };
    let at = |page, offset| Some(nums([page, offset]));
    let tile = |store| NexScreen::Tilemap {
        registers: nums([1, 2, 3, 4]),
        store,
    };
    let bmp = |save_palette, palette_offset| NexScreen::Bmp {
        picture: file("a.bmp"),
        save_palette,
        palette_offset,
    };
    for (words, expected) in [
        ("l2", memory(NexPixels::Layer2, None, None)),
        ("l2 0,1", memory(NexPixels::Layer2, at(0, 1), None)),
        ("lr 0,1,4,5", memory(NexPixels::LoRes, at(0, 1), at(4, 5))),
        ("l2_320", memory(NexPixels::Layer2x320, None, None)),
        ("L2_640 6,0", memory(NexPixels::Layer2x640, at(6, 0), None)),
        ("scr", NexScreen::Ula),
        ("shc", NexScreen::HiColour),
        ("shr", NexScreen::HiRes(None)),
        ("shr 5", NexScreen::HiRes(Some(Ir::Num(5)))),
        ("tile 1,2,3,4", tile(None)),
        ("tile 1,2,3,4,0", tile(Some(Ir::Num(0)))),
        ("bmp \"a.bmp\"", bmp(None, None)),
        ("bmp \"a.bmp\",0", bmp(Some(Ir::Num(0)), None)),
        ("bmp \"a.bmp\",1,7", bmp(Some(Ir::Num(1)), Some(Ir::Num(7)))),
    ] {
        let expected = NexStep::Screen(expected);
        assert_eq!(step(&format!("screen {words}")), Ok(expected), "{words}");
    }
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
    for (words, message) in [
        ("cfg", "expected syntax is CFG <border"),
        ("cfg 1,", "expected syntax is CFG <border"),
        ("cfg 1,2,3,4,5", "expected syntax is CFG <border"),
        ("cfg3", "expected syntax is CFG3 <DoCRC"),
        ("cfg3 1,1,$8000", "expected syntax is CFG3 <DoCRC"),
        ("bar 1", "expected syntax is BAR <loadBar"),
        ("bank", "expected bank number 0..111"),
        ("bank 0,", "expected bank number 0..111"),
        ("copper 0", "expected syntax is COPPER <Page8kNum"),
        ("palette", "unknown palette command"),
        ("palette mem 4", "expected syntax is MEM <palPage8kNum"),
        ("palette bmp", "expected syntax is BMP <filename>"),
        ("palette bmp \"a\",1", "expected syntax is BMP <filename>"),
        ("palette bmp \"nope\"", "Error opening file: nope"),
        ("screen", "unknown screen type"),
        ("screen Scr", "unknown screen type"),
        ("screen scr 5", "Unexpected: 5"),
        ("screen l2 0", "expected syntax is ... [<Page8kNum"),
        ("screen l2 0,0,4", "expected syntax is ... [<Page8kNum"),
        ("screen tile 1,2,3", "expected syntax is TILE <NextReg $6B>"),
        ("screen bmp", "Error opening file: "),
        ("screen bmp \"a\",", "expected syntax is BMP <filename>[,"),
        ("close \"nope\"", "Error opening append file: nope"),
        ("close \"a\" \"b\"", "Unexpected: \"b\""),
        ("close,", "unknown command"),
        ("Cfg 3", "unknown command"),
    ] {
        let refused = step(words).expect_err(words);
        assert!(refused.contains(message), "{words}: {refused}");
    }
    // The device comes first, whatever the command.
    for program in [
        " device zxspectrum48\n savenex cfg 1\n",
        " device zxspectrum48\n savenex auto\n",
        " savenex 1\n",
    ] {
        let elsewhere = lowers(program).err();
        let message = "[SAVENEX] is allowed only in ZXSPECTRUMNEXT device mode";
        assert_eq!(elsewhere.as_deref(), Some(message), "{program}");
    }
}

#[test]
fn a_backslash_in_a_file_name_is_warned_of() {
    let mut asked = Vec::new();
    let line = lowers_with(&format!("{NEXT} close \"d\\a\"\n"), &mut |name: &str| {
        asked.push(name.to_owned());
        Some(Vec::new())
    })
    .expect("a file to add");
    let ids: Vec<_> = line.warned.iter().map(Warning::id).collect();
    assert_eq!(
        (asked, ids),
        (vec!["d/a".to_owned()], vec![Some("backslash")])
    );
}
