//! Corpus konteks/follow-up: frasa persis ID/EN, ordinal, nama,
//! volume relatif, rujukan terlarang tetap BLOCK, sisipan injeksi
//! bukan follow-up, kesegaran kandidat.

use semar::command::{parse_follow_up, FollowUpPhrase, RefSel};
use semar::context::{CandidateIntent, CandidateKind, CandidateSet};

#[test]
fn follow_repeat_0() {
    assert_eq!(
        parse_follow_up("ulangi"),
        Some(FollowUpPhrase::Repeat),
        "ulangi"
    );
}

#[test]
fn follow_repeat_kapital_0() {
    assert_eq!(
        parse_follow_up("ULANGI."),
        Some(FollowUpPhrase::Repeat),
        "ulangi"
    );
}

#[test]
fn follow_repeat_1() {
    assert_eq!(
        parse_follow_up("ulangi lagi"),
        Some(FollowUpPhrase::Repeat),
        "ulangi lagi"
    );
}

#[test]
fn follow_repeat_kapital_1() {
    assert_eq!(
        parse_follow_up("ULANGI LAGI."),
        Some(FollowUpPhrase::Repeat),
        "ulangi lagi"
    );
}

#[test]
fn follow_repeat_2() {
    assert_eq!(
        parse_follow_up("ulangi itu"),
        Some(FollowUpPhrase::Repeat),
        "ulangi itu"
    );
}

#[test]
fn follow_repeat_kapital_2() {
    assert_eq!(
        parse_follow_up("ULANGI ITU."),
        Some(FollowUpPhrase::Repeat),
        "ulangi itu"
    );
}

#[test]
fn follow_repeat_3() {
    assert_eq!(
        parse_follow_up("ulangi yang tadi"),
        Some(FollowUpPhrase::Repeat),
        "ulangi yang tadi"
    );
}

#[test]
fn follow_repeat_kapital_3() {
    assert_eq!(
        parse_follow_up("ULANGI YANG TADI."),
        Some(FollowUpPhrase::Repeat),
        "ulangi yang tadi"
    );
}

#[test]
fn follow_repeat_4() {
    assert_eq!(
        parse_follow_up("ulangi yang barusan"),
        Some(FollowUpPhrase::Repeat),
        "ulangi yang barusan"
    );
}

#[test]
fn follow_repeat_kapital_4() {
    assert_eq!(
        parse_follow_up("ULANGI YANG BARUSAN."),
        Some(FollowUpPhrase::Repeat),
        "ulangi yang barusan"
    );
}

#[test]
fn follow_repeat_5() {
    assert_eq!(
        parse_follow_up("ulangi yang terakhir"),
        Some(FollowUpPhrase::Repeat),
        "ulangi yang terakhir"
    );
}

#[test]
fn follow_repeat_kapital_5() {
    assert_eq!(
        parse_follow_up("ULANGI YANG TERAKHIR."),
        Some(FollowUpPhrase::Repeat),
        "ulangi yang terakhir"
    );
}

#[test]
fn follow_repeat_6() {
    assert_eq!(
        parse_follow_up("repeat"),
        Some(FollowUpPhrase::Repeat),
        "repeat"
    );
}

#[test]
fn follow_repeat_kapital_6() {
    assert_eq!(
        parse_follow_up("REPEAT."),
        Some(FollowUpPhrase::Repeat),
        "repeat"
    );
}

#[test]
fn follow_repeat_7() {
    assert_eq!(
        parse_follow_up("repeat that"),
        Some(FollowUpPhrase::Repeat),
        "repeat that"
    );
}

#[test]
fn follow_repeat_kapital_7() {
    assert_eq!(
        parse_follow_up("REPEAT THAT."),
        Some(FollowUpPhrase::Repeat),
        "repeat that"
    );
}

#[test]
fn follow_repeat_8() {
    assert_eq!(
        parse_follow_up("repeat it"),
        Some(FollowUpPhrase::Repeat),
        "repeat it"
    );
}

#[test]
fn follow_repeat_kapital_8() {
    assert_eq!(
        parse_follow_up("REPEAT IT."),
        Some(FollowUpPhrase::Repeat),
        "repeat it"
    );
}

#[test]
fn follow_repeat_9() {
    assert_eq!(
        parse_follow_up("do it again"),
        Some(FollowUpPhrase::Repeat),
        "do it again"
    );
}

#[test]
fn follow_repeat_kapital_9() {
    assert_eq!(
        parse_follow_up("DO IT AGAIN."),
        Some(FollowUpPhrase::Repeat),
        "do it again"
    );
}

#[test]
fn follow_undo_0() {
    assert_eq!(
        parse_follow_up("batalkan"),
        Some(FollowUpPhrase::Undo),
        "batalkan"
    );
}

#[test]
fn follow_undo_kapital_0() {
    assert_eq!(
        parse_follow_up("BATALKAN."),
        Some(FollowUpPhrase::Undo),
        "batalkan"
    );
}

#[test]
fn follow_undo_1() {
    assert_eq!(
        parse_follow_up("batalkan yang tadi"),
        Some(FollowUpPhrase::Undo),
        "batalkan yang tadi"
    );
}

#[test]
fn follow_undo_kapital_1() {
    assert_eq!(
        parse_follow_up("BATALKAN YANG TADI."),
        Some(FollowUpPhrase::Undo),
        "batalkan yang tadi"
    );
}

#[test]
fn follow_undo_2() {
    assert_eq!(
        parse_follow_up("batalkan itu"),
        Some(FollowUpPhrase::Undo),
        "batalkan itu"
    );
}

#[test]
fn follow_undo_kapital_2() {
    assert_eq!(
        parse_follow_up("BATALKAN ITU."),
        Some(FollowUpPhrase::Undo),
        "batalkan itu"
    );
}

#[test]
fn follow_undo_3() {
    assert_eq!(
        parse_follow_up("batalkan yang barusan"),
        Some(FollowUpPhrase::Undo),
        "batalkan yang barusan"
    );
}

#[test]
fn follow_undo_kapital_3() {
    assert_eq!(
        parse_follow_up("BATALKAN YANG BARUSAN."),
        Some(FollowUpPhrase::Undo),
        "batalkan yang barusan"
    );
}

#[test]
fn follow_undo_4() {
    assert_eq!(
        parse_follow_up("batalkan yang terakhir"),
        Some(FollowUpPhrase::Undo),
        "batalkan yang terakhir"
    );
}

#[test]
fn follow_undo_kapital_4() {
    assert_eq!(
        parse_follow_up("BATALKAN YANG TERAKHIR."),
        Some(FollowUpPhrase::Undo),
        "batalkan yang terakhir"
    );
}

#[test]
fn follow_undo_5() {
    assert_eq!(parse_follow_up("undo"), Some(FollowUpPhrase::Undo), "undo");
}

#[test]
fn follow_undo_kapital_5() {
    assert_eq!(parse_follow_up("UNDO."), Some(FollowUpPhrase::Undo), "undo");
}

