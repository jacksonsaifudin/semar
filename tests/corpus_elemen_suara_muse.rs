//! Corpus elemen bernomor, suara robot, dan nama Muse AI.
//!
//! Tiap nomor 1..=60 diuji sebagai digit, kata bilangan
//! Indonesia, dan kata bilangan Inggris, untuk aktivasi dan
//! isi, dengan/tanpa kata nomor, ejaan elemen/element, dan
//! token snapshot. Ditambah bentuk cacat (klarifikasi lokal),
//! profil suara robot/normal, format kunci bridge baru
//! `semar_muse_` dan lama, serta redaksi awalan kunci.

use std::collections::BTreeSet;

use semar::command::{parse_command, Action};
use semar::grounding::{is_numbered_element_command, parse_grounding_command, GroundingIntent};
use semar::mandor::validate_bridge_key;
use semar::routing::redact_sensitive;
use semar::voice::{TtsSettings, VoiceProfile};

fn nomor(input: &str) -> (GroundingIntent, u16, Option<String>) {
    let desc = parse_grounding_command(input)
        .unwrap_or_else(|| panic!("{input}: bukan grounding"))
        .unwrap_or_else(|e| panic!("{input}: {e}"));
    let numbered = desc.numbered.expect("elemen bernomor");
    (desc.intent, numbered.number, desc.text)
}

