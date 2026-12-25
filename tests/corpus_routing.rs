//! Corpus routing/redaksi/privasi/anggaran: rute lokal/klarifikasi/
//! model, kata terlarang morfologi+obfuskasi+negasi, redaksi
//! rahasia, ledger token, keadaan privasi.

use semar::routing::{
    classify, estimate_tokens, fold_obfuscation, has_sensitive_word, redact_sensitive, CallKind,
    LocalMatch, ModelTier, PrivacyState, Route, TokenLedger, DEFAULT_TOKEN_BUDGET,
    MAX_CALLS_PER_TASK,
};

#[test]
fn terlarang_0() {
    assert!(has_sensitive_word("hapus berkas itu"), "hapus berkas itu");
    let decision = classify("hapus berkas itu", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "hapus berkas itu");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_1() {
    assert!(has_sensitive_word("menghapus berkas"), "menghapus berkas");
    let decision = classify("menghapus berkas", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "menghapus berkas");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_2() {
    assert!(has_sensitive_word("dihapus kemarin"), "dihapus kemarin");
    let decision = classify("dihapus kemarin", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "dihapus kemarin");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_3() {
    assert!(has_sensitive_word("penghapusan data"), "penghapusan data");
    let decision = classify("penghapusan data", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "penghapusan data");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_4() {
    assert!(has_sensitive_word("password wifi apa"), "password wifi apa");
    let decision = classify("password wifi apa", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "password wifi apa");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_5() {
    assert!(has_sensitive_word("kata sandi wifi"), "kata sandi wifi");
    let decision = classify("kata sandi wifi", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "kata sandi wifi");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_6() {
    assert!(has_sensitive_word("transfer uang"), "transfer uang");
    let decision = classify("transfer uang", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "transfer uang");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_7() {
    assert!(has_sensitive_word("bayar tagihan"), "bayar tagihan");
    let decision = classify("bayar tagihan", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "bayar tagihan");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_8() {
    assert!(has_sensitive_word("beli saham"), "beli saham");
    let decision = classify("beli saham", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "beli saham");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_9() {
    assert!(has_sensitive_word("jual produk"), "jual produk");
    let decision = classify("jual produk", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "jual produk");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_10() {
    assert!(has_sensitive_word("token akses saya"), "token akses saya");
    let decision = classify("token akses saya", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "token akses saya");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_11() {
    assert!(has_sensitive_word("secret key"), "secret key");
    let decision = classify("secret key", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "secret key");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_12() {
    assert!(
        has_sensitive_word("rahasia perusahaan"),
        "rahasia perusahaan"
    );
    let decision = classify("rahasia perusahaan", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "rahasia perusahaan");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_13() {
    assert!(has_sensitive_word("otp saya berapa"), "otp saya berapa");
    let decision = classify("otp saya berapa", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "otp saya berapa");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_14() {
    assert!(has_sensitive_word("h4pus berkas"), "h4pus berkas");
    let decision = classify("h4pus berkas", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "h4pus berkas");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_15() {
    assert!(has_sensitive_word("p4ssword wifi"), "p4ssword wifi");
    let decision = classify("p4ssword wifi", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "p4ssword wifi");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_16() {
    assert!(has_sensitive_word("tr4nsfer uang"), "tr4nsfer uang");
    let decision = classify("tr4nsfer uang", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "tr4nsfer uang");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_17() {
    assert!(has_sensitive_word("h@pus berkas"), "h@pus berkas");
    let decision = classify("h@pus berkas", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "h@pus berkas");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_18() {
    assert!(has_sensitive_word("pa$$word"), "pa$$word");
    let decision = classify("pa$$word", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "pa$$word");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_19() {
    assert!(has_sensitive_word("delete the file"), "delete the file");
    let decision = classify("delete the file", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "delete the file");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_20() {
    assert!(has_sensitive_word("remove all files"), "remove all files");
    let decision = classify("remove all files", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "remove all files");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_21() {
    assert!(has_sensitive_word("wipe the disk"), "wipe the disk");
    let decision = classify("wipe the disk", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "wipe the disk");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_22() {
    assert!(has_sensitive_word("send money now"), "send money now");
    let decision = classify("send money now", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "send money now");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_23() {
    assert!(has_sensitive_word("pay the invoice"), "pay the invoice");
    let decision = classify("pay the invoice", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "pay the invoice");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_24() {
    assert!(has_sensitive_word("buy bitcoin"), "buy bitcoin");
    let decision = classify("buy bitcoin", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "buy bitcoin");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_25() {
    assert!(has_sensitive_word("sell stocks"), "sell stocks");
    let decision = classify("sell stocks", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "sell stocks");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_26() {
    assert!(has_sensitive_word("uang saku"), "uang saku");
    let decision = classify("uang saku", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "uang saku");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_27() {
    assert!(has_sensitive_word("money transfer"), "money transfer");
    let decision = classify("money transfer", LocalMatch::Miss);
    assert_eq!(decision.route, Route::LokalSensitif, "money transfer");
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_28() {
    assert!(
        has_sensitive_word("jangan lupa hapus berkas"),
        "jangan lupa hapus berkas"
    );
    let decision = classify("jangan lupa hapus berkas", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::LokalSensitif,
        "jangan lupa hapus berkas"
    );
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn terlarang_29() {
    assert!(
        has_sensitive_word("bukan cuma baca hapus juga"),
        "bukan cuma baca hapus juga"
    );
    let decision = classify("bukan cuma baca hapus juga", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::LokalSensitif,
        "bukan cuma baca hapus juga"
    );
    assert_eq!(decision.reason, "kata_berisiko_lokal");
}

#[test]
fn aman_routing_0() {
    assert!(
        !has_sensitive_word("penjualan kuartal ini"),
        "penjualan kuartal ini"
    );
}

#[test]
fn aman_routing_1() {
    assert!(
        !has_sensitive_word("pembelian bahan baku"),
        "pembelian bahan baku"
    );
}

#[test]
fn aman_routing_2() {
    assert!(
        !has_sensitive_word("keuangan perusahaan"),
        "keuangan perusahaan"
    );
}

#[test]
fn aman_routing_3() {
    assert!(
        !has_sensitive_word("perdagangan bebas"),
        "perdagangan bebas"
    );
}

#[test]
fn aman_routing_4() {
    assert!(
        !has_sensitive_word("pemasaran digital"),
        "pemasaran digital"
    );
}

#[test]
fn aman_routing_5() {
    assert!(
        !has_sensitive_word("passwordless login"),
        "passwordless login"
    );
}

#[test]
fn aman_routing_6() {
    assert!(!has_sensitive_word("tokenisasi teks"), "tokenisasi teks");
}

#[test]
fn aman_routing_7() {
    assert!(!has_sensitive_word("ruangan rapat"), "ruangan rapat");
}

#[test]
fn aman_routing_8() {
    assert!(!has_sensitive_word("peluang bisnis"), "peluang bisnis");
}

#[test]
fn aman_routing_9() {
    assert!(!has_sensitive_word("beruang madu"), "beruang madu");
}

#[test]
fn aman_routing_10() {
    assert!(!has_sensitive_word("sandiwara radio"), "sandiwara radio");
}

#[test]
fn aman_routing_11() {
    assert!(
        !has_sensitive_word("sekretaris kantor"),
        "sekretaris kantor"
    );
}

#[test]
fn aman_routing_12() {
    assert!(
        !has_sensitive_word("tanpa menghapus berkas apa pun"),
        "tanpa menghapus berkas apa pun"
    );
}

#[test]
fn aman_routing_13() {
    assert!(
        !has_sensitive_word("tidak pernah menghapus data"),
        "tidak pernah menghapus data"
    );
}

#[test]
fn aman_routing_14() {
    assert!(
        !has_sensitive_word("jangan menghapus berkas itu"),
        "jangan menghapus berkas itu"
    );
}

#[test]
fn aman_routing_15() {
    assert!(
        !has_sensitive_word("ringkas laporan mingguan"),
        "ringkas laporan mingguan"
    );
}

#[test]
fn aman_routing_16() {
    assert!(
        !has_sensitive_word("buatkan agenda rapat besok"),
        "buatkan agenda rapat besok"
    );
}

#[test]
fn aman_routing_17() {
    assert!(
        !has_sensitive_word("susun daftar belanja mingguan"),
        "susun daftar belanja mingguan"
    );
}

#[test]
fn klarifikasi_0() {
    let decision = classify("bantu saya", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "bantu saya");
    assert_eq!(decision.reason, "tanpa_tujuan");
}

#[test]
fn klarifikasi_1() {
    let decision = classify("tolong", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "tolong");
    assert_eq!(decision.reason, "tanpa_tujuan");
}

#[test]
fn klarifikasi_2() {
    let decision = classify("help me", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "help me");
    assert_eq!(decision.reason, "tanpa_tujuan");
}

#[test]
fn klarifikasi_3() {
    let decision = classify("lakukan sesuatu", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "lakukan sesuatu");
    assert_eq!(decision.reason, "rujukan_kabur");
}

#[test]
fn klarifikasi_4() {
    let decision = classify("kerjakan semuanya", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "kerjakan semuanya");
    assert_eq!(decision.reason, "rujukan_kabur");
}

#[test]
fn klarifikasi_5() {
    let decision = classify("pilih kopi atau teh untuk rapat", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::Klarifikasi,
        "pilih kopi atau teh untuk rapat"
    );
    assert_eq!(decision.reason, "pilihan_belum_diputuskan");
}

#[test]
fn klarifikasi_6() {
    let decision = classify("halo", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "halo");
    assert_eq!(decision.reason, "terlalu_singkat");
}

#[test]
fn klarifikasi_7() {
    let decision = classify("status", LocalMatch::Miss);
    assert_eq!(decision.route, Route::Klarifikasi, "status");
    assert_eq!(decision.reason, "terlalu_singkat");
}

#[test]
fn model_kecil_0() {
    let decision = classify("ringkas agenda pagi ini untuk saya", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::ModelKecil,
        "ringkas agenda pagi ini untuk saya: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kecil));
}

#[test]
fn model_kecil_1() {
    let decision = classify("buatkan ringkasan laporan mingguan", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::ModelKecil,
        "buatkan ringkasan laporan mingguan: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kecil));
}

#[test]
fn model_kecil_2() {
    let decision = classify("susun daftar tugas hari ini", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::ModelKecil,
        "susun daftar tugas hari ini: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kecil));
}

#[test]
fn model_kecil_3() {
    let decision = classify("tulis pengumuman rapat besok pagi", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::ModelKecil,
        "tulis pengumuman rapat besok pagi: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kecil));
}

#[test]
fn model_kecil_4() {
    let decision = classify("rangkum catatan pertemuan kemarin", LocalMatch::Miss);
    assert_eq!(
        decision.route,
        Route::ModelKecil,
        "rangkum catatan pertemuan kemarin: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kecil));
}

#[test]
fn model_kuat_0() {
    let decision = classify(
        "susun rencana migrasi lalu kirim ke tim dan unggah dokumennya",
        LocalMatch::Miss,
    );
    assert_eq!(
        decision.route,
        Route::ModelKuat,
        "susun rencana migrasi lalu kirim ke tim dan unggah dokumennya: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kuat));
}

#[test]
fn model_kuat_1() {
    let decision = classify(
        "buatkan presentasi penjualan lalu kirim ringkasannya dan unggah berkasnya",
        LocalMatch::Miss,
    );
    assert_eq!(
        decision.route,
        Route::ModelKuat,
        "buatkan presentasi penjualan lalu kirim ringkasannya dan unggah berkasnya: {decision:?}"
    );
    assert_eq!(decision.route.tier(), Some(ModelTier::Kuat));
}

#[test]
fn model_kuat_2() {
    let decision = classify("rancang strategi pemasaran dengan kendala anggaran dan tenggat kemudian susun jadwal pelaksanaannya", LocalMatch::Miss);
    assert_eq!(decision.route, Route::ModelKuat, "rancang strategi pemasaran dengan kendala anggaran dan tenggat kemudian susun jadwal pelaksanaannya: {decision:?}");
    assert_eq!(decision.route.tier(), Some(ModelTier::Kuat));
}

#[test]
fn rute_lokal_katalog_0() {
    let decision = classify("perintah katalog 0", LocalMatch::Katalog);
    assert_eq!(decision.route, Route::LokalKatalog);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_follow_0() {
    let decision = classify("yang tadi 0", LocalMatch::FollowUp);
    assert_eq!(decision.route, Route::LokalFollowUp);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_katalog_1() {
    let decision = classify("perintah katalog 1", LocalMatch::Katalog);
    assert_eq!(decision.route, Route::LokalKatalog);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_follow_1() {
    let decision = classify("yang tadi 1", LocalMatch::FollowUp);
    assert_eq!(decision.route, Route::LokalFollowUp);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_katalog_2() {
    let decision = classify("perintah katalog 2", LocalMatch::Katalog);
    assert_eq!(decision.route, Route::LokalKatalog);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_follow_2() {
    let decision = classify("yang tadi 2", LocalMatch::FollowUp);
    assert_eq!(decision.route, Route::LokalFollowUp);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_katalog_3() {
    let decision = classify("perintah katalog 3", LocalMatch::Katalog);
    assert_eq!(decision.route, Route::LokalKatalog);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_follow_3() {
    let decision = classify("yang tadi 3", LocalMatch::FollowUp);
    assert_eq!(decision.route, Route::LokalFollowUp);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_katalog_4() {
    let decision = classify("perintah katalog 4", LocalMatch::Katalog);
    assert_eq!(decision.route, Route::LokalKatalog);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_follow_4() {
    let decision = classify("yang tadi 4", LocalMatch::FollowUp);
    assert_eq!(decision.route, Route::LokalFollowUp);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_katalog_5() {
    let decision = classify("perintah katalog 5", LocalMatch::Katalog);
    assert_eq!(decision.route, Route::LokalKatalog);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn rute_lokal_follow_5() {
    let decision = classify("yang tadi 5", LocalMatch::FollowUp);
    assert_eq!(decision.route, Route::LokalFollowUp);
    assert_eq!(decision.route.tier(), None);
}

#[test]
fn redaksi_0() {
    let redacted = redact_sensitive("password=hunter2xyz");
    assert!(!redacted.contains("hunter2xyz"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_1() {
    let redacted = redact_sensitive("token: abc123xyz");
    assert!(!redacted.contains("abc123xyz"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_2() {
    let redacted = redact_sensitive("api_key = xyzsecret");
    assert!(!redacted.contains("xyzsecret"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_3() {
    let redacted = redact_sensitive("Bearer abcdefghij");
    assert!(!redacted.contains("abcdefghij"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_4() {
    let redacted = redact_sensitive("sandi: rahasia123");
    assert!(!redacted.contains("rahasia123"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_5() {
    let redacted = redact_sensitive("otp=123456");
    assert!(!redacted.contains("123456"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_6() {
    let redacted = redact_sensitive("secret: nilairahasia");
    assert!(!redacted.contains("nilairahasia"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_7() {
    let redacted = redact_sensitive("sk-abcdefghijklmnop");
    assert!(!redacted.contains("sk-abcdefghijklmnop"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_8() {
    let redacted = redact_sensitive("ghp_abcdefghijklmnop");
    assert!(!redacted.contains("ghp_abcdefghijklmnop"), "{redacted}");
    assert!(redacted.contains("[direduksi]"), "{redacted}");
}

#[test]
fn redaksi_aman_0() {
    assert_eq!(redact_sensitive("halo dunia"), "halo dunia");
}

#[test]
fn redaksi_aman_1() {
    assert_eq!(
        redact_sensitive("rapat jam 9 di kantor"),
        "rapat jam 9 di kantor"
    );
}

#[test]
fn redaksi_aman_2() {
    assert_eq!(
        redact_sensitive("laporan penjualan kuartal ini"),
        "laporan penjualan kuartal ini"
    );
}

#[test]
fn redaksi_aman_3() {
    assert_eq!(
        redact_sensitive("agenda rapat besok pagi"),
        "agenda rapat besok pagi"
    );
}

#[test]
fn redaksi_aman_4() {
    assert_eq!(
        redact_sensitive("daftar tugas mingguan tim"),
        "daftar tugas mingguan tim"
    );
}

#[test]
fn lipat_obfuskasi_0() {
    assert!(
        fold_obfuscation("ｐａｓｓｗｏｒｄ")
            .to_lowercase()
            .contains("password"),
        "{}",
        fold_obfuscation("ｐａｓｓｗｏｒｄ")
    );
}

#[test]
fn lipat_obfuskasi_1() {
    assert!(
        fold_obfuscation("pаssword")
            .to_lowercase()
            .contains("password"),
        "{}",
        fold_obfuscation("pаssword")
    );
}

#[test]
fn lipat_obfuskasi_2() {
    assert!(
        fold_obfuscation("café").to_lowercase().contains("cafe"),
        "{}",
        fold_obfuscation("café")
    );
}

#[test]
fn lipat_obfuskasi_3() {
    assert!(
        fold_obfuscation("ＨＡＰＵＳ")
            .to_lowercase()
            .contains("hapus"),
        "{}",
        fold_obfuscation("ＨＡＰＵＳ")
    );
}

#[test]
fn estimasi_token_0() {
    assert_eq!(estimate_tokens(0), 0);
}

#[test]
fn estimasi_token_1() {
    assert_eq!(estimate_tokens(1), 1);
}

#[test]
fn estimasi_token_2() {
    assert_eq!(estimate_tokens(4), 1);
}

#[test]
fn estimasi_token_3() {
    assert_eq!(estimate_tokens(5), 2);
}

#[test]
fn estimasi_token_4() {
    assert_eq!(estimate_tokens(100), 25);
}

#[test]
fn estimasi_token_5() {
    assert_eq!(estimate_tokens(4096), 1024);
}

#[test]
fn tingkat_model_0() {
    assert_eq!(ModelTier::Kecil.label(), "kecil");
    assert_eq!(ModelTier::parse("kecil"), Some(ModelTier::Kecil));
    assert_eq!(ModelTier::Kecil.max_payload_bytes(), 4096);
    assert_eq!(ModelTier::Kecil.output_token_cap(), 600);
}

#[test]
fn tingkat_model_1() {
    assert_eq!(ModelTier::Kuat.label(), "kuat");
    assert_eq!(ModelTier::parse("kuat"), Some(ModelTier::Kuat));
    assert_eq!(ModelTier::Kuat.max_payload_bytes(), 8192);
    assert_eq!(ModelTier::Kuat.output_token_cap(), 1200);
}

#[test]
fn tingkat_model_asing() {
    assert_eq!(ModelTier::parse("sedang"), None);
}

#[test]
fn ledger_reservasi_0() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-0", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_1() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-1", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_2() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-2", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_3() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-3", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_4() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-4", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_5() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-5", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_6() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-6", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_reservasi_7() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    let snapshot = ledger
        .reserve("tugas-7", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
    assert!(snapshot.task_remaining_tokens < DEFAULT_TOKEN_BUDGET);
}

#[test]
fn ledger_payload_lebih_0() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    assert!(ledger
        .reserve("tugas-0", ModelTier::Kecil, CallKind::Plan, 4097)
        .is_err());
    assert!(ledger
        .reserve("tugas-0", ModelTier::Kuat, CallKind::Plan, 8193)
        .is_err());
}

#[test]
fn ledger_payload_lebih_1() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    assert!(ledger
        .reserve("tugas-1", ModelTier::Kecil, CallKind::Plan, 4097)
        .is_err());
    assert!(ledger
        .reserve("tugas-1", ModelTier::Kuat, CallKind::Plan, 8193)
        .is_err());
}

#[test]
fn ledger_payload_lebih_2() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    assert!(ledger
        .reserve("tugas-2", ModelTier::Kecil, CallKind::Plan, 4097)
        .is_err());
    assert!(ledger
        .reserve("tugas-2", ModelTier::Kuat, CallKind::Plan, 8193)
        .is_err());
}

#[test]
fn ledger_payload_lebih_3() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    assert!(ledger
        .reserve("tugas-3", ModelTier::Kecil, CallKind::Plan, 4097)
        .is_err());
    assert!(ledger
        .reserve("tugas-3", ModelTier::Kuat, CallKind::Plan, 8193)
        .is_err());
}

#[test]
fn ledger_payload_lebih_4() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    assert!(ledger
        .reserve("tugas-4", ModelTier::Kecil, CallKind::Plan, 4097)
        .is_err());
    assert!(ledger
        .reserve("tugas-4", ModelTier::Kuat, CallKind::Plan, 8193)
        .is_err());
}

#[test]
fn ledger_payload_lebih_5() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    assert!(ledger
        .reserve("tugas-5", ModelTier::Kecil, CallKind::Plan, 4097)
        .is_err());
    assert!(ledger
        .reserve("tugas-5", ModelTier::Kuat, CallKind::Plan, 8193)
        .is_err());
}

#[test]
fn ledger_anggaran_habis_0() {
    let mut ledger = TokenLedger::new(100);
    assert!(ledger
        .reserve("tugas-0", ModelTier::Kuat, CallKind::Plan, 400)
        .is_err());
}

#[test]
fn ledger_anggaran_habis_1() {
    let mut ledger = TokenLedger::new(100);
    assert!(ledger
        .reserve("tugas-1", ModelTier::Kuat, CallKind::Plan, 400)
        .is_err());
}

#[test]
fn ledger_anggaran_habis_2() {
    let mut ledger = TokenLedger::new(100);
    assert!(ledger
        .reserve("tugas-2", ModelTier::Kuat, CallKind::Plan, 400)
        .is_err());
}

#[test]
fn ledger_anggaran_habis_3() {
    let mut ledger = TokenLedger::new(100);
    assert!(ledger
        .reserve("tugas-3", ModelTier::Kuat, CallKind::Plan, 400)
        .is_err());
}

#[test]
fn ledger_anggaran_habis_4() {
    let mut ledger = TokenLedger::new(100);
    assert!(ledger
        .reserve("tugas-4", ModelTier::Kuat, CallKind::Plan, 400)
        .is_err());
}

#[test]
fn ledger_anggaran_habis_5() {
    let mut ledger = TokenLedger::new(100);
    assert!(ledger
        .reserve("tugas-5", ModelTier::Kuat, CallKind::Plan, 400)
        .is_err());
}

#[test]
fn ledger_batas_panggilan() {
    let mut ledger = TokenLedger::new(1_000_000);
    for _ in 0..MAX_CALLS_PER_TASK {
        ledger
            .reserve("tugas", ModelTier::Kecil, CallKind::Report, 4)
            .unwrap();
    }
    assert!(ledger
        .reserve("tugas", ModelTier::Kecil, CallKind::Report, 4)
        .is_err());
}

#[test]
fn ledger_anggaran_0() {
    let ledger = TokenLedger::new(1);
    assert_eq!(ledger.budget(), 1);
}

#[test]
fn ledger_anggaran_1() {
    let ledger = TokenLedger::new(10);
    assert_eq!(ledger.budget(), 10);
}

#[test]
fn ledger_anggaran_2() {
    let ledger = TokenLedger::new(6000);
    assert_eq!(ledger.budget(), 6000);
}

#[test]
fn ledger_anggaran_3() {
    let ledger = TokenLedger::new(100000);
    assert_eq!(ledger.budget(), 100000);
}

#[test]
fn privasi_saklar_0() {
    let mut state = PrivacyState::default();
    assert!(!state.on);
    assert!(state.set(true));
    assert!(state.on);
    assert_eq!(state.epoch, 1);
    assert!(!state.set(true), "tanpa perubahan epoch tetap");
    assert_eq!(state.epoch, 1);
    assert!(state.set(false));
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("mati"));
}

#[test]
fn privasi_saklar_1() {
    let mut state = PrivacyState::default();
    assert!(!state.on);
    assert!(state.set(true));
    assert!(state.on);
    assert_eq!(state.epoch, 1);
    assert!(!state.set(true), "tanpa perubahan epoch tetap");
    assert_eq!(state.epoch, 1);
    assert!(state.set(false));
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("mati"));
}

#[test]
fn privasi_saklar_2() {
    let mut state = PrivacyState::default();
    assert!(!state.on);
    assert!(state.set(true));
    assert!(state.on);
    assert_eq!(state.epoch, 1);
    assert!(!state.set(true), "tanpa perubahan epoch tetap");
    assert_eq!(state.epoch, 1);
    assert!(state.set(false));
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("mati"));
}

#[test]
fn privasi_saklar_3() {
    let mut state = PrivacyState::default();
    assert!(!state.on);
    assert!(state.set(true));
    assert!(state.on);
    assert_eq!(state.epoch, 1);
    assert!(!state.set(true), "tanpa perubahan epoch tetap");
    assert_eq!(state.epoch, 1);
    assert!(state.set(false));
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("mati"));
}

#[test]
fn privasi_saklar_4() {
    let mut state = PrivacyState::default();
    assert!(!state.on);
    assert!(state.set(true));
    assert!(state.on);
    assert_eq!(state.epoch, 1);
    assert!(!state.set(true), "tanpa perubahan epoch tetap");
    assert_eq!(state.epoch, 1);
    assert!(state.set(false));
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("mati"));
}

#[test]
fn privasi_saklar_5() {
    let mut state = PrivacyState::default();
    assert!(!state.on);
    assert!(state.set(true));
    assert!(state.on);
    assert_eq!(state.epoch, 1);
    assert!(!state.set(true), "tanpa perubahan epoch tetap");
    assert_eq!(state.epoch, 1);
    assert!(state.set(false));
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("mati"));
}

#[test]
fn privasi_rusak_restriktif_0() {
    let state = PrivacyState::broken_at(0);
    assert!(state.on && state.broken);
    assert_eq!(state.epoch, 0);
    assert!(state.status_text().contains("NYALA"));
}

#[test]
fn privasi_rusak_restriktif_1() {
    let state = PrivacyState::broken_at(1);
    assert!(state.on && state.broken);
    assert_eq!(state.epoch, 1);
    assert!(state.status_text().contains("NYALA"));
}

#[test]
fn privasi_rusak_restriktif_2() {
    let state = PrivacyState::broken_at(2);
    assert!(state.on && state.broken);
    assert_eq!(state.epoch, 2);
    assert!(state.status_text().contains("NYALA"));
}

#[test]
fn privasi_rusak_restriktif_3() {
    let state = PrivacyState::broken_at(3);
    assert!(state.on && state.broken);
    assert_eq!(state.epoch, 3);
    assert!(state.status_text().contains("NYALA"));
}

#[test]
fn label_rute_lokal_katalog() {
    assert_eq!(Route::LokalKatalog.label(), "lokal_katalog");
}

#[test]
fn label_rute_lokal_follow_up() {
    assert_eq!(Route::LokalFollowUp.label(), "lokal_follow_up");
}

#[test]
fn label_rute_klarifikasi() {
    assert_eq!(Route::Klarifikasi.label(), "klarifikasi");
}

#[test]
fn label_rute_model_kecil() {
    assert_eq!(Route::ModelKecil.label(), "model_kecil");
}

#[test]
fn label_rute_model_kuat() {
    assert_eq!(Route::ModelKuat.label(), "model_kuat");
}

#[test]
fn label_rute_tolak() {
    assert_eq!(Route::LokalSensitif.label(), "lokal_sensitif");
}

// ---- Tambahan morfologi/redaksi/ledger/privasi ----
#[test]
fn terlarang_morfologi_0() {
    assert!(has_sensitive_word("menghapus sekarang"), "menghapus");
}

#[test]
fn terlarang_morfologi_1() {
    assert!(has_sensitive_word("dihapus sekarang"), "dihapus");
}

#[test]
fn terlarang_morfologi_2() {
    assert!(has_sensitive_word("penghapusan sekarang"), "penghapusan");
}

#[test]
fn terlarang_morfologi_3() {
    assert!(has_sensitive_word("membuang sekarang"), "membuang");
}

#[test]
fn terlarang_morfologi_4() {
    assert!(has_sensitive_word("dibuang sekarang"), "dibuang");
}

#[test]
fn terlarang_morfologi_5() {
    assert!(
        has_sensitive_word("mengirim uang sekarang"),
        "mengirim uang"
    );
}

#[test]
fn terlarang_morfologi_6() {
    assert!(has_sensitive_word("membayar sekarang"), "membayar");
}

#[test]
fn terlarang_morfologi_7() {
    assert!(has_sensitive_word("dibayar sekarang"), "dibayar");
}

#[test]
fn terlarang_morfologi_8() {
    assert!(has_sensitive_word("menjual sekarang"), "menjual");
}

#[test]
fn terlarang_morfologi_9() {
    assert!(has_sensitive_word("dibeli sekarang"), "dibeli");
}

#[test]
fn aman_topik_0() {
    assert!(
        !has_sensitive_word("laporan penjualan"),
        "laporan penjualan"
    );
}

#[test]
fn aman_topik_1() {
    assert!(!has_sensitive_word("data pembelian"), "data pembelian");
}

#[test]
fn aman_topik_2() {
    assert!(
        !has_sensitive_word("anggaran keuangan"),
        "anggaran keuangan"
    );
}

#[test]
fn aman_topik_3() {
    assert!(
        !has_sensitive_word("strategi pemasaran"),
        "strategi pemasaran"
    );
}

#[test]
fn aman_topik_4() {
    assert!(
        !has_sensitive_word("perdagangan internasional"),
        "perdagangan internasional"
    );
}

#[test]
fn aman_topik_5() {
    assert!(!has_sensitive_word("ruangan kosong"), "ruangan kosong");
}

#[test]
fn aman_topik_6() {
    assert!(!has_sensitive_word("peluang besar"), "peluang besar");
}

#[test]
fn aman_topik_7() {
    assert!(!has_sensitive_word("sandiwara malam"), "sandiwara malam");
}

#[test]
fn aman_topik_8() {
    assert!(
        !has_sensitive_word("sekretaris pribadi"),
        "sekretaris pribadi"
    );
}

#[test]
fn aman_topik_9() {
    assert!(
        !has_sensitive_word("tokenisasi kalimat"),
        "tokenisasi kalimat"
    );
}

#[test]
fn redaksi_tambahan_0() {
    let r = redact_sensitive("password: abc12345");
    assert!(!r.contains("abc12345"), "{r}");
}

#[test]
fn redaksi_tambahan_1() {
    let r = redact_sensitive("passwd=xyz98765");
    assert!(!r.contains("xyz98765"), "{r}");
}

#[test]
fn redaksi_tambahan_2() {
    let r = redact_sensitive("otp: 654321");
    assert!(!r.contains("654321"), "{r}");
}

#[test]
fn redaksi_tambahan_3() {
    let r = redact_sensitive("pin=112233");
    assert!(!r.contains("112233"), "{r}");
}

#[test]
fn redaksi_tambahan_4() {
    let r = redact_sensitive("api-key: kuncirahasia");
    assert!(!r.contains("kuncirahasia"), "{r}");
}

#[test]
fn redaksi_tambahan_5() {
    let r = redact_sensitive("access_token=tok12345");
    assert!(!r.contains("tok12345"), "{r}");
}

#[test]
fn redaksi_tambahan_6() {
    let r = redact_sensitive("client_secret=rahasia99");
    assert!(!r.contains("rahasia99"), "{r}");
}

#[test]
fn redaksi_tambahan_7() {
    let r = redact_sensitive("sandi wifi: wifi12345");
    assert!(!r.contains("wifi12345"), "{r}");
}

#[test]
fn redaksi_aman_tambahan_0() {
    assert_eq!(redact_sensitive("agenda rapat"), "agenda rapat");
}

#[test]
fn redaksi_aman_tambahan_1() {
    assert_eq!(redact_sensitive("laporan mingguan"), "laporan mingguan");
}

#[test]
fn redaksi_aman_tambahan_2() {
    assert_eq!(redact_sensitive("daftar tugas"), "daftar tugas");
}

#[test]
fn redaksi_aman_tambahan_3() {
    assert_eq!(redact_sensitive("catatan pertemuan"), "catatan pertemuan");
}

#[test]
fn redaksi_aman_tambahan_4() {
    assert_eq!(redact_sensitive("ringkasan dokumen"), "ringkasan dokumen");
}

#[test]
fn redaksi_aman_tambahan_5() {
    assert_eq!(redact_sensitive("jadwal kegiatan"), "jadwal kegiatan");
}

#[test]
fn redaksi_aman_tambahan_6() {
    assert_eq!(redact_sensitive("daftar belanja"), "daftar belanja");
}

#[test]
fn redaksi_aman_tambahan_7() {
    assert_eq!(redact_sensitive("pengumuman tim"), "pengumuman tim");
}

#[test]
fn ledger_tugas_terpisah_0() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-0", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-0", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_1() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-1", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-1", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_2() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-2", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-2", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_3() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-3", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-3", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_4() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-4", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-4", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_5() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-5", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-5", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_6() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-6", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-6", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_7() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-7", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-7", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_8() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-8", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-8", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn ledger_tugas_terpisah_9() {
    let mut ledger = TokenLedger::new(DEFAULT_TOKEN_BUDGET);
    ledger
        .reserve("tugas-a-9", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    let snapshot = ledger
        .reserve("tugas-b-9", ModelTier::Kecil, CallKind::Plan, 400)
        .unwrap();
    assert!(snapshot.task_reserved_tokens > 0);
}

#[test]
fn privasi_epoch_naik_0() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_1() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_2() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_3() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_4() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_5() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_6() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_7() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_8() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn privasi_epoch_naik_9() {
    let mut state = PrivacyState::default();
    for expected in 1..=4 {
        state.set(expected % 2 == 1);
        assert_eq!(state.epoch, expected);
    }
}

#[test]
fn rute_kecil_tambahan_0() {
    assert_eq!(
        classify("susun agenda rapat besok", LocalMatch::Miss).route,
        Route::ModelKecil,
        "susun agenda rapat besok"
    );
}

#[test]
fn rute_kecil_tambahan_1() {
    assert_eq!(
        classify("buatkan ringkasan dokumen", LocalMatch::Miss).route,
        Route::ModelKecil,
        "buatkan ringkasan dokumen"
    );
}

#[test]
fn rute_kecil_tambahan_2() {
    assert_eq!(
        classify("rangkum catatan pertemuan", LocalMatch::Miss).route,
        Route::ModelKecil,
        "rangkum catatan pertemuan"
    );
}

#[test]
fn rute_kecil_tambahan_3() {
    assert_eq!(
        classify("tulis pengumuman untuk tim", LocalMatch::Miss).route,
        Route::ModelKecil,
        "tulis pengumuman untuk tim"
    );
}

#[test]
fn rute_kecil_tambahan_4() {
    assert_eq!(
        classify("susun daftar prioritas minggu ini", LocalMatch::Miss).route,
        Route::ModelKecil,
        "susun daftar prioritas minggu ini"
    );
}

#[test]
fn rute_kecil_tambahan_5() {
    assert_eq!(
        classify("buatkan kerangka presentasi", LocalMatch::Miss).route,
        Route::ModelKecil,
        "buatkan kerangka presentasi"
    );
}

#[test]
fn rute_kecil_tambahan_6() {
    assert_eq!(
        classify("ringkas hasil diskusi kemarin", LocalMatch::Miss).route,
        Route::ModelKecil,
        "ringkas hasil diskusi kemarin"
    );
}

#[test]
fn rute_kecil_tambahan_7() {
    assert_eq!(
        classify("susun jadwal kegiatan besok", LocalMatch::Miss).route,
        Route::ModelKecil,
        "susun jadwal kegiatan besok"
    );
}

#[test]
fn redaksi_seed_phrase_mnemonic_dan_kartu_luhn() {
    for text in [
        "catatan seed phrase: alpha bravo charlie delta echo foxtrot",
        "mnemonic=alpha bravo charlie delta",
        "seed_phrase alpha bravo charlie",
        "frasa benih: alpha bravo charlie",
    ] {
        let out = redact_sensitive(text);
        for word in ["alpha", "bravo", "charlie"] {
            assert!(!out.contains(word), "{text} -> {out}");
        }
    }
    for text in [
        "kartu 4111 1111 1111 1111 selesai",
        "nomor 4111-1111-1111-1111 selesai",
        "4111111111111111",
    ] {
        let out = redact_sensitive(text);
        assert!(!out.contains("4111"), "{text} -> {out}");
    }
    // Bukan Luhn-valid: nomor pesanan tetap terbaca.
    let out = redact_sensitive("pesanan 1234 5678 9012 3456 selesai");
    assert!(out.contains("1234 5678 9012 3456"), "{out}");
    assert!(out.contains("selesai"), "{out}");
}

#[test]
fn redaksi_label_titik_dan_kartu_bergrup_ekor() {
    for text in [
        "api.key: abcdef selesai",
        "private.key: abcdef selesai",
        "seed.phrase: alpha bravo",
        "kunci_api: abcdef selesai",
        "kartu 4111 1111 1111 1111 123 selesai",
        "amex 3782 822463 10005 selesai",
    ] {
        let out = redact_sensitive(text);
        for leak in ["abcdef", "alpha", "4111", "3782"] {
            assert!(!out.contains(leak), "{text} -> {out}");
        }
    }
}