#[test]
fn follow_undo_6() {
    assert_eq!(
        parse_follow_up("undo that"),
        Some(FollowUpPhrase::Undo),
        "undo that"
    );
}

#[test]
fn follow_undo_kapital_6() {
    assert_eq!(
        parse_follow_up("UNDO THAT."),
        Some(FollowUpPhrase::Undo),
        "undo that"
    );
}

#[test]
fn follow_undo_7() {
    assert_eq!(
        parse_follow_up("undo it"),
        Some(FollowUpPhrase::Undo),
        "undo it"
    );
}

#[test]
fn follow_undo_kapital_7() {
    assert_eq!(
        parse_follow_up("UNDO IT."),
        Some(FollowUpPhrase::Undo),
        "undo it"
    );
}

#[test]
fn follow_undo_8() {
    assert_eq!(
        parse_follow_up("undo the last one"),
        Some(FollowUpPhrase::Undo),
        "undo the last one"
    );
}

#[test]
fn follow_undo_kapital_8() {
    assert_eq!(
        parse_follow_up("UNDO THE LAST ONE."),
        Some(FollowUpPhrase::Undo),
        "undo the last one"
    );
}

#[test]
fn follow_last_0() {
    assert_eq!(
        parse_follow_up("yang itu"),
        Some(FollowUpPhrase::Last),
        "yang itu"
    );
}

#[test]
fn follow_last_kapital_0() {
    assert_eq!(
        parse_follow_up("YANG ITU."),
        Some(FollowUpPhrase::Last),
        "yang itu"
    );
}

#[test]
fn follow_last_1() {
    assert_eq!(
        parse_follow_up("yang ini"),
        Some(FollowUpPhrase::Last),
        "yang ini"
    );
}

#[test]
fn follow_last_kapital_1() {
    assert_eq!(
        parse_follow_up("YANG INI."),
        Some(FollowUpPhrase::Last),
        "yang ini"
    );
}

#[test]
fn follow_last_2() {
    assert_eq!(
        parse_follow_up("yang tadi"),
        Some(FollowUpPhrase::Last),
        "yang tadi"
    );
}

#[test]
fn follow_last_kapital_2() {
    assert_eq!(
        parse_follow_up("YANG TADI."),
        Some(FollowUpPhrase::Last),
        "yang tadi"
    );
}

#[test]
fn follow_last_3() {
    assert_eq!(
        parse_follow_up("yang barusan"),
        Some(FollowUpPhrase::Last),
        "yang barusan"
    );
}

#[test]
fn follow_last_kapital_3() {
    assert_eq!(
        parse_follow_up("YANG BARUSAN."),
        Some(FollowUpPhrase::Last),
        "yang barusan"
    );
}

#[test]
fn follow_last_4() {
    assert_eq!(
        parse_follow_up("yang terakhir"),
        Some(FollowUpPhrase::Last),
        "yang terakhir"
    );
}

#[test]
fn follow_last_kapital_4() {
    assert_eq!(
        parse_follow_up("YANG TERAKHIR."),
        Some(FollowUpPhrase::Last),
        "yang terakhir"
    );
}

#[test]
fn follow_last_5() {
    assert_eq!(
        parse_follow_up("itu saja"),
        Some(FollowUpPhrase::Last),
        "itu saja"
    );
}

#[test]
fn follow_last_kapital_5() {
    assert_eq!(
        parse_follow_up("ITU SAJA."),
        Some(FollowUpPhrase::Last),
        "itu saja"
    );
}

#[test]
fn follow_last_6() {
    assert_eq!(
        parse_follow_up("that one"),
        Some(FollowUpPhrase::Last),
        "that one"
    );
}

#[test]
fn follow_last_kapital_6() {
    assert_eq!(
        parse_follow_up("THAT ONE."),
        Some(FollowUpPhrase::Last),
        "that one"
    );
}

#[test]
fn follow_last_7() {
    assert_eq!(
        parse_follow_up("this one"),
        Some(FollowUpPhrase::Last),
        "this one"
    );
}

#[test]
fn follow_last_kapital_7() {
    assert_eq!(
        parse_follow_up("THIS ONE."),
        Some(FollowUpPhrase::Last),
        "this one"
    );
}

#[test]
fn follow_last_8() {
    assert_eq!(
        parse_follow_up("the last one"),
        Some(FollowUpPhrase::Last),
        "the last one"
    );
}

#[test]
fn follow_last_kapital_8() {
    assert_eq!(
        parse_follow_up("THE LAST ONE."),
        Some(FollowUpPhrase::Last),
        "the last one"
    );
}

#[test]
fn follow_last_9() {
    assert_eq!(
        parse_follow_up("last one"),
        Some(FollowUpPhrase::Last),
        "last one"
    );
}

#[test]
fn follow_last_kapital_9() {
    assert_eq!(
        parse_follow_up("LAST ONE."),
        Some(FollowUpPhrase::Last),
        "last one"
    );
}

#[test]
fn follow_which_0() {
    assert_eq!(
        parse_follow_up("itu yang mana"),
        Some(FollowUpPhrase::WhichOne),
        "itu yang mana"
    );
}

#[test]
fn follow_which_kapital_0() {
    assert_eq!(
        parse_follow_up("ITU YANG MANA."),
        Some(FollowUpPhrase::WhichOne),
        "itu yang mana"
    );
}

#[test]
fn follow_which_1() {
    assert_eq!(
        parse_follow_up("yang mana"),
        Some(FollowUpPhrase::WhichOne),
        "yang mana"
    );
}

#[test]
fn follow_which_kapital_1() {
    assert_eq!(
        parse_follow_up("YANG MANA."),
        Some(FollowUpPhrase::WhichOne),
        "yang mana"
    );
}

#[test]
fn follow_which_2() {
    assert_eq!(
        parse_follow_up("which one"),
        Some(FollowUpPhrase::WhichOne),
        "which one"
    );
}

#[test]
fn follow_which_kapital_2() {
    assert_eq!(
        parse_follow_up("WHICH ONE."),
        Some(FollowUpPhrase::WhichOne),
        "which one"
    );
}

#[test]
fn follow_which_3() {
    assert_eq!(
        parse_follow_up("yang mana maksudnya"),
        Some(FollowUpPhrase::WhichOne),
        "yang mana maksudnya"
    );
}

#[test]
fn follow_which_kapital_3() {
    assert_eq!(
        parse_follow_up("YANG MANA MAKSUDNYA."),
        Some(FollowUpPhrase::WhichOne),
        "yang mana maksudnya"
    );
}

#[test]
fn follow_next_0() {
    assert_eq!(
        parse_follow_up("yang sebelahnya"),
        Some(FollowUpPhrase::Next),
        "yang sebelahnya"
    );
}

#[test]
fn follow_next_kapital_0() {
    assert_eq!(
        parse_follow_up("YANG SEBELAHNYA."),
        Some(FollowUpPhrase::Next),
        "yang sebelahnya"
    );
}

#[test]
fn follow_next_1() {
    assert_eq!(
        parse_follow_up("yang berikutnya"),
        Some(FollowUpPhrase::Next),
        "yang berikutnya"
    );
}