#[test]
fn aktifkan_1() {
    let (intent, number, text) = nomor("Aktifkan Elemen 1");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 1"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 1", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_2() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 1");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 1"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 1", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_3() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 1");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 1"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 1", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_4() {
    let (intent, number, text) = nomor("activate element number 1");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 1"));
    assert!(matches!(
        parse_command("activate element number 1", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_5() {
    let (intent, number, text) = nomor("aktifkan elemen satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen satu"));
    assert!(matches!(
        parse_command("aktifkan elemen satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_6() {
    let (intent, number, text) = nomor("aktifkan elemen nomor satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor satu"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_7() {
    let (intent, number, text) = nomor("activate element one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element one"));
    assert!(matches!(
        parse_command("activate element one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_8() {
    let (intent, number, text) = nomor("activate element number one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number one"));
    assert!(matches!(
        parse_command("activate element number one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_9() {
    let (intent, number, text) = nomor("klik elemen 1");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 1"));
    assert!(matches!(
        parse_command("klik elemen 1", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_10() {
    let (intent, number, text) = nomor("pilih element satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 1);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element satu"));
    assert!(matches!(
        parse_command("pilih element satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_11() {
    let (intent, number, text) = nomor("Aktifkan Elemen 2");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 2"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 2", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_12() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 2");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 2"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 2", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_13() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 2");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 2"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 2", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_14() {
    let (intent, number, text) = nomor("activate element number 2");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 2"));
    assert!(matches!(
        parse_command("activate element number 2", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_15() {
    let (intent, number, text) = nomor("aktifkan elemen dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen dua"));
    assert!(matches!(
        parse_command("aktifkan elemen dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_16() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor dua"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_17() {
    let (intent, number, text) = nomor("activate element two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element two"));
    assert!(matches!(
        parse_command("activate element two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_18() {
    let (intent, number, text) = nomor("activate element number two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number two"));
    assert!(matches!(
        parse_command("activate element number two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_19() {
    let (intent, number, text) = nomor("klik elemen 2");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 2"));
    assert!(matches!(
        parse_command("klik elemen 2", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_20() {
    let (intent, number, text) = nomor("pilih element dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 2);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua"));
    assert!(matches!(
        parse_command("pilih element dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_21() {
    let (intent, number, text) = nomor("Aktifkan Elemen 3");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 3"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 3", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_22() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 3");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 3"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 3", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_23() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 3");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 3"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 3", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_24() {
    let (intent, number, text) = nomor("activate element number 3");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 3"));
    assert!(matches!(
        parse_command("activate element number 3", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_25() {
    let (intent, number, text) = nomor("aktifkan elemen tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen tiga"));
    assert!(matches!(
        parse_command("aktifkan elemen tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_26() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor tiga"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_27() {
    let (intent, number, text) = nomor("activate element three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element three"));
    assert!(matches!(
        parse_command("activate element three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_28() {
    let (intent, number, text) = nomor("activate element number three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number three"));
    assert!(matches!(
        parse_command("activate element number three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_29() {
    let (intent, number, text) = nomor("klik elemen 3");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 3"));
    assert!(matches!(
        parse_command("klik elemen 3", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_30() {
    let (intent, number, text) = nomor("pilih element tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 3);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga"));
    assert!(matches!(
        parse_command("pilih element tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_31() {
    let (intent, number, text) = nomor("Aktifkan Elemen 4");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 4"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 4", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_32() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 4");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 4"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 4", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_33() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 4");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 4"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 4", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_34() {
    let (intent, number, text) = nomor("activate element number 4");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 4"));
    assert!(matches!(
        parse_command("activate element number 4", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_35() {
    let (intent, number, text) = nomor("aktifkan elemen empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen empat"));
    assert!(matches!(
        parse_command("aktifkan elemen empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_36() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor empat"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_37() {
    let (intent, number, text) = nomor("activate element four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element four"));
    assert!(matches!(
        parse_command("activate element four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_38() {
    let (intent, number, text) = nomor("activate element number four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number four"));
    assert!(matches!(
        parse_command("activate element number four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_39() {
    let (intent, number, text) = nomor("klik elemen 4");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 4"));
    assert!(matches!(
        parse_command("klik elemen 4", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_40() {
    let (intent, number, text) = nomor("pilih element empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 4);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element empat"));
    assert!(matches!(
        parse_command("pilih element empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_41() {
    let (intent, number, text) = nomor("Aktifkan Elemen 5");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 5"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 5", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_42() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 5");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 5"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 5", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_43() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 5");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 5"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 5", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_44() {
    let (intent, number, text) = nomor("activate element number 5");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 5"));
    assert!(matches!(
        parse_command("activate element number 5", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_45() {
    let (intent, number, text) = nomor("aktifkan elemen lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen lima"));
    assert!(matches!(
        parse_command("aktifkan elemen lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_46() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor lima"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_47() {
    let (intent, number, text) = nomor("activate element five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element five"));
    assert!(matches!(
        parse_command("activate element five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_48() {
    let (intent, number, text) = nomor("activate element number five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number five"));
    assert!(matches!(
        parse_command("activate element number five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_49() {
    let (intent, number, text) = nomor("klik elemen 5");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 5"));
    assert!(matches!(
        parse_command("klik elemen 5", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_50() {
    let (intent, number, text) = nomor("pilih element lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 5);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima"));
    assert!(matches!(
        parse_command("pilih element lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_51() {
    let (intent, number, text) = nomor("Aktifkan Elemen 6");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 6"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 6", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_52() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 6");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 6"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 6", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_53() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 6");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 6"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 6", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_54() {
    let (intent, number, text) = nomor("activate element number 6");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 6"));
    assert!(matches!(
        parse_command("activate element number 6", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_55() {
    let (intent, number, text) = nomor("aktifkan elemen enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen enam"));
    assert!(matches!(
        parse_command("aktifkan elemen enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_56() {
    let (intent, number, text) = nomor("aktifkan elemen nomor enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor enam"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_57() {
    let (intent, number, text) = nomor("activate element six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element six"));
    assert!(matches!(
        parse_command("activate element six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_58() {
    let (intent, number, text) = nomor("activate element number six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number six"));
    assert!(matches!(
        parse_command("activate element number six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_59() {
    let (intent, number, text) = nomor("klik elemen 6");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 6"));
    assert!(matches!(
        parse_command("klik elemen 6", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_60() {
    let (intent, number, text) = nomor("pilih element enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 6);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element enam"));
    assert!(matches!(
        parse_command("pilih element enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_61() {
    let (intent, number, text) = nomor("Aktifkan Elemen 7");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 7"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 7", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_62() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 7");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 7"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 7", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_63() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 7");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 7"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 7", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_64() {
    let (intent, number, text) = nomor("activate element number 7");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 7"));
    assert!(matches!(
        parse_command("activate element number 7", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_65() {
    let (intent, number, text) = nomor("aktifkan elemen tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen tujuh"));
    assert!(matches!(
        parse_command("aktifkan elemen tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_66() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor tujuh"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_67() {
    let (intent, number, text) = nomor("activate element seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element seven"));
    assert!(matches!(
        parse_command("activate element seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_68() {
    let (intent, number, text) = nomor("activate element number seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number seven"));
    assert!(matches!(
        parse_command("activate element number seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_69() {
    let (intent, number, text) = nomor("klik elemen 7");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 7"));
    assert!(matches!(
        parse_command("klik elemen 7", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_70() {
    let (intent, number, text) = nomor("pilih element tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 7);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tujuh"));
    assert!(matches!(
        parse_command("pilih element tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_71() {
    let (intent, number, text) = nomor("Aktifkan Elemen 8");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 8"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 8", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_72() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 8");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 8"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 8", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_73() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 8");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 8"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 8", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_74() {
    let (intent, number, text) = nomor("activate element number 8");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 8"));
    assert!(matches!(
        parse_command("activate element number 8", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_75() {
    let (intent, number, text) = nomor("aktifkan elemen delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen delapan"));
    assert!(matches!(
        parse_command("aktifkan elemen delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_76() {
    let (intent, number, text) = nomor("aktifkan elemen nomor delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor delapan"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_77() {
    let (intent, number, text) = nomor("activate element eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element eight"));
    assert!(matches!(
        parse_command("activate element eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_78() {
    let (intent, number, text) = nomor("activate element number eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number eight"));
    assert!(matches!(
        parse_command("activate element number eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_79() {
    let (intent, number, text) = nomor("klik elemen 8");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 8"));
    assert!(matches!(
        parse_command("klik elemen 8", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_80() {
    let (intent, number, text) = nomor("pilih element delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 8);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element delapan"));
    assert!(matches!(
        parse_command("pilih element delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_81() {
    let (intent, number, text) = nomor("Aktifkan Elemen 9");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 9"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 9", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_82() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 9");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 9"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 9", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_83() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 9");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 9"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 9", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_84() {
    let (intent, number, text) = nomor("activate element number 9");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 9"));
    assert!(matches!(
        parse_command("activate element number 9", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_85() {
    let (intent, number, text) = nomor("aktifkan elemen sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen sembilan"));
    assert!(matches!(
        parse_command("aktifkan elemen sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_86() {
    let (intent, number, text) = nomor("aktifkan elemen nomor sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor sembilan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_87() {
    let (intent, number, text) = nomor("activate element nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element nine"));
    assert!(matches!(
        parse_command("activate element nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_88() {
    let (intent, number, text) = nomor("activate element number nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number nine"));
    assert!(matches!(
        parse_command("activate element number nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_89() {
    let (intent, number, text) = nomor("klik elemen 9");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 9"));
    assert!(matches!(
        parse_command("klik elemen 9", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_90() {
    let (intent, number, text) = nomor("pilih element sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 9);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element sembilan"));
    assert!(matches!(
        parse_command("pilih element sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_91() {
    let (intent, number, text) = nomor("Aktifkan Elemen 10");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 10"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 10", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_92() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 10");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 10"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 10", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_93() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 10");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 10"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 10", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_94() {
    let (intent, number, text) = nomor("activate element number 10");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 10"));
    assert!(matches!(
        parse_command("activate element number 10", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_95() {
    let (intent, number, text) = nomor("aktifkan elemen sepuluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen sepuluh"));
    assert!(matches!(
        parse_command("aktifkan elemen sepuluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_96() {
    let (intent, number, text) = nomor("aktifkan elemen nomor sepuluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor sepuluh"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor sepuluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_97() {
    let (intent, number, text) = nomor("activate element ten");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element ten"));
    assert!(matches!(
        parse_command("activate element ten", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_98() {
    let (intent, number, text) = nomor("activate element number ten");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number ten"));
    assert!(matches!(
        parse_command("activate element number ten", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_99() {
    let (intent, number, text) = nomor("klik elemen 10");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 10"));
    assert!(matches!(
        parse_command("klik elemen 10", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_100() {
    let (intent, number, text) = nomor("pilih element sepuluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 10);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element sepuluh"));
    assert!(matches!(
        parse_command("pilih element sepuluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_101() {
    let (intent, number, text) = nomor("Aktifkan Elemen 11");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 11"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 11", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_102() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 11");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 11"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 11", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_103() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 11");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 11"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 11", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_104() {
    let (intent, number, text) = nomor("activate element number 11");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 11"));
    assert!(matches!(
        parse_command("activate element number 11", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_105() {
    let (intent, number, text) = nomor("aktifkan elemen sebelas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen sebelas"));
    assert!(matches!(
        parse_command("aktifkan elemen sebelas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_106() {
    let (intent, number, text) = nomor("aktifkan elemen nomor sebelas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor sebelas"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor sebelas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_107() {
    let (intent, number, text) = nomor("activate element eleven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element eleven"));
    assert!(matches!(
        parse_command("activate element eleven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_108() {
    let (intent, number, text) = nomor("activate element number eleven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number eleven"
    ));
    assert!(matches!(
        parse_command("activate element number eleven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_109() {
    let (intent, number, text) = nomor("klik elemen 11");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 11"));
    assert!(matches!(
        parse_command("klik elemen 11", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_110() {
    let (intent, number, text) = nomor("pilih element sebelas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 11);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element sebelas"));
    assert!(matches!(
        parse_command("pilih element sebelas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_111() {
    let (intent, number, text) = nomor("Aktifkan Elemen 12");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 12"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 12", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_112() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 12");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 12"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 12", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_113() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 12");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 12"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 12", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_114() {
    let (intent, number, text) = nomor("activate element number 12");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 12"));
    assert!(matches!(
        parse_command("activate element number 12", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_115() {
    let (intent, number, text) = nomor("aktifkan elemen dua belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen dua belas"));
    assert!(matches!(
        parse_command("aktifkan elemen dua belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_116() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_117() {
    let (intent, number, text) = nomor("activate element twelve");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twelve"));
    assert!(matches!(
        parse_command("activate element twelve", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_118() {
    let (intent, number, text) = nomor("activate element number twelve");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twelve"
    ));
    assert!(matches!(
        parse_command("activate element number twelve", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_119() {
    let (intent, number, text) = nomor("klik elemen 12");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 12"));
    assert!(matches!(
        parse_command("klik elemen 12", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_120() {
    let (intent, number, text) = nomor("pilih element dua belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 12);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua belas"));
    assert!(matches!(
        parse_command("pilih element dua belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_121() {
    let (intent, number, text) = nomor("Aktifkan Elemen 13");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 13"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 13", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_122() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 13");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 13"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 13", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_123() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 13");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 13"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 13", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_124() {
    let (intent, number, text) = nomor("activate element number 13");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 13"));
    assert!(matches!(
        parse_command("activate element number 13", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_125() {
    let (intent, number, text) = nomor("aktifkan elemen tiga belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen tiga belas"));
    assert!(matches!(
        parse_command("aktifkan elemen tiga belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_126() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_127() {
    let (intent, number, text) = nomor("activate element thirteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirteen"));
    assert!(matches!(
        parse_command("activate element thirteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_128() {
    let (intent, number, text) = nomor("activate element number thirteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirteen"
    ));
    assert!(matches!(
        parse_command("activate element number thirteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_129() {
    let (intent, number, text) = nomor("klik elemen 13");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 13"));
    assert!(matches!(
        parse_command("klik elemen 13", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_130() {
    let (intent, number, text) = nomor("pilih element tiga belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 13);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga belas"));
    assert!(matches!(
        parse_command("pilih element tiga belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_131() {
    let (intent, number, text) = nomor("Aktifkan Elemen 14");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 14"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 14", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_132() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 14");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 14"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 14", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_133() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 14");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 14"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 14", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_134() {
    let (intent, number, text) = nomor("activate element number 14");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 14"));
    assert!(matches!(
        parse_command("activate element number 14", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_135() {
    let (intent, number, text) = nomor("aktifkan elemen empat belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen empat belas"));
    assert!(matches!(
        parse_command("aktifkan elemen empat belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_136() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_137() {
    let (intent, number, text) = nomor("activate element fourteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fourteen"));
    assert!(matches!(
        parse_command("activate element fourteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_138() {
    let (intent, number, text) = nomor("activate element number fourteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fourteen"
    ));
    assert!(matches!(
        parse_command("activate element number fourteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_139() {
    let (intent, number, text) = nomor("klik elemen 14");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 14"));
    assert!(matches!(
        parse_command("klik elemen 14", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_140() {
    let (intent, number, text) = nomor("pilih element empat belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 14);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element empat belas"));
    assert!(matches!(
        parse_command("pilih element empat belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_141() {
    let (intent, number, text) = nomor("Aktifkan Elemen 15");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 15"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 15", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_142() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 15");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 15"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 15", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_143() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 15");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 15"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 15", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_144() {
    let (intent, number, text) = nomor("activate element number 15");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 15"));
    assert!(matches!(
        parse_command("activate element number 15", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_145() {
    let (intent, number, text) = nomor("aktifkan elemen lima belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen lima belas"));
    assert!(matches!(
        parse_command("aktifkan elemen lima belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_146() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_147() {
    let (intent, number, text) = nomor("activate element fifteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifteen"));
    assert!(matches!(
        parse_command("activate element fifteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_148() {
    let (intent, number, text) = nomor("activate element number fifteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifteen"
    ));
    assert!(matches!(
        parse_command("activate element number fifteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_149() {
    let (intent, number, text) = nomor("klik elemen 15");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 15"));
    assert!(matches!(
        parse_command("klik elemen 15", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_150() {
    let (intent, number, text) = nomor("pilih element lima belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 15);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima belas"));
    assert!(matches!(
        parse_command("pilih element lima belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_151() {
    let (intent, number, text) = nomor("Aktifkan Elemen 16");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 16"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 16", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_152() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 16");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 16"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 16", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_153() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 16");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 16"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 16", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_154() {
    let (intent, number, text) = nomor("activate element number 16");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 16"));
    assert!(matches!(
        parse_command("activate element number 16", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_155() {
    let (intent, number, text) = nomor("aktifkan elemen enam belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen enam belas"));
    assert!(matches!(
        parse_command("aktifkan elemen enam belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_156() {
    let (intent, number, text) = nomor("aktifkan elemen nomor enam belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor enam belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor enam belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_157() {
    let (intent, number, text) = nomor("activate element sixteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element sixteen"));
    assert!(matches!(
        parse_command("activate element sixteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_158() {
    let (intent, number, text) = nomor("activate element number sixteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number sixteen"
    ));
    assert!(matches!(
        parse_command("activate element number sixteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_159() {
    let (intent, number, text) = nomor("klik elemen 16");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 16"));
    assert!(matches!(
        parse_command("klik elemen 16", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_160() {
    let (intent, number, text) = nomor("pilih element enam belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 16);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element enam belas"));
    assert!(matches!(
        parse_command("pilih element enam belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_161() {
    let (intent, number, text) = nomor("Aktifkan Elemen 17");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 17"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 17", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_162() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 17");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 17"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 17", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_163() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 17");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 17"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 17", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_164() {
    let (intent, number, text) = nomor("activate element number 17");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 17"));
    assert!(matches!(
        parse_command("activate element number 17", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_165() {
    let (intent, number, text) = nomor("aktifkan elemen tujuh belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen tujuh belas"));
    assert!(matches!(
        parse_command("aktifkan elemen tujuh belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_166() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tujuh belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tujuh belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tujuh belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_167() {
    let (intent, number, text) = nomor("activate element seventeen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element seventeen"));
    assert!(matches!(
        parse_command("activate element seventeen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_168() {
    let (intent, number, text) = nomor("activate element number seventeen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number seventeen"
    ));
    assert!(matches!(
        parse_command("activate element number seventeen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_169() {
    let (intent, number, text) = nomor("klik elemen 17");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 17"));
    assert!(matches!(
        parse_command("klik elemen 17", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_170() {
    let (intent, number, text) = nomor("pilih element tujuh belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 17);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tujuh belas"));
    assert!(matches!(
        parse_command("pilih element tujuh belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_171() {
    let (intent, number, text) = nomor("Aktifkan Elemen 18");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 18"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 18", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_172() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 18");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 18"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 18", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_173() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 18");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 18"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 18", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_174() {
    let (intent, number, text) = nomor("activate element number 18");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 18"));
    assert!(matches!(
        parse_command("activate element number 18", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_175() {
    let (intent, number, text) = nomor("aktifkan elemen delapan belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen delapan belas"));
    assert!(matches!(
        parse_command("aktifkan elemen delapan belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_176() {
    let (intent, number, text) = nomor("aktifkan elemen nomor delapan belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor delapan belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor delapan belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_177() {
    let (intent, number, text) = nomor("activate element eighteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element eighteen"));
    assert!(matches!(
        parse_command("activate element eighteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_178() {
    let (intent, number, text) = nomor("activate element number eighteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number eighteen"
    ));
    assert!(matches!(
        parse_command("activate element number eighteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_179() {
    let (intent, number, text) = nomor("klik elemen 18");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 18"));
    assert!(matches!(
        parse_command("klik elemen 18", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_180() {
    let (intent, number, text) = nomor("pilih element delapan belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 18);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element delapan belas"));
    assert!(matches!(
        parse_command("pilih element delapan belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_181() {
    let (intent, number, text) = nomor("Aktifkan Elemen 19");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 19"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 19", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_182() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 19");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 19"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 19", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_183() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 19");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 19"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 19", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_184() {
    let (intent, number, text) = nomor("activate element number 19");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 19"));
    assert!(matches!(
        parse_command("activate element number 19", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_185() {
    let (intent, number, text) = nomor("aktifkan elemen sembilan belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen sembilan belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen sembilan belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_186() {
    let (intent, number, text) = nomor("aktifkan elemen nomor sembilan belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor sembilan belas"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor sembilan belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_187() {
    let (intent, number, text) = nomor("activate element nineteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element nineteen"));
    assert!(matches!(
        parse_command("activate element nineteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_188() {
    let (intent, number, text) = nomor("activate element number nineteen");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number nineteen"
    ));
    assert!(matches!(
        parse_command("activate element number nineteen", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_189() {
    let (intent, number, text) = nomor("klik elemen 19");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 19"));
    assert!(matches!(
        parse_command("klik elemen 19", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_190() {
    let (intent, number, text) = nomor("pilih element sembilan belas");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 19);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element sembilan belas"));
    assert!(matches!(
        parse_command("pilih element sembilan belas", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_191() {
    let (intent, number, text) = nomor("Aktifkan Elemen 20");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 20"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 20", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_192() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 20");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 20"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 20", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_193() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 20");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 20"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 20", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_194() {
    let (intent, number, text) = nomor("activate element number 20");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 20"));
    assert!(matches!(
        parse_command("activate element number 20", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_195() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen dua puluh"));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_196() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_197() {
    let (intent, number, text) = nomor("activate element twenty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty"));
    assert!(matches!(
        parse_command("activate element twenty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_198() {
    let (intent, number, text) = nomor("activate element number twenty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty"
    ));
    assert!(matches!(
        parse_command("activate element number twenty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_199() {
    let (intent, number, text) = nomor("klik elemen 20");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 20"));
    assert!(matches!(
        parse_command("klik elemen 20", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_200() {
    let (intent, number, text) = nomor("pilih element dua puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 20);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh"));
    assert!(matches!(
        parse_command("pilih element dua puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_201() {
    let (intent, number, text) = nomor("Aktifkan Elemen 21");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 21"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 21", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_202() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 21");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 21"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 21", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_203() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 21");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 21"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 21", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_204() {
    let (intent, number, text) = nomor("activate element number 21");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 21"));
    assert!(matches!(
        parse_command("activate element number 21", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_205() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_206() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_207() {
    let (intent, number, text) = nomor("activate element twenty-one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-one"));
    assert!(matches!(
        parse_command("activate element twenty-one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_208() {
    let (intent, number, text) = nomor("activate element number twenty one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty one"
    ));
    assert!(matches!(
        parse_command("activate element number twenty one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_209() {
    let (intent, number, text) = nomor("klik elemen 21");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 21"));
    assert!(matches!(
        parse_command("klik elemen 21", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_210() {
    let (intent, number, text) = nomor("pilih element dua puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 21);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh satu"));
    assert!(matches!(
        parse_command("pilih element dua puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_211() {
    let (intent, number, text) = nomor("Aktifkan Elemen 22");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 22"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 22", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_212() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 22");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 22"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 22", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_213() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 22");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 22"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 22", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_214() {
    let (intent, number, text) = nomor("activate element number 22");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 22"));
    assert!(matches!(
        parse_command("activate element number 22", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_215() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen dua puluh dua"));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_216() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_217() {
    let (intent, number, text) = nomor("activate element twenty-two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-two"));
    assert!(matches!(
        parse_command("activate element twenty-two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_218() {
    let (intent, number, text) = nomor("activate element number twenty two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty two"
    ));
    assert!(matches!(
        parse_command("activate element number twenty two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_219() {
    let (intent, number, text) = nomor("klik elemen 22");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 22"));
    assert!(matches!(
        parse_command("klik elemen 22", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_220() {
    let (intent, number, text) = nomor("pilih element dua puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 22);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh dua"));
    assert!(matches!(
        parse_command("pilih element dua puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_221() {
    let (intent, number, text) = nomor("Aktifkan Elemen 23");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 23"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 23", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_222() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 23");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 23"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 23", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_223() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 23");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 23"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 23", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_224() {
    let (intent, number, text) = nomor("activate element number 23");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 23"));
    assert!(matches!(
        parse_command("activate element number 23", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_225() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_226() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_227() {
    let (intent, number, text) = nomor("activate element twenty-three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-three"));
    assert!(matches!(
        parse_command("activate element twenty-three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_228() {
    let (intent, number, text) = nomor("activate element number twenty three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty three"
    ));
    assert!(matches!(
        parse_command("activate element number twenty three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_229() {
    let (intent, number, text) = nomor("klik elemen 23");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 23"));
    assert!(matches!(
        parse_command("klik elemen 23", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_230() {
    let (intent, number, text) = nomor("pilih element dua puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 23);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh tiga"));
    assert!(matches!(
        parse_command("pilih element dua puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_231() {
    let (intent, number, text) = nomor("Aktifkan Elemen 24");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 24"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 24", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_232() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 24");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 24"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 24", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_233() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 24");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 24"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 24", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_234() {
    let (intent, number, text) = nomor("activate element number 24");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 24"));
    assert!(matches!(
        parse_command("activate element number 24", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_235() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_236() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_237() {
    let (intent, number, text) = nomor("activate element twenty-four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-four"));
    assert!(matches!(
        parse_command("activate element twenty-four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_238() {
    let (intent, number, text) = nomor("activate element number twenty four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty four"
    ));
    assert!(matches!(
        parse_command("activate element number twenty four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_239() {
    let (intent, number, text) = nomor("klik elemen 24");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 24"));
    assert!(matches!(
        parse_command("klik elemen 24", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_240() {
    let (intent, number, text) = nomor("pilih element dua puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 24);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh empat"));
    assert!(matches!(
        parse_command("pilih element dua puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_241() {
    let (intent, number, text) = nomor("Aktifkan Elemen 25");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 25"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 25", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_242() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 25");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 25"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 25", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_243() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 25");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 25"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 25", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_244() {
    let (intent, number, text) = nomor("activate element number 25");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 25"));
    assert!(matches!(
        parse_command("activate element number 25", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_245() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_246() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_247() {
    let (intent, number, text) = nomor("activate element twenty-five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-five"));
    assert!(matches!(
        parse_command("activate element twenty-five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_248() {
    let (intent, number, text) = nomor("activate element number twenty five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty five"
    ));
    assert!(matches!(
        parse_command("activate element number twenty five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_249() {
    let (intent, number, text) = nomor("klik elemen 25");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 25"));
    assert!(matches!(
        parse_command("klik elemen 25", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_250() {
    let (intent, number, text) = nomor("pilih element dua puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 25);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh lima"));
    assert!(matches!(
        parse_command("pilih element dua puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_251() {
    let (intent, number, text) = nomor("Aktifkan Elemen 26");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 26"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 26", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_252() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 26");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 26"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 26", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_253() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 26");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 26"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 26", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_254() {
    let (intent, number, text) = nomor("activate element number 26");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 26"));
    assert!(matches!(
        parse_command("activate element number 26", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_255() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_256() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_257() {
    let (intent, number, text) = nomor("activate element twenty-six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-six"));
    assert!(matches!(
        parse_command("activate element twenty-six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_258() {
    let (intent, number, text) = nomor("activate element number twenty six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty six"
    ));
    assert!(matches!(
        parse_command("activate element number twenty six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_259() {
    let (intent, number, text) = nomor("klik elemen 26");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 26"));
    assert!(matches!(
        parse_command("klik elemen 26", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_260() {
    let (intent, number, text) = nomor("pilih element dua puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 26);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh enam"));
    assert!(matches!(
        parse_command("pilih element dua puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_261() {
    let (intent, number, text) = nomor("Aktifkan Elemen 27");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 27"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 27", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_262() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 27");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 27"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 27", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_263() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 27");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 27"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 27", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_264() {
    let (intent, number, text) = nomor("activate element number 27");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 27"));
    assert!(matches!(
        parse_command("activate element number 27", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_265() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_266() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_267() {
    let (intent, number, text) = nomor("activate element twenty-seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-seven"));
    assert!(matches!(
        parse_command("activate element twenty-seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_268() {
    let (intent, number, text) = nomor("activate element number twenty seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty seven"
    ));
    assert!(matches!(
        parse_command("activate element number twenty seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_269() {
    let (intent, number, text) = nomor("klik elemen 27");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 27"));
    assert!(matches!(
        parse_command("klik elemen 27", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_270() {
    let (intent, number, text) = nomor("pilih element dua puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 27);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element dua puluh tujuh"));
    assert!(matches!(
        parse_command("pilih element dua puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_271() {
    let (intent, number, text) = nomor("Aktifkan Elemen 28");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 28"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 28", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_272() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 28");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 28"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 28", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_273() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 28");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 28"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 28", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_274() {
    let (intent, number, text) = nomor("activate element number 28");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 28"));
    assert!(matches!(
        parse_command("activate element number 28", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_275() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_276() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_277() {
    let (intent, number, text) = nomor("activate element twenty-eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-eight"));
    assert!(matches!(
        parse_command("activate element twenty-eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_278() {
    let (intent, number, text) = nomor("activate element number twenty eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty eight"
    ));
    assert!(matches!(
        parse_command("activate element number twenty eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_279() {
    let (intent, number, text) = nomor("klik elemen 28");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 28"));
    assert!(matches!(
        parse_command("klik elemen 28", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_280() {
    let (intent, number, text) = nomor("pilih element dua puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 28);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element dua puluh delapan"
    ));
    assert!(matches!(
        parse_command("pilih element dua puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_281() {
    let (intent, number, text) = nomor("Aktifkan Elemen 29");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 29"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 29", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_282() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 29");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 29"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 29", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_283() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 29");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 29"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 29", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_284() {
    let (intent, number, text) = nomor("activate element number 29");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 29"));
    assert!(matches!(
        parse_command("activate element number 29", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_285() {
    let (intent, number, text) = nomor("aktifkan elemen dua puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen dua puluh sembilan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen dua puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_286() {
    let (intent, number, text) = nomor("aktifkan elemen nomor dua puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor dua puluh sembilan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor dua puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_287() {
    let (intent, number, text) = nomor("activate element twenty-nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element twenty-nine"));
    assert!(matches!(
        parse_command("activate element twenty-nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_288() {
    let (intent, number, text) = nomor("activate element number twenty nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number twenty nine"
    ));
    assert!(matches!(
        parse_command("activate element number twenty nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_289() {
    let (intent, number, text) = nomor("klik elemen 29");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 29"));
    assert!(matches!(
        parse_command("klik elemen 29", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_290() {
    let (intent, number, text) = nomor("pilih element dua puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 29);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element dua puluh sembilan"
    ));
    assert!(matches!(
        parse_command("pilih element dua puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_291() {
    let (intent, number, text) = nomor("Aktifkan Elemen 30");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 30"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 30", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_292() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 30");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 30"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 30", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_293() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 30");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 30"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 30", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_294() {
    let (intent, number, text) = nomor("activate element number 30");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 30"));
    assert!(matches!(
        parse_command("activate element number 30", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_295() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen tiga puluh"));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_296() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_297() {
    let (intent, number, text) = nomor("activate element thirty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty"));
    assert!(matches!(
        parse_command("activate element thirty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_298() {
    let (intent, number, text) = nomor("activate element number thirty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty"
    ));
    assert!(matches!(
        parse_command("activate element number thirty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_299() {
    let (intent, number, text) = nomor("klik elemen 30");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 30"));
    assert!(matches!(
        parse_command("klik elemen 30", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_300() {
    let (intent, number, text) = nomor("pilih element tiga puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 30);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga puluh"));
    assert!(matches!(
        parse_command("pilih element tiga puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_301() {
    let (intent, number, text) = nomor("Aktifkan Elemen 31");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 31"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 31", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_302() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 31");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 31"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 31", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_303() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 31");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 31"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 31", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_304() {
    let (intent, number, text) = nomor("activate element number 31");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 31"));
    assert!(matches!(
        parse_command("activate element number 31", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_305() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_306() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_307() {
    let (intent, number, text) = nomor("activate element thirty-one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-one"));
    assert!(matches!(
        parse_command("activate element thirty-one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_308() {
    let (intent, number, text) = nomor("activate element number thirty one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty one"
    ));
    assert!(matches!(
        parse_command("activate element number thirty one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_309() {
    let (intent, number, text) = nomor("klik elemen 31");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 31"));
    assert!(matches!(
        parse_command("klik elemen 31", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_310() {
    let (intent, number, text) = nomor("pilih element tiga puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 31);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga puluh satu"));
    assert!(matches!(
        parse_command("pilih element tiga puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_311() {
    let (intent, number, text) = nomor("Aktifkan Elemen 32");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 32"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 32", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_312() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 32");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 32"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 32", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_313() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 32");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 32"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 32", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_314() {
    let (intent, number, text) = nomor("activate element number 32");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 32"));
    assert!(matches!(
        parse_command("activate element number 32", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_315() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_316() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_317() {
    let (intent, number, text) = nomor("activate element thirty-two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-two"));
    assert!(matches!(
        parse_command("activate element thirty-two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_318() {
    let (intent, number, text) = nomor("activate element number thirty two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty two"
    ));
    assert!(matches!(
        parse_command("activate element number thirty two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_319() {
    let (intent, number, text) = nomor("klik elemen 32");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 32"));
    assert!(matches!(
        parse_command("klik elemen 32", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_320() {
    let (intent, number, text) = nomor("pilih element tiga puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 32);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga puluh dua"));
    assert!(matches!(
        parse_command("pilih element tiga puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_321() {
    let (intent, number, text) = nomor("Aktifkan Elemen 33");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 33"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 33", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_322() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 33");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 33"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 33", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_323() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 33");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 33"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 33", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_324() {
    let (intent, number, text) = nomor("activate element number 33");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 33"));
    assert!(matches!(
        parse_command("activate element number 33", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_325() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_326() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_327() {
    let (intent, number, text) = nomor("activate element thirty-three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-three"));
    assert!(matches!(
        parse_command("activate element thirty-three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_328() {
    let (intent, number, text) = nomor("activate element number thirty three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty three"
    ));
    assert!(matches!(
        parse_command("activate element number thirty three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_329() {
    let (intent, number, text) = nomor("klik elemen 33");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 33"));
    assert!(matches!(
        parse_command("klik elemen 33", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_330() {
    let (intent, number, text) = nomor("pilih element tiga puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 33);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga puluh tiga"));
    assert!(matches!(
        parse_command("pilih element tiga puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_331() {
    let (intent, number, text) = nomor("Aktifkan Elemen 34");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 34"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 34", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_332() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 34");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 34"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 34", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_333() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 34");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 34"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 34", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_334() {
    let (intent, number, text) = nomor("activate element number 34");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 34"));
    assert!(matches!(
        parse_command("activate element number 34", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_335() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_336() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_337() {
    let (intent, number, text) = nomor("activate element thirty-four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-four"));
    assert!(matches!(
        parse_command("activate element thirty-four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_338() {
    let (intent, number, text) = nomor("activate element number thirty four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty four"
    ));
    assert!(matches!(
        parse_command("activate element number thirty four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_339() {
    let (intent, number, text) = nomor("klik elemen 34");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 34"));
    assert!(matches!(
        parse_command("klik elemen 34", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_340() {
    let (intent, number, text) = nomor("pilih element tiga puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 34);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element tiga puluh empat"
    ));
    assert!(matches!(
        parse_command("pilih element tiga puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_341() {
    let (intent, number, text) = nomor("Aktifkan Elemen 35");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 35"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 35", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_342() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 35");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 35"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 35", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_343() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 35");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 35"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 35", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_344() {
    let (intent, number, text) = nomor("activate element number 35");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 35"));
    assert!(matches!(
        parse_command("activate element number 35", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_345() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_346() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_347() {
    let (intent, number, text) = nomor("activate element thirty-five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-five"));
    assert!(matches!(
        parse_command("activate element thirty-five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_348() {
    let (intent, number, text) = nomor("activate element number thirty five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty five"
    ));
    assert!(matches!(
        parse_command("activate element number thirty five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_349() {
    let (intent, number, text) = nomor("klik elemen 35");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 35"));
    assert!(matches!(
        parse_command("klik elemen 35", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_350() {
    let (intent, number, text) = nomor("pilih element tiga puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 35);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga puluh lima"));
    assert!(matches!(
        parse_command("pilih element tiga puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_351() {
    let (intent, number, text) = nomor("Aktifkan Elemen 36");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 36"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 36", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_352() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 36");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 36"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 36", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_353() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 36");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 36"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 36", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_354() {
    let (intent, number, text) = nomor("activate element number 36");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 36"));
    assert!(matches!(
        parse_command("activate element number 36", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_355() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_356() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_357() {
    let (intent, number, text) = nomor("activate element thirty-six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-six"));
    assert!(matches!(
        parse_command("activate element thirty-six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_358() {
    let (intent, number, text) = nomor("activate element number thirty six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty six"
    ));
    assert!(matches!(
        parse_command("activate element number thirty six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_359() {
    let (intent, number, text) = nomor("klik elemen 36");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 36"));
    assert!(matches!(
        parse_command("klik elemen 36", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_360() {
    let (intent, number, text) = nomor("pilih element tiga puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 36);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element tiga puluh enam"));
    assert!(matches!(
        parse_command("pilih element tiga puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_361() {
    let (intent, number, text) = nomor("Aktifkan Elemen 37");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 37"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 37", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_362() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 37");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 37"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 37", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_363() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 37");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 37"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 37", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_364() {
    let (intent, number, text) = nomor("activate element number 37");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 37"));
    assert!(matches!(
        parse_command("activate element number 37", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_365() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_366() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_367() {
    let (intent, number, text) = nomor("activate element thirty-seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-seven"));
    assert!(matches!(
        parse_command("activate element thirty-seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_368() {
    let (intent, number, text) = nomor("activate element number thirty seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty seven"
    ));
    assert!(matches!(
        parse_command("activate element number thirty seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_369() {
    let (intent, number, text) = nomor("klik elemen 37");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 37"));
    assert!(matches!(
        parse_command("klik elemen 37", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_370() {
    let (intent, number, text) = nomor("pilih element tiga puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 37);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element tiga puluh tujuh"
    ));
    assert!(matches!(
        parse_command("pilih element tiga puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_371() {
    let (intent, number, text) = nomor("Aktifkan Elemen 38");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 38"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 38", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_372() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 38");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 38"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 38", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_373() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 38");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 38"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 38", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_374() {
    let (intent, number, text) = nomor("activate element number 38");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 38"));
    assert!(matches!(
        parse_command("activate element number 38", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_375() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_376() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor tiga puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_377() {
    let (intent, number, text) = nomor("activate element thirty-eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-eight"));
    assert!(matches!(
        parse_command("activate element thirty-eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_378() {
    let (intent, number, text) = nomor("activate element number thirty eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty eight"
    ));
    assert!(matches!(
        parse_command("activate element number thirty eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_379() {
    let (intent, number, text) = nomor("klik elemen 38");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 38"));
    assert!(matches!(
        parse_command("klik elemen 38", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_380() {
    let (intent, number, text) = nomor("pilih element tiga puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 38);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element tiga puluh delapan"
    ));
    assert!(matches!(
        parse_command("pilih element tiga puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_381() {
    let (intent, number, text) = nomor("Aktifkan Elemen 39");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 39"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 39", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_382() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 39");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 39"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 39", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_383() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 39");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 39"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 39", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_384() {
    let (intent, number, text) = nomor("activate element number 39");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 39"));
    assert!(matches!(
        parse_command("activate element number 39", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_385() {
    let (intent, number, text) = nomor("aktifkan elemen tiga puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen tiga puluh sembilan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen tiga puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_386() {
    let (intent, number, text) = nomor("aktifkan elemen nomor tiga puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor tiga puluh sembilan"
    ));
    assert!(matches!(
        parse_command(
            "aktifkan elemen nomor tiga puluh sembilan",
            &BTreeSet::new()
        ),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_387() {
    let (intent, number, text) = nomor("activate element thirty-nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element thirty-nine"));
    assert!(matches!(
        parse_command("activate element thirty-nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_388() {
    let (intent, number, text) = nomor("activate element number thirty nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number thirty nine"
    ));
    assert!(matches!(
        parse_command("activate element number thirty nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_389() {
    let (intent, number, text) = nomor("klik elemen 39");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 39"));
    assert!(matches!(
        parse_command("klik elemen 39", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_390() {
    let (intent, number, text) = nomor("pilih element tiga puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 39);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element tiga puluh sembilan"
    ));
    assert!(matches!(
        parse_command("pilih element tiga puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_391() {
    let (intent, number, text) = nomor("Aktifkan Elemen 40");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 40"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 40", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_392() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 40");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 40"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 40", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_393() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 40");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 40"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 40", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_394() {
    let (intent, number, text) = nomor("activate element number 40");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 40"));
    assert!(matches!(
        parse_command("activate element number 40", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_395() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen empat puluh"));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_396() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_397() {
    let (intent, number, text) = nomor("activate element forty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty"));
    assert!(matches!(
        parse_command("activate element forty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_398() {
    let (intent, number, text) = nomor("activate element number forty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number forty"));
    assert!(matches!(
        parse_command("activate element number forty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_399() {
    let (intent, number, text) = nomor("klik elemen 40");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 40"));
    assert!(matches!(
        parse_command("klik elemen 40", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_400() {
    let (intent, number, text) = nomor("pilih element empat puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 40);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element empat puluh"));
    assert!(matches!(
        parse_command("pilih element empat puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_401() {
    let (intent, number, text) = nomor("Aktifkan Elemen 41");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 41"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 41", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_402() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 41");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 41"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 41", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_403() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 41");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 41"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 41", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_404() {
    let (intent, number, text) = nomor("activate element number 41");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 41"));
    assert!(matches!(
        parse_command("activate element number 41", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_405() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_406() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_407() {
    let (intent, number, text) = nomor("activate element forty-one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-one"));
    assert!(matches!(
        parse_command("activate element forty-one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_408() {
    let (intent, number, text) = nomor("activate element number forty one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty one"
    ));
    assert!(matches!(
        parse_command("activate element number forty one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_409() {
    let (intent, number, text) = nomor("klik elemen 41");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 41"));
    assert!(matches!(
        parse_command("klik elemen 41", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_410() {
    let (intent, number, text) = nomor("pilih element empat puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 41);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh satu"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_411() {
    let (intent, number, text) = nomor("Aktifkan Elemen 42");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 42"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 42", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_412() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 42");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 42"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 42", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_413() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 42");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 42"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 42", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_414() {
    let (intent, number, text) = nomor("activate element number 42");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 42"));
    assert!(matches!(
        parse_command("activate element number 42", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_415() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_416() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_417() {
    let (intent, number, text) = nomor("activate element forty-two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-two"));
    assert!(matches!(
        parse_command("activate element forty-two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_418() {
    let (intent, number, text) = nomor("activate element number forty two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty two"
    ));
    assert!(matches!(
        parse_command("activate element number forty two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_419() {
    let (intent, number, text) = nomor("klik elemen 42");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 42"));
    assert!(matches!(
        parse_command("klik elemen 42", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_420() {
    let (intent, number, text) = nomor("pilih element empat puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 42);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element empat puluh dua"));
    assert!(matches!(
        parse_command("pilih element empat puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_421() {
    let (intent, number, text) = nomor("Aktifkan Elemen 43");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 43"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 43", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_422() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 43");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 43"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 43", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_423() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 43");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 43"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 43", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_424() {
    let (intent, number, text) = nomor("activate element number 43");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 43"));
    assert!(matches!(
        parse_command("activate element number 43", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_425() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_426() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_427() {
    let (intent, number, text) = nomor("activate element forty-three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-three"));
    assert!(matches!(
        parse_command("activate element forty-three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_428() {
    let (intent, number, text) = nomor("activate element number forty three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty three"
    ));
    assert!(matches!(
        parse_command("activate element number forty three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_429() {
    let (intent, number, text) = nomor("klik elemen 43");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 43"));
    assert!(matches!(
        parse_command("klik elemen 43", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_430() {
    let (intent, number, text) = nomor("pilih element empat puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 43);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh tiga"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_431() {
    let (intent, number, text) = nomor("Aktifkan Elemen 44");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 44"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 44", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_432() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 44");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 44"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 44", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_433() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 44");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 44"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 44", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_434() {
    let (intent, number, text) = nomor("activate element number 44");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 44"));
    assert!(matches!(
        parse_command("activate element number 44", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_435() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_436() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_437() {
    let (intent, number, text) = nomor("activate element forty-four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-four"));
    assert!(matches!(
        parse_command("activate element forty-four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_438() {
    let (intent, number, text) = nomor("activate element number forty four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty four"
    ));
    assert!(matches!(
        parse_command("activate element number forty four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_439() {
    let (intent, number, text) = nomor("klik elemen 44");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 44"));
    assert!(matches!(
        parse_command("klik elemen 44", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_440() {
    let (intent, number, text) = nomor("pilih element empat puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 44);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh empat"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_441() {
    let (intent, number, text) = nomor("Aktifkan Elemen 45");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 45"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 45", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_442() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 45");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 45"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 45", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_443() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 45");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 45"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 45", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_444() {
    let (intent, number, text) = nomor("activate element number 45");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 45"));
    assert!(matches!(
        parse_command("activate element number 45", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_445() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_446() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_447() {
    let (intent, number, text) = nomor("activate element forty-five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-five"));
    assert!(matches!(
        parse_command("activate element forty-five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_448() {
    let (intent, number, text) = nomor("activate element number forty five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty five"
    ));
    assert!(matches!(
        parse_command("activate element number forty five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_449() {
    let (intent, number, text) = nomor("klik elemen 45");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 45"));
    assert!(matches!(
        parse_command("klik elemen 45", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_450() {
    let (intent, number, text) = nomor("pilih element empat puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 45);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh lima"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_451() {
    let (intent, number, text) = nomor("Aktifkan Elemen 46");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 46"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 46", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_452() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 46");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 46"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 46", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_453() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 46");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 46"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 46", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_454() {
    let (intent, number, text) = nomor("activate element number 46");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 46"));
    assert!(matches!(
        parse_command("activate element number 46", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_455() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_456() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_457() {
    let (intent, number, text) = nomor("activate element forty-six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-six"));
    assert!(matches!(
        parse_command("activate element forty-six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_458() {
    let (intent, number, text) = nomor("activate element number forty six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty six"
    ));
    assert!(matches!(
        parse_command("activate element number forty six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_459() {
    let (intent, number, text) = nomor("klik elemen 46");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 46"));
    assert!(matches!(
        parse_command("klik elemen 46", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_460() {
    let (intent, number, text) = nomor("pilih element empat puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 46);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh enam"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_461() {
    let (intent, number, text) = nomor("Aktifkan Elemen 47");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 47"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 47", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_462() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 47");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 47"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 47", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_463() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 47");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 47"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 47", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_464() {
    let (intent, number, text) = nomor("activate element number 47");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 47"));
    assert!(matches!(
        parse_command("activate element number 47", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_465() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_466() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor empat puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_467() {
    let (intent, number, text) = nomor("activate element forty-seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-seven"));
    assert!(matches!(
        parse_command("activate element forty-seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_468() {
    let (intent, number, text) = nomor("activate element number forty seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty seven"
    ));
    assert!(matches!(
        parse_command("activate element number forty seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_469() {
    let (intent, number, text) = nomor("klik elemen 47");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 47"));
    assert!(matches!(
        parse_command("klik elemen 47", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_470() {
    let (intent, number, text) = nomor("pilih element empat puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 47);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh tujuh"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_471() {
    let (intent, number, text) = nomor("Aktifkan Elemen 48");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 48"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 48", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_472() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 48");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 48"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 48", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_473() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 48");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 48"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 48", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_474() {
    let (intent, number, text) = nomor("activate element number 48");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 48"));
    assert!(matches!(
        parse_command("activate element number 48", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_475() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_476() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh delapan"
    ));
    assert!(matches!(
        parse_command(
            "aktifkan elemen nomor empat puluh delapan",
            &BTreeSet::new()
        ),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_477() {
    let (intent, number, text) = nomor("activate element forty-eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-eight"));
    assert!(matches!(
        parse_command("activate element forty-eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_478() {
    let (intent, number, text) = nomor("activate element number forty eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty eight"
    ));
    assert!(matches!(
        parse_command("activate element number forty eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_479() {
    let (intent, number, text) = nomor("klik elemen 48");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 48"));
    assert!(matches!(
        parse_command("klik elemen 48", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_480() {
    let (intent, number, text) = nomor("pilih element empat puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 48);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh delapan"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_481() {
    let (intent, number, text) = nomor("Aktifkan Elemen 49");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 49"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 49", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_482() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 49");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 49"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 49", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_483() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 49");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 49"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 49", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_484() {
    let (intent, number, text) = nomor("activate element number 49");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 49"));
    assert!(matches!(
        parse_command("activate element number 49", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_485() {
    let (intent, number, text) = nomor("aktifkan elemen empat puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen empat puluh sembilan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen empat puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_486() {
    let (intent, number, text) = nomor("aktifkan elemen nomor empat puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor empat puluh sembilan"
    ));
    assert!(matches!(
        parse_command(
            "aktifkan elemen nomor empat puluh sembilan",
            &BTreeSet::new()
        ),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_487() {
    let (intent, number, text) = nomor("activate element forty-nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element forty-nine"));
    assert!(matches!(
        parse_command("activate element forty-nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_488() {
    let (intent, number, text) = nomor("activate element number forty nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number forty nine"
    ));
    assert!(matches!(
        parse_command("activate element number forty nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_489() {
    let (intent, number, text) = nomor("klik elemen 49");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 49"));
    assert!(matches!(
        parse_command("klik elemen 49", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_490() {
    let (intent, number, text) = nomor("pilih element empat puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 49);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element empat puluh sembilan"
    ));
    assert!(matches!(
        parse_command("pilih element empat puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_491() {
    let (intent, number, text) = nomor("Aktifkan Elemen 50");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 50"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 50", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_492() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 50");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 50"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 50", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_493() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 50");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 50"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 50", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_494() {
    let (intent, number, text) = nomor("activate element number 50");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 50"));
    assert!(matches!(
        parse_command("activate element number 50", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_495() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen lima puluh"));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_496() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_497() {
    let (intent, number, text) = nomor("activate element fifty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty"));
    assert!(matches!(
        parse_command("activate element fifty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_498() {
    let (intent, number, text) = nomor("activate element number fifty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number fifty"));
    assert!(matches!(
        parse_command("activate element number fifty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_499() {
    let (intent, number, text) = nomor("klik elemen 50");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 50"));
    assert!(matches!(
        parse_command("klik elemen 50", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_500() {
    let (intent, number, text) = nomor("pilih element lima puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 50);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima puluh"));
    assert!(matches!(
        parse_command("pilih element lima puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_501() {
    let (intent, number, text) = nomor("Aktifkan Elemen 51");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 51"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 51", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_502() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 51");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 51"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 51", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_503() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 51");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 51"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 51", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_504() {
    let (intent, number, text) = nomor("activate element number 51");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 51"));
    assert!(matches!(
        parse_command("activate element number 51", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_505() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_506() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh satu"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_507() {
    let (intent, number, text) = nomor("activate element fifty-one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-one"));
    assert!(matches!(
        parse_command("activate element fifty-one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_508() {
    let (intent, number, text) = nomor("activate element number fifty one");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty one"
    ));
    assert!(matches!(
        parse_command("activate element number fifty one", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_509() {
    let (intent, number, text) = nomor("klik elemen 51");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 51"));
    assert!(matches!(
        parse_command("klik elemen 51", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_510() {
    let (intent, number, text) = nomor("pilih element lima puluh satu");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 51);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima puluh satu"));
    assert!(matches!(
        parse_command("pilih element lima puluh satu", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_511() {
    let (intent, number, text) = nomor("Aktifkan Elemen 52");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 52"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 52", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_512() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 52");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 52"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 52", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_513() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 52");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 52"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 52", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_514() {
    let (intent, number, text) = nomor("activate element number 52");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 52"));
    assert!(matches!(
        parse_command("activate element number 52", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_515() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_516() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh dua"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_517() {
    let (intent, number, text) = nomor("activate element fifty-two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-two"));
    assert!(matches!(
        parse_command("activate element fifty-two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_518() {
    let (intent, number, text) = nomor("activate element number fifty two");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty two"
    ));
    assert!(matches!(
        parse_command("activate element number fifty two", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_519() {
    let (intent, number, text) = nomor("klik elemen 52");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 52"));
    assert!(matches!(
        parse_command("klik elemen 52", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_520() {
    let (intent, number, text) = nomor("pilih element lima puluh dua");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 52);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima puluh dua"));
    assert!(matches!(
        parse_command("pilih element lima puluh dua", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_521() {
    let (intent, number, text) = nomor("Aktifkan Elemen 53");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 53"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 53", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_522() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 53");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 53"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 53", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_523() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 53");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 53"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 53", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_524() {
    let (intent, number, text) = nomor("activate element number 53");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 53"));
    assert!(matches!(
        parse_command("activate element number 53", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_525() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_526() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh tiga"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_527() {
    let (intent, number, text) = nomor("activate element fifty-three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-three"));
    assert!(matches!(
        parse_command("activate element fifty-three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_528() {
    let (intent, number, text) = nomor("activate element number fifty three");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty three"
    ));
    assert!(matches!(
        parse_command("activate element number fifty three", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_529() {
    let (intent, number, text) = nomor("klik elemen 53");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 53"));
    assert!(matches!(
        parse_command("klik elemen 53", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_530() {
    let (intent, number, text) = nomor("pilih element lima puluh tiga");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 53);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima puluh tiga"));
    assert!(matches!(
        parse_command("pilih element lima puluh tiga", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_531() {
    let (intent, number, text) = nomor("Aktifkan Elemen 54");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 54"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 54", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_532() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 54");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 54"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 54", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_533() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 54");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 54"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 54", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_534() {
    let (intent, number, text) = nomor("activate element number 54");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 54"));
    assert!(matches!(
        parse_command("activate element number 54", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_535() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_536() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh empat"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_537() {
    let (intent, number, text) = nomor("activate element fifty-four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-four"));
    assert!(matches!(
        parse_command("activate element fifty-four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_538() {
    let (intent, number, text) = nomor("activate element number fifty four");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty four"
    ));
    assert!(matches!(
        parse_command("activate element number fifty four", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_539() {
    let (intent, number, text) = nomor("klik elemen 54");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 54"));
    assert!(matches!(
        parse_command("klik elemen 54", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_540() {
    let (intent, number, text) = nomor("pilih element lima puluh empat");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 54);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element lima puluh empat"
    ));
    assert!(matches!(
        parse_command("pilih element lima puluh empat", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_541() {
    let (intent, number, text) = nomor("Aktifkan Elemen 55");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 55"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 55", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_542() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 55");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 55"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 55", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_543() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 55");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 55"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 55", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_544() {
    let (intent, number, text) = nomor("activate element number 55");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 55"));
    assert!(matches!(
        parse_command("activate element number 55", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_545() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_546() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh lima"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_547() {
    let (intent, number, text) = nomor("activate element fifty-five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-five"));
    assert!(matches!(
        parse_command("activate element fifty-five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_548() {
    let (intent, number, text) = nomor("activate element number fifty five");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty five"
    ));
    assert!(matches!(
        parse_command("activate element number fifty five", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_549() {
    let (intent, number, text) = nomor("klik elemen 55");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 55"));
    assert!(matches!(
        parse_command("klik elemen 55", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_550() {
    let (intent, number, text) = nomor("pilih element lima puluh lima");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 55);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima puluh lima"));
    assert!(matches!(
        parse_command("pilih element lima puluh lima", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_551() {
    let (intent, number, text) = nomor("Aktifkan Elemen 56");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 56"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 56", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_552() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 56");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 56"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 56", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_553() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 56");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 56"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 56", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_554() {
    let (intent, number, text) = nomor("activate element number 56");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 56"));
    assert!(matches!(
        parse_command("activate element number 56", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_555() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_556() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh enam"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_557() {
    let (intent, number, text) = nomor("activate element fifty-six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-six"));
    assert!(matches!(
        parse_command("activate element fifty-six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_558() {
    let (intent, number, text) = nomor("activate element number fifty six");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty six"
    ));
    assert!(matches!(
        parse_command("activate element number fifty six", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_559() {
    let (intent, number, text) = nomor("klik elemen 56");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 56"));
    assert!(matches!(
        parse_command("klik elemen 56", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_560() {
    let (intent, number, text) = nomor("pilih element lima puluh enam");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 56);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element lima puluh enam"));
    assert!(matches!(
        parse_command("pilih element lima puluh enam", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_561() {
    let (intent, number, text) = nomor("Aktifkan Elemen 57");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 57"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 57", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_562() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 57");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 57"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 57", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_563() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 57");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 57"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 57", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_564() {
    let (intent, number, text) = nomor("activate element number 57");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 57"));
    assert!(matches!(
        parse_command("activate element number 57", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_565() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_566() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh tujuh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_567() {
    let (intent, number, text) = nomor("activate element fifty-seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-seven"));
    assert!(matches!(
        parse_command("activate element fifty-seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_568() {
    let (intent, number, text) = nomor("activate element number fifty seven");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty seven"
    ));
    assert!(matches!(
        parse_command("activate element number fifty seven", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_569() {
    let (intent, number, text) = nomor("klik elemen 57");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 57"));
    assert!(matches!(
        parse_command("klik elemen 57", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_570() {
    let (intent, number, text) = nomor("pilih element lima puluh tujuh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 57);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element lima puluh tujuh"
    ));
    assert!(matches!(
        parse_command("pilih element lima puluh tujuh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_571() {
    let (intent, number, text) = nomor("Aktifkan Elemen 58");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 58"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 58", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_572() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 58");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 58"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 58", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_573() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 58");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 58"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 58", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_574() {
    let (intent, number, text) = nomor("activate element number 58");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 58"));
    assert!(matches!(
        parse_command("activate element number 58", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_575() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_576() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh delapan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor lima puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_577() {
    let (intent, number, text) = nomor("activate element fifty-eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-eight"));
    assert!(matches!(
        parse_command("activate element fifty-eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_578() {
    let (intent, number, text) = nomor("activate element number fifty eight");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty eight"
    ));
    assert!(matches!(
        parse_command("activate element number fifty eight", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_579() {
    let (intent, number, text) = nomor("klik elemen 58");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 58"));
    assert!(matches!(
        parse_command("klik elemen 58", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_580() {
    let (intent, number, text) = nomor("pilih element lima puluh delapan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 58);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element lima puluh delapan"
    ));
    assert!(matches!(
        parse_command("pilih element lima puluh delapan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_581() {
    let (intent, number, text) = nomor("Aktifkan Elemen 59");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 59"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 59", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_582() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 59");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 59"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 59", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_583() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 59");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 59"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 59", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_584() {
    let (intent, number, text) = nomor("activate element number 59");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 59"));
    assert!(matches!(
        parse_command("activate element number 59", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_585() {
    let (intent, number, text) = nomor("aktifkan elemen lima puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen lima puluh sembilan"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen lima puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_586() {
    let (intent, number, text) = nomor("aktifkan elemen nomor lima puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor lima puluh sembilan"
    ));
    assert!(matches!(
        parse_command(
            "aktifkan elemen nomor lima puluh sembilan",
            &BTreeSet::new()
        ),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_587() {
    let (intent, number, text) = nomor("activate element fifty-nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element fifty-nine"));
    assert!(matches!(
        parse_command("activate element fifty-nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_588() {
    let (intent, number, text) = nomor("activate element number fifty nine");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "activate element number fifty nine"
    ));
    assert!(matches!(
        parse_command("activate element number fifty nine", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_589() {
    let (intent, number, text) = nomor("klik elemen 59");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 59"));
    assert!(matches!(
        parse_command("klik elemen 59", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_590() {
    let (intent, number, text) = nomor("pilih element lima puluh sembilan");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 59);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "pilih element lima puluh sembilan"
    ));
    assert!(matches!(
        parse_command("pilih element lima puluh sembilan", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_591() {
    let (intent, number, text) = nomor("Aktifkan Elemen 60");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Elemen 60"));
    assert!(matches!(
        parse_command("Aktifkan Elemen 60", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_592() {
    let (intent, number, text) = nomor("aktifkan elemen nomor 60");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen nomor 60"));
    assert!(matches!(
        parse_command("aktifkan elemen nomor 60", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_593() {
    let (intent, number, text) = nomor("Aktifkan Element Nomor 60");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("Aktifkan Element Nomor 60"));
    assert!(matches!(
        parse_command("Aktifkan Element Nomor 60", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_594() {
    let (intent, number, text) = nomor("activate element number 60");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number 60"));
    assert!(matches!(
        parse_command("activate element number 60", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_595() {
    let (intent, number, text) = nomor("aktifkan elemen enam puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("aktifkan elemen enam puluh"));
    assert!(matches!(
        parse_command("aktifkan elemen enam puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_596() {
    let (intent, number, text) = nomor("aktifkan elemen nomor enam puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command(
        "aktifkan elemen nomor enam puluh"
    ));
    assert!(matches!(
        parse_command("aktifkan elemen nomor enam puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_597() {
    let (intent, number, text) = nomor("activate element sixty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element sixty"));
    assert!(matches!(
        parse_command("activate element sixty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_598() {
    let (intent, number, text) = nomor("activate element number sixty");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("activate element number sixty"));
    assert!(matches!(
        parse_command("activate element number sixty", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_599() {
    let (intent, number, text) = nomor("klik elemen 60");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("klik elemen 60"));
    assert!(matches!(
        parse_command("klik elemen 60", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn aktifkan_600() {
    let (intent, number, text) = nomor("pilih element enam puluh");
    assert_eq!(intent, GroundingIntent::Activate);
    assert_eq!(number, 60);
    assert_eq!(text, None);
    assert!(is_numbered_element_command("pilih element enam puluh"));
    assert!(matches!(
        parse_command("pilih element enam puluh", &BTreeSet::new()),
        Ok(Action::GroundElement { .. })
    ));
}

#[test]
fn isi_601() {
    let (intent, number, text) = nomor("isi elemen 1 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 1);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_602() {
    let (intent, number, text) = nomor("Isi Element Nomor 1 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 1);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_603() {
    let (intent, number, text) = nomor("isi elemen satu dengan satu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 1);
    assert_eq!(text.as_deref(), Some("satu"));
}

#[test]
fn isi_604() {
    let (intent, number, text) = nomor("fill element one with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 1);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_605() {
    let (intent, number, text) = nomor("isi elemen 2 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 2);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_606() {
    let (intent, number, text) = nomor("Isi Element Nomor 2 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 2);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_607() {
    let (intent, number, text) = nomor("isi elemen dua dengan dua");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 2);
    assert_eq!(text.as_deref(), Some("dua"));
}

#[test]
fn isi_608() {
    let (intent, number, text) = nomor("fill element two with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 2);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_609() {
    let (intent, number, text) = nomor("isi elemen 3 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 3);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_610() {
    let (intent, number, text) = nomor("Isi Element Nomor 3 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 3);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_611() {
    let (intent, number, text) = nomor("isi elemen tiga dengan tiga");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 3);
    assert_eq!(text.as_deref(), Some("tiga"));
}

#[test]
fn isi_612() {
    let (intent, number, text) = nomor("fill element three with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 3);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_613() {
    let (intent, number, text) = nomor("isi elemen 4 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 4);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_614() {
    let (intent, number, text) = nomor("Isi Element Nomor 4 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 4);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_615() {
    let (intent, number, text) = nomor("isi elemen empat dengan empat");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 4);
    assert_eq!(text.as_deref(), Some("empat"));
}

#[test]
fn isi_616() {
    let (intent, number, text) = nomor("fill element four with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 4);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_617() {
    let (intent, number, text) = nomor("isi elemen 5 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 5);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_618() {
    let (intent, number, text) = nomor("Isi Element Nomor 5 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 5);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_619() {
    let (intent, number, text) = nomor("isi elemen lima dengan lima");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 5);
    assert_eq!(text.as_deref(), Some("lima"));
}

#[test]
fn isi_620() {
    let (intent, number, text) = nomor("fill element five with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 5);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_621() {
    let (intent, number, text) = nomor("isi elemen 6 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 6);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_622() {
    let (intent, number, text) = nomor("Isi Element Nomor 6 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 6);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_623() {
    let (intent, number, text) = nomor("isi elemen enam dengan enam");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 6);
    assert_eq!(text.as_deref(), Some("enam"));
}

#[test]
fn isi_624() {
    let (intent, number, text) = nomor("fill element six with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 6);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_625() {
    let (intent, number, text) = nomor("isi elemen 7 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 7);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_626() {
    let (intent, number, text) = nomor("Isi Element Nomor 7 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 7);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_627() {
    let (intent, number, text) = nomor("isi elemen tujuh dengan tujuh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 7);
    assert_eq!(text.as_deref(), Some("tujuh"));
}

#[test]
fn isi_628() {
    let (intent, number, text) = nomor("fill element seven with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 7);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_629() {
    let (intent, number, text) = nomor("isi elemen 8 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 8);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_630() {
    let (intent, number, text) = nomor("Isi Element Nomor 8 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 8);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_631() {
    let (intent, number, text) = nomor("isi elemen delapan dengan delapan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 8);
    assert_eq!(text.as_deref(), Some("delapan"));
}

#[test]
fn isi_632() {
    let (intent, number, text) = nomor("fill element eight with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 8);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_633() {
    let (intent, number, text) = nomor("isi elemen 9 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 9);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_634() {
    let (intent, number, text) = nomor("Isi Element Nomor 9 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 9);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_635() {
    let (intent, number, text) = nomor("isi elemen sembilan dengan sembilan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 9);
    assert_eq!(text.as_deref(), Some("sembilan"));
}

#[test]
fn isi_636() {
    let (intent, number, text) = nomor("fill element nine with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 9);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_637() {
    let (intent, number, text) = nomor("isi elemen 10 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 10);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_638() {
    let (intent, number, text) = nomor("Isi Element Nomor 10 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 10);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_639() {
    let (intent, number, text) = nomor("isi elemen sepuluh dengan sepuluh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 10);
    assert_eq!(text.as_deref(), Some("sepuluh"));
}

#[test]
fn isi_640() {
    let (intent, number, text) = nomor("fill element ten with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 10);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_641() {
    let (intent, number, text) = nomor("isi elemen 11 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 11);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_642() {
    let (intent, number, text) = nomor("Isi Element Nomor 11 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 11);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_643() {
    let (intent, number, text) = nomor("isi elemen sebelas dengan sebelas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 11);
    assert_eq!(text.as_deref(), Some("sebelas"));
}

#[test]
fn isi_644() {
    let (intent, number, text) = nomor("fill element eleven with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 11);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_645() {
    let (intent, number, text) = nomor("isi elemen 12 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 12);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_646() {
    let (intent, number, text) = nomor("Isi Element Nomor 12 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 12);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_647() {
    let (intent, number, text) = nomor("isi elemen dua belas dengan dua belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 12);
    assert_eq!(text.as_deref(), Some("dua belas"));
}

#[test]
fn isi_648() {
    let (intent, number, text) = nomor("fill element twelve with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 12);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_649() {
    let (intent, number, text) = nomor("isi elemen 13 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 13);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_650() {
    let (intent, number, text) = nomor("Isi Element Nomor 13 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 13);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_651() {
    let (intent, number, text) = nomor("isi elemen tiga belas dengan tiga belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 13);
    assert_eq!(text.as_deref(), Some("tiga belas"));
}

#[test]
fn isi_652() {
    let (intent, number, text) = nomor("fill element thirteen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 13);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_653() {
    let (intent, number, text) = nomor("isi elemen 14 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 14);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_654() {
    let (intent, number, text) = nomor("Isi Element Nomor 14 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 14);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_655() {
    let (intent, number, text) = nomor("isi elemen empat belas dengan empat belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 14);
    assert_eq!(text.as_deref(), Some("empat belas"));
}

#[test]
fn isi_656() {
    let (intent, number, text) = nomor("fill element fourteen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 14);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_657() {
    let (intent, number, text) = nomor("isi elemen 15 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 15);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_658() {
    let (intent, number, text) = nomor("Isi Element Nomor 15 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 15);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_659() {
    let (intent, number, text) = nomor("isi elemen lima belas dengan lima belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 15);
    assert_eq!(text.as_deref(), Some("lima belas"));
}

#[test]
fn isi_660() {
    let (intent, number, text) = nomor("fill element fifteen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 15);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_661() {
    let (intent, number, text) = nomor("isi elemen 16 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 16);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_662() {
    let (intent, number, text) = nomor("Isi Element Nomor 16 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 16);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_663() {
    let (intent, number, text) = nomor("isi elemen enam belas dengan enam belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 16);
    assert_eq!(text.as_deref(), Some("enam belas"));
}

#[test]
fn isi_664() {
    let (intent, number, text) = nomor("fill element sixteen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 16);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_665() {
    let (intent, number, text) = nomor("isi elemen 17 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 17);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_666() {
    let (intent, number, text) = nomor("Isi Element Nomor 17 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 17);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_667() {
    let (intent, number, text) = nomor("isi elemen tujuh belas dengan tujuh belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 17);
    assert_eq!(text.as_deref(), Some("tujuh belas"));
}

#[test]
fn isi_668() {
    let (intent, number, text) = nomor("fill element seventeen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 17);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_669() {
    let (intent, number, text) = nomor("isi elemen 18 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 18);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_670() {
    let (intent, number, text) = nomor("Isi Element Nomor 18 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 18);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_671() {
    let (intent, number, text) = nomor("isi elemen delapan belas dengan delapan belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 18);
    assert_eq!(text.as_deref(), Some("delapan belas"));
}

#[test]
fn isi_672() {
    let (intent, number, text) = nomor("fill element eighteen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 18);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_673() {
    let (intent, number, text) = nomor("isi elemen 19 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 19);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_674() {
    let (intent, number, text) = nomor("Isi Element Nomor 19 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 19);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_675() {
    let (intent, number, text) = nomor("isi elemen sembilan belas dengan sembilan belas");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 19);
    assert_eq!(text.as_deref(), Some("sembilan belas"));
}

#[test]
fn isi_676() {
    let (intent, number, text) = nomor("fill element nineteen with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 19);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_677() {
    let (intent, number, text) = nomor("isi elemen 20 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 20);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_678() {
    let (intent, number, text) = nomor("Isi Element Nomor 20 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 20);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_679() {
    let (intent, number, text) = nomor("isi elemen dua puluh dengan dua puluh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 20);
    assert_eq!(text.as_deref(), Some("dua puluh"));
}

#[test]
fn isi_680() {
    let (intent, number, text) = nomor("fill element twenty with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 20);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_681() {
    let (intent, number, text) = nomor("isi elemen 21 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 21);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_682() {
    let (intent, number, text) = nomor("Isi Element Nomor 21 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 21);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_683() {
    let (intent, number, text) = nomor("isi elemen dua puluh satu dengan dua puluh satu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 21);
    assert_eq!(text.as_deref(), Some("dua puluh satu"));
}

#[test]
fn isi_684() {
    let (intent, number, text) = nomor("fill element twenty-one with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 21);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_685() {
    let (intent, number, text) = nomor("isi elemen 22 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 22);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_686() {
    let (intent, number, text) = nomor("Isi Element Nomor 22 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 22);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_687() {
    let (intent, number, text) = nomor("isi elemen dua puluh dua dengan dua puluh dua");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 22);
    assert_eq!(text.as_deref(), Some("dua puluh dua"));
}

#[test]
fn isi_688() {
    let (intent, number, text) = nomor("fill element twenty-two with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 22);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_689() {
    let (intent, number, text) = nomor("isi elemen 23 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 23);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_690() {
    let (intent, number, text) = nomor("Isi Element Nomor 23 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 23);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_691() {
    let (intent, number, text) = nomor("isi elemen dua puluh tiga dengan dua puluh tiga");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 23);
    assert_eq!(text.as_deref(), Some("dua puluh tiga"));
}

#[test]
fn isi_692() {
    let (intent, number, text) = nomor("fill element twenty-three with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 23);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_693() {
    let (intent, number, text) = nomor("isi elemen 24 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 24);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_694() {
    let (intent, number, text) = nomor("Isi Element Nomor 24 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 24);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_695() {
    let (intent, number, text) = nomor("isi elemen dua puluh empat dengan dua puluh empat");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 24);
    assert_eq!(text.as_deref(), Some("dua puluh empat"));
}

#[test]
fn isi_696() {
    let (intent, number, text) = nomor("fill element twenty-four with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 24);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_697() {
    let (intent, number, text) = nomor("isi elemen 25 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 25);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_698() {
    let (intent, number, text) = nomor("Isi Element Nomor 25 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 25);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_699() {
    let (intent, number, text) = nomor("isi elemen dua puluh lima dengan dua puluh lima");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 25);
    assert_eq!(text.as_deref(), Some("dua puluh lima"));
}

#[test]
fn isi_700() {
    let (intent, number, text) = nomor("fill element twenty-five with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 25);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_701() {
    let (intent, number, text) = nomor("isi elemen 26 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 26);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_702() {
    let (intent, number, text) = nomor("Isi Element Nomor 26 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 26);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_703() {
    let (intent, number, text) = nomor("isi elemen dua puluh enam dengan dua puluh enam");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 26);
    assert_eq!(text.as_deref(), Some("dua puluh enam"));
}

#[test]
fn isi_704() {
    let (intent, number, text) = nomor("fill element twenty-six with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 26);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_705() {
    let (intent, number, text) = nomor("isi elemen 27 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 27);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_706() {
    let (intent, number, text) = nomor("Isi Element Nomor 27 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 27);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_707() {
    let (intent, number, text) = nomor("isi elemen dua puluh tujuh dengan dua puluh tujuh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 27);
    assert_eq!(text.as_deref(), Some("dua puluh tujuh"));
}

#[test]
fn isi_708() {
    let (intent, number, text) = nomor("fill element twenty-seven with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 27);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_709() {
    let (intent, number, text) = nomor("isi elemen 28 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 28);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_710() {
    let (intent, number, text) = nomor("Isi Element Nomor 28 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 28);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_711() {
    let (intent, number, text) = nomor("isi elemen dua puluh delapan dengan dua puluh delapan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 28);
    assert_eq!(text.as_deref(), Some("dua puluh delapan"));
}

#[test]
fn isi_712() {
    let (intent, number, text) = nomor("fill element twenty-eight with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 28);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_713() {
    let (intent, number, text) = nomor("isi elemen 29 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 29);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_714() {
    let (intent, number, text) = nomor("Isi Element Nomor 29 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 29);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_715() {
    let (intent, number, text) = nomor("isi elemen dua puluh sembilan dengan dua puluh sembilan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 29);
    assert_eq!(text.as_deref(), Some("dua puluh sembilan"));
}

#[test]
fn isi_716() {
    let (intent, number, text) = nomor("fill element twenty-nine with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 29);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_717() {
    let (intent, number, text) = nomor("isi elemen 30 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 30);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_718() {
    let (intent, number, text) = nomor("Isi Element Nomor 30 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 30);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_719() {
    let (intent, number, text) = nomor("isi elemen tiga puluh dengan tiga puluh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 30);
    assert_eq!(text.as_deref(), Some("tiga puluh"));
}

#[test]
fn isi_720() {
    let (intent, number, text) = nomor("fill element thirty with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 30);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_721() {
    let (intent, number, text) = nomor("isi elemen 31 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 31);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_722() {
    let (intent, number, text) = nomor("Isi Element Nomor 31 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 31);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_723() {
    let (intent, number, text) = nomor("isi elemen tiga puluh satu dengan tiga puluh satu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 31);
    assert_eq!(text.as_deref(), Some("tiga puluh satu"));
}

#[test]
fn isi_724() {
    let (intent, number, text) = nomor("fill element thirty-one with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 31);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_725() {
    let (intent, number, text) = nomor("isi elemen 32 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 32);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_726() {
    let (intent, number, text) = nomor("Isi Element Nomor 32 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 32);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_727() {
    let (intent, number, text) = nomor("isi elemen tiga puluh dua dengan tiga puluh dua");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 32);
    assert_eq!(text.as_deref(), Some("tiga puluh dua"));
}

#[test]
fn isi_728() {
    let (intent, number, text) = nomor("fill element thirty-two with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 32);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_729() {
    let (intent, number, text) = nomor("isi elemen 33 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 33);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_730() {
    let (intent, number, text) = nomor("Isi Element Nomor 33 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 33);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_731() {
    let (intent, number, text) = nomor("isi elemen tiga puluh tiga dengan tiga puluh tiga");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 33);
    assert_eq!(text.as_deref(), Some("tiga puluh tiga"));
}

#[test]
fn isi_732() {
    let (intent, number, text) = nomor("fill element thirty-three with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 33);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_733() {
    let (intent, number, text) = nomor("isi elemen 34 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 34);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_734() {
    let (intent, number, text) = nomor("Isi Element Nomor 34 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 34);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_735() {
    let (intent, number, text) = nomor("isi elemen tiga puluh empat dengan tiga puluh empat");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 34);
    assert_eq!(text.as_deref(), Some("tiga puluh empat"));
}

#[test]
fn isi_736() {
    let (intent, number, text) = nomor("fill element thirty-four with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 34);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_737() {
    let (intent, number, text) = nomor("isi elemen 35 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 35);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_738() {
    let (intent, number, text) = nomor("Isi Element Nomor 35 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 35);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_739() {
    let (intent, number, text) = nomor("isi elemen tiga puluh lima dengan tiga puluh lima");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 35);
    assert_eq!(text.as_deref(), Some("tiga puluh lima"));
}

#[test]
fn isi_740() {
    let (intent, number, text) = nomor("fill element thirty-five with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 35);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_741() {
    let (intent, number, text) = nomor("isi elemen 36 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 36);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_742() {
    let (intent, number, text) = nomor("Isi Element Nomor 36 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 36);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_743() {
    let (intent, number, text) = nomor("isi elemen tiga puluh enam dengan tiga puluh enam");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 36);
    assert_eq!(text.as_deref(), Some("tiga puluh enam"));
}

#[test]
fn isi_744() {
    let (intent, number, text) = nomor("fill element thirty-six with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 36);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_745() {
    let (intent, number, text) = nomor("isi elemen 37 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 37);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_746() {
    let (intent, number, text) = nomor("Isi Element Nomor 37 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 37);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_747() {
    let (intent, number, text) = nomor("isi elemen tiga puluh tujuh dengan tiga puluh tujuh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 37);
    assert_eq!(text.as_deref(), Some("tiga puluh tujuh"));
}

#[test]
fn isi_748() {
    let (intent, number, text) = nomor("fill element thirty-seven with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 37);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_749() {
    let (intent, number, text) = nomor("isi elemen 38 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 38);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_750() {
    let (intent, number, text) = nomor("Isi Element Nomor 38 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 38);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_751() {
    let (intent, number, text) = nomor("isi elemen tiga puluh delapan dengan tiga puluh delapan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 38);
    assert_eq!(text.as_deref(), Some("tiga puluh delapan"));
}

#[test]
fn isi_752() {
    let (intent, number, text) = nomor("fill element thirty-eight with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 38);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_753() {
    let (intent, number, text) = nomor("isi elemen 39 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 39);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_754() {
    let (intent, number, text) = nomor("Isi Element Nomor 39 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 39);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_755() {
    let (intent, number, text) = nomor("isi elemen tiga puluh sembilan dengan tiga puluh sembilan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 39);
    assert_eq!(text.as_deref(), Some("tiga puluh sembilan"));
}

#[test]
fn isi_756() {
    let (intent, number, text) = nomor("fill element thirty-nine with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 39);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_757() {
    let (intent, number, text) = nomor("isi elemen 40 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 40);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_758() {
    let (intent, number, text) = nomor("Isi Element Nomor 40 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 40);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_759() {
    let (intent, number, text) = nomor("isi elemen empat puluh dengan empat puluh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 40);
    assert_eq!(text.as_deref(), Some("empat puluh"));
}

#[test]
fn isi_760() {
    let (intent, number, text) = nomor("fill element forty with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 40);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_761() {
    let (intent, number, text) = nomor("isi elemen 41 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 41);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_762() {
    let (intent, number, text) = nomor("Isi Element Nomor 41 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 41);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_763() {
    let (intent, number, text) = nomor("isi elemen empat puluh satu dengan empat puluh satu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 41);
    assert_eq!(text.as_deref(), Some("empat puluh satu"));
}

#[test]
fn isi_764() {
    let (intent, number, text) = nomor("fill element forty-one with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 41);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_765() {
    let (intent, number, text) = nomor("isi elemen 42 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 42);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_766() {
    let (intent, number, text) = nomor("Isi Element Nomor 42 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 42);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_767() {
    let (intent, number, text) = nomor("isi elemen empat puluh dua dengan empat puluh dua");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 42);
    assert_eq!(text.as_deref(), Some("empat puluh dua"));
}

#[test]
fn isi_768() {
    let (intent, number, text) = nomor("fill element forty-two with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 42);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_769() {
    let (intent, number, text) = nomor("isi elemen 43 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 43);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_770() {
    let (intent, number, text) = nomor("Isi Element Nomor 43 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 43);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_771() {
    let (intent, number, text) = nomor("isi elemen empat puluh tiga dengan empat puluh tiga");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 43);
    assert_eq!(text.as_deref(), Some("empat puluh tiga"));
}

#[test]
fn isi_772() {
    let (intent, number, text) = nomor("fill element forty-three with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 43);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_773() {
    let (intent, number, text) = nomor("isi elemen 44 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 44);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_774() {
    let (intent, number, text) = nomor("Isi Element Nomor 44 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 44);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_775() {
    let (intent, number, text) = nomor("isi elemen empat puluh empat dengan empat puluh empat");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 44);
    assert_eq!(text.as_deref(), Some("empat puluh empat"));
}

#[test]
fn isi_776() {
    let (intent, number, text) = nomor("fill element forty-four with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 44);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_777() {
    let (intent, number, text) = nomor("isi elemen 45 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 45);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_778() {
    let (intent, number, text) = nomor("Isi Element Nomor 45 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 45);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_779() {
    let (intent, number, text) = nomor("isi elemen empat puluh lima dengan empat puluh lima");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 45);
    assert_eq!(text.as_deref(), Some("empat puluh lima"));
}

#[test]
fn isi_780() {
    let (intent, number, text) = nomor("fill element forty-five with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 45);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_781() {
    let (intent, number, text) = nomor("isi elemen 46 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 46);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_782() {
    let (intent, number, text) = nomor("Isi Element Nomor 46 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 46);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_783() {
    let (intent, number, text) = nomor("isi elemen empat puluh enam dengan empat puluh enam");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 46);
    assert_eq!(text.as_deref(), Some("empat puluh enam"));
}

#[test]
fn isi_784() {
    let (intent, number, text) = nomor("fill element forty-six with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 46);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_785() {
    let (intent, number, text) = nomor("isi elemen 47 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 47);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_786() {
    let (intent, number, text) = nomor("Isi Element Nomor 47 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 47);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_787() {
    let (intent, number, text) = nomor("isi elemen empat puluh tujuh dengan empat puluh tujuh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 47);
    assert_eq!(text.as_deref(), Some("empat puluh tujuh"));
}

#[test]
fn isi_788() {
    let (intent, number, text) = nomor("fill element forty-seven with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 47);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_789() {
    let (intent, number, text) = nomor("isi elemen 48 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 48);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_790() {
    let (intent, number, text) = nomor("Isi Element Nomor 48 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 48);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_791() {
    let (intent, number, text) = nomor("isi elemen empat puluh delapan dengan empat puluh delapan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 48);
    assert_eq!(text.as_deref(), Some("empat puluh delapan"));
}

#[test]
fn isi_792() {
    let (intent, number, text) = nomor("fill element forty-eight with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 48);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_793() {
    let (intent, number, text) = nomor("isi elemen 49 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 49);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_794() {
    let (intent, number, text) = nomor("Isi Element Nomor 49 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 49);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_795() {
    let (intent, number, text) =
        nomor("isi elemen empat puluh sembilan dengan empat puluh sembilan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 49);
    assert_eq!(text.as_deref(), Some("empat puluh sembilan"));
}

#[test]
fn isi_796() {
    let (intent, number, text) = nomor("fill element forty-nine with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 49);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_797() {
    let (intent, number, text) = nomor("isi elemen 50 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 50);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_798() {
    let (intent, number, text) = nomor("Isi Element Nomor 50 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 50);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_799() {
    let (intent, number, text) = nomor("isi elemen lima puluh dengan lima puluh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 50);
    assert_eq!(text.as_deref(), Some("lima puluh"));
}

#[test]
fn isi_800() {
    let (intent, number, text) = nomor("fill element fifty with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 50);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_801() {
    let (intent, number, text) = nomor("isi elemen 51 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 51);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_802() {
    let (intent, number, text) = nomor("Isi Element Nomor 51 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 51);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_803() {
    let (intent, number, text) = nomor("isi elemen lima puluh satu dengan lima puluh satu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 51);
    assert_eq!(text.as_deref(), Some("lima puluh satu"));
}

#[test]
fn isi_804() {
    let (intent, number, text) = nomor("fill element fifty-one with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 51);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_805() {
    let (intent, number, text) = nomor("isi elemen 52 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 52);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_806() {
    let (intent, number, text) = nomor("Isi Element Nomor 52 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 52);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_807() {
    let (intent, number, text) = nomor("isi elemen lima puluh dua dengan lima puluh dua");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 52);
    assert_eq!(text.as_deref(), Some("lima puluh dua"));
}

#[test]
fn isi_808() {
    let (intent, number, text) = nomor("fill element fifty-two with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 52);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_809() {
    let (intent, number, text) = nomor("isi elemen 53 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 53);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_810() {
    let (intent, number, text) = nomor("Isi Element Nomor 53 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 53);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_811() {
    let (intent, number, text) = nomor("isi elemen lima puluh tiga dengan lima puluh tiga");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 53);
    assert_eq!(text.as_deref(), Some("lima puluh tiga"));
}

#[test]
fn isi_812() {
    let (intent, number, text) = nomor("fill element fifty-three with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 53);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_813() {
    let (intent, number, text) = nomor("isi elemen 54 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 54);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_814() {
    let (intent, number, text) = nomor("Isi Element Nomor 54 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 54);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_815() {
    let (intent, number, text) = nomor("isi elemen lima puluh empat dengan lima puluh empat");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 54);
    assert_eq!(text.as_deref(), Some("lima puluh empat"));
}

#[test]
fn isi_816() {
    let (intent, number, text) = nomor("fill element fifty-four with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 54);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_817() {
    let (intent, number, text) = nomor("isi elemen 55 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 55);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_818() {
    let (intent, number, text) = nomor("Isi Element Nomor 55 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 55);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_819() {
    let (intent, number, text) = nomor("isi elemen lima puluh lima dengan lima puluh lima");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 55);
    assert_eq!(text.as_deref(), Some("lima puluh lima"));
}

#[test]
fn isi_820() {
    let (intent, number, text) = nomor("fill element fifty-five with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 55);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_821() {
    let (intent, number, text) = nomor("isi elemen 56 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 56);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_822() {
    let (intent, number, text) = nomor("Isi Element Nomor 56 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 56);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_823() {
    let (intent, number, text) = nomor("isi elemen lima puluh enam dengan lima puluh enam");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 56);
    assert_eq!(text.as_deref(), Some("lima puluh enam"));
}

#[test]
fn isi_824() {
    let (intent, number, text) = nomor("fill element fifty-six with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 56);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_825() {
    let (intent, number, text) = nomor("isi elemen 57 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 57);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_826() {
    let (intent, number, text) = nomor("Isi Element Nomor 57 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 57);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_827() {
    let (intent, number, text) = nomor("isi elemen lima puluh tujuh dengan lima puluh tujuh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 57);
    assert_eq!(text.as_deref(), Some("lima puluh tujuh"));
}

#[test]
fn isi_828() {
    let (intent, number, text) = nomor("fill element fifty-seven with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 57);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_829() {
    let (intent, number, text) = nomor("isi elemen 58 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 58);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_830() {
    let (intent, number, text) = nomor("Isi Element Nomor 58 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 58);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_831() {
    let (intent, number, text) = nomor("isi elemen lima puluh delapan dengan lima puluh delapan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 58);
    assert_eq!(text.as_deref(), Some("lima puluh delapan"));
}

#[test]
fn isi_832() {
    let (intent, number, text) = nomor("fill element fifty-eight with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 58);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_833() {
    let (intent, number, text) = nomor("isi elemen 59 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 59);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_834() {
    let (intent, number, text) = nomor("Isi Element Nomor 59 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 59);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_835() {
    let (intent, number, text) = nomor("isi elemen lima puluh sembilan dengan lima puluh sembilan");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 59);
    assert_eq!(text.as_deref(), Some("lima puluh sembilan"));
}

#[test]
fn isi_836() {
    let (intent, number, text) = nomor("fill element fifty-nine with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 59);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn isi_837() {
    let (intent, number, text) = nomor("isi elemen 60 dengan halo Bos");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 60);
    assert_eq!(text.as_deref(), Some("halo Bos"));
}

#[test]
fn isi_838() {
    let (intent, number, text) = nomor("Isi Element Nomor 60 dengan kopi dengan susu");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 60);
    assert_eq!(text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn isi_839() {
    let (intent, number, text) = nomor("isi elemen enam puluh dengan enam puluh");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 60);
    assert_eq!(text.as_deref(), Some("enam puluh"));
}

#[test]
fn isi_840() {
    let (intent, number, text) = nomor("fill element sixty with tea with milk");
    assert_eq!(intent, GroundingIntent::Type);
    assert_eq!(number, 60);
    assert_eq!(text.as_deref(), Some("tea with milk"));
}

#[test]
fn snapshot_841() {
    let desc = parse_grounding_command("aktifkan elemen 1 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 1);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_842() {
    let desc = parse_grounding_command("aktifkan elemen 2 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 2);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_843() {
    let desc = parse_grounding_command("aktifkan elemen 3 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 3);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_844() {
    let desc = parse_grounding_command("aktifkan elemen 4 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 4);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_845() {
    let desc = parse_grounding_command("aktifkan elemen 5 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 5);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_846() {
    let desc = parse_grounding_command("aktifkan elemen 6 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 6);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_847() {
    let desc = parse_grounding_command("aktifkan elemen 7 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 7);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_848() {
    let desc = parse_grounding_command("aktifkan elemen 8 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 8);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_849() {
    let desc = parse_grounding_command("aktifkan elemen 9 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 9);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_850() {
    let desc = parse_grounding_command("aktifkan elemen 10 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 10);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_851() {
    let desc = parse_grounding_command("aktifkan elemen 11 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 11);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_852() {
    let desc = parse_grounding_command("aktifkan elemen 12 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 12);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_853() {
    let desc = parse_grounding_command("aktifkan elemen 13 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 13);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_854() {
    let desc = parse_grounding_command("aktifkan elemen 14 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 14);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_855() {
    let desc = parse_grounding_command("aktifkan elemen 15 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 15);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_856() {
    let desc = parse_grounding_command("aktifkan elemen 16 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 16);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_857() {
    let desc = parse_grounding_command("aktifkan elemen 17 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 17);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_858() {
    let desc = parse_grounding_command("aktifkan elemen 18 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 18);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_859() {
    let desc = parse_grounding_command("aktifkan elemen 19 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 19);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_860() {
    let desc = parse_grounding_command("aktifkan elemen 20 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 20);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_861() {
    let desc = parse_grounding_command("aktifkan elemen 21 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 21);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_862() {
    let desc = parse_grounding_command("aktifkan elemen 22 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 22);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_863() {
    let desc = parse_grounding_command("aktifkan elemen 23 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 23);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_864() {
    let desc = parse_grounding_command("aktifkan elemen 24 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 24);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_865() {
    let desc = parse_grounding_command("aktifkan elemen 25 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 25);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_866() {
    let desc = parse_grounding_command("aktifkan elemen 26 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 26);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_867() {
    let desc = parse_grounding_command("aktifkan elemen 27 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 27);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_868() {
    let desc = parse_grounding_command("aktifkan elemen 28 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 28);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_869() {
    let desc = parse_grounding_command("aktifkan elemen 29 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 29);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_870() {
    let desc = parse_grounding_command("aktifkan elemen 30 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 30);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_871() {
    let desc = parse_grounding_command("aktifkan elemen 31 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 31);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_872() {
    let desc = parse_grounding_command("aktifkan elemen 32 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 32);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_873() {
    let desc = parse_grounding_command("aktifkan elemen 33 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 33);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_874() {
    let desc = parse_grounding_command("aktifkan elemen 34 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 34);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_875() {
    let desc = parse_grounding_command("aktifkan elemen 35 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 35);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_876() {
    let desc = parse_grounding_command("aktifkan elemen 36 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 36);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_877() {
    let desc = parse_grounding_command("aktifkan elemen 37 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 37);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_878() {
    let desc = parse_grounding_command("aktifkan elemen 38 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 38);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_879() {
    let desc = parse_grounding_command("aktifkan elemen 39 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 39);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_880() {
    let desc = parse_grounding_command("aktifkan elemen 40 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 40);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_881() {
    let desc = parse_grounding_command("aktifkan elemen 41 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 41);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_882() {
    let desc = parse_grounding_command("aktifkan elemen 42 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 42);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_883() {
    let desc = parse_grounding_command("aktifkan elemen 43 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 43);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_884() {
    let desc = parse_grounding_command("aktifkan elemen 44 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 44);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_885() {
    let desc = parse_grounding_command("aktifkan elemen 45 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 45);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_886() {
    let desc = parse_grounding_command("aktifkan elemen 46 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 46);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_887() {
    let desc = parse_grounding_command("aktifkan elemen 47 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 47);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_888() {
    let desc = parse_grounding_command("aktifkan elemen 48 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 48);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_889() {
    let desc = parse_grounding_command("aktifkan elemen 49 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 49);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_890() {
    let desc = parse_grounding_command("aktifkan elemen 50 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 50);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_891() {
    let desc = parse_grounding_command("aktifkan elemen 51 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 51);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_892() {
    let desc = parse_grounding_command("aktifkan elemen 52 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 52);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_893() {
    let desc = parse_grounding_command("aktifkan elemen 53 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 53);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_894() {
    let desc = parse_grounding_command("aktifkan elemen 54 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 54);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_895() {
    let desc = parse_grounding_command("aktifkan elemen 55 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 55);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_896() {
    let desc = parse_grounding_command("aktifkan elemen 56 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 56);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_897() {
    let desc = parse_grounding_command("aktifkan elemen 57 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 57);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_898() {
    let desc = parse_grounding_command("aktifkan elemen 58 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 58);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_899() {
    let desc = parse_grounding_command("aktifkan elemen 59 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 59);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn snapshot_900() {
    let desc = parse_grounding_command("aktifkan elemen 60 snapshot abcdef0123456789")
        .unwrap()
        .unwrap();
    let numbered = desc.numbered.unwrap();
    assert_eq!(numbered.number, 60);
    assert_eq!(numbered.snapshot, "abcdef0123456789");
}

#[test]
fn cacat_901() {
    assert!(
        is_numbered_element_command("aktifkan elemen"),
        "aktifkan elemen"
    );
    assert!(
        parse_command("aktifkan elemen", &BTreeSet::new()).is_err(),
        "aktifkan elemen"
    );
}

#[test]
fn cacat_902() {
    assert!(
        is_numbered_element_command("aktifkan elemen nomor"),
        "aktifkan elemen nomor"
    );
    assert!(
        parse_command("aktifkan elemen nomor", &BTreeSet::new()).is_err(),
        "aktifkan elemen nomor"
    );
}

#[test]
fn cacat_903() {
    assert!(is_numbered_element_command("isi elemen"), "isi elemen");
    assert!(
        parse_command("isi elemen", &BTreeSet::new()).is_err(),
        "isi elemen"
    );
}

#[test]
fn cacat_904() {
    assert!(
        is_numbered_element_command("isi elemen dengan halo"),
        "isi elemen dengan halo"
    );
    assert!(
        parse_command("isi elemen dengan halo", &BTreeSet::new()).is_err(),
        "isi elemen dengan halo"
    );
}

#[test]
fn cacat_905() {
    assert!(
        is_numbered_element_command("aktifkan elemen 0"),
        "aktifkan elemen 0"
    );
    assert!(
        parse_command("aktifkan elemen 0", &BTreeSet::new()).is_err(),
        "aktifkan elemen 0"
    );
}

#[test]
fn cacat_906() {
    assert!(
        is_numbered_element_command("aktifkan elemen nol"),
        "aktifkan elemen nol"
    );
    assert!(
        parse_command("aktifkan elemen nol", &BTreeSet::new()).is_err(),
        "aktifkan elemen nol"
    );
}

#[test]
fn cacat_907() {
    assert!(
        is_numbered_element_command("activate element zero"),
        "activate element zero"
    );
    assert!(
        parse_command("activate element zero", &BTreeSet::new()).is_err(),
        "activate element zero"
    );
}

#[test]
fn cacat_908() {
    assert!(
        is_numbered_element_command("aktifkan elemen 61"),
        "aktifkan elemen 61"
    );
    assert!(
        parse_command("aktifkan elemen 61", &BTreeSet::new()).is_err(),
        "aktifkan elemen 61"
    );
}

#[test]
fn cacat_909() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh satu"),
        "aktifkan elemen enam puluh satu"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh satu", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh satu"
    );
}

#[test]
fn cacat_910() {
    assert!(
        is_numbered_element_command("activate element sixty-one"),
        "activate element sixty-one"
    );
    assert!(
        parse_command("activate element sixty-one", &BTreeSet::new()).is_err(),
        "activate element sixty-one"
    );
}

#[test]
fn cacat_911() {
    assert!(
        is_numbered_element_command("aktifkan elemen 62"),
        "aktifkan elemen 62"
    );
    assert!(
        parse_command("aktifkan elemen 62", &BTreeSet::new()).is_err(),
        "aktifkan elemen 62"
    );
}

#[test]
fn cacat_912() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh dua"),
        "aktifkan elemen enam puluh dua"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh dua", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh dua"
    );
}

#[test]
fn cacat_913() {
    assert!(
        is_numbered_element_command("activate element sixty-two"),
        "activate element sixty-two"
    );
    assert!(
        parse_command("activate element sixty-two", &BTreeSet::new()).is_err(),
        "activate element sixty-two"
    );
}

#[test]
fn cacat_914() {
    assert!(
        is_numbered_element_command("aktifkan elemen 63"),
        "aktifkan elemen 63"
    );
    assert!(
        parse_command("aktifkan elemen 63", &BTreeSet::new()).is_err(),
        "aktifkan elemen 63"
    );
}

#[test]
fn cacat_915() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh tiga"),
        "aktifkan elemen enam puluh tiga"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh tiga", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh tiga"
    );
}

#[test]
fn cacat_916() {
    assert!(
        is_numbered_element_command("activate element sixty-three"),
        "activate element sixty-three"
    );
    assert!(
        parse_command("activate element sixty-three", &BTreeSet::new()).is_err(),
        "activate element sixty-three"
    );
}

#[test]
fn cacat_917() {
    assert!(
        is_numbered_element_command("aktifkan elemen 64"),
        "aktifkan elemen 64"
    );
    assert!(
        parse_command("aktifkan elemen 64", &BTreeSet::new()).is_err(),
        "aktifkan elemen 64"
    );
}

#[test]
fn cacat_918() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh empat"),
        "aktifkan elemen enam puluh empat"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh empat", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh empat"
    );
}

#[test]
fn cacat_919() {
    assert!(
        is_numbered_element_command("activate element sixty-four"),
        "activate element sixty-four"
    );
    assert!(
        parse_command("activate element sixty-four", &BTreeSet::new()).is_err(),
        "activate element sixty-four"
    );
}

#[test]
fn cacat_920() {
    assert!(
        is_numbered_element_command("aktifkan elemen 65"),
        "aktifkan elemen 65"
    );
    assert!(
        parse_command("aktifkan elemen 65", &BTreeSet::new()).is_err(),
        "aktifkan elemen 65"
    );
}

#[test]
fn cacat_921() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh lima"),
        "aktifkan elemen enam puluh lima"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh lima", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh lima"
    );
}

#[test]
fn cacat_922() {
    assert!(
        is_numbered_element_command("activate element sixty-five"),
        "activate element sixty-five"
    );
    assert!(
        parse_command("activate element sixty-five", &BTreeSet::new()).is_err(),
        "activate element sixty-five"
    );
}

#[test]
fn cacat_923() {
    assert!(
        is_numbered_element_command("aktifkan elemen 66"),
        "aktifkan elemen 66"
    );
    assert!(
        parse_command("aktifkan elemen 66", &BTreeSet::new()).is_err(),
        "aktifkan elemen 66"
    );
}

#[test]
fn cacat_924() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh enam"),
        "aktifkan elemen enam puluh enam"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh enam", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh enam"
    );
}

#[test]
fn cacat_925() {
    assert!(
        is_numbered_element_command("activate element sixty-six"),
        "activate element sixty-six"
    );
    assert!(
        parse_command("activate element sixty-six", &BTreeSet::new()).is_err(),
        "activate element sixty-six"
    );
}

#[test]
fn cacat_926() {
    assert!(
        is_numbered_element_command("aktifkan elemen 67"),
        "aktifkan elemen 67"
    );
    assert!(
        parse_command("aktifkan elemen 67", &BTreeSet::new()).is_err(),
        "aktifkan elemen 67"
    );
}

#[test]
fn cacat_927() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh tujuh"),
        "aktifkan elemen enam puluh tujuh"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh tujuh", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh tujuh"
    );
}

#[test]
fn cacat_928() {
    assert!(
        is_numbered_element_command("activate element sixty-seven"),
        "activate element sixty-seven"
    );
    assert!(
        parse_command("activate element sixty-seven", &BTreeSet::new()).is_err(),
        "activate element sixty-seven"
    );
}

#[test]
fn cacat_929() {
    assert!(
        is_numbered_element_command("aktifkan elemen 68"),
        "aktifkan elemen 68"
    );
    assert!(
        parse_command("aktifkan elemen 68", &BTreeSet::new()).is_err(),
        "aktifkan elemen 68"
    );
}

#[test]
fn cacat_930() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh delapan"),
        "aktifkan elemen enam puluh delapan"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh delapan", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh delapan"
    );
}

#[test]
fn cacat_931() {
    assert!(
        is_numbered_element_command("activate element sixty-eight"),
        "activate element sixty-eight"
    );
    assert!(
        parse_command("activate element sixty-eight", &BTreeSet::new()).is_err(),
        "activate element sixty-eight"
    );
}

#[test]
fn cacat_932() {
    assert!(
        is_numbered_element_command("aktifkan elemen 69"),
        "aktifkan elemen 69"
    );
    assert!(
        parse_command("aktifkan elemen 69", &BTreeSet::new()).is_err(),
        "aktifkan elemen 69"
    );
}

#[test]
fn cacat_933() {
    assert!(
        is_numbered_element_command("aktifkan elemen enam puluh sembilan"),
        "aktifkan elemen enam puluh sembilan"
    );
    assert!(
        parse_command("aktifkan elemen enam puluh sembilan", &BTreeSet::new()).is_err(),
        "aktifkan elemen enam puluh sembilan"
    );
}

#[test]
fn cacat_934() {
    assert!(
        is_numbered_element_command("activate element sixty-nine"),
        "activate element sixty-nine"
    );
    assert!(
        parse_command("activate element sixty-nine", &BTreeSet::new()).is_err(),
        "activate element sixty-nine"
    );
}

#[test]
fn cacat_935() {
    assert!(
        is_numbered_element_command("aktifkan elemen 70"),
        "aktifkan elemen 70"
    );
    assert!(
        parse_command("aktifkan elemen 70", &BTreeSet::new()).is_err(),
        "aktifkan elemen 70"
    );
}

#[test]
fn cacat_936() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh"),
        "aktifkan elemen tujuh puluh"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh"
    );
}

#[test]
fn cacat_937() {
    assert!(
        is_numbered_element_command("activate element seventy"),
        "activate element seventy"
    );
    assert!(
        parse_command("activate element seventy", &BTreeSet::new()).is_err(),
        "activate element seventy"
    );
}

#[test]
fn cacat_938() {
    assert!(
        is_numbered_element_command("aktifkan elemen 71"),
        "aktifkan elemen 71"
    );
    assert!(
        parse_command("aktifkan elemen 71", &BTreeSet::new()).is_err(),
        "aktifkan elemen 71"
    );
}

#[test]
fn cacat_939() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh satu"),
        "aktifkan elemen tujuh puluh satu"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh satu", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh satu"
    );
}

#[test]
fn cacat_940() {
    assert!(
        is_numbered_element_command("activate element seventy-one"),
        "activate element seventy-one"
    );
    assert!(
        parse_command("activate element seventy-one", &BTreeSet::new()).is_err(),
        "activate element seventy-one"
    );
}

#[test]
fn cacat_941() {
    assert!(
        is_numbered_element_command("aktifkan elemen 72"),
        "aktifkan elemen 72"
    );
    assert!(
        parse_command("aktifkan elemen 72", &BTreeSet::new()).is_err(),
        "aktifkan elemen 72"
    );
}

#[test]
fn cacat_942() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh dua"),
        "aktifkan elemen tujuh puluh dua"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh dua", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh dua"
    );
}

#[test]
fn cacat_943() {
    assert!(
        is_numbered_element_command("activate element seventy-two"),
        "activate element seventy-two"
    );
    assert!(
        parse_command("activate element seventy-two", &BTreeSet::new()).is_err(),
        "activate element seventy-two"
    );
}

#[test]
fn cacat_944() {
    assert!(
        is_numbered_element_command("aktifkan elemen 73"),
        "aktifkan elemen 73"
    );
    assert!(
        parse_command("aktifkan elemen 73", &BTreeSet::new()).is_err(),
        "aktifkan elemen 73"
    );
}

#[test]
fn cacat_945() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh tiga"),
        "aktifkan elemen tujuh puluh tiga"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh tiga", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh tiga"
    );
}

#[test]
fn cacat_946() {
    assert!(
        is_numbered_element_command("activate element seventy-three"),
        "activate element seventy-three"
    );
    assert!(
        parse_command("activate element seventy-three", &BTreeSet::new()).is_err(),
        "activate element seventy-three"
    );
}

#[test]
fn cacat_947() {
    assert!(
        is_numbered_element_command("aktifkan elemen 74"),
        "aktifkan elemen 74"
    );
    assert!(
        parse_command("aktifkan elemen 74", &BTreeSet::new()).is_err(),
        "aktifkan elemen 74"
    );
}

#[test]
fn cacat_948() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh empat"),
        "aktifkan elemen tujuh puluh empat"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh empat", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh empat"
    );
}

#[test]
fn cacat_949() {
    assert!(
        is_numbered_element_command("activate element seventy-four"),
        "activate element seventy-four"
    );
    assert!(
        parse_command("activate element seventy-four", &BTreeSet::new()).is_err(),
        "activate element seventy-four"
    );
}

#[test]
fn cacat_950() {
    assert!(
        is_numbered_element_command("aktifkan elemen 75"),
        "aktifkan elemen 75"
    );
    assert!(
        parse_command("aktifkan elemen 75", &BTreeSet::new()).is_err(),
        "aktifkan elemen 75"
    );
}

#[test]
fn cacat_951() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh lima"),
        "aktifkan elemen tujuh puluh lima"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh lima", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh lima"
    );
}

#[test]
fn cacat_952() {
    assert!(
        is_numbered_element_command("activate element seventy-five"),
        "activate element seventy-five"
    );
    assert!(
        parse_command("activate element seventy-five", &BTreeSet::new()).is_err(),
        "activate element seventy-five"
    );
}

#[test]
fn cacat_953() {
    assert!(
        is_numbered_element_command("aktifkan elemen 76"),
        "aktifkan elemen 76"
    );
    assert!(
        parse_command("aktifkan elemen 76", &BTreeSet::new()).is_err(),
        "aktifkan elemen 76"
    );
}

#[test]
fn cacat_954() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh enam"),
        "aktifkan elemen tujuh puluh enam"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh enam", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh enam"
    );
}

#[test]
fn cacat_955() {
    assert!(
        is_numbered_element_command("activate element seventy-six"),
        "activate element seventy-six"
    );
    assert!(
        parse_command("activate element seventy-six", &BTreeSet::new()).is_err(),
        "activate element seventy-six"
    );
}

#[test]
fn cacat_956() {
    assert!(
        is_numbered_element_command("aktifkan elemen 77"),
        "aktifkan elemen 77"
    );
    assert!(
        parse_command("aktifkan elemen 77", &BTreeSet::new()).is_err(),
        "aktifkan elemen 77"
    );
}

#[test]
fn cacat_957() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh tujuh"),
        "aktifkan elemen tujuh puluh tujuh"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh tujuh", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh tujuh"
    );
}

#[test]
fn cacat_958() {
    assert!(
        is_numbered_element_command("activate element seventy-seven"),
        "activate element seventy-seven"
    );
    assert!(
        parse_command("activate element seventy-seven", &BTreeSet::new()).is_err(),
        "activate element seventy-seven"
    );
}

#[test]
fn cacat_959() {
    assert!(
        is_numbered_element_command("aktifkan elemen 78"),
        "aktifkan elemen 78"
    );
    assert!(
        parse_command("aktifkan elemen 78", &BTreeSet::new()).is_err(),
        "aktifkan elemen 78"
    );
}

#[test]
fn cacat_960() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh delapan"),
        "aktifkan elemen tujuh puluh delapan"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh delapan", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh delapan"
    );
}

#[test]
fn cacat_961() {
    assert!(
        is_numbered_element_command("activate element seventy-eight"),
        "activate element seventy-eight"
    );
    assert!(
        parse_command("activate element seventy-eight", &BTreeSet::new()).is_err(),
        "activate element seventy-eight"
    );
}

#[test]
fn cacat_962() {
    assert!(
        is_numbered_element_command("aktifkan elemen 79"),
        "aktifkan elemen 79"
    );
    assert!(
        parse_command("aktifkan elemen 79", &BTreeSet::new()).is_err(),
        "aktifkan elemen 79"
    );
}

#[test]
fn cacat_963() {
    assert!(
        is_numbered_element_command("aktifkan elemen tujuh puluh sembilan"),
        "aktifkan elemen tujuh puluh sembilan"
    );
    assert!(
        parse_command("aktifkan elemen tujuh puluh sembilan", &BTreeSet::new()).is_err(),
        "aktifkan elemen tujuh puluh sembilan"
    );
}

#[test]
fn cacat_964() {
    assert!(
        is_numbered_element_command("activate element seventy-nine"),
        "activate element seventy-nine"
    );
    assert!(
        parse_command("activate element seventy-nine", &BTreeSet::new()).is_err(),
        "activate element seventy-nine"
    );
}

#[test]
fn cacat_965() {
    assert!(
        is_numbered_element_command("aktifkan elemen 80"),
        "aktifkan elemen 80"
    );
    assert!(
        parse_command("aktifkan elemen 80", &BTreeSet::new()).is_err(),
        "aktifkan elemen 80"
    );
}

#[test]
fn cacat_966() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh"),
        "aktifkan elemen delapan puluh"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh"
    );
}

#[test]
fn cacat_967() {
    assert!(
        is_numbered_element_command("activate element eighty"),
        "activate element eighty"
    );
    assert!(
        parse_command("activate element eighty", &BTreeSet::new()).is_err(),
        "activate element eighty"
    );
}

#[test]
fn cacat_968() {
    assert!(
        is_numbered_element_command("aktifkan elemen 81"),
        "aktifkan elemen 81"
    );
    assert!(
        parse_command("aktifkan elemen 81", &BTreeSet::new()).is_err(),
        "aktifkan elemen 81"
    );
}

#[test]
fn cacat_969() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh satu"),
        "aktifkan elemen delapan puluh satu"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh satu", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh satu"
    );
}

#[test]
fn cacat_970() {
    assert!(
        is_numbered_element_command("activate element eighty-one"),
        "activate element eighty-one"
    );
    assert!(
        parse_command("activate element eighty-one", &BTreeSet::new()).is_err(),
        "activate element eighty-one"
    );
}

#[test]
fn cacat_971() {
    assert!(
        is_numbered_element_command("aktifkan elemen 82"),
        "aktifkan elemen 82"
    );
    assert!(
        parse_command("aktifkan elemen 82", &BTreeSet::new()).is_err(),
        "aktifkan elemen 82"
    );
}

#[test]
fn cacat_972() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh dua"),
        "aktifkan elemen delapan puluh dua"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh dua", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh dua"
    );
}

#[test]
fn cacat_973() {
    assert!(
        is_numbered_element_command("activate element eighty-two"),
        "activate element eighty-two"
    );
    assert!(
        parse_command("activate element eighty-two", &BTreeSet::new()).is_err(),
        "activate element eighty-two"
    );
}

#[test]
fn cacat_974() {
    assert!(
        is_numbered_element_command("aktifkan elemen 83"),
        "aktifkan elemen 83"
    );
    assert!(
        parse_command("aktifkan elemen 83", &BTreeSet::new()).is_err(),
        "aktifkan elemen 83"
    );
}

#[test]
fn cacat_975() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh tiga"),
        "aktifkan elemen delapan puluh tiga"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh tiga", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh tiga"
    );
}

#[test]
fn cacat_976() {
    assert!(
        is_numbered_element_command("activate element eighty-three"),
        "activate element eighty-three"
    );
    assert!(
        parse_command("activate element eighty-three", &BTreeSet::new()).is_err(),
        "activate element eighty-three"
    );
}

#[test]
fn cacat_977() {
    assert!(
        is_numbered_element_command("aktifkan elemen 84"),
        "aktifkan elemen 84"
    );
    assert!(
        parse_command("aktifkan elemen 84", &BTreeSet::new()).is_err(),
        "aktifkan elemen 84"
    );
}

#[test]
fn cacat_978() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh empat"),
        "aktifkan elemen delapan puluh empat"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh empat", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh empat"
    );
}

#[test]
fn cacat_979() {
    assert!(
        is_numbered_element_command("activate element eighty-four"),
        "activate element eighty-four"
    );
    assert!(
        parse_command("activate element eighty-four", &BTreeSet::new()).is_err(),
        "activate element eighty-four"
    );
}

#[test]
fn cacat_980() {
    assert!(
        is_numbered_element_command("aktifkan elemen 85"),
        "aktifkan elemen 85"
    );
    assert!(
        parse_command("aktifkan elemen 85", &BTreeSet::new()).is_err(),
        "aktifkan elemen 85"
    );
}

#[test]
fn cacat_981() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh lima"),
        "aktifkan elemen delapan puluh lima"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh lima", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh lima"
    );
}

#[test]
fn cacat_982() {
    assert!(
        is_numbered_element_command("activate element eighty-five"),
        "activate element eighty-five"
    );
    assert!(
        parse_command("activate element eighty-five", &BTreeSet::new()).is_err(),
        "activate element eighty-five"
    );
}

#[test]
fn cacat_983() {
    assert!(
        is_numbered_element_command("aktifkan elemen 86"),
        "aktifkan elemen 86"
    );
    assert!(
        parse_command("aktifkan elemen 86", &BTreeSet::new()).is_err(),
        "aktifkan elemen 86"
    );
}

#[test]
fn cacat_984() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh enam"),
        "aktifkan elemen delapan puluh enam"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh enam", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh enam"
    );
}

#[test]
fn cacat_985() {
    assert!(
        is_numbered_element_command("activate element eighty-six"),
        "activate element eighty-six"
    );
    assert!(
        parse_command("activate element eighty-six", &BTreeSet::new()).is_err(),
        "activate element eighty-six"
    );
}

#[test]
fn cacat_986() {
    assert!(
        is_numbered_element_command("aktifkan elemen 87"),
        "aktifkan elemen 87"
    );
    assert!(
        parse_command("aktifkan elemen 87", &BTreeSet::new()).is_err(),
        "aktifkan elemen 87"
    );
}

#[test]
fn cacat_987() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh tujuh"),
        "aktifkan elemen delapan puluh tujuh"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh tujuh", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh tujuh"
    );
}

#[test]
fn cacat_988() {
    assert!(
        is_numbered_element_command("activate element eighty-seven"),
        "activate element eighty-seven"
    );
    assert!(
        parse_command("activate element eighty-seven", &BTreeSet::new()).is_err(),
        "activate element eighty-seven"
    );
}

#[test]
fn cacat_989() {
    assert!(
        is_numbered_element_command("aktifkan elemen 88"),
        "aktifkan elemen 88"
    );
    assert!(
        parse_command("aktifkan elemen 88", &BTreeSet::new()).is_err(),
        "aktifkan elemen 88"
    );
}

#[test]
fn cacat_990() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh delapan"),
        "aktifkan elemen delapan puluh delapan"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh delapan", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh delapan"
    );
}

#[test]
fn cacat_991() {
    assert!(
        is_numbered_element_command("activate element eighty-eight"),
        "activate element eighty-eight"
    );
    assert!(
        parse_command("activate element eighty-eight", &BTreeSet::new()).is_err(),
        "activate element eighty-eight"
    );
}

#[test]
fn cacat_992() {
    assert!(
        is_numbered_element_command("aktifkan elemen 89"),
        "aktifkan elemen 89"
    );
    assert!(
        parse_command("aktifkan elemen 89", &BTreeSet::new()).is_err(),
        "aktifkan elemen 89"
    );
}

#[test]
fn cacat_993() {
    assert!(
        is_numbered_element_command("aktifkan elemen delapan puluh sembilan"),
        "aktifkan elemen delapan puluh sembilan"
    );
    assert!(
        parse_command("aktifkan elemen delapan puluh sembilan", &BTreeSet::new()).is_err(),
        "aktifkan elemen delapan puluh sembilan"
    );
}

#[test]
fn cacat_994() {
    assert!(
        is_numbered_element_command("activate element eighty-nine"),
        "activate element eighty-nine"
    );
    assert!(
        parse_command("activate element eighty-nine", &BTreeSet::new()).is_err(),
        "activate element eighty-nine"
    );
}

#[test]
fn cacat_995() {
    assert!(
        is_numbered_element_command("aktifkan elemen 90"),
        "aktifkan elemen 90"
    );
    assert!(
        parse_command("aktifkan elemen 90", &BTreeSet::new()).is_err(),
        "aktifkan elemen 90"
    );
}

#[test]
fn cacat_996() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh"),
        "aktifkan elemen sembilan puluh"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh"
    );
}

#[test]
fn cacat_997() {
    assert!(
        is_numbered_element_command("activate element ninety"),
        "activate element ninety"
    );
    assert!(
        parse_command("activate element ninety", &BTreeSet::new()).is_err(),
        "activate element ninety"
    );
}

#[test]
fn cacat_998() {
    assert!(
        is_numbered_element_command("aktifkan elemen 91"),
        "aktifkan elemen 91"
    );
    assert!(
        parse_command("aktifkan elemen 91", &BTreeSet::new()).is_err(),
        "aktifkan elemen 91"
    );
}

#[test]
fn cacat_999() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh satu"),
        "aktifkan elemen sembilan puluh satu"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh satu", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh satu"
    );
}

#[test]
fn cacat_1000() {
    assert!(
        is_numbered_element_command("activate element ninety-one"),
        "activate element ninety-one"
    );
    assert!(
        parse_command("activate element ninety-one", &BTreeSet::new()).is_err(),
        "activate element ninety-one"
    );
}

#[test]
fn cacat_1001() {
    assert!(
        is_numbered_element_command("aktifkan elemen 92"),
        "aktifkan elemen 92"
    );
    assert!(
        parse_command("aktifkan elemen 92", &BTreeSet::new()).is_err(),
        "aktifkan elemen 92"
    );
}

#[test]
fn cacat_1002() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh dua"),
        "aktifkan elemen sembilan puluh dua"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh dua", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh dua"
    );
}

#[test]
fn cacat_1003() {
    assert!(
        is_numbered_element_command("activate element ninety-two"),
        "activate element ninety-two"
    );
    assert!(
        parse_command("activate element ninety-two", &BTreeSet::new()).is_err(),
        "activate element ninety-two"
    );
}

#[test]
fn cacat_1004() {
    assert!(
        is_numbered_element_command("aktifkan elemen 93"),
        "aktifkan elemen 93"
    );
    assert!(
        parse_command("aktifkan elemen 93", &BTreeSet::new()).is_err(),
        "aktifkan elemen 93"
    );
}

#[test]
fn cacat_1005() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh tiga"),
        "aktifkan elemen sembilan puluh tiga"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh tiga", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh tiga"
    );
}

#[test]
fn cacat_1006() {
    assert!(
        is_numbered_element_command("activate element ninety-three"),
        "activate element ninety-three"
    );
    assert!(
        parse_command("activate element ninety-three", &BTreeSet::new()).is_err(),
        "activate element ninety-three"
    );
}

#[test]
fn cacat_1007() {
    assert!(
        is_numbered_element_command("aktifkan elemen 94"),
        "aktifkan elemen 94"
    );
    assert!(
        parse_command("aktifkan elemen 94", &BTreeSet::new()).is_err(),
        "aktifkan elemen 94"
    );
}

#[test]
fn cacat_1008() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh empat"),
        "aktifkan elemen sembilan puluh empat"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh empat", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh empat"
    );
}

#[test]
fn cacat_1009() {
    assert!(
        is_numbered_element_command("activate element ninety-four"),
        "activate element ninety-four"
    );
    assert!(
        parse_command("activate element ninety-four", &BTreeSet::new()).is_err(),
        "activate element ninety-four"
    );
}

#[test]
fn cacat_1010() {
    assert!(
        is_numbered_element_command("aktifkan elemen 95"),
        "aktifkan elemen 95"
    );
    assert!(
        parse_command("aktifkan elemen 95", &BTreeSet::new()).is_err(),
        "aktifkan elemen 95"
    );
}

#[test]
fn cacat_1011() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh lima"),
        "aktifkan elemen sembilan puluh lima"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh lima", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh lima"
    );
}

#[test]
fn cacat_1012() {
    assert!(
        is_numbered_element_command("activate element ninety-five"),
        "activate element ninety-five"
    );
    assert!(
        parse_command("activate element ninety-five", &BTreeSet::new()).is_err(),
        "activate element ninety-five"
    );
}

#[test]
fn cacat_1013() {
    assert!(
        is_numbered_element_command("aktifkan elemen 96"),
        "aktifkan elemen 96"
    );
    assert!(
        parse_command("aktifkan elemen 96", &BTreeSet::new()).is_err(),
        "aktifkan elemen 96"
    );
}

#[test]
fn cacat_1014() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh enam"),
        "aktifkan elemen sembilan puluh enam"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh enam", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh enam"
    );
}

#[test]
fn cacat_1015() {
    assert!(
        is_numbered_element_command("activate element ninety-six"),
        "activate element ninety-six"
    );
    assert!(
        parse_command("activate element ninety-six", &BTreeSet::new()).is_err(),
        "activate element ninety-six"
    );
}

#[test]
fn cacat_1016() {
    assert!(
        is_numbered_element_command("aktifkan elemen 97"),
        "aktifkan elemen 97"
    );
    assert!(
        parse_command("aktifkan elemen 97", &BTreeSet::new()).is_err(),
        "aktifkan elemen 97"
    );
}

#[test]
fn cacat_1017() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh tujuh"),
        "aktifkan elemen sembilan puluh tujuh"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh tujuh", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh tujuh"
    );
}

#[test]
fn cacat_1018() {
    assert!(
        is_numbered_element_command("activate element ninety-seven"),
        "activate element ninety-seven"
    );
    assert!(
        parse_command("activate element ninety-seven", &BTreeSet::new()).is_err(),
        "activate element ninety-seven"
    );
}

#[test]
fn cacat_1019() {
    assert!(
        is_numbered_element_command("aktifkan elemen 98"),
        "aktifkan elemen 98"
    );
    assert!(
        parse_command("aktifkan elemen 98", &BTreeSet::new()).is_err(),
        "aktifkan elemen 98"
    );
}

#[test]
fn cacat_1020() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh delapan"),
        "aktifkan elemen sembilan puluh delapan"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh delapan", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh delapan"
    );
}

#[test]
fn cacat_1021() {
    assert!(
        is_numbered_element_command("activate element ninety-eight"),
        "activate element ninety-eight"
    );
    assert!(
        parse_command("activate element ninety-eight", &BTreeSet::new()).is_err(),
        "activate element ninety-eight"
    );
}

#[test]
fn cacat_1022() {
    assert!(
        is_numbered_element_command("aktifkan elemen 99"),
        "aktifkan elemen 99"
    );
    assert!(
        parse_command("aktifkan elemen 99", &BTreeSet::new()).is_err(),
        "aktifkan elemen 99"
    );
}

#[test]
fn cacat_1023() {
    assert!(
        is_numbered_element_command("aktifkan elemen sembilan puluh sembilan"),
        "aktifkan elemen sembilan puluh sembilan"
    );
    assert!(
        parse_command("aktifkan elemen sembilan puluh sembilan", &BTreeSet::new()).is_err(),
        "aktifkan elemen sembilan puluh sembilan"
    );
}

#[test]
fn cacat_1024() {
    assert!(
        is_numbered_element_command("activate element ninety-nine"),
        "activate element ninety-nine"
    );
    assert!(
        parse_command("activate element ninety-nine", &BTreeSet::new()).is_err(),
        "activate element ninety-nine"
    );
}

#[test]
fn cacat_1025() {
    assert!(is_numbered_element_command("isi elemen 1"), "isi elemen 1");
    assert!(
        parse_command("isi elemen 1", &BTreeSet::new()).is_err(),
        "isi elemen 1"
    );
}

#[test]
fn cacat_1026() {
    assert!(
        is_numbered_element_command("isi elemen 1 dengan"),
        "isi elemen 1 dengan"
    );
    assert!(
        parse_command("isi elemen 1 dengan", &BTreeSet::new()).is_err(),
        "isi elemen 1 dengan"
    );
}

#[test]
fn cacat_1027() {
    assert!(
        is_numbered_element_command("aktifkan elemen 1 ekstra"),
        "aktifkan elemen 1 ekstra"
    );
    assert!(
        parse_command("aktifkan elemen 1 ekstra", &BTreeSet::new()).is_err(),
        "aktifkan elemen 1 ekstra"
    );
}

#[test]
fn cacat_1028() {
    assert!(
        is_numbered_element_command("aktifkan elemen 1 snapshot abc"),
        "aktifkan elemen 1 snapshot abc"
    );
    assert!(
        parse_command("aktifkan elemen 1 snapshot abc", &BTreeSet::new()).is_err(),
        "aktifkan elemen 1 snapshot abc"
    );
}

#[test]
fn cacat_1029() {
    assert!(
        is_numbered_element_command("aktifkan elemen 1 snapshot abcdef01234567890"),
        "aktifkan elemen 1 snapshot abcdef01234567890"
    );
    assert!(
        parse_command(
            "aktifkan elemen 1 snapshot abcdef01234567890",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 1 snapshot abcdef01234567890"
    );
}

#[test]
fn cacat_1030() {
    assert!(
        is_numbered_element_command("aktifkan elemen 1 snapshot zzzzzzzzzzzzzzzz"),
        "aktifkan elemen 1 snapshot zzzzzzzzzzzzzzzz"
    );
    assert!(
        parse_command(
            "aktifkan elemen 1 snapshot zzzzzzzzzzzzzzzz",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 1 snapshot zzzzzzzzzzzzzzzz"
    );
}

#[test]
fn cacat_1031() {
    assert!(is_numbered_element_command("isi elemen 3"), "isi elemen 3");
    assert!(
        parse_command("isi elemen 3", &BTreeSet::new()).is_err(),
        "isi elemen 3"
    );
}

#[test]
fn cacat_1032() {
    assert!(
        is_numbered_element_command("isi elemen 3 dengan"),
        "isi elemen 3 dengan"
    );
    assert!(
        parse_command("isi elemen 3 dengan", &BTreeSet::new()).is_err(),
        "isi elemen 3 dengan"
    );
}

#[test]
fn cacat_1033() {
    assert!(
        is_numbered_element_command("aktifkan elemen 3 ekstra"),
        "aktifkan elemen 3 ekstra"
    );
    assert!(
        parse_command("aktifkan elemen 3 ekstra", &BTreeSet::new()).is_err(),
        "aktifkan elemen 3 ekstra"
    );
}

#[test]
fn cacat_1034() {
    assert!(
        is_numbered_element_command("aktifkan elemen 3 snapshot abc"),
        "aktifkan elemen 3 snapshot abc"
    );
    assert!(
        parse_command("aktifkan elemen 3 snapshot abc", &BTreeSet::new()).is_err(),
        "aktifkan elemen 3 snapshot abc"
    );
}

#[test]
fn cacat_1035() {
    assert!(
        is_numbered_element_command("aktifkan elemen 3 snapshot abcdef01234567890"),
        "aktifkan elemen 3 snapshot abcdef01234567890"
    );
    assert!(
        parse_command(
            "aktifkan elemen 3 snapshot abcdef01234567890",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 3 snapshot abcdef01234567890"
    );
}

#[test]
fn cacat_1036() {
    assert!(
        is_numbered_element_command("aktifkan elemen 3 snapshot zzzzzzzzzzzzzzzz"),
        "aktifkan elemen 3 snapshot zzzzzzzzzzzzzzzz"
    );
    assert!(
        parse_command(
            "aktifkan elemen 3 snapshot zzzzzzzzzzzzzzzz",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 3 snapshot zzzzzzzzzzzzzzzz"
    );
}

#[test]
fn cacat_1037() {
    assert!(
        is_numbered_element_command("isi elemen 38"),
        "isi elemen 38"
    );
    assert!(
        parse_command("isi elemen 38", &BTreeSet::new()).is_err(),
        "isi elemen 38"
    );
}

#[test]
fn cacat_1038() {
    assert!(
        is_numbered_element_command("isi elemen 38 dengan"),
        "isi elemen 38 dengan"
    );
    assert!(
        parse_command("isi elemen 38 dengan", &BTreeSet::new()).is_err(),
        "isi elemen 38 dengan"
    );
}

#[test]
fn cacat_1039() {
    assert!(
        is_numbered_element_command("aktifkan elemen 38 ekstra"),
        "aktifkan elemen 38 ekstra"
    );
    assert!(
        parse_command("aktifkan elemen 38 ekstra", &BTreeSet::new()).is_err(),
        "aktifkan elemen 38 ekstra"
    );
}

#[test]
fn cacat_1040() {
    assert!(
        is_numbered_element_command("aktifkan elemen 38 snapshot abc"),
        "aktifkan elemen 38 snapshot abc"
    );
    assert!(
        parse_command("aktifkan elemen 38 snapshot abc", &BTreeSet::new()).is_err(),
        "aktifkan elemen 38 snapshot abc"
    );
}

#[test]
fn cacat_1041() {
    assert!(
        is_numbered_element_command("aktifkan elemen 38 snapshot abcdef01234567890"),
        "aktifkan elemen 38 snapshot abcdef01234567890"
    );
    assert!(
        parse_command(
            "aktifkan elemen 38 snapshot abcdef01234567890",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 38 snapshot abcdef01234567890"
    );
}

#[test]
fn cacat_1042() {
    assert!(
        is_numbered_element_command("aktifkan elemen 38 snapshot zzzzzzzzzzzzzzzz"),
        "aktifkan elemen 38 snapshot zzzzzzzzzzzzzzzz"
    );
    assert!(
        parse_command(
            "aktifkan elemen 38 snapshot zzzzzzzzzzzzzzzz",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 38 snapshot zzzzzzzzzzzzzzzz"
    );
}

#[test]
fn cacat_1043() {
    assert!(
        is_numbered_element_command("isi elemen 60"),
        "isi elemen 60"
    );
    assert!(
        parse_command("isi elemen 60", &BTreeSet::new()).is_err(),
        "isi elemen 60"
    );
}

#[test]
fn cacat_1044() {
    assert!(
        is_numbered_element_command("isi elemen 60 dengan"),
        "isi elemen 60 dengan"
    );
    assert!(
        parse_command("isi elemen 60 dengan", &BTreeSet::new()).is_err(),
        "isi elemen 60 dengan"
    );
}

#[test]
fn cacat_1045() {
    assert!(
        is_numbered_element_command("aktifkan elemen 60 ekstra"),
        "aktifkan elemen 60 ekstra"
    );
    assert!(
        parse_command("aktifkan elemen 60 ekstra", &BTreeSet::new()).is_err(),
        "aktifkan elemen 60 ekstra"
    );
}

#[test]
fn cacat_1046() {
    assert!(
        is_numbered_element_command("aktifkan elemen 60 snapshot abc"),
        "aktifkan elemen 60 snapshot abc"
    );
    assert!(
        parse_command("aktifkan elemen 60 snapshot abc", &BTreeSet::new()).is_err(),
        "aktifkan elemen 60 snapshot abc"
    );
}

#[test]
fn cacat_1047() {
    assert!(
        is_numbered_element_command("aktifkan elemen 60 snapshot abcdef01234567890"),
        "aktifkan elemen 60 snapshot abcdef01234567890"
    );
    assert!(
        parse_command(
            "aktifkan elemen 60 snapshot abcdef01234567890",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 60 snapshot abcdef01234567890"
    );
}

#[test]
fn cacat_1048() {
    assert!(
        is_numbered_element_command("aktifkan elemen 60 snapshot zzzzzzzzzzzzzzzz"),
        "aktifkan elemen 60 snapshot zzzzzzzzzzzzzzzz"
    );
    assert!(
        parse_command(
            "aktifkan elemen 60 snapshot zzzzzzzzzzzzzzzz",
            &BTreeSet::new()
        )
        .is_err(),
        "aktifkan elemen 60 snapshot zzzzzzzzzzzzzzzz"
    );
}

#[test]
fn bukan_elemen_1049() {
    assert!(
        !is_numbered_element_command("aktifkan tombol simpan"),
        "aktifkan tombol simpan"
    );
}

#[test]
fn bukan_elemen_1050() {
    assert!(
        !is_numbered_element_command("isi kolom email dengan halo"),
        "isi kolom email dengan halo"
    );
}

#[test]
fn bukan_elemen_1051() {
    assert!(
        !is_numbered_element_command("klik tombol biru di kanan"),
        "klik tombol biru di kanan"
    );
}

#[test]
fn bukan_elemen_1052() {
    assert!(!is_numbered_element_command("status"), "status");
}

#[test]
fn bukan_elemen_1053() {
    assert!(
        !is_numbered_element_command("daftar elemen"),
        "daftar elemen"
    );
}

#[test]
fn bukan_elemen_1054() {
    assert!(!is_numbered_element_command("buka firefox"), "buka firefox");
}

#[test]
fn bukan_elemen_1055() {
    assert!(
        !is_numbered_element_command("ketik halo dunia"),
        "ketik halo dunia"
    );
}

#[test]
fn profil_parse_1056() {
    assert_eq!(VoiceProfile::parse("robot"), Some(VoiceProfile::Robot));
}

#[test]
fn profil_parse_1057() {
    assert_eq!(VoiceProfile::parse("ROBOT"), Some(VoiceProfile::Robot));
}

#[test]
fn profil_parse_1058() {
    assert_eq!(VoiceProfile::parse(" robot "), Some(VoiceProfile::Robot));
}

#[test]
fn profil_parse_1059() {
    assert_eq!(VoiceProfile::parse("normal"), Some(VoiceProfile::Normal));
}

#[test]
fn profil_parse_1060() {
    assert_eq!(VoiceProfile::parse("Normal"), Some(VoiceProfile::Normal));
}

#[test]
fn profil_tolak_1061() {
    assert_eq!(VoiceProfile::parse(""), None);
}

#[test]
fn profil_tolak_1062() {
    assert_eq!(VoiceProfile::parse("mesin"), None);
}

#[test]
fn profil_tolak_1063() {
    assert_eq!(VoiceProfile::parse("robot2"), None);
}

#[test]
fn profil_tolak_1064() {
    assert_eq!(VoiceProfile::parse("nor mal"), None);
}

#[test]
fn profil_tolak_1065() {
    assert_eq!(VoiceProfile::parse("0"), None);
}

#[test]
fn profil_bawaan_robot_1066() {
    assert_eq!(VoiceProfile::default(), VoiceProfile::Robot);
    assert_eq!(TtsSettings::default().profile, VoiceProfile::Robot);
    assert_eq!(TtsSettings::default().pitch, 12);
    assert_eq!(TtsSettings::default().rate_wpm, 138);
}

#[test]
fn profil_robot_hud_1067() {
    assert_eq!(VoiceProfile::Robot.hud_pitch(), 0.3);
    assert_eq!(VoiceProfile::Robot.hud_rate(), 0.88);
    assert!(VoiceProfile::Robot.hud_pitch() < VoiceProfile::Normal.hud_pitch());
}

#[test]
fn profil_normal_hud_1068() {
    assert_eq!(VoiceProfile::Normal.hud_pitch(), 0.9);
    assert_eq!(VoiceProfile::Normal.hud_rate(), 0.98);
    assert_eq!(VoiceProfile::Normal.settings().pitch, 50);
    assert_eq!(VoiceProfile::Normal.settings().rate_wpm, 165);
}

#[test]
fn profil_robot_spd_1069() {
    let robot = VoiceProfile::Robot.settings();
    assert_eq!(robot.spd_pitch(), -76);
    assert!(robot.spd_rate() < 0);
    let normal = VoiceProfile::Normal.settings();
    assert_eq!(normal.spd_pitch(), 0);
    assert_eq!(normal.spd_rate(), 0);
}

#[test]
fn tts_sah_1070() {
    let s = TtsSettings::new(80, 0).unwrap();
    assert_eq!(s.rate_wpm, 80);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1071() {
    let s = TtsSettings::new(80, 12).unwrap();
    assert_eq!(s.rate_wpm, 80);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1072() {
    let s = TtsSettings::new(80, 50).unwrap();
    assert_eq!(s.rate_wpm, 80);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1073() {
    let s = TtsSettings::new(80, 99).unwrap();
    assert_eq!(s.rate_wpm, 80);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1074() {
    let s = TtsSettings::new(100, 0).unwrap();
    assert_eq!(s.rate_wpm, 100);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1075() {
    let s = TtsSettings::new(100, 12).unwrap();
    assert_eq!(s.rate_wpm, 100);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1076() {
    let s = TtsSettings::new(100, 50).unwrap();
    assert_eq!(s.rate_wpm, 100);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1077() {
    let s = TtsSettings::new(100, 99).unwrap();
    assert_eq!(s.rate_wpm, 100);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1078() {
    let s = TtsSettings::new(138, 0).unwrap();
    assert_eq!(s.rate_wpm, 138);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1079() {
    let s = TtsSettings::new(138, 12).unwrap();
    assert_eq!(s.rate_wpm, 138);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1080() {
    let s = TtsSettings::new(138, 50).unwrap();
    assert_eq!(s.rate_wpm, 138);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1081() {
    let s = TtsSettings::new(138, 99).unwrap();
    assert_eq!(s.rate_wpm, 138);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1082() {
    let s = TtsSettings::new(165, 0).unwrap();
    assert_eq!(s.rate_wpm, 165);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1083() {
    let s = TtsSettings::new(165, 12).unwrap();
    assert_eq!(s.rate_wpm, 165);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1084() {
    let s = TtsSettings::new(165, 50).unwrap();
    assert_eq!(s.rate_wpm, 165);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1085() {
    let s = TtsSettings::new(165, 99).unwrap();
    assert_eq!(s.rate_wpm, 165);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1086() {
    let s = TtsSettings::new(200, 0).unwrap();
    assert_eq!(s.rate_wpm, 200);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1087() {
    let s = TtsSettings::new(200, 12).unwrap();
    assert_eq!(s.rate_wpm, 200);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1088() {
    let s = TtsSettings::new(200, 50).unwrap();
    assert_eq!(s.rate_wpm, 200);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1089() {
    let s = TtsSettings::new(200, 99).unwrap();
    assert_eq!(s.rate_wpm, 200);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1090() {
    let s = TtsSettings::new(300, 0).unwrap();
    assert_eq!(s.rate_wpm, 300);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1091() {
    let s = TtsSettings::new(300, 12).unwrap();
    assert_eq!(s.rate_wpm, 300);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1092() {
    let s = TtsSettings::new(300, 50).unwrap();
    assert_eq!(s.rate_wpm, 300);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1093() {
    let s = TtsSettings::new(300, 99).unwrap();
    assert_eq!(s.rate_wpm, 300);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1094() {
    let s = TtsSettings::new(450, 0).unwrap();
    assert_eq!(s.rate_wpm, 450);
    assert_eq!(s.pitch, 0);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1095() {
    let s = TtsSettings::new(450, 12).unwrap();
    assert_eq!(s.rate_wpm, 450);
    assert_eq!(s.pitch, 12);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1096() {
    let s = TtsSettings::new(450, 50).unwrap();
    assert_eq!(s.rate_wpm, 450);
    assert_eq!(s.pitch, 50);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_sah_1097() {
    let s = TtsSettings::new(450, 99).unwrap();
    assert_eq!(s.rate_wpm, 450);
    assert_eq!(s.pitch, 99);
    assert_eq!(s.profile, VoiceProfile::Normal);
}

#[test]
fn tts_tolak_1098() {
    assert!(TtsSettings::new(79, 50).is_err());
}

#[test]
fn tts_tolak_1099() {
    assert!(TtsSettings::new(451, 50).is_err());
}

#[test]
fn tts_tolak_1100() {
    assert!(TtsSettings::new(0, 0).is_err());
}

#[test]
fn tts_tolak_1101() {
    assert!(TtsSettings::new(165, 100).is_err());
}

#[test]
fn tts_tolak_1102() {
    assert!(TtsSettings::new(1000, 50).is_err());
}

#[test]
fn kunci_sah_1103() {
    assert!(validate_bridge_key(
        "semar_muse_af50be0b11c3355bf5c1dee6a986e04161fbc9b7fd17e66693199f4569cc8887"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1104() {
    assert!(validate_bridge_key(
        "semar_muse_1cd24de74618f40946d985aa86cddfb111c8b8e5f525b63b1fc8bac140b70529"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1105() {
    assert!(validate_bridge_key(
        "semar_muse_e89bcd7d273dfe4a557c7e55a7564c92d6995b1fe2e1723deb5875c5e2519255"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1106() {
    assert!(validate_bridge_key(
        "semar_muse_fb3b60bca812d976db8427143086ccae6f5ee930bd112520cd51fca5ece06ea4"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1107() {
    assert!(validate_bridge_key(
        "semar_muse_4042a0e0ec6cf23e05931e022e7c538f97393c28cc7af6f5efb5f3ec7338d342"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1108() {
    assert!(validate_bridge_key(
        "semar_muse_d6f85dee91d8e365919efceb69350fa8990a29d4b018388921e521d7e1be07fd"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1109() {
    assert!(validate_bridge_key(
        "semar_muse_9af4b4de6b4a697b5f1591f08e34c6f088ed1d39f649bdd871ef886fadfdb808"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1110() {
    assert!(validate_bridge_key(
        "semar_muse_358b75fba3bc0d19e9a9a28b9a0bdafa6fe6a2d224f58ade6d0e476c5aac9619"
    )
    .is_ok());
}

#[test]
fn kunci_tolak_1111() {
    assert!(validate_bridge_key("semar_muse_abc").is_err());
}

#[test]
fn kunci_tolak_1112() {
    assert!(validate_bridge_key(
        "semar_muse_zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
    )
    .is_err());
}

#[test]
fn kunci_tolak_1113() {
    assert!(validate_bridge_key("semar_muse_abababababababababab").is_err());
}

#[test]
fn kunci_tolak_1114() {
    assert!(validate_bridge_key("semar_muse_abababababababababababababababababababababababababababababababababababababababab").is_err());
}

#[test]
fn kunci_tolak_1115() {
    assert!(validate_bridge_key("semar_muse_").is_err());
}

#[test]
fn kunci_sah_1116() {
    assert!(validate_bridge_key(
        "semar_mandor_af50be0b11c3355bf5c1dee6a986e04161fbc9b7fd17e66693199f4569cc8887"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1117() {
    assert!(validate_bridge_key(
        "semar_mandor_1cd24de74618f40946d985aa86cddfb111c8b8e5f525b63b1fc8bac140b70529"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1118() {
    assert!(validate_bridge_key(
        "semar_mandor_e89bcd7d273dfe4a557c7e55a7564c92d6995b1fe2e1723deb5875c5e2519255"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1119() {
    assert!(validate_bridge_key(
        "semar_mandor_fb3b60bca812d976db8427143086ccae6f5ee930bd112520cd51fca5ece06ea4"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1120() {
    assert!(validate_bridge_key(
        "semar_mandor_4042a0e0ec6cf23e05931e022e7c538f97393c28cc7af6f5efb5f3ec7338d342"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1121() {
    assert!(validate_bridge_key(
        "semar_mandor_d6f85dee91d8e365919efceb69350fa8990a29d4b018388921e521d7e1be07fd"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1122() {
    assert!(validate_bridge_key(
        "semar_mandor_9af4b4de6b4a697b5f1591f08e34c6f088ed1d39f649bdd871ef886fadfdb808"
    )
    .is_ok());
}

#[test]
fn kunci_sah_1123() {
    assert!(validate_bridge_key(
        "semar_mandor_358b75fba3bc0d19e9a9a28b9a0bdafa6fe6a2d224f58ade6d0e476c5aac9619"
    )
    .is_ok());
}

#[test]
fn kunci_tolak_1124() {
    assert!(validate_bridge_key("semar_mandor_abc").is_err());
}

#[test]
fn kunci_tolak_1125() {
    assert!(validate_bridge_key(
        "semar_mandor_zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
    )
    .is_err());
}

#[test]
fn kunci_tolak_1126() {
    assert!(validate_bridge_key("semar_mandor_abababababababababab").is_err());
}

#[test]
fn kunci_tolak_1127() {
    assert!(validate_bridge_key("semar_mandor_abababababababababababababababababababababababababababababababababababababababab").is_err());
}

#[test]
fn kunci_tolak_1128() {
    assert!(validate_bridge_key("semar_mandor_").is_err());
}

#[test]
fn redaksi_kunci_1129() {
    let out = redact_sensitive("kunci semar_muse_abcdef0123456789abcdef0123456789");
    assert!(!out.contains("abcdef0123456789"), "{out}");
    assert!(!out.contains("0123456789abcdef"), "{out}");
}

#[test]
fn redaksi_kunci_1130() {
    let out = redact_sensitive("awalan semar_muse_0123456789abcdef0123456789abcdef");
    assert!(!out.contains("abcdef0123456789"), "{out}");
    assert!(!out.contains("0123456789abcdef"), "{out}");
}

#[test]
fn redaksi_kunci_1131() {
    let out = redact_sensitive("lihat semar_muse_fedcba9876543210fedcba9876543210 ya");
    assert!(!out.contains("abcdef0123456789"), "{out}");
    assert!(!out.contains("0123456789abcdef"), "{out}");
}

#[test]
fn redaksi_kunci_1132() {
    let out = redact_sensitive("kunci semar_mandor_abcdef0123456789abcdef0123456789");
    assert!(!out.contains("abcdef0123456789"), "{out}");
    assert!(!out.contains("0123456789abcdef"), "{out}");
}

#[test]
fn redaksi_kunci_1133() {
    let out = redact_sensitive("awalan semar_mandor_0123456789abcdef0123456789abcdef");
    assert!(!out.contains("abcdef0123456789"), "{out}");
    assert!(!out.contains("0123456789abcdef"), "{out}");
}

#[test]
fn redaksi_kunci_1134() {
    let out = redact_sensitive("lihat semar_mandor_fedcba9876543210fedcba9876543210 ya");
    assert!(!out.contains("abcdef0123456789"), "{out}");
    assert!(!out.contains("0123456789abcdef"), "{out}");
}