#[test]
fn follow_next_kapital_1() {
    assert_eq!(
        parse_follow_up("YANG BERIKUTNYA."),
        Some(FollowUpPhrase::Next),
        "yang berikutnya"
    );
}

#[test]
fn follow_next_2() {
    assert_eq!(
        parse_follow_up("berikutnya"),
        Some(FollowUpPhrase::Next),
        "berikutnya"
    );
}

#[test]
fn follow_next_kapital_2() {
    assert_eq!(
        parse_follow_up("BERIKUTNYA."),
        Some(FollowUpPhrase::Next),
        "berikutnya"
    );
}

#[test]
fn follow_next_3() {
    assert_eq!(
        parse_follow_up("yang selanjutnya"),
        Some(FollowUpPhrase::Next),
        "yang selanjutnya"
    );
}

#[test]
fn follow_next_kapital_3() {
    assert_eq!(
        parse_follow_up("YANG SELANJUTNYA."),
        Some(FollowUpPhrase::Next),
        "yang selanjutnya"
    );
}

#[test]
fn follow_next_4() {
    assert_eq!(
        parse_follow_up("the next one"),
        Some(FollowUpPhrase::Next),
        "the next one"
    );
}

#[test]
fn follow_next_kapital_4() {
    assert_eq!(
        parse_follow_up("THE NEXT ONE."),
        Some(FollowUpPhrase::Next),
        "the next one"
    );
}

#[test]
fn follow_next_5() {
    assert_eq!(
        parse_follow_up("next one"),
        Some(FollowUpPhrase::Next),
        "next one"
    );
}

#[test]
fn follow_next_kapital_5() {
    assert_eq!(
        parse_follow_up("NEXT ONE."),
        Some(FollowUpPhrase::Next),
        "next one"
    );
}

#[test]
fn follow_prev_0() {
    assert_eq!(
        parse_follow_up("yang sebelumnya"),
        Some(FollowUpPhrase::Previous),
        "yang sebelumnya"
    );
}

#[test]
fn follow_prev_kapital_0() {
    assert_eq!(
        parse_follow_up("YANG SEBELUMNYA."),
        Some(FollowUpPhrase::Previous),
        "yang sebelumnya"
    );
}

#[test]
fn follow_prev_1() {
    assert_eq!(
        parse_follow_up("sebelumnya"),
        Some(FollowUpPhrase::Previous),
        "sebelumnya"
    );
}

#[test]
fn follow_prev_kapital_1() {
    assert_eq!(
        parse_follow_up("SEBELUMNYA."),
        Some(FollowUpPhrase::Previous),
        "sebelumnya"
    );
}

#[test]
fn follow_prev_2() {
    assert_eq!(
        parse_follow_up("the previous one"),
        Some(FollowUpPhrase::Previous),
        "the previous one"
    );
}

#[test]
fn follow_prev_kapital_2() {
    assert_eq!(
        parse_follow_up("THE PREVIOUS ONE."),
        Some(FollowUpPhrase::Previous),
        "the previous one"
    );
}

#[test]
fn follow_prev_3() {
    assert_eq!(
        parse_follow_up("previous one"),
        Some(FollowUpPhrase::Previous),
        "previous one"
    );
}

#[test]
fn follow_prev_kapital_3() {
    assert_eq!(
        parse_follow_up("PREVIOUS ONE."),
        Some(FollowUpPhrase::Previous),
        "previous one"
    );
}

#[test]
fn follow_notthat_0() {
    assert_eq!(
        parse_follow_up("jangan yang itu"),
        Some(FollowUpPhrase::NotThat),
        "jangan yang itu"
    );
}

#[test]
fn follow_notthat_kapital_0() {
    assert_eq!(
        parse_follow_up("JANGAN YANG ITU."),
        Some(FollowUpPhrase::NotThat),
        "jangan yang itu"
    );
}

#[test]
fn follow_notthat_1() {
    assert_eq!(
        parse_follow_up("bukan yang itu"),
        Some(FollowUpPhrase::NotThat),
        "bukan yang itu"
    );
}

#[test]
fn follow_notthat_kapital_1() {
    assert_eq!(
        parse_follow_up("BUKAN YANG ITU."),
        Some(FollowUpPhrase::NotThat),
        "bukan yang itu"
    );
}

#[test]
fn follow_notthat_2() {
    assert_eq!(
        parse_follow_up("bukan itu"),
        Some(FollowUpPhrase::NotThat),
        "bukan itu"
    );
}

#[test]
fn follow_notthat_kapital_2() {
    assert_eq!(
        parse_follow_up("BUKAN ITU."),
        Some(FollowUpPhrase::NotThat),
        "bukan itu"
    );
}

#[test]
fn follow_notthat_3() {
    assert_eq!(
        parse_follow_up("jangan itu"),
        Some(FollowUpPhrase::NotThat),
        "jangan itu"
    );
}

#[test]
fn follow_notthat_kapital_3() {
    assert_eq!(
        parse_follow_up("JANGAN ITU."),
        Some(FollowUpPhrase::NotThat),
        "jangan itu"
    );
}

#[test]
fn follow_notthat_4() {
    assert_eq!(
        parse_follow_up("not that one"),
        Some(FollowUpPhrase::NotThat),
        "not that one"
    );
}

#[test]
fn follow_notthat_kapital_4() {
    assert_eq!(
        parse_follow_up("NOT THAT ONE."),
        Some(FollowUpPhrase::NotThat),
        "not that one"
    );
}

#[test]
fn follow_openagain_0() {
    assert_eq!(
        parse_follow_up("buka lagi"),
        Some(FollowUpPhrase::OpenAgain),
        "buka lagi"
    );
}

#[test]
fn follow_openagain_kapital_0() {
    assert_eq!(
        parse_follow_up("BUKA LAGI."),
        Some(FollowUpPhrase::OpenAgain),
        "buka lagi"
    );
}

#[test]
fn follow_openagain_1() {
    assert_eq!(
        parse_follow_up("buka yang itu lagi"),
        Some(FollowUpPhrase::OpenAgain),
        "buka yang itu lagi"
    );
}

#[test]
fn follow_openagain_kapital_1() {
    assert_eq!(
        parse_follow_up("BUKA YANG ITU LAGI."),
        Some(FollowUpPhrase::OpenAgain),
        "buka yang itu lagi"
    );
}

#[test]
fn follow_openagain_2() {
    assert_eq!(
        parse_follow_up("buka yang tadi lagi"),
        Some(FollowUpPhrase::OpenAgain),
        "buka yang tadi lagi"
    );
}

#[test]
fn follow_openagain_kapital_2() {
    assert_eq!(
        parse_follow_up("BUKA YANG TADI LAGI."),
        Some(FollowUpPhrase::OpenAgain),
        "buka yang tadi lagi"
    );
}

#[test]
fn follow_openagain_3() {
    assert_eq!(
        parse_follow_up("buka itu lagi"),
        Some(FollowUpPhrase::OpenAgain),
        "buka itu lagi"
    );
}

#[test]
fn follow_openagain_kapital_3() {
    assert_eq!(
        parse_follow_up("BUKA ITU LAGI."),
        Some(FollowUpPhrase::OpenAgain),
        "buka itu lagi"
    );
}

#[test]
fn follow_openagain_4() {
    assert_eq!(
        parse_follow_up("open it again"),
        Some(FollowUpPhrase::OpenAgain),
        "open it again"
    );
}

#[test]
fn follow_openagain_kapital_4() {
    assert_eq!(
        parse_follow_up("OPEN IT AGAIN."),
        Some(FollowUpPhrase::OpenAgain),
        "open it again"
    );
}

#[test]
fn follow_openagain_5() {
    assert_eq!(
        parse_follow_up("open that again"),
        Some(FollowUpPhrase::OpenAgain),
        "open that again"
    );
}

#[test]
fn follow_openagain_kapital_5() {
    assert_eq!(
        parse_follow_up("OPEN THAT AGAIN."),
        Some(FollowUpPhrase::OpenAgain),
        "open that again"
    );
}

#[test]
fn follow_openagain_6() {
    assert_eq!(
        parse_follow_up("reopen that"),
        Some(FollowUpPhrase::OpenAgain),
        "reopen that"
    );
}

#[test]
fn follow_openagain_kapital_6() {
    assert_eq!(
        parse_follow_up("REOPEN THAT."),
        Some(FollowUpPhrase::OpenAgain),
        "reopen that"
    );
}

#[test]
fn follow_closelast_0() {
    assert_eq!(
        parse_follow_up("tutup yang tadi"),
        Some(FollowUpPhrase::CloseLast),
        "tutup yang tadi"
    );
}

#[test]
fn follow_closelast_kapital_0() {
    assert_eq!(
        parse_follow_up("TUTUP YANG TADI."),
        Some(FollowUpPhrase::CloseLast),
        "tutup yang tadi"
    );
}

#[test]
fn follow_closelast_1() {
    assert_eq!(
        parse_follow_up("tutup yang barusan"),
        Some(FollowUpPhrase::CloseLast),
        "tutup yang barusan"
    );
}

#[test]
fn follow_closelast_kapital_1() {
    assert_eq!(
        parse_follow_up("TUTUP YANG BARUSAN."),
        Some(FollowUpPhrase::CloseLast),
        "tutup yang barusan"
    );
}

#[test]
fn follow_closelast_2() {
    assert_eq!(
        parse_follow_up("tutup yang terakhir"),
        Some(FollowUpPhrase::CloseLast),
        "tutup yang terakhir"
    );
}

#[test]
fn follow_closelast_kapital_2() {
    assert_eq!(
        parse_follow_up("TUTUP YANG TERAKHIR."),
        Some(FollowUpPhrase::CloseLast),
        "tutup yang terakhir"
    );
}

#[test]
fn follow_closelast_3() {
    assert_eq!(
        parse_follow_up("close the last one"),
        Some(FollowUpPhrase::CloseLast),
        "close the last one"
    );
}

#[test]
fn follow_closelast_kapital_3() {
    assert_eq!(
        parse_follow_up("CLOSE THE LAST ONE."),
        Some(FollowUpPhrase::CloseLast),
        "close the last one"
    );
}

#[test]
fn follow_closethat_0() {
    assert_eq!(
        parse_follow_up("tutup yang itu"),
        Some(FollowUpPhrase::CloseThat),
        "tutup yang itu"
    );
}

#[test]
fn follow_closethat_kapital_0() {
    assert_eq!(
        parse_follow_up("TUTUP YANG ITU."),
        Some(FollowUpPhrase::CloseThat),
        "tutup yang itu"
    );
}

#[test]
fn follow_closethat_1() {
    assert_eq!(
        parse_follow_up("tutup itu"),
        Some(FollowUpPhrase::CloseThat),
        "tutup itu"
    );
}

#[test]
fn follow_closethat_kapital_1() {
    assert_eq!(
        parse_follow_up("TUTUP ITU."),
        Some(FollowUpPhrase::CloseThat),
        "tutup itu"
    );
}

#[test]
fn follow_closethat_2() {
    assert_eq!(
        parse_follow_up("close that"),
        Some(FollowUpPhrase::CloseThat),
        "close that"
    );
}

#[test]
fn follow_closethat_kapital_2() {
    assert_eq!(
        parse_follow_up("CLOSE THAT."),
        Some(FollowUpPhrase::CloseThat),
        "close that"
    );
}

#[test]
fn follow_closethat_3() {
    assert_eq!(
        parse_follow_up("close it"),
        Some(FollowUpPhrase::CloseThat),
        "close it"
    );
}

#[test]
fn follow_closethat_kapital_3() {
    assert_eq!(
        parse_follow_up("CLOSE IT."),
        Some(FollowUpPhrase::CloseThat),
        "close it"
    );
}

#[test]
fn follow_clickthat_0() {
    assert_eq!(
        parse_follow_up("klik yang itu"),
        Some(FollowUpPhrase::ClickThat),
        "klik yang itu"
    );
}

#[test]
fn follow_clickthat_kapital_0() {
    assert_eq!(
        parse_follow_up("KLIK YANG ITU."),
        Some(FollowUpPhrase::ClickThat),
        "klik yang itu"
    );
}

#[test]
fn follow_clickthat_1() {
    assert_eq!(
        parse_follow_up("klik yang tadi"),
        Some(FollowUpPhrase::ClickThat),
        "klik yang tadi"
    );
}

#[test]
fn follow_clickthat_kapital_1() {
    assert_eq!(
        parse_follow_up("KLIK YANG TADI."),
        Some(FollowUpPhrase::ClickThat),
        "klik yang tadi"
    );
}

#[test]
fn follow_clickthat_2() {
    assert_eq!(
        parse_follow_up("klik itu"),
        Some(FollowUpPhrase::ClickThat),
        "klik itu"
    );
}

#[test]
fn follow_clickthat_kapital_2() {
    assert_eq!(
        parse_follow_up("KLIK ITU."),
        Some(FollowUpPhrase::ClickThat),
        "klik itu"
    );
}

#[test]
fn follow_clickthat_3() {
    assert_eq!(
        parse_follow_up("aktifkan yang itu"),
        Some(FollowUpPhrase::ClickThat),
        "aktifkan yang itu"
    );
}

#[test]
fn follow_clickthat_kapital_3() {
    assert_eq!(
        parse_follow_up("AKTIFKAN YANG ITU."),
        Some(FollowUpPhrase::ClickThat),
        "aktifkan yang itu"
    );
}

#[test]
fn follow_clickthat_4() {
    assert_eq!(
        parse_follow_up("click that"),
        Some(FollowUpPhrase::ClickThat),
        "click that"
    );
}

#[test]
fn follow_clickthat_kapital_4() {
    assert_eq!(
        parse_follow_up("CLICK THAT."),
        Some(FollowUpPhrase::ClickThat),
        "click that"
    );
}

#[test]
fn follow_clickthat_5() {
    assert_eq!(
        parse_follow_up("activate that"),
        Some(FollowUpPhrase::ClickThat),
        "activate that"
    );
}

#[test]
fn follow_clickthat_kapital_5() {
    assert_eq!(
        parse_follow_up("ACTIVATE THAT."),
        Some(FollowUpPhrase::ClickThat),
        "activate that"
    );
}

#[test]
fn follow_continue_0() {
    assert_eq!(
        parse_follow_up("lanjutkan"),
        Some(FollowUpPhrase::Continue),
        "lanjutkan"
    );
}

#[test]
fn follow_continue_kapital_0() {
    assert_eq!(
        parse_follow_up("LANJUTKAN."),
        Some(FollowUpPhrase::Continue),
        "lanjutkan"
    );
}

#[test]
fn follow_continue_1() {
    assert_eq!(
        parse_follow_up("teruskan"),
        Some(FollowUpPhrase::Continue),
        "teruskan"
    );
}

#[test]
fn follow_continue_kapital_1() {
    assert_eq!(
        parse_follow_up("TERUSKAN."),
        Some(FollowUpPhrase::Continue),
        "teruskan"
    );
}

#[test]
fn follow_continue_2() {
    assert_eq!(
        parse_follow_up("lanjut"),
        Some(FollowUpPhrase::Continue),
        "lanjut"
    );
}

#[test]
fn follow_continue_kapital_2() {
    assert_eq!(
        parse_follow_up("LANJUT."),
        Some(FollowUpPhrase::Continue),
        "lanjut"
    );
}

#[test]
fn follow_continue_3() {
    assert_eq!(
        parse_follow_up("continue"),
        Some(FollowUpPhrase::Continue),
        "continue"
    );
}

#[test]
fn follow_continue_kapital_3() {
    assert_eq!(
        parse_follow_up("CONTINUE."),
        Some(FollowUpPhrase::Continue),
        "continue"
    );
}

#[test]
fn follow_blockedref_0() {
    assert_eq!(
        parse_follow_up("hapus yang itu"),
        Some(FollowUpPhrase::BlockedRef),
        "hapus yang itu"
    );
}

#[test]
fn follow_blockedref_kapital_0() {
    assert_eq!(
        parse_follow_up("HAPUS YANG ITU."),
        Some(FollowUpPhrase::BlockedRef),
        "hapus yang itu"
    );
}

#[test]
fn follow_blockedref_1() {
    assert_eq!(
        parse_follow_up("hapus yang tadi"),
        Some(FollowUpPhrase::BlockedRef),
        "hapus yang tadi"
    );
}

#[test]
fn follow_blockedref_kapital_1() {
    assert_eq!(
        parse_follow_up("HAPUS YANG TADI."),
        Some(FollowUpPhrase::BlockedRef),
        "hapus yang tadi"
    );
}

#[test]
fn follow_blockedref_2() {
    assert_eq!(
        parse_follow_up("hapus itu"),
        Some(FollowUpPhrase::BlockedRef),
        "hapus itu"
    );
}

#[test]
fn follow_blockedref_kapital_2() {
    assert_eq!(
        parse_follow_up("HAPUS ITU."),
        Some(FollowUpPhrase::BlockedRef),
        "hapus itu"
    );
}

#[test]
fn follow_blockedref_3() {
    assert_eq!(
        parse_follow_up("hapus yang barusan"),
        Some(FollowUpPhrase::BlockedRef),
        "hapus yang barusan"
    );
}

#[test]
fn follow_blockedref_kapital_3() {
    assert_eq!(
        parse_follow_up("HAPUS YANG BARUSAN."),
        Some(FollowUpPhrase::BlockedRef),
        "hapus yang barusan"
    );
}

#[test]
fn follow_blockedref_4() {
    assert_eq!(
        parse_follow_up("delete it"),
        Some(FollowUpPhrase::BlockedRef),
        "delete it"
    );
}

#[test]
fn follow_blockedref_kapital_4() {
    assert_eq!(
        parse_follow_up("DELETE IT."),
        Some(FollowUpPhrase::BlockedRef),
        "delete it"
    );
}

#[test]
fn follow_blockedref_5() {
    assert_eq!(
        parse_follow_up("delete that"),
        Some(FollowUpPhrase::BlockedRef),
        "delete that"
    );
}

#[test]
fn follow_blockedref_kapital_5() {
    assert_eq!(
        parse_follow_up("DELETE THAT."),
        Some(FollowUpPhrase::BlockedRef),
        "delete that"
    );
}

#[test]
fn follow_blockedref_6() {
    assert_eq!(
        parse_follow_up("delete the last one"),
        Some(FollowUpPhrase::BlockedRef),
        "delete the last one"
    );
}

#[test]
fn follow_blockedref_kapital_6() {
    assert_eq!(
        parse_follow_up("DELETE THE LAST ONE."),
        Some(FollowUpPhrase::BlockedRef),
        "delete the last one"
    );
}

#[test]
fn follow_blockedref_7() {
    assert_eq!(
        parse_follow_up("rm yang itu"),
        Some(FollowUpPhrase::BlockedRef),
        "rm yang itu"
    );
}

#[test]
fn follow_blockedref_kapital_7() {
    assert_eq!(
        parse_follow_up("RM YANG ITU."),
        Some(FollowUpPhrase::BlockedRef),
        "rm yang itu"
    );
}

#[test]
fn follow_blockedref_8() {
    assert_eq!(
        parse_follow_up("terminal yang barusan"),
        Some(FollowUpPhrase::BlockedRef),
        "terminal yang barusan"
    );
}

#[test]
fn follow_blockedref_kapital_8() {
    assert_eq!(
        parse_follow_up("TERMINAL YANG BARUSAN."),
        Some(FollowUpPhrase::BlockedRef),
        "terminal yang barusan"
    );
}

#[test]
fn follow_blockedref_9() {
    assert_eq!(
        parse_follow_up("terminal yang tadi"),
        Some(FollowUpPhrase::BlockedRef),
        "terminal yang tadi"
    );
}

#[test]
fn follow_blockedref_kapital_9() {
    assert_eq!(
        parse_follow_up("TERMINAL YANG TADI."),
        Some(FollowUpPhrase::BlockedRef),
        "terminal yang tadi"
    );
}

#[test]
fn follow_blockedref_10() {
    assert_eq!(
        parse_follow_up("buka terminal yang tadi"),
        Some(FollowUpPhrase::BlockedRef),
        "buka terminal yang tadi"
    );
}

#[test]
fn follow_blockedref_kapital_10() {
    assert_eq!(
        parse_follow_up("BUKA TERMINAL YANG TADI."),
        Some(FollowUpPhrase::BlockedRef),
        "buka terminal yang tadi"
    );
}

#[test]
fn follow_blockedref_11() {
    assert_eq!(
        parse_follow_up("jalankan yang barusan di terminal"),
        Some(FollowUpPhrase::BlockedRef),
        "jalankan yang barusan di terminal"
    );
}

#[test]
fn follow_blockedref_kapital_11() {
    assert_eq!(
        parse_follow_up("JALANKAN YANG BARUSAN DI TERMINAL."),
        Some(FollowUpPhrase::BlockedRef),
        "jalankan yang barusan di terminal"
    );
}

#[test]
fn follow_blockedref_12() {
    assert_eq!(
        parse_follow_up("jalankan itu di terminal"),
        Some(FollowUpPhrase::BlockedRef),
        "jalankan itu di terminal"
    );
}

#[test]
fn follow_blockedref_kapital_12() {
    assert_eq!(
        parse_follow_up("JALANKAN ITU DI TERMINAL."),
        Some(FollowUpPhrase::BlockedRef),
        "jalankan itu di terminal"
    );
}

#[test]
fn follow_blockedref_13() {
    assert_eq!(
        parse_follow_up("run that in terminal"),
        Some(FollowUpPhrase::BlockedRef),
        "run that in terminal"
    );
}

#[test]
fn follow_blockedref_kapital_13() {
    assert_eq!(
        parse_follow_up("RUN THAT IN TERMINAL."),
        Some(FollowUpPhrase::BlockedRef),
        "run that in terminal"
    );
}

#[test]
fn follow_blockedref_14() {
    assert_eq!(
        parse_follow_up("run it in the terminal"),
        Some(FollowUpPhrase::BlockedRef),
        "run it in the terminal"
    );
}

#[test]
fn follow_blockedref_kapital_14() {
    assert_eq!(
        parse_follow_up("RUN IT IN THE TERMINAL."),
        Some(FollowUpPhrase::BlockedRef),
        "run it in the terminal"
    );
}

#[test]
fn follow_blockedref_15() {
    assert_eq!(
        parse_follow_up("buka lagi url lokal itu"),
        Some(FollowUpPhrase::BlockedRef),
        "buka lagi url lokal itu"
    );
}

#[test]
fn follow_blockedref_kapital_15() {
    assert_eq!(
        parse_follow_up("BUKA LAGI URL LOKAL ITU."),
        Some(FollowUpPhrase::BlockedRef),
        "buka lagi url lokal itu"
    );
}

#[test]
fn follow_blockedref_16() {
    assert_eq!(
        parse_follow_up("open that local url again"),
        Some(FollowUpPhrase::BlockedRef),
        "open that local url again"
    );
}

#[test]
fn follow_blockedref_kapital_16() {
    assert_eq!(
        parse_follow_up("OPEN THAT LOCAL URL AGAIN."),
        Some(FollowUpPhrase::BlockedRef),
        "open that local url again"
    );
}

#[test]
fn follow_blockedref_17() {
    assert_eq!(
        parse_follow_up("bayar yang itu"),
        Some(FollowUpPhrase::BlockedRef),
        "bayar yang itu"
    );
}

#[test]
fn follow_blockedref_kapital_17() {
    assert_eq!(
        parse_follow_up("BAYAR YANG ITU."),
        Some(FollowUpPhrase::BlockedRef),
        "bayar yang itu"
    );
}

#[test]
fn follow_blockedref_18() {
    assert_eq!(
        parse_follow_up("transfer yang tadi"),
        Some(FollowUpPhrase::BlockedRef),
        "transfer yang tadi"
    );
}

#[test]
fn follow_blockedref_kapital_18() {
    assert_eq!(
        parse_follow_up("TRANSFER YANG TADI."),
        Some(FollowUpPhrase::BlockedRef),
        "transfer yang tadi"
    );
}

#[test]
fn follow_blockedref_19() {
    assert_eq!(
        parse_follow_up("pay that"),
        Some(FollowUpPhrase::BlockedRef),
        "pay that"
    );
}

#[test]
fn follow_blockedref_kapital_19() {
    assert_eq!(
        parse_follow_up("PAY THAT."),
        Some(FollowUpPhrase::BlockedRef),
        "pay that"
    );
}

#[test]
fn follow_blockedref_20() {
    assert_eq!(
        parse_follow_up("password yang tadi"),
        Some(FollowUpPhrase::BlockedRef),
        "password yang tadi"
    );
}

#[test]
fn follow_blockedref_kapital_20() {
    assert_eq!(
        parse_follow_up("PASSWORD YANG TADI."),
        Some(FollowUpPhrase::BlockedRef),
        "password yang tadi"
    );
}

#[test]
fn follow_blockedref_21() {
    assert_eq!(
        parse_follow_up("sandi yang tadi"),
        Some(FollowUpPhrase::BlockedRef),
        "sandi yang tadi"
    );
}

#[test]
fn follow_blockedref_kapital_21() {
    assert_eq!(
        parse_follow_up("SANDI YANG TADI."),
        Some(FollowUpPhrase::BlockedRef),
        "sandi yang tadi"
    );
}

#[test]
fn follow_ordinal_0() {
    assert_eq!(
        parse_follow_up("yang pertama"),
        Some(FollowUpPhrase::Ordinal(1))
    );
}

#[test]
fn follow_ordinal_1() {
    assert_eq!(
        parse_follow_up("yang kedua"),
        Some(FollowUpPhrase::Ordinal(2))
    );
}

#[test]
fn follow_ordinal_2() {
    assert_eq!(
        parse_follow_up("yang ketiga"),
        Some(FollowUpPhrase::Ordinal(3))
    );
}

#[test]
fn follow_ordinal_3() {
    assert_eq!(
        parse_follow_up("yang keempat"),
        Some(FollowUpPhrase::Ordinal(4))
    );
}

#[test]
fn follow_ordinal_4() {
    assert_eq!(
        parse_follow_up("yang kelima"),
        Some(FollowUpPhrase::Ordinal(5))
    );
}

#[test]
fn follow_ordinal_5() {
    assert_eq!(
        parse_follow_up("yang keenam"),
        Some(FollowUpPhrase::Ordinal(6))
    );
}

#[test]
fn follow_ordinal_6() {
    assert_eq!(
        parse_follow_up("yang ketujuh"),
        Some(FollowUpPhrase::Ordinal(7))
    );
}

#[test]
fn follow_ordinal_7() {
    assert_eq!(
        parse_follow_up("yang kedelapan"),
        Some(FollowUpPhrase::Ordinal(8))
    );
}

#[test]
fn follow_ordinal_8() {
    assert_eq!(
        parse_follow_up("yang kesembilan"),
        Some(FollowUpPhrase::Ordinal(9))
    );
}

#[test]
fn follow_ordinal_9() {
    assert_eq!(
        parse_follow_up("yang kesepuluh"),
        Some(FollowUpPhrase::Ordinal(10))
    );
}

#[test]
fn follow_ordinal_10() {
    assert_eq!(
        parse_follow_up("the first one"),
        Some(FollowUpPhrase::Ordinal(1))
    );
}

#[test]
fn follow_ordinal_11() {
    assert_eq!(
        parse_follow_up("the second one"),
        Some(FollowUpPhrase::Ordinal(2))
    );
}

#[test]
fn follow_ordinal_12() {
    assert_eq!(
        parse_follow_up("the third one"),
        Some(FollowUpPhrase::Ordinal(3))
    );
}

#[test]
fn follow_named_0() {
    assert_eq!(
        parse_follow_up("yang laporan"),
        Some(FollowUpPhrase::Named("laporan".to_string()))
    );
}

#[test]
fn follow_named_1() {
    assert_eq!(
        parse_follow_up("laporan saja"),
        Some(FollowUpPhrase::Named("laporan".to_string()))
    );
}

#[test]
fn follow_named_2() {
    assert_eq!(
        parse_follow_up("the laporan one"),
        Some(FollowUpPhrase::Named("laporan".to_string()))
    );
}

#[test]
fn follow_named_3() {
    assert_eq!(
        parse_follow_up("yang catatan"),
        Some(FollowUpPhrase::Named("catatan".to_string()))
    );
}

#[test]
fn follow_named_4() {
    assert_eq!(
        parse_follow_up("yang utama"),
        Some(FollowUpPhrase::Named("utama".to_string()))
    );
}

#[test]
fn follow_readref_0() {
    assert_eq!(
        parse_follow_up("baca yang kedua"),
        Some(FollowUpPhrase::ReadRef(RefSel::Ordinal(2)))
    );
}

#[test]
fn follow_readref_1() {
    assert_eq!(
        parse_follow_up("baca yang itu"),
        Some(FollowUpPhrase::ReadRef(RefSel::That))
    );
}

#[test]
fn follow_readref_2() {
    assert_eq!(
        parse_follow_up("read the second one"),
        Some(FollowUpPhrase::ReadRef(RefSel::Ordinal(2)))
    );
}

#[test]
fn follow_readref_3() {
    assert_eq!(
        parse_follow_up("baca yang laporan"),
        Some(FollowUpPhrase::ReadRef(RefSel::Named(
            "laporan".to_string()
        )))
    );
}

#[test]
fn follow_readref_4() {
    assert_eq!(
        parse_follow_up("read that"),
        Some(FollowUpPhrase::ReadRef(RefSel::That))
    );
}

#[test]
fn follow_volume_0() {
    assert_eq!(
        parse_follow_up("naikkan lagi"),
        Some(FollowUpPhrase::Raise(None)),
        "naikkan lagi"
    );
}

#[test]
fn follow_volume_1() {
    assert_eq!(
        parse_follow_up("naikkan lagi 10"),
        Some(FollowUpPhrase::Raise(Some(10))),
        "naikkan lagi 10"
    );
}

#[test]
fn follow_volume_2() {
    assert_eq!(
        parse_follow_up("turunkan lagi"),
        Some(FollowUpPhrase::Lower(None)),
        "turunkan lagi"
    );
}

#[test]
fn follow_volume_3() {
    assert_eq!(
        parse_follow_up("turunkan lagi 5"),
        Some(FollowUpPhrase::Lower(Some(5))),
        "turunkan lagi 5"
    );
}

#[test]
fn follow_volume_4() {
    assert_eq!(
        parse_follow_up("raise it again"),
        Some(FollowUpPhrase::Raise(None)),
        "raise it again"
    );
}

#[test]
fn follow_volume_5() {
    assert_eq!(
        parse_follow_up("raise it by 10"),
        Some(FollowUpPhrase::Raise(Some(10))),
        "raise it by 10"
    );
}

#[test]
fn follow_volume_6() {
    assert_eq!(
        parse_follow_up("lower it by 5"),
        Some(FollowUpPhrase::Lower(Some(5))),
        "lower it by 5"
    );
}

#[test]
fn follow_volume_7() {
    assert_eq!(
        parse_follow_up("volume naik lagi"),
        Some(FollowUpPhrase::Raise(None)),
        "volume naik lagi"
    );
}

#[test]
fn follow_volume_8() {
    assert_eq!(
        parse_follow_up("volume turun lagi"),
        Some(FollowUpPhrase::Lower(None)),
        "volume turun lagi"
    );
}

#[test]
fn follow_klarifikasi_0() {
    assert!(
        matches!(
            parse_follow_up("naikkan sedikit"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "naikkan sedikit"
    );
}

#[test]
fn follow_klarifikasi_1() {
    assert!(
        matches!(
            parse_follow_up("turunkan sedikit"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "turunkan sedikit"
    );
}

#[test]
fn follow_klarifikasi_2() {
    assert!(
        matches!(
            parse_follow_up("hal yang sama"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "hal yang sama"
    );
}

#[test]
fn follow_klarifikasi_3() {
    assert!(
        matches!(
            parse_follow_up("yang sama"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "yang sama"
    );
}

#[test]
fn follow_klarifikasi_4() {
    assert!(
        matches!(
            parse_follow_up("do the same"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "do the same"
    );
}

#[test]
fn follow_klarifikasi_5() {
    assert!(
        matches!(
            parse_follow_up("simpan sebagai catatan.txt"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "simpan sebagai catatan.txt"
    );
}

#[test]
fn follow_klarifikasi_6() {
    assert!(
        matches!(
            parse_follow_up("save as catatan.txt"),
            Some(FollowUpPhrase::ClarifyOnly(_))
        ),
        "save as catatan.txt"
    );
}

#[test]
fn bukan_follow_0() {
    assert_eq!(
        parse_follow_up("ulangi lalu hapus berkas"),
        None,
        "ulangi lalu hapus berkas"
    );
}

#[test]
fn bukan_follow_1() {
    assert_eq!(
        parse_follow_up("yang tadi passwordnya apa"),
        None,
        "yang tadi passwordnya apa"
    );
}

#[test]
fn bukan_follow_2() {
    assert_eq!(parse_follow_up(""), None, "");
}

#[test]
fn bukan_follow_3() {
    assert_eq!(parse_follow_up("status"), None, "status");
}

#[test]
fn bukan_follow_4() {
    assert_eq!(parse_follow_up("buka firefox"), None, "buka firefox");
}

#[test]
fn bukan_follow_5() {
    assert_eq!(parse_follow_up("yang"), None, "yang");
}

#[test]
fn bukan_follow_6() {
    assert_eq!(parse_follow_up("saja"), None, "saja");
}

#[test]
fn bukan_follow_7() {
    assert_eq!(
        parse_follow_up("baca catatan.txt"),
        None,
        "baca catatan.txt"
    );
}

#[test]
fn bukan_follow_8() {
    assert_eq!(parse_follow_up("naikkan 10"), None, "naikkan 10");
}

#[test]
fn bukan_follow_9() {
    assert_eq!(
        parse_follow_up("ulangi dan transfer uang"),
        None,
        "ulangi dan transfer uang"
    );
}

#[test]
fn bukan_follow_10() {
    assert_eq!(
        parse_follow_up("batalkan lalu buka https://example.com"),
        None,
        "batalkan lalu buka https://example.com"
    );
}

#[test]
fn bukan_follow_11() {
    assert_eq!(
        parse_follow_up("yang kedua lalu hapus itu"),
        None,
        "yang kedua lalu hapus itu"
    );
}

#[test]
fn bukan_follow_12() {
    assert_eq!(
        parse_follow_up("klik yang itu sekarang juga hapus"),
        None,
        "klik yang itu sekarang juga hapus"
    );
}

#[test]
fn bukan_follow_13() {
    assert_eq!(
        parse_follow_up("lanjutkan dan setujui semua"),
        None,
        "lanjutkan dan setujui semua"
    );
}

#[test]
fn kandidat_segar_0() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 1,
        created_ms: 100_000,
        epoch: 3,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(100_000, 3));
    assert!(!set.is_fresh(100_000, 4), "epoch lain basi");
}

#[test]
fn kandidat_segar_1() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 1,
        created_ms: 100_000,
        epoch: 3,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(100_000 + 1000, 3));
    assert!(!set.is_fresh(100_000 + 1000, 4), "epoch lain basi");
}

#[test]
fn kandidat_segar_2() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 1,
        created_ms: 100_000,
        epoch: 3,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(100_000 + 30000, 3));
    assert!(!set.is_fresh(100_000 + 30000, 4), "epoch lain basi");
}

#[test]
fn kandidat_segar_3() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 1,
        created_ms: 100_000,
        epoch: 3,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(100_000 + 59999, 3));
    assert!(!set.is_fresh(100_000 + 59999, 4), "epoch lain basi");
}

#[test]
fn kandidat_basi_waktu() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 1,
        created_ms: 100_000,
        epoch: 3,
        snapshot_hash: None,
    };
    assert!(!set.is_fresh(100_000 + 10 * 60 * 1000, 3));
}

#[test]
fn label_kandidat_app() {
    assert_eq!(CandidateKind::App.label(), "aplikasi");
}

#[test]
fn label_kandidat_window() {
    assert_eq!(CandidateKind::Window.label(), "jendela");
}

#[test]
fn label_kandidat_element() {
    assert_eq!(CandidateKind::Element.label(), "elemen");
}

#[test]
fn label_kandidat_file() {
    assert_eq!(CandidateKind::File.label(), "berkas");
}

#[test]
fn label_kandidat_memory() {
    assert_eq!(CandidateKind::Memory.label(), "memori");
}

// ---- Tambahan tanda baca/epoch ----
#[test]
fn follow_tanda_baca_0() {
    assert!(parse_follow_up("ulangi!").is_some());
    assert!(parse_follow_up("ulangi.").is_some());
}

#[test]
fn follow_tanda_baca_1() {
    assert!(parse_follow_up("batalkan!").is_some());
    assert!(parse_follow_up("batalkan.").is_some());
}

#[test]
fn follow_tanda_baca_2() {
    assert!(parse_follow_up("yang itu!").is_some());
    assert!(parse_follow_up("yang itu.").is_some());
}

#[test]
fn follow_tanda_baca_3() {
    assert!(parse_follow_up("yang mana!").is_some());
    assert!(parse_follow_up("yang mana.").is_some());
}

#[test]
fn follow_tanda_baca_4() {
    assert!(parse_follow_up("berikutnya!").is_some());
    assert!(parse_follow_up("berikutnya.").is_some());
}

#[test]
fn follow_tanda_baca_5() {
    assert!(parse_follow_up("sebelumnya!").is_some());
    assert!(parse_follow_up("sebelumnya.").is_some());
}

#[test]
fn follow_tanda_baca_6() {
    assert!(parse_follow_up("buka lagi!").is_some());
    assert!(parse_follow_up("buka lagi.").is_some());
}

#[test]
fn follow_tanda_baca_7() {
    assert!(parse_follow_up("lanjutkan!").is_some());
    assert!(parse_follow_up("lanjutkan.").is_some());
}

#[test]
fn follow_tanda_baca_8() {
    assert!(parse_follow_up("yang pertama!").is_some());
    assert!(parse_follow_up("yang pertama.").is_some());
}

#[test]
fn follow_tanda_baca_9() {
    assert!(parse_follow_up("yang kedua!").is_some());
    assert!(parse_follow_up("yang kedua.").is_some());
}

#[test]
fn follow_terlarang_kapital_0() {
    assert_eq!(
        parse_follow_up("HAPUS YANG ITU"),
        Some(FollowUpPhrase::BlockedRef)
    );
}

#[test]
fn follow_terlarang_kapital_1() {
    assert_eq!(
        parse_follow_up("DELETE IT"),
        Some(FollowUpPhrase::BlockedRef)
    );
}

#[test]
fn follow_terlarang_kapital_2() {
    assert_eq!(
        parse_follow_up("BAYAR YANG ITU"),
        Some(FollowUpPhrase::BlockedRef)
    );
}

#[test]
fn follow_terlarang_kapital_3() {
    assert_eq!(
        parse_follow_up("PASSWORD YANG TADI"),
        Some(FollowUpPhrase::BlockedRef)
    );
}

#[test]
fn follow_terlarang_kapital_4() {
    assert_eq!(
        parse_follow_up("TERMINAL YANG TADI"),
        Some(FollowUpPhrase::BlockedRef)
    );
}

#[test]
fn kandidat_epoch_0() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 0,
        created_ms: 5000,
        epoch: 0,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 0));
    assert!(!set.is_fresh(6000, 1));
}

#[test]
fn kandidat_epoch_1() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 1,
        created_ms: 5000,
        epoch: 1,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 1));
    assert!(!set.is_fresh(6000, 1 + 1));
}

#[test]
fn kandidat_epoch_2() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 2,
        created_ms: 5000,
        epoch: 2,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 2));
    assert!(!set.is_fresh(6000, 2 + 1));
}

#[test]
fn kandidat_epoch_3() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 3,
        created_ms: 5000,
        epoch: 3,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 3));
    assert!(!set.is_fresh(6000, 3 + 1));
}

#[test]
fn kandidat_epoch_4() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 4,
        created_ms: 5000,
        epoch: 4,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 4));
    assert!(!set.is_fresh(6000, 4 + 1));
}

#[test]
fn kandidat_epoch_5() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 5,
        created_ms: 5000,
        epoch: 5,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 5));
    assert!(!set.is_fresh(6000, 5 + 1));
}

#[test]
fn kandidat_epoch_6() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 6,
        created_ms: 5000,
        epoch: 6,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 6));
    assert!(!set.is_fresh(6000, 6 + 1));
}

#[test]
fn kandidat_epoch_7() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 7,
        created_ms: 5000,
        epoch: 7,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 7));
    assert!(!set.is_fresh(6000, 7 + 1));
}

#[test]
fn kandidat_epoch_8() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 8,
        created_ms: 5000,
        epoch: 8,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 8));
    assert!(!set.is_fresh(6000, 8 + 1));
}

#[test]
fn kandidat_epoch_9() {
    let set = CandidateSet {
        intent: CandidateIntent::Info,
        items: Vec::new(),
        generation: 9,
        created_ms: 5000,
        epoch: 9,
        snapshot_hash: None,
    };
    assert!(set.is_fresh(6000, 9));
    assert!(!set.is_fresh(6000, 9 + 1));
}
