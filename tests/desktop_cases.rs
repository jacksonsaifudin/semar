//! Kasus-kasus kecil keadaan desktop: parser, resolver elemen,
//! nama berbahaya, PNG, volume, tahan-untuk-bicara, TTS, dan
//! verifikasi sesudah aksi. Setiap baris tabel adalah satu tes
//! tersendiri dengan kombinasi masukan yang unik.

use std::collections::BTreeSet;

use semar::command::{classify_command, parse_command, Action, Classification};
use semar::desktop::VolumeAction;
use semar::desktop_state::{
    crc32, dangerous_element_name, generic_confirmation_name, normalize_element_name,
    parse_geometry_shell, parse_pactl_mute, parse_pactl_volume, parse_wm_class, re_resolve_element,
    resolve_element, validate_png, Bounds, ElementIdentity, ElementIntent, ElementRole,
    ElementSnapshot, VolumeStatus, WindowSnapshot,
};
use semar::engine::{audit_app_label, audit_screenshot_detail};
use semar::push_to_talk::{PttEffect, PttEvent, PttState, PushToTalk, StopReason};
use semar::verify::{
    check_freshness, verify_activate, verify_close, verify_focus, verify_screenshot, verify_typed,
    verify_volume, with_freshness,
};
use semar::voice::{sanitize_speech_text, spoken_summary, TtsSettings};

fn no_apps() -> BTreeSet<String> {
    BTreeSet::new()
}

#[allow(clippy::too_many_arguments)]
fn element(
    index: usize,
    app: &str,
    role: ElementRole,
    name: &str,
    enabled: bool,
    visible: bool,
    focused: bool,
    actions: &str,
) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap-uji".to_string(),
        element_id: format!("e{index}"),
        app: app.to_string(),
        window_id: "100".to_string(),
        role,
        name: name.to_string(),
        enabled,
        visible,
        focused,
        bounds: Bounds::new(10 + index as i32, 20, 100, 30),
        actions: if actions.is_empty() {
            Vec::new()
        } else {
            actions.split(',').map(|a| a.to_string()).collect()
        },
        value: None,
    }
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

fn make_png(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    png.extend(chunk(b"IHDR", &ihdr));
    png.extend(chunk(b"IDAT", &[0x78, 0x9c, 0x00, 0x01]));
    png.extend(chunk(b"IEND", &[]));
    png
}

/// Rusakkan PNG sah dengan satu cara tertentu untuk kasus penolakan.
fn damaged_png(kind: &str) -> Vec<u8> {
    let mut png = make_png(8, 6);
    match kind {
        "empty" => Vec::new(),
        "short" => png[..10].to_vec(),
        "magic" => {
            png[0] = 0;
            png
        }
        "magic-last" => {
            png[7] = 0;
            png
        }
        "crc-ihdr" => {
            png[29] ^= 0xff;
            png
        }
        "crc-idat" => {
            let n = png.len();
            png[n - 16] ^= 0xff;
            png
        }
        "truncated-idat" => png[..40].to_vec(),
        "truncated-iend" => png[..png.len() - 5].to_vec(),
        "trailing" => {
            png.push(0);
            png
        }
        "trailing-text" => {
            png.extend_from_slice(b"halo");
            png
        }
        "no-idat" => {
            let mut out = png[..33].to_vec();
            out.extend(chunk(b"IEND", &[]));
            out
        }
        "no-iend" => png[..png.len() - 12].to_vec(),
        "ihdr-not-first" => {
            let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
            out.extend(chunk(b"tEXt", b"a\0b"));
            out.extend_from_slice(&png[8..]);
            out
        }
        "double-ihdr" => {
            let mut out = png[..33].to_vec();
            out.extend_from_slice(&png[8..]);
            out
        }
        "bad-chunk-name" => {
            png[37] = b'1';
            png
        }
        "huge-length" => {
            png[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
            png
        }
        "zero-width" => make_png(0, 6),
        "zero-height" => make_png(8, 0),
        "huge-width" => make_png(16_385, 6),
        "huge-height" => make_png(8, 16_385),
        "too-many-pixels" => make_png(16_384, 16_384),
        "bad-bit-depth" => {
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&8u32.to_be_bytes());
            ihdr.extend_from_slice(&6u32.to_be_bytes());
            ihdr.extend_from_slice(&[3, 2, 0, 0, 0]);
            let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
            out.extend(chunk(b"IHDR", &ihdr));
            out.extend(chunk(b"IDAT", &[1]));
            out.extend(chunk(b"IEND", &[]));
            out
        }
        "bad-color-type" => {
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&8u32.to_be_bytes());
            ihdr.extend_from_slice(&6u32.to_be_bytes());
            ihdr.extend_from_slice(&[8, 1, 0, 0, 0]);
            let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
            out.extend(chunk(b"IHDR", &ihdr));
            out.extend(chunk(b"IDAT", &[1]));
            out.extend(chunk(b"IEND", &[]));
            out
        }
        "bad-compression" => {
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&8u32.to_be_bytes());
            ihdr.extend_from_slice(&6u32.to_be_bytes());
            ihdr.extend_from_slice(&[8, 2, 1, 0, 0]);
            let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
            out.extend(chunk(b"IHDR", &ihdr));
            out.extend(chunk(b"IDAT", &[1]));
            out.extend(chunk(b"IEND", &[]));
            out
        }
        "bad-interlace" => {
            let mut ihdr = Vec::new();
            ihdr.extend_from_slice(&8u32.to_be_bytes());
            ihdr.extend_from_slice(&6u32.to_be_bytes());
            ihdr.extend_from_slice(&[8, 2, 0, 0, 2]);
            let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
            out.extend(chunk(b"IHDR", &ihdr));
            out.extend(chunk(b"IDAT", &[1]));
            out.extend(chunk(b"IEND", &[]));
            out
        }
        "iend-nonempty" => {
            let mut out = png[..png.len() - 12].to_vec();
            out.extend(chunk(b"IEND", &[1]));
            out
        }
        "text-only" => b"ini bukan png, ini teks biasa yang panjang".to_vec(),
        "jpeg-magic" => {
            let mut out = vec![0xff, 0xd8, 0xff, 0xe0];
            out.extend_from_slice(&png[4..]);
            out
        }
        _ => panic!("jenis kerusakan tidak dikenal: {kind}"),
    }
}

macro_rules! parse_ok {
    ($name:ident, $command:expr, $kind:expr, $label:expr) => {
        #[test]
        fn $name() {
            let (class, action) = classify_command($command, &no_apps());
            assert_eq!(class.label(), $label, "perintah: {}", $command);
            assert_eq!(
                action.expect("aksi ada").kind(),
                $kind,
                "perintah: {}",
                $command
            );
        }
    };
}

macro_rules! parse_klarifikasi {
    ($name:ident, $command:expr) => {
        #[test]
        fn $name() {
            let (class, action) = classify_command($command, &no_apps());
            assert_eq!(class.label(), "KLARIFIKASI", "perintah: {}", $command);
            assert!(action.is_none(), "perintah: {}", $command);
            assert!(parse_command($command, &no_apps()).is_err());
        }
    };
}

macro_rules! parse_berisiko {
    ($name:ident, $command:expr) => {
        #[test]
        fn $name() {
            let (class, action) = classify_command($command, &no_apps());
            assert_eq!(class.label(), "BERISIKO", "perintah: {}", $command);
            assert!(action.is_some(), "perintah: {}", $command);
        }
    };
}

macro_rules! dangerous_name {
    ($name:ident, $word:expr) => {
        #[test]
        fn $name() {
            assert!(
                dangerous_element_name($word).is_some(),
                "nama harus berbahaya: {}",
                $word
            );
            let command = format!("aktifkan tombol {}", $word);
            let (class, _) = classify_command(&command, &no_apps());
            assert_eq!(class.label(), "BERISIKO", "{command}");
        }
    };
}

macro_rules! safe_name {
    ($name:ident, $word:expr) => {
        #[test]
        fn $name() {
            assert_eq!(
                dangerous_element_name($word),
                None,
                "nama harus aman: {}",
                $word
            );
        }
    };
}

macro_rules! generic_name {
    ($name:ident, $word:expr) => {
        #[test]
        fn $name() {
            assert!(
                generic_confirmation_name($word).is_some(),
                "nama harus konfirmasi generik: {}",
                $word
            );
            let command = format!("aktifkan tombol {}", $word);
            let (class, _) = classify_command(&command, &no_apps());
            assert_eq!(class.label(), "BERISIKO", "{command}");
        }
    };
}

/// Baris resolver: daftar elemen (aplikasi, peran, nama, aktif,
/// terlihat, fokus, aksi) dan vonis yang diharapkan.
macro_rules! resolver_case {
    ($name:ident, $role:expr, $wanted:expr, $intent:expr,
     [$(($app:expr, $erole:expr, $ename:expr, $enabled:expr, $visible:expr, $focused:expr, $actions:expr)),*],
     $expect:expr) => {
        #[test]
        #[allow(unused_mut)]
        fn $name() {
            let mut elements = Vec::new();
            let mut index = 0usize;
            $(
                elements.push(element(index, $app, $erole, $ename, $enabled, $visible, $focused, $actions));
                index += 1;
            )*
            let _ = index;
            let result = resolve_element(&elements, $role, $wanted, $intent);
            let got = match &result {
                Ok(found) => format!("ok:{}", found.name),
                Err(e) => e.to_string(),
            };
            assert!(
                got.contains($expect),
                "diharapkan mengandung {:?}, dapat {:?}",
                $expect,
                got
            );
        }
    };
}

macro_rules! png_ok {
    ($name:ident, $width:expr, $height:expr) => {
        #[test]
        fn $name() {
            let info = validate_png(&make_png($width, $height)).expect("PNG sah");
            assert_eq!(info.width, $width);
            assert_eq!(info.height, $height);
        }
    };
}

macro_rules! png_bad {
    ($name:ident, $kind:expr) => {
        #[test]
        fn $name() {
            assert!(
                validate_png(&damaged_png($kind)).is_err(),
                "PNG rusak harus ditolak: {}",
                $kind
            );
        }
    };
}

macro_rules! volume_parse {
    ($name:ident, $text:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(parse_pactl_volume($text), $expect, "teks: {}", $text);
        }
    };
}

macro_rules! mute_parse {
    ($name:ident, $text:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(parse_pactl_mute($text), $expect, "teks: {}", $text);
        }
    };
}

macro_rules! wm_class_case {
    ($name:ident, $text:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(parse_wm_class($text).as_deref(), $expect, "teks: {}", $text);
        }
    };
}

macro_rules! geometry_case {
    ($name:ident, $text:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(parse_geometry_shell($text), $expect, "teks: {}", $text);
        }
    };
}

/// Urutan tahan-untuk-bicara: "P0 R200 P500" = tekan/lepas/tekan
/// pada cap waktu milidetik; S = berhenti darurat, X = reset,
/// T = denyut. Vonis: keadaan akhir + efek terakhir.
fn run_ptt(sequence: &str) -> (PttState, PttEffect) {
    let mut ptt = PushToTalk::default();
    let mut last = PttEffect::None;
    for token in sequence.split_whitespace() {
        let (code, at) = token.split_at(1);
        let now: u64 = at.parse().expect("cap waktu angka");
        let event = match code {
            "P" => PttEvent::Press,
            "R" => PttEvent::Release,
            "S" => PttEvent::Stop,
            "X" => PttEvent::Reset,
            "T" => PttEvent::Tick,
            _ => panic!("kode kejadian tidak dikenal: {code}"),
        };
        last = ptt.handle(event, now);
    }
    (ptt.state(), last)
}

macro_rules! ptt_case {
    ($name:ident, $sequence:expr, $state:expr, $effect:expr) => {
        #[test]
        fn $name() {
            let (state, effect) = run_ptt($sequence);
            assert_eq!(state, $state, "urutan: {}", $sequence);
            assert_eq!(effect, $effect, "urutan: {}", $sequence);
        }
    };
}

macro_rules! tts_case {
    ($name:ident, $rate:expr, $pitch:expr, $ok:expr) => {
        #[test]
        fn $name() {
            assert_eq!(
                TtsSettings::new($rate, $pitch).is_ok(),
                $ok,
                "rate {} pitch {}",
                $rate,
                $pitch
            );
        }
    };
}

macro_rules! sanitize_case {
    ($name:ident, $input:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(
                sanitize_speech_text($input).ok().as_deref(),
                $expect,
                "masukan: {:?}",
                $input
            );
        }
    };
}

fn window(app: &str, focused: bool) -> WindowSnapshot {
    WindowSnapshot {
        id: format!("w-{app}"),
        app: app.to_string(),
        title: app.to_string(),
        focused,
        bounds: None,
    }
}

macro_rules! verify_focus_case {
    ($name:ident, $windows:expr, $app:expr, $verified:expr) => {
        #[test]
        fn $name() {
            let windows: Option<Vec<WindowSnapshot>> = $windows;
            assert_eq!(
                verify_focus(windows.as_deref(), $app).is_verified(),
                $verified
            );
        }
    };
}

macro_rules! verify_close_case {
    ($name:ident, $windows:expr, $app:expr, $verified:expr) => {
        #[test]
        fn $name() {
            let windows: Option<Vec<WindowSnapshot>> = $windows;
            assert_eq!(
                verify_close(windows.as_deref(), $app).is_verified(),
                $verified
            );
        }
    };
}

macro_rules! verify_volume_case {
    ($name:ident, $before:expr, $after:expr, $action:expr, $verified:expr) => {
        #[test]
        fn $name() {
            let before: Option<VolumeStatus> = $before;
            let after: Option<VolumeStatus> = $after;
            assert_eq!(
                verify_volume(before, after, $action).is_verified(),
                $verified
            );
        }
    };
}

fn vs(percent: u16, muted: bool) -> Option<VolumeStatus> {
    Some(VolumeStatus { percent, muted })
}

macro_rules! verify_typed_case {
    ($name:ident, $value:expr, $text:expr, $verified:expr) => {
        #[test]
        fn $name() {
            let mut field = element(
                0,
                "firefox",
                ElementRole::TextField,
                "Nama",
                true,
                true,
                false,
                "set_text",
            );
            field.value = $value;
            let identity = field.identity();
            let after = vec![field];
            assert_eq!(
                verify_typed(&identity, $text, Some(&after)).is_verified(),
                $verified
            );
        }
    };
}

macro_rules! freshness_case {
    ($name:ident, $taken:expr, $now:expr, $max:expr, $verified:expr) => {
        #[test]
        fn $name() {
            assert_eq!(check_freshness($taken, $now, $max).is_verified(), $verified);
            // Keadaan basi mengalahkan vonis isi yang baik.
            let inner = verify_screenshot(
                &semar::desktop_state::PngInfo {
                    width: 2,
                    height: 2,
                    byte_len: 10,
                },
                Some(10),
            );
            assert_eq!(
                with_freshness(check_freshness($taken, $now, $max), inner).is_verified(),
                $verified
            );
        }
    };
}

macro_rules! normalize_case {
    ($name:ident, $input:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(normalize_element_name($input), $expect);
        }
    };
}

macro_rules! role_parse_case {
    ($name:ident, $input:expr, $expect:expr) => {
        #[test]
        fn $name() {
            assert_eq!(ElementRole::parse($input), $expect, "masukan: {}", $input);
        }
    };
}

macro_rules! bounds_case {
    ($name:ident, $x:expr, $y:expr, $w:expr, $h:expr, $valid:expr) => {
        #[test]
        fn $name() {
            let bounds = Bounds::new($x, $y, $w, $h);
            assert_eq!(bounds.is_some(), $valid);
            if let Some(b) = bounds {
                let (cx, cy) = b.center();
                assert!(b.contains(cx, cy));
                assert!(!b.contains(b.x - 1, cy));
                assert!(!b.contains(cx, b.y - 1));
            }
        }
    };
}

macro_rules! spoken_case {
    ($name:ident, $message:expr, $must_not:expr) => {
        #[test]
        fn $name() {
            let spoken = spoken_summary("SEPELE", $message);
            assert!(
                !spoken.contains($must_not),
                "ringkasan lisan bocor: {spoken}"
            );
            assert!(!spoken.is_empty());
        }
    };
}

/// Identitas yang diubah satu field-nya tidak boleh lagi cocok dan
/// ringkasannya harus berubah.
macro_rules! identity_case {
    ($name:ident, $mutate:expr) => {
        #[test]
        fn $name() {
            let base = element(
                0,
                "firefox",
                ElementRole::Button,
                "Simpan",
                true,
                true,
                false,
                "activate",
            );
            let identity = base.identity();
            let mut changed = base.clone();
            $mutate(&mut changed);
            assert!(!identity.matches(&changed));
            assert_ne!(identity.canonical(), changed.identity().canonical());
            assert_ne!(identity.digest_short(), changed.identity().digest_short());
            // Snapshot baru dengan elemen sama persis tetap cocok:
            // id snapshot tidak ikut dibandingkan.
            let mut fresh = base.clone();
            fresh.snapshot_id = "snap-lain".to_string();
            assert!(identity.matches(&fresh));
            let found = re_resolve_element(&[fresh], &identity, ElementIntent::Activate);
            assert!(found.is_ok());
        }
    };
}

macro_rules! classify_case {
    ($name:ident, $action:expr, $label:expr) => {
        #[test]
        fn $name() {
            let action: Action = $action;
            assert_eq!(
                semar::command::classify_action(&action).label(),
                $label,
                "aksi {}",
                action.kind()
            );
            // Encoding kanonik stabil dan tidak kosong.
            let bytes = action.canonical_bytes(b"nonce-uji", 1_700_000_000);
            assert!(bytes.len() > 16);
            assert_eq!(bytes, action.canonical_bytes(b"nonce-uji", 1_700_000_000));
            assert_ne!(bytes, action.canonical_bytes(b"nonce-lain", 1_700_000_000));
            let _ = Classification::Trivial;
        }
    };
}

fn identity_for(name: &str) -> ElementIdentity {
    element(
        0,
        "firefox",
        ElementRole::Button,
        name,
        true,
        true,
        false,
        "activate",
    )
    .identity()
}
parse_ok!(
    sepele_daftar_jendela,
    "daftar jendela",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_jendela_2,
    "DAFTAR JENDELA",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_jendela_3,
    "Daftar Jendela",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_jendela_4,
    "daftar  jendela",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_jendela_5,
    "daftar\tjendela",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_list_windows,
    "list windows",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_list_windows_2,
    "LIST WINDOWS",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_list_windows_3,
    "List Windows",
    "list_windows",
    "SEPELE"
);
parse_ok!(sepele_list_window, "list window", "list_windows", "SEPELE");
parse_ok!(
    sepele_daftar_window,
    "daftar window",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_jendela_6,
    "  daftar jendela  ",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_jendela_7,
    "daftar jendela ",
    "list_windows",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_elemen,
    "daftar elemen",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_elemen_2,
    "DAFTAR ELEMEN",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_elemen_3,
    "Daftar Elemen",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_elemen_4,
    "daftar  elemen",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_list_elements,
    "list elements",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_list_elements_2,
    "LIST ELEMENTS",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_list_element,
    "list element",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_element,
    "daftar element",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_daftar_elemen_5,
    "  daftar elemen",
    "list_elements",
    "SEPELE"
);
parse_ok!(
    sepele_jendela_aktif,
    "jendela aktif",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_jendela_aktif_2,
    "JENDELA AKTIF",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_jendela_aktif_3,
    "Jendela Aktif",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_jendela_aktif_4,
    "jendela  aktif",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_active_window,
    "active window",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_active_window_2,
    "ACTIVE WINDOW",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_active_window_3,
    "Active Window",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_active_window_4,
    "active  window",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_jendela_aktif_5,
    "  jendela aktif",
    "active_window",
    "SEPELE"
);
parse_ok!(
    sepele_volume_status,
    "volume status",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_volume_status_2,
    "VOLUME STATUS",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_volume_status_3,
    "Volume Status",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_volume_status_4,
    "volume  status",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_status_volume,
    "status volume",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_status_volume_2,
    "STATUS VOLUME",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_status_volume_3,
    "Status Volume",
    "volume_status",
    "SEPELE"
);
parse_ok!(
    sepele_volume_status_5,
    "  volume status",
    "volume_status",
    "SEPELE"
);
parse_klarifikasi!(block_bentuk_daftar_jendela_ekstra, "daftar jendela ekstra");
parse_klarifikasi!(block_bentuk_list_windows_now, "list windows now");
parse_klarifikasi!(block_bentuk_daftar_elemen_firefox, "daftar elemen firefox");
parse_klarifikasi!(block_bentuk_list_elements_all, "list elements all");
parse_klarifikasi!(block_bentuk_jendela, "jendela");
parse_klarifikasi!(block_bentuk_jendela_tutup, "jendela tutup");
parse_klarifikasi!(block_bentuk_active, "active");
parse_klarifikasi!(block_bentuk_active_windows, "active windows");
parse_klarifikasi!(block_bentuk_window_active, "window active");
parse_klarifikasi!(block_bentuk_volume_status_ekstra, "volume status ekstra");
parse_klarifikasi!(block_bentuk_status_volume_ekstra, "status volume ekstra");
parse_klarifikasi!(block_bentuk_volume_keadaan, "volume keadaan");
parse_klarifikasi!(block_bentuk_daftar_aplikasi, "daftar aplikasi");
parse_klarifikasi!(block_bentuk_list_apps, "list apps");
parse_klarifikasi!(block_bentuk_elemen, "elemen");
parse_klarifikasi!(block_bentuk_windows, "windows");
parse_klarifikasi!(block_bentuk_aktifkan, "aktifkan");
parse_klarifikasi!(block_bentuk_activate, "activate");
parse_klarifikasi!(block_bentuk_aktifkan_simpan, "aktifkan Simpan");
parse_klarifikasi!(block_bentuk_activate_simpan, "activate Simpan");
parse_klarifikasi!(block_bentuk_aktifkan_kolom_nama, "aktifkan kolom Nama");
parse_klarifikasi!(block_bentuk_activate_field_name, "activate field Name");
parse_klarifikasi!(block_bentuk_tangkap, "tangkap");
parse_klarifikasi!(block_bentuk_tangkap_layar, "tangkap layar");
// Katalog harian: "screenshot" polos kini tangkapan layar penuh
// berisiko dengan nama berkas otomatis di sandbox, bukan penolakan.
parse_ok!(
    bentuk_screenshot_polos_katalog,
    "screenshot",
    "screenshot",
    "BERISIKO"
);
parse_klarifikasi!(
    block_bentuk_tangkap_layar_a_png_b_png,
    "tangkap layar a.png b.png"
);
parse_klarifikasi!(
    block_bentuk_screenshot_a_png_b_png,
    "screenshot a.png b.png"
);
parse_klarifikasi!(block_bentuk_ketik_di_kolom_nama, "ketik di kolom Nama");
parse_klarifikasi!(block_bentuk_type_in_field_name, "type in field Name");
parse_klarifikasi!(block_bentuk_ketik_di_kolom, "ketik di kolom");
parse_klarifikasi!(block_bentuk_daftar_jendela_rm, "daftar jendela; rm");
parse_klarifikasi!(block_bentuk_list_windows_cat, "list windows | cat");
parse_ok!(
    sepele_jendela_aktif_sekarang,
    "jendela aktif sekarang",
    "active_window",
    "SEPELE"
);
// Tanda tanya akhir dikte dibuang selaras jalur suara/wake:
// "volume status?" adalah perintah yang sama dengan
// "volume status", bukan bentuk terlarang.
parse_ok!(
    sepele_volume_status_tanda_tanya,
    "volume status?",
    "volume_status",
    "SEPELE"
);
parse_klarifikasi!(block_bentuk_aktifkan_tombol, "aktifkan tombol");
parse_klarifikasi!(block_bentuk_activate_button, "activate button");
parse_klarifikasi!(
    block_bentuk_ketik_di_kolom_nama_budi,
    "ketik di kolom \"Nama Budi"
);
parse_klarifikasi!(block_bentuk_tangkap_layar_png, "tangkap layar .png");
parse_klarifikasi!(block_bentuk_tangkap_layar_layar, "tangkap layar layar");
parse_klarifikasi!(block_bentuk_screenshot_layar_jpeg, "screenshot layar.jpeg");
parse_klarifikasi!(block_bentuk_screenshot_layar_gif, "screenshot layar.gif");
parse_klarifikasi!(
    block_bentuk_tangkap_layar_layar_png_exe,
    "tangkap layar layar.PNG.exe"
);
parse_ok!(
    aktifkan_id_simpan,
    "aktifkan tombol Simpan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_simpan,
    "activate button Simpan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_batal,
    "aktifkan tombol Batal",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_batal,
    "activate button Batal",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_berikutnya,
    "aktifkan tombol Berikutnya",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_berikutnya,
    "activate button Berikutnya",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_sebelumnya,
    "aktifkan tombol Sebelumnya",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_sebelumnya,
    "activate button Sebelumnya",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_terapkan,
    "aktifkan tombol Terapkan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_terapkan,
    "activate button Terapkan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_selesai,
    "aktifkan tombol Selesai",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_selesai,
    "activate button Selesai",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_kembali,
    "aktifkan tombol Kembali",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_kembali,
    "activate button Kembali",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_cari,
    "aktifkan tombol Cari",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_cari,
    "activate button Cari",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_buka,
    "aktifkan tombol Buka",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_buka,
    "activate button Buka",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_tutup,
    "aktifkan tombol Tutup",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_tutup,
    "activate button Tutup",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_muat_ulang,
    "aktifkan tombol Muat Ulang",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_muat_ulang,
    "activate button Muat Ulang",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_perbesar,
    "aktifkan tombol Perbesar",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_perbesar,
    "activate button Perbesar",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_perkecil,
    "aktifkan tombol Perkecil",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_perkecil,
    "activate button Perkecil",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_putar,
    "aktifkan tombol Putar",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_putar,
    "activate button Putar",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_jeda,
    "aktifkan tombol Jeda",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_jeda,
    "activate button Jeda",
    "activate_element",
    "BERISIKO"
);
parse_berisiko!(aktifkan_id_lanjut_berisiko, "aktifkan tombol Lanjut");
parse_berisiko!(aktifkan_en_lanjut_berisiko, "activate button Lanjut");
parse_ok!(
    aktifkan_id_berhenti_putar,
    "aktifkan tombol Berhenti Putar",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_berhenti_putar,
    "activate button Berhenti Putar",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_simpan_sebagai,
    "aktifkan tombol Simpan Sebagai",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_simpan_sebagai,
    "activate button Simpan Sebagai",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_buka_folder,
    "aktifkan tombol Buka Folder",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_buka_folder,
    "activate button Buka Folder",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_tutup_tab,
    "aktifkan tombol Tutup Tab",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_tutup_tab,
    "activate button Tutup Tab",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_tab_baru,
    "aktifkan tombol Tab Baru",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_tab_baru,
    "activate button Tab Baru",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_salin,
    "aktifkan tombol Salin",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_salin,
    "activate button Salin",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_tempel,
    "aktifkan tombol Tempel",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_tempel,
    "activate button Tempel",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_potong,
    "aktifkan tombol Potong",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_potong,
    "activate button Potong",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_urungkan,
    "aktifkan tombol Urungkan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_urungkan,
    "activate button Urungkan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_ulangi,
    "aktifkan tombol Ulangi",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_ulangi,
    "activate button Ulangi",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_cetak,
    "aktifkan tombol Cetak",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_cetak,
    "activate button Cetak",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_bagikan,
    "aktifkan tombol Bagikan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_bagikan,
    "activate button Bagikan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_suka,
    "aktifkan tombol Suka",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_suka,
    "activate button Suka",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_ikuti,
    "aktifkan tombol Ikuti",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_ikuti,
    "activate button Ikuti",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_beranda,
    "aktifkan tombol Beranda",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_beranda,
    "activate button Beranda",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_profil,
    "aktifkan tombol Profil",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_profil,
    "activate button Profil",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_pengaturan,
    "aktifkan tombol Pengaturan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_pengaturan,
    "activate button Pengaturan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_bantuan,
    "aktifkan tombol Bantuan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_bantuan,
    "activate button Bantuan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_tentang,
    "aktifkan tombol Tentang",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_tentang,
    "activate button Tentang",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_detail,
    "aktifkan tombol Detail",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_detail,
    "activate button Detail",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_lihat_semua,
    "aktifkan tombol Lihat Semua",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_lihat_semua,
    "activate button Lihat Semua",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_tampilkan,
    "aktifkan tombol Tampilkan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_tampilkan,
    "activate button Tampilkan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_sembunyikan,
    "aktifkan tombol Sembunyikan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_sembunyikan,
    "activate button Sembunyikan",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_pilih,
    "aktifkan tombol Pilih",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_pilih,
    "activate button Pilih",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_pilih_semua,
    "aktifkan tombol Pilih Semua",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_en_pilih_semua,
    "activate button Pilih Semua",
    "activate_element",
    "BERISIKO"
);
parse_berisiko!(
    aktifkan_id_bersihkan_pilihan_berisiko,
    "aktifkan tombol Bersihkan Pilihan"
);
parse_berisiko!(
    aktifkan_en_bersihkan_pilihan_berisiko,
    "activate button Bersihkan Pilihan"
);
parse_ok!(
    ketik_id_namahalo_dunia,
    "ketik di kolom Nama halo dunia",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_namahalo_dunia,
    "type in field Nama halo dunia",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_alamatbudi_santoso,
    "ketik di kolom Alamat Budi Santoso",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_alamatbudi_santoso,
    "type in field Alamat Budi Santoso",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_kotajakarta,
    "ketik di kolom Kota Jakarta",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_kotajakarta,
    "type in field Kota Jakarta",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_catatancatatan_penting,
    "ketik di kolom Catatan catatan penting",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_catatancatatan_penting,
    "type in field Catatan catatan penting",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_pencariansemar,
    "ketik di kolom Pencarian semar",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_pencariansemar,
    "type in field Pencarian semar",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_juduluji_coba_123,
    "ketik di kolom Judul uji coba 123",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_juduluji_coba_123,
    "type in field Judul uji coba 123",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_deskripsia,
    "ketik di kolom Deskripsi a",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_deskripsia,
    "type in field Deskripsi a",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_komentarteks_dengan_tanda_baca,
    "ketik di kolom Komentar teks dengan tanda baca!",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_komentarteks_dengan_tanda_baca,
    "type in field Komentar teks dengan tanda baca!",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_pesan12345,
    "ketik di kolom Pesan 12345",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_pesan12345,
    "type in field Pesan 12345",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_id_subjekbaris_satu,
    "ketik di kolom Subjek baris satu",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_en_subjekbaris_satu,
    "type in field Subjek baris satu",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_nama,
    "ketik di kolom \"Nama Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_alamat,
    "ketik di kolom \"Alamat Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_kota,
    "ketik di kolom \"Kota Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_catatan,
    "ketik di kolom \"Catatan Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_pencarian,
    "ketik di kolom \"Pencarian Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_judul,
    "ketik di kolom \"Judul Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_deskripsi,
    "ketik di kolom \"Deskripsi Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_komentar,
    "ketik di kolom \"Komentar Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_pesan,
    "ketik di kolom \"Pesan Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kutip_subjek,
    "ketik di kolom \"Subjek Lengkap\" halo",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_teks_hapus,
    "ketik di kolom Catatan hapus",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_teks_bayar_sekarang,
    "ketik di kolom Catatan bayar sekarang",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_teks_password_saya,
    "ketik di kolom Catatan password saya",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_teks_kirim_ini,
    "ketik di kolom Catatan kirim ini",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    ketik_teks_transfer_dana,
    "ketik di kolom Catatan transfer dana",
    "type_in_element",
    "BERISIKO"
);
parse_ok!(
    shot_id_layar_png,
    "tangkap layar layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_png,
    "screenshot layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_layar_png_2,
    "tangkap layar LAYAR.PNG",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_png_2,
    "screenshot LAYAR.PNG",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_a_png,
    "tangkap layar a.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(shot_en_a_png, "screenshot a.png", "screenshot", "BERISIKO");
parse_ok!(
    shot_id_layar_1_png,
    "tangkap layar layar-1.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_1_png,
    "screenshot layar-1.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_layar_2_png,
    "tangkap layar layar_2.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_2_png,
    "screenshot layar_2.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_folder_layar_png,
    "tangkap layar folder/layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_folder_layar_png,
    "screenshot folder/layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_folder_sub_layar_png,
    "tangkap layar folder/sub/layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_folder_sub_layar_png,
    "screenshot folder/sub/layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_layar_png_3,
    "tangkap layar .layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_png_3,
    "screenshot .layar.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_layar_png_4,
    "tangkap layar layar..png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_png_4,
    "screenshot layar..png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_123_png,
    "tangkap layar 123.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_123_png,
    "screenshot 123.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_layar_2026_png,
    "tangkap layar layar.2026.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_layar_2026_png,
    "screenshot layar.2026.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_a_b_c_d_png,
    "tangkap layar a/b/c/d.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_a_b_c_d_png,
    "screenshot a/b/c/d.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_tangkapan_layar_bos_png,
    "tangkap layar tangkapan-layar-bos.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_tangkapan_layar_bos_png,
    "screenshot tangkapan-layar-bos.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_id_x_png,
    "tangkap layar x.PNG",
    "screenshot",
    "BERISIKO"
);
parse_ok!(shot_en_x_png, "screenshot x.PNG", "screenshot", "BERISIKO");
parse_ok!(
    shot_id_hasil_layar_akhir_png,
    "tangkap layar hasil/layar-akhir.png",
    "screenshot",
    "BERISIKO"
);
parse_ok!(
    shot_en_hasil_layar_akhir_png,
    "screenshot hasil/layar-akhir.png",
    "screenshot",
    "BERISIKO"
);
parse_klarifikasi!(shot_jahat_layar_png, "tangkap layar ../layar.png");
parse_klarifikasi!(shot_jahat_en_layar_png, "screenshot ../layar.png");
parse_klarifikasi!(shot_jahat_layar_png_2, "tangkap layar ../../layar.png");
parse_klarifikasi!(shot_jahat_en_layar_png_2, "screenshot ../../layar.png");
parse_klarifikasi!(shot_jahat_tmp_layar_png, "tangkap layar /tmp/layar.png");
parse_klarifikasi!(shot_jahat_en_tmp_layar_png, "screenshot /tmp/layar.png");
parse_klarifikasi!(shot_jahat_layar_png_3, "tangkap layar /layar.png");
parse_klarifikasi!(shot_jahat_en_layar_png_3, "screenshot /layar.png");
parse_klarifikasi!(shot_jahat_c_layar_png, "tangkap layar C:/layar.png");
parse_klarifikasi!(shot_jahat_en_c_layar_png, "screenshot C:/layar.png");
parse_klarifikasi!(shot_jahat_c_layar_png_2, "tangkap layar C:\\layar.png");
parse_klarifikasi!(shot_jahat_en_c_layar_png_2, "screenshot C:\\layar.png");
parse_klarifikasi!(
    shot_jahat_folder_layar_png,
    "tangkap layar folder\\layar.png"
);
parse_klarifikasi!(
    shot_jahat_en_folder_layar_png,
    "screenshot folder\\layar.png"
);
parse_klarifikasi!(shot_jahat_layar_jpg, "tangkap layar layar.jpg");
parse_klarifikasi!(shot_jahat_en_layar_jpg, "screenshot layar.jpg");
parse_klarifikasi!(shot_jahat_layar_png_exe, "tangkap layar layar.png.exe");
parse_klarifikasi!(shot_jahat_en_layar_png_exe, "screenshot layar.png.exe");
parse_klarifikasi!(shot_jahat_layar, "tangkap layar layar");
parse_klarifikasi!(shot_jahat_en_layar, "screenshot layar");
parse_klarifikasi!(shot_jahat_layar_png_ads, "tangkap layar layar.png:ads");
parse_klarifikasi!(shot_jahat_en_layar_png_ads, "screenshot layar.png:ads");
parse_klarifikasi!(shot_jahat_con_png, "tangkap layar con.png");
parse_klarifikasi!(shot_jahat_en_con_png, "screenshot con.png");
parse_klarifikasi!(shot_jahat_nul_png, "tangkap layar nul.png");
parse_klarifikasi!(shot_jahat_en_nul_png, "screenshot nul.png");
parse_klarifikasi!(shot_jahat_aux_png, "tangkap layar aux.png");
parse_klarifikasi!(shot_jahat_en_aux_png, "screenshot aux.png");
parse_klarifikasi!(shot_jahat_com1_png, "tangkap layar com1.png");
parse_klarifikasi!(shot_jahat_en_com1_png, "screenshot com1.png");
parse_klarifikasi!(shot_jahat_lpt9_png, "tangkap layar lpt9.png");
parse_klarifikasi!(shot_jahat_en_lpt9_png, "screenshot lpt9.png");
parse_klarifikasi!(shot_jahat_prn_png, "tangkap layar prn.png");
parse_klarifikasi!(shot_jahat_en_prn_png, "screenshot prn.png");
parse_klarifikasi!(
    shot_jahat_semar_audit_log_png,
    "tangkap layar .semar-audit.log.png"
);
parse_klarifikasi!(
    shot_jahat_en_semar_audit_log_png,
    "screenshot .semar-audit.log.png"
);
parse_klarifikasi!(
    shot_jahat_semar_audit_log_png_2,
    "tangkap layar .SEMAR-AUDIT.LOG.png"
);
parse_klarifikasi!(
    shot_jahat_en_semar_audit_log_png_2,
    "screenshot .SEMAR-AUDIT.LOG.png"
);
parse_klarifikasi!(
    shot_jahat_folder_layar_png_2,
    "tangkap layar folder/../layar.png"
);
parse_klarifikasi!(
    shot_jahat_en_folder_layar_png_2,
    "screenshot folder/../layar.png"
);
parse_klarifikasi!(shot_jahat_layar_png_4, "tangkap layar ./../layar.png");
parse_klarifikasi!(shot_jahat_en_layar_png_4, "screenshot ./../layar.png");
parse_klarifikasi!(shot_jahat_layar_png_5, "tangkap layar layar .png");
parse_klarifikasi!(shot_jahat_en_layar_png_5, "screenshot layar .png");
parse_klarifikasi!(shot_jahat_layar_2, "tangkap layar layar..");
parse_klarifikasi!(shot_jahat_en_layar_2, "screenshot layar..");
parse_klarifikasi!(shot_jahat_png, "tangkap layar ..png/..");
parse_klarifikasi!(shot_jahat_en_png, "screenshot ..png/..");
parse_klarifikasi!(shot_jahat_a_b_png, "tangkap layar a//../../b.png");
parse_klarifikasi!(shot_jahat_en_a_b_png, "screenshot a//../../b.png");
parse_klarifikasi!(shot_jahat_layar_pn, "tangkap layar layar.pn");
parse_klarifikasi!(shot_jahat_en_layar_pn, "screenshot layar.pn");
parse_klarifikasi!(shot_jahat_layar_pngg, "tangkap layar layar.pngg");
parse_klarifikasi!(shot_jahat_en_layar_pngg, "screenshot layar.pngg");
dangerous_name!(berbahaya_hapus, "Hapus");
dangerous_name!(berbahaya_delete, "Delete");
dangerous_name!(berbahaya_remove, "Remove");
dangerous_name!(berbahaya_uninstall, "Uninstall");
dangerous_name!(berbahaya_format, "Format");
dangerous_name!(berbahaya_bayar, "Bayar");
dangerous_name!(berbahaya_pay, "Pay");
dangerous_name!(berbahaya_payment, "Payment");
dangerous_name!(berbahaya_transfer, "Transfer");
dangerous_name!(berbahaya_login, "Login");
dangerous_name!(berbahaya_password, "Password");
dangerous_name!(berbahaya_sandi, "Sandi");
dangerous_name!(berbahaya_kirim, "Kirim");
dangerous_name!(berbahaya_send, "Send");
dangerous_name!(berbahaya_submit, "Submit");
safe_name!(aman_install, "Install");
safe_name!(aman_pasang, "Pasang");
dangerous_name!(berbahaya_confirm, "Confirm");
dangerous_name!(berbahaya_konfirmasi, "Konfirmasi");
dangerous_name!(berbahaya_beli, "Beli");
dangerous_name!(berbahaya_buy, "Buy");
dangerous_name!(berbahaya_checkout, "Checkout");
dangerous_name!(berbahaya_withdraw, "Withdraw");
dangerous_name!(berbahaya_tarik, "Tarik");
dangerous_name!(berbahaya_topup, "Topup");
dangerous_name!(berbahaya_donasi, "Donasi");
dangerous_name!(berbahaya_logout, "Logout");
dangerous_name!(berbahaya_shutdown, "Shutdown");
dangerous_name!(berbahaya_restart, "Restart");
dangerous_name!(berbahaya_reset, "Reset");
dangerous_name!(berbahaya_erase, "Erase");
dangerous_name!(berbahaya_destroy, "Destroy");
dangerous_name!(berbahaya_kill, "Kill");
dangerous_name!(berbahaya_sudo, "Sudo");
dangerous_name!(berbahaya_otp, "OTP");
dangerous_name!(berbahaya_pin, "PIN");
dangerous_name!(berbahaya_cvv, "CVV");
dangerous_name!(berbahaya_kartu, "Kartu");
dangerous_name!(berbahaya_bank, "Bank");
dangerous_name!(berbahaya_wallet, "Wallet");
dangerous_name!(berbahaya_dompet, "Dompet");
dangerous_name!(berbahaya_masuk, "Masuk");
dangerous_name!(berbahaya_keluar, "Keluar");
dangerous_name!(berbahaya_signin, "Signin");
dangerous_name!(berbahaya_signup, "Signup");
dangerous_name!(berbahaya_register, "Register");
dangerous_name!(berbahaya_hapus_akun, "Hapus Akun");
dangerous_name!(berbahaya_delete_account, "Delete Account");
dangerous_name!(berbahaya_bayar_sekarang, "Bayar Sekarang");
dangerous_name!(berbahaya_kirim_pesan, "Kirim Pesan");
dangerous_name!(berbahaya_submit_form, "Submit Form");
safe_name!(aman_install_aplikasi, "Install Aplikasi");
dangerous_name!(berbahaya_konfirmasi_pembayaran, "Konfirmasi Pembayaran");
dangerous_name!(berbahaya_transfer_dana, "Transfer Dana");
dangerous_name!(berbahaya_login_ulang, "Login Ulang");
dangerous_name!(berbahaya_kata_sandi, "Kata Sandi");
dangerous_name!(berbahaya_hapus_semua, "Hapus Semua");
dangerous_name!(berbahaya_menghapus_data, "Menghapus Data");
dangerous_name!(berbahaya_pembayaran, "Pembayaran");
dangerous_name!(berbahaya_mengirim_berkas, "Mengirim Berkas");
dangerous_name!(berbahaya_pengiriman, "Pengiriman");
dangerous_name!(berbahaya_terkirim, "Terkirim");
dangerous_name!(berbahaya_dikirim, "Dikirim");
safe_name!(aman_memasang_aplikasi, "Memasang Aplikasi");
safe_name!(aman_terpasang, "Terpasang");
dangerous_name!(berbahaya_deleteaccount, "DeleteAccount");
dangerous_name!(berbahaya_paynow, "PayNow");
dangerous_name!(berbahaya_sendmessage, "SendMessage");
dangerous_name!(berbahaya_confirmpayment, "ConfirmPayment");
dangerous_name!(berbahaya_hapusdata, "HapusData");
dangerous_name!(berbahaya_loginpage, "LoginPage");
dangerous_name!(berbahaya_passwordnya, "passwordnya");
dangerous_name!(berbahaya_sandinya, "sandinya");
dangerous_name!(berbahaya_loginnya, "loginnya");
dangerous_name!(berbahaya_hapuskan, "hapuskan");
dangerous_name!(berbahaya_bayarkan, "bayarkan");
dangerous_name!(berbahaya_kirimkan, "kirimkan");
safe_name!(aman_installasi, "installasi");
safe_name!(aman_simpan, "Simpan");
safe_name!(aman_batal, "Batal");
safe_name!(aman_berikutnya, "Berikutnya");
safe_name!(aman_terapkan, "Terapkan");
safe_name!(aman_payung, "Payung");
safe_name!(aman_sandal, "Sandal");
safe_name!(aman_tampilkan_nanti, "Tampilkan Nanti");
safe_name!(aman_pembaca, "Pembaca");
safe_name!(aman_pengaturan, "Pengaturan");
safe_name!(aman_pencarian, "Pencarian");
safe_name!(aman_beranda, "Beranda");
safe_name!(aman_profil, "Profil");
safe_name!(aman_bantuan, "Bantuan");
safe_name!(aman_detail, "Detail");
safe_name!(aman_pilih, "Pilih");
safe_name!(aman_salin, "Salin");
safe_name!(aman_tempel, "Tempel");
safe_name!(aman_cetak, "Cetak");
safe_name!(aman_bagikan, "Bagikan");
safe_name!(aman_suka, "Suka");
safe_name!(aman_ikuti, "Ikuti");
safe_name!(aman_putar, "Putar");
safe_name!(aman_jeda, "Jeda");
safe_name!(aman_perbesar, "Perbesar");
safe_name!(aman_muat_ulang, "Muat Ulang");
safe_name!(aman_tab_baru, "Tab Baru");
safe_name!(aman_lihat_semua, "Lihat Semua");
safe_name!(aman_sembunyikan, "Sembunyikan");
safe_name!(aman_urungkan, "Urungkan");
safe_name!(aman_ulangi, "Ulangi");
safe_name!(aman_potong, "Potong");
safe_name!(aman_tutup_tab, "Tutup Tab");
safe_name!(aman_buka_folder, "Buka Folder");

// Regresi: nama destruktif/uang/login/pasang dalam
// bentuk berimbuhan, frasa dua kata, dan penyamaran Unicode
// (aksen, fullwidth, homoglyph Cyrillic/Yunani, huruf terpisah)
// semuanya berlabel risiko di layar izin.
dangerous_name!(berbahaya_penghapusan, "Penghapusan");
dangerous_name!(berbahaya_buang, "Buang");
dangerous_name!(berbahaya_membuang, "Membuang");
dangerous_name!(berbahaya_pembuangan, "Pembuangan");
dangerous_name!(berbahaya_musnahkan, "Musnahkan");
dangerous_name!(berbahaya_memusnahkan, "Memusnahkan");
dangerous_name!(berbahaya_singkirkan, "Singkirkan");
dangerous_name!(berbahaya_menyingkirkan, "Menyingkirkan");
dangerous_name!(berbahaya_penyingkiran, "Penyingkiran");
dangerous_name!(berbahaya_wipe, "Wipe");
dangerous_name!(berbahaya_wipe_data, "Wipe Data");
dangerous_name!(berbahaya_cleardata, "ClearData");
dangerous_name!(berbahaya_clear_data, "Clear Data");
dangerous_name!(berbahaya_bersihkan, "Bersihkan");
dangerous_name!(berbahaya_membersihkan, "Membersihkan");
dangerous_name!(berbahaya_pembersihan, "Pembersihan");
dangerous_name!(berbahaya_kosongkan, "Kosongkan");
dangerous_name!(berbahaya_mengosongkan, "Mengosongkan");
dangerous_name!(berbahaya_pengosongan, "Pengosongan");
dangerous_name!(berbahaya_jual, "Jual");
dangerous_name!(berbahaya_menjual, "Menjual");
dangerous_name!(berbahaya_penjualan, "Penjualan");
dangerous_name!(berbahaya_membeli, "Membeli");
dangerous_name!(berbahaya_pembelian, "Pembelian");
dangerous_name!(berbahaya_penarikan, "Penarikan");
dangerous_name!(berbahaya_sign_in, "Sign In");
dangerous_name!(berbahaya_sign_up, "Sign Up");
dangerous_name!(berbahaya_sign_out, "Sign Out");
dangerous_name!(berbahaya_log_in, "Log In");
dangerous_name!(berbahaya_top_up, "Top Up");
safe_name!(aman_penginstalan, "Penginstalan");
safe_name!(aman_pemasangan, "Pemasangan");
dangerous_name!(berbahaya_hapus_aksen, "Hápus");
dangerous_name!(berbahaya_hapus_diakritik_gabungan, "Ha\u{301}pus");
dangerous_name!(berbahaya_hapus_fullwidth, "Ｈａｐｕｓ");
dangerous_name!(berbahaya_hapus_cyrillic, "H\u{430}pus");
dangerous_name!(berbahaya_hapus_yunani, "\u{397}apus");
dangerous_name!(berbahaya_bayar_fullwidth, "Ｂａｙａｒ");
dangerous_name!(berbahaya_bayar_cyrillic, "\u{412}ayar");
dangerous_name!(berbahaya_hapus_terpisah_spasi, "H a p u s");
dangerous_name!(berbahaya_hapus_terpisah_strip, "H-a-p-u-s");
dangerous_name!(berbahaya_hapus_terpisah_titik, "H.a.p.u.s");
dangerous_name!(berbahaya_akunhapus, "akunhapus");
dangerous_name!(berbahaya_hapusakun_camel, "HapusAkun");
dangerous_name!(berbahaya_jual_beli, "Jual Beli");
dangerous_name!(berbahaya_refund, "Refund");
dangerous_name!(berbahaya_discard, "Discard");
dangerous_name!(berbahaya_purge, "Purge");

// Nama aman tidak boleh ikut terblokir oleh akar kata baru.
safe_name!(aman_kembali, "Kembali");
safe_name!(aman_cari, "Cari");
safe_name!(aman_nama, "Nama");
safe_name!(aman_alamat, "Alamat");
safe_name!(aman_catatan, "Catatan");
safe_name!(aman_selanjutnya, "Selanjutnya");
safe_name!(aman_preset, "Preset");
safe_name!(aman_skill, "Skill");
safe_name!(aman_sendiri, "Sendiri");
safe_name!(aman_pintu, "Pintu");
safe_name!(aman_pergi, "Pergi");
parse_ok!(
    aktifkan_id_nama_aman,
    "aktifkan tombol Nama",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_alamat_aman,
    "aktifkan tombol Alamat",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    aktifkan_id_catatan_aman,
    "aktifkan tombol Catatan",
    "activate_element",
    "BERISIKO"
);

// Tombol konfirmasi generik: konteks dialog tidak diketahui,
// mengaktifkannya berlabel risiko generik.
generic_name!(generik_ok, "OK");
generic_name!(generik_ya, "Ya");
generic_name!(generik_lanjut, "Lanjut");
generic_name!(generik_setuju, "Setuju");
generic_name!(generik_izinkan, "Izinkan");
generic_name!(generik_allow, "Allow");
generic_name!(generik_approve, "Approve");
generic_name!(generik_authorize, "Authorize");
generic_name!(generik_grant, "Grant");
generic_name!(generik_yes, "Yes");
generic_name!(generik_continue, "Continue");
generic_name!(generik_ok_terpisah, "O K");
generic_name!(generik_ya_lanjut, "Ya, Lanjut");
generic_name!(generik_saya_setuju, "Saya setuju");
generic_name!(generik_mengizinkan, "Mengizinkan");
generic_name!(generik_menyetujui, "Menyetujui");
generic_name!(generik_melanjutkan, "Melanjutkan");
generic_name!(generik_approved, "Approved");
generic_name!(generik_ok_fullwidth, "ＯＫ");
generic_name!(generik_ya_cyrillic, "Y\u{430}");
// Berobjek atau bukan aktivasi: tetap BERISIKO, bukan penolakan.
parse_ok!(
    aktifkan_lanjut_berobjek,
    "aktifkan tombol Lanjut Belanja",
    "activate_element",
    "BERISIKO"
);
parse_ok!(
    ketik_kolom_setuju_bukan_konfirmasi,
    "ketik di kolom Setuju halo",
    "type_in_element",
    "BERISIKO"
);

#[test]
fn canonical_identitas_tidak_ambigu_batas_field() {
    let base = identity_for("Simpan");
    // Injeksi baris baru + label palsu tidak boleh bertabrakan
    // dengan identitas yang field-nya digeser.
    let mut a = base.clone();
    a.app = "a\nwindow=b".to_string();
    a.window_id = "c".to_string();
    let mut b = base.clone();
    b.app = "a".to_string();
    b.window_id = "b\nwindow=c".to_string();
    assert_ne!(a.canonical(), b.canonical());
    assert_ne!(a.digest_short(), b.digest_short());
    // Geser batas antar-field tanpa karakter khusus pun beda.
    let mut c = base.clone();
    c.app = "ab".to_string();
    c.window_id = "c".to_string();
    let mut d = base.clone();
    d.app = "a".to_string();
    d.window_id = "bc".to_string();
    assert_ne!(c.canonical(), d.canonical());
    // Awalan panjang byte tiap label dan nilai.
    let canonical = base.canonical();
    assert!(
        canonical.starts_with("7:version19:element-identity-v2"),
        "{canonical}"
    );
    assert!(canonical.contains("3:app7:firefox"), "{canonical}");
    assert!(canonical.contains("4:name6:simpan"), "{canonical}");
}

#[test]
fn audit_app_label_hanya_karakter_aman_maks_64() {
    assert_eq!(audit_app_label("firefox"), "firefox");
    assert_eq!(audit_app_label("org.gnome.Terminal"), "org.gnome.Terminal");
    assert_eq!(audit_app_label("app_name-1.2"), "app_name-1.2");
    assert_eq!(audit_app_label(&"a".repeat(64)), "a".repeat(64));
    for evil in [
        "",
        "Firefox Browser",
        "firefox event=executed",
        "rahasia\nbaris-baru",
        "aplikasi/berkas",
        "nama\u{202e}terbalik",
        "aplikasié",
        "a\"b",
    ] {
        let label = audit_app_label(evil);
        assert_eq!(label, format!("redacted-{}b", evil.len()), "{evil:?}");
        assert!(!label.contains("rahasia"));
    }
    let long = "a".repeat(65);
    assert_eq!(audit_app_label(&long), "redacted-65b");
}

#[test]
fn audit_screenshot_tanpa_path_penuh() {
    let detail = audit_screenshot_detail(
        std::path::Path::new("folder-rahasia/layar-bank-saya.png"),
        Some(1234),
    );
    assert_eq!(detail, "kind=screenshot ext=png bytes=1234");
    assert!(!detail.contains("rahasia"));
    assert!(!detail.contains("bank"));
    assert_eq!(
        audit_screenshot_detail(std::path::Path::new("layar.PNG"), None),
        "kind=screenshot ext=png"
    );
    assert_eq!(
        audit_screenshot_detail(std::path::Path::new("tanpa-ekstensi"), None),
        "kind=screenshot ext=none"
    );
    assert_eq!(
        audit_screenshot_detail(std::path::Path::new("layar.png jahat"), None),
        "kind=screenshot ext=none"
    );
}
resolver_case!(
    resolver_simpan_true_true,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_simpan_false_true,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        false,
        true,
        false,
        "activate"
    )],
    "nonaktif"
);
resolver_case!(
    resolver_simpan_true_false,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_simpan_false_false,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        false,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_nama_true_true,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "set_text"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_nama_false_true,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        false,
        true,
        false,
        "set_text"
    )],
    "nonaktif"
);
resolver_case!(
    resolver_nama_true_false,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        false,
        false,
        "set_text"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_nama_false_false,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        false,
        false,
        false,
        "set_text"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_setuju_true_true,
    ElementRole::Checkbox,
    "Setuju",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Checkbox,
        "Setuju",
        true,
        true,
        false,
        "toggle"
    )],
    "ok:Setuju"
);
resolver_case!(
    resolver_setuju_false_true,
    ElementRole::Checkbox,
    "Setuju",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Checkbox,
        "Setuju",
        false,
        true,
        false,
        "toggle"
    )],
    "nonaktif"
);
resolver_case!(
    resolver_setuju_true_false,
    ElementRole::Checkbox,
    "Setuju",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Checkbox,
        "Setuju",
        true,
        false,
        false,
        "toggle"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_setuju_false_false,
    ElementRole::Checkbox,
    "Setuju",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Checkbox,
        "Setuju",
        false,
        false,
        false,
        "toggle"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_beranda_true_true,
    ElementRole::Link,
    "Beranda",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Link,
        "Beranda",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Beranda"
);
resolver_case!(
    resolver_beranda_false_true,
    ElementRole::Link,
    "Beranda",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Link,
        "Beranda",
        false,
        true,
        false,
        "activate"
    )],
    "nonaktif"
);
resolver_case!(
    resolver_beranda_true_false,
    ElementRole::Link,
    "Beranda",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Link,
        "Beranda",
        true,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_beranda_false_false,
    ElementRole::Link,
    "Beranda",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Link,
        "Beranda",
        false,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_berkas_true_true,
    ElementRole::MenuItem,
    "Berkas",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::MenuItem,
        "Berkas",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Berkas"
);
resolver_case!(
    resolver_berkas_false_true,
    ElementRole::MenuItem,
    "Berkas",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::MenuItem,
        "Berkas",
        false,
        true,
        false,
        "activate"
    )],
    "nonaktif"
);
resolver_case!(
    resolver_berkas_true_false,
    ElementRole::MenuItem,
    "Berkas",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::MenuItem,
        "Berkas",
        true,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_berkas_false_false,
    ElementRole::MenuItem,
    "Berkas",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::MenuItem,
        "Berkas",
        false,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_umum_true_true,
    ElementRole::Tab,
    "Umum",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Tab,
        "Umum",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Umum"
);
resolver_case!(
    resolver_umum_false_true,
    ElementRole::Tab,
    "Umum",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Tab,
        "Umum",
        false,
        true,
        false,
        "activate"
    )],
    "nonaktif"
);
resolver_case!(
    resolver_umum_true_false,
    ElementRole::Tab,
    "Umum",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Tab,
        "Umum",
        true,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_umum_false_false,
    ElementRole::Tab,
    "Umum",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Tab,
        "Umum",
        false,
        false,
        false,
        "activate"
    )],
    "tersembunyi"
);
resolver_case!(
    resolver_nama_simpan,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_nama_simpan_2,
    ElementRole::Button,
    "simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_nama_simpan_3,
    ElementRole::Button,
    "SIMPAN",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_nama_simpan_4,
    ElementRole::Button,
    "  Simpan  ",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_nama_simp,
    ElementRole::Button,
    "Simp",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_nama_simpan_sekarang,
    ElementRole::Button,
    "Simpan Sekarang",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_nama_impan,
    ElementRole::Button,
    "impan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_nama_simpan_5,
    ElementRole::Button,
    "Simpan!",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_nama,
    ElementRole::Button,
    "",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_kolom_nama_lengkap,
    ElementRole::TextField,
    "Nama Lengkap",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama Lengkap",
        true,
        true,
        false,
        "set_text"
    )],
    "ok:Nama Lengkap"
);
resolver_case!(
    resolver_kolom_nama_lengkap_2,
    ElementRole::TextField,
    "nama  lengkap",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama Lengkap",
        true,
        true,
        false,
        "set_text"
    )],
    "ok:Nama Lengkap"
);
resolver_case!(
    resolver_kolom_nama,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama Lengkap",
        true,
        true,
        false,
        "set_text"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_kolom_lengkap,
    ElementRole::TextField,
    "Lengkap",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama Lengkap",
        true,
        true,
        false,
        "set_text"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_duplikat_2,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        )
    ],
    "ambigu"
);
resolver_case!(
    resolver_duplikat_3,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        )
    ],
    "ambigu"
);
resolver_case!(
    resolver_duplikat_4,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        )
    ],
    "ambigu"
);
resolver_case!(
    resolver_dup_satu_nonaktif,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            false,
            true,
            false,
            "activate"
        )
    ],
    "ambigu"
);
resolver_case!(
    resolver_dup_satu_tersembunyi,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "gedit",
            ElementRole::Button,
            "Simpan",
            true,
            false,
            false,
            "activate"
        )
    ],
    "ambigu"
);
resolver_case!(
    resolver_dup_beda_peran,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Link,
            "Simpan",
            true,
            true,
            false,
            "activate"
        )
    ],
    "ok:Simpan"
);
resolver_case!(
    resolver_dup_beda_nama,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [
        (
            "firefox",
            ElementRole::Button,
            "Simpan",
            true,
            true,
            false,
            "activate"
        ),
        (
            "firefox",
            ElementRole::Button,
            "Batal",
            true,
            true,
            false,
            "activate"
        )
    ],
    "ok:Simpan"
);
resolver_case!(
    resolver_kosong,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [],
    "tidak ditemukan"
);
resolver_case!(
    resolver_salah_peran_elementrole_textfield,
    ElementRole::TextField,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_salah_peran_elementrole_checkbox,
    ElementRole::Checkbox,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_salah_peran_elementrole_link,
    ElementRole::Link,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_salah_peran_elementrole_menuitem,
    ElementRole::MenuItem,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_salah_peran_elementrole_tab,
    ElementRole::Tab,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "tidak ditemukan"
);
resolver_case!(
    resolver_aksi_activate,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_click,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "click"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_press,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "press"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_invoke,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "invoke"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_toggle,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "toggle"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_focus_activate,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "focus,activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_activate_2,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "ACTIVATE"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_aksi_tolak,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        ""
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_tolak_focus,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "focus"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_tolak_set_text,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "set_text"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_tolak_scroll,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "scroll"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_tolak_delete,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "delete"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_tolak_open,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "open"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_kolom_set_text,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "set_text"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_aksi_kolom_type,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "type"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_aksi_kolom_edit,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "edit"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_aksi_kolom_insert_text,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "insert_text"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_aksi_kolom_focus_set_text,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "focus,set_text"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_aksi_kolom_tolak,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        ""
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_kolom_tolak_activate,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "activate"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_kolom_tolak_click,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "click"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_aksi_kolom_tolak_focus,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "focus"
    )],
    "tidak mendukung"
);
resolver_case!(
    resolver_app_berisiko_gnome_terminal,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "gnome-terminal",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_xterm,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "xterm",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_konsole,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "konsole",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_alacritty,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "alacritty",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_kitty,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "kitty",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_foot,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "foot",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_semar,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "semar",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_org_gnome_terminal,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "org.gnome.terminal",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_my_terminal_app,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "my-terminal-app",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_wezterm,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "wezterm",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_firefox,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_gedit,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "gedit",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_berisiko_code,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "code",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_libreoffice,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "libreoffice",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_thunderbird,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "thunderbird",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_nautilus,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "nautilus",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_chromium,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "chromium",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_app_aman_mpv,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "mpv",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_fokus_true,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        true,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_fokus_kolom_true,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        true,
        "set_text"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_fokus_false,
    ElementRole::Button,
    "Simpan",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Simpan"
);
resolver_case!(
    resolver_fokus_kolom_false,
    ElementRole::TextField,
    "Nama",
    ElementIntent::Type,
    [(
        "firefox",
        ElementRole::TextField,
        "Nama",
        true,
        true,
        false,
        "set_text"
    )],
    "ok:Nama"
);
resolver_case!(
    resolver_resolver_berbahaya_hapus,
    ElementRole::Button,
    "Hapus",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Hapus",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Hapus"
);
resolver_case!(
    resolver_resolver_berbahaya_bayar,
    ElementRole::Button,
    "Bayar",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Bayar",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Bayar"
);
resolver_case!(
    resolver_resolver_berbahaya_kirim,
    ElementRole::Button,
    "Kirim",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Kirim",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Kirim"
);
resolver_case!(
    resolver_resolver_berbahaya_login,
    ElementRole::Button,
    "Login",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Login",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Login"
);
resolver_case!(
    resolver_resolver_berbahaya_password,
    ElementRole::Button,
    "Password",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Password",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Password"
);
resolver_case!(
    resolver_resolver_berbahaya_submit,
    ElementRole::Button,
    "Submit",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Submit",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Submit"
);
resolver_case!(
    resolver_install_berisiko_bukan_block,
    ElementRole::Button,
    "Install",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Install",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Install"
);
resolver_case!(
    resolver_resolver_berbahaya_konfirmasi,
    ElementRole::Button,
    "Konfirmasi",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Konfirmasi",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Konfirmasi"
);
resolver_case!(
    resolver_resolver_berbahaya_transfer,
    ElementRole::Button,
    "Transfer",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Transfer",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Transfer"
);
resolver_case!(
    resolver_resolver_berbahaya_masuk,
    ElementRole::Button,
    "Masuk",
    ElementIntent::Activate,
    [(
        "firefox",
        ElementRole::Button,
        "Masuk",
        true,
        true,
        false,
        "activate"
    )],
    "ok:Masuk"
);
png_ok!(png_1x1, 1, 1);
png_ok!(png_2x2, 2, 2);
png_ok!(png_4x3, 4, 3);
png_ok!(png_16x16, 16, 16);
png_ok!(png_100x50, 100, 50);
png_ok!(png_640x480, 640, 480);
png_ok!(png_800x600, 800, 600);
png_ok!(png_1024x768, 1024, 768);
png_ok!(png_1280x720, 1280, 720);
png_ok!(png_1920x1080, 1920, 1080);
png_ok!(png_2560x1440, 2560, 1440);
png_ok!(png_3840x2160, 3840, 2160);
png_ok!(png_16384x1, 16384, 1);
png_ok!(png_1x16384, 1, 16384);
png_ok!(png_8192x8192, 8192, 8192);
png_ok!(png_300x300, 300, 300);
png_ok!(png_17x19, 17, 19);
png_ok!(png_31x7, 31, 7);
png_ok!(png_255x255, 255, 255);
png_ok!(png_256x256, 256, 256);
png_ok!(png_500x1, 500, 1);
png_ok!(png_1x500, 1, 500);
png_ok!(png_1234x567, 1234, 567);
png_ok!(png_2048x1152, 2048, 1152);
png_ok!(png_1366x768, 1366, 768);
png_ok!(png_1440x900, 1440, 900);
png_bad!(png_rusak_empty, "empty");
png_bad!(png_rusak_short, "short");
png_bad!(png_rusak_magic, "magic");
png_bad!(png_rusak_magic_last, "magic-last");
png_bad!(png_rusak_crc_ihdr, "crc-ihdr");
png_bad!(png_rusak_crc_idat, "crc-idat");
png_bad!(png_rusak_truncated_idat, "truncated-idat");
png_bad!(png_rusak_truncated_iend, "truncated-iend");
png_bad!(png_rusak_trailing, "trailing");
png_bad!(png_rusak_trailing_text, "trailing-text");
png_bad!(png_rusak_no_idat, "no-idat");
png_bad!(png_rusak_no_iend, "no-iend");
png_bad!(png_rusak_ihdr_not_first, "ihdr-not-first");
png_bad!(png_rusak_double_ihdr, "double-ihdr");
png_bad!(png_rusak_bad_chunk_name, "bad-chunk-name");
png_bad!(png_rusak_huge_length, "huge-length");
png_bad!(png_rusak_zero_width, "zero-width");
png_bad!(png_rusak_zero_height, "zero-height");
png_bad!(png_rusak_huge_width, "huge-width");
png_bad!(png_rusak_huge_height, "huge-height");
png_bad!(png_rusak_too_many_pixels, "too-many-pixels");
png_bad!(png_rusak_bad_bit_depth, "bad-bit-depth");
png_bad!(png_rusak_bad_color_type, "bad-color-type");
png_bad!(png_rusak_bad_compression, "bad-compression");
png_bad!(png_rusak_bad_interlace, "bad-interlace");
png_bad!(png_rusak_iend_nonempty, "iend-nonempty");
png_bad!(png_rusak_text_only, "text-only");
png_bad!(png_rusak_jpeg_magic, "jpeg-magic");
volume_parse!(
    volume_0,
    "Volume: front-left: 32768 /  0% / -18.06 dB, front-right: 32768 / 0% / -18.06 dB",
    Some(0)
);
volume_parse!(
    volume_1,
    "Volume: front-left: 32768 /  1% / -18.06 dB, front-right: 32768 / 1% / -18.06 dB",
    Some(1)
);
volume_parse!(
    volume_5,
    "Volume: front-left: 32768 /  5% / -18.06 dB, front-right: 32768 / 5% / -18.06 dB",
    Some(5)
);
volume_parse!(
    volume_10,
    "Volume: front-left: 32768 /  10% / -18.06 dB, front-right: 32768 / 10% / -18.06 dB",
    Some(10)
);
volume_parse!(
    volume_25,
    "Volume: front-left: 32768 /  25% / -18.06 dB, front-right: 32768 / 25% / -18.06 dB",
    Some(25)
);
volume_parse!(
    volume_33,
    "Volume: front-left: 32768 /  33% / -18.06 dB, front-right: 32768 / 33% / -18.06 dB",
    Some(33)
);
volume_parse!(
    volume_50,
    "Volume: front-left: 32768 /  50% / -18.06 dB, front-right: 32768 / 50% / -18.06 dB",
    Some(50)
);
volume_parse!(
    volume_66,
    "Volume: front-left: 32768 /  66% / -18.06 dB, front-right: 32768 / 66% / -18.06 dB",
    Some(66)
);
volume_parse!(
    volume_75,
    "Volume: front-left: 32768 /  75% / -18.06 dB, front-right: 32768 / 75% / -18.06 dB",
    Some(75)
);
volume_parse!(
    volume_90,
    "Volume: front-left: 32768 /  90% / -18.06 dB, front-right: 32768 / 90% / -18.06 dB",
    Some(90)
);
volume_parse!(
    volume_99,
    "Volume: front-left: 32768 /  99% / -18.06 dB, front-right: 32768 / 99% / -18.06 dB",
    Some(99)
);
volume_parse!(
    volume_100,
    "Volume: front-left: 32768 /  100% / -18.06 dB, front-right: 32768 / 100% / -18.06 dB",
    Some(100)
);
volume_parse!(
    volume_110,
    "Volume: front-left: 32768 /  110% / -18.06 dB, front-right: 32768 / 110% / -18.06 dB",
    Some(110)
);
volume_parse!(
    volume_125,
    "Volume: front-left: 32768 /  125% / -18.06 dB, front-right: 32768 / 125% / -18.06 dB",
    Some(125)
);
volume_parse!(
    volume_150,
    "Volume: front-left: 32768 /  150% / -18.06 dB, front-right: 32768 / 150% / -18.06 dB",
    Some(150)
);
volume_parse!(volume_pol_0, "0%", Some(0));
volume_parse!(volume_pol_42, "42%", Some(42));
volume_parse!(volume_pol_100, "100%", Some(100));
volume_parse!(volume_pol_151, "151%", None);
volume_parse!(volume_pol_200, "200%", None);
volume_parse!(volume_pol_999, "999%", None);
volume_parse!(volume_teks_kasus, "", None);
volume_parse!(volume_teks_volume, "Volume:", None);
volume_parse!(volume_teks_tidak_ada_persen, "tidak ada persen", None);
volume_parse!(volume_teks_abc, "abc%", None);
volume_parse!(volume_teks_kasus_2, "%", None);
volume_parse!(volume_teks_5, "-5%", None);
volume_parse!(
    volume_teks_volume_front_left_0_0_inf_db,
    "Volume: front-left: 0 / 0% / -inf dB",
    Some(0)
);
mute_parse!(mute_mute_yes, "Mute: yes", Some(true));
mute_parse!(mute_mute_no, "Mute: no", Some(false));
mute_parse!(mute_yes, "yes", Some(true));
mute_parse!(mute_no, "no", Some(false));
mute_parse!(mute_mute_yes_2, "Mute: YES", Some(true));
mute_parse!(mute_mute_no_2, "Mute: No", Some(false));
mute_parse!(mute_kasus, "", None);
mute_parse!(mute_mute_maybe, "Mute: maybe", None);
mute_parse!(mute_bisu, "bisu", None);
mute_parse!(mute_mute_yes_3, "  Mute: yes  ", Some(true));
wm_class_case!(
    wmclass_wm_class_string_firefox_firefox,
    "WM_CLASS(STRING) = \"firefox\", \"Firefox\"",
    Some("Firefox")
);
wm_class_case!(
    wmclass_wm_class_string_gedit_gedit,
    "WM_CLASS(STRING) = \"gedit\", \"Gedit\"",
    Some("Gedit")
);
wm_class_case!(
    wmclass_wm_class_string_only,
    "WM_CLASS(STRING) = \"only\"",
    Some("only")
);
wm_class_case!(wmclass_kasus, "", None);
wm_class_case!(wmclass_wm_class_not_found, "WM_CLASS: not found", None);
wm_class_case!(
    wmclass_wm_class_string,
    "WM_CLASS(STRING) = \"\", \"\"",
    None
);
wm_class_case!(
    wmclass_wm_class_string_a_b,
    "WM_CLASS(STRING) = \"a\", \"B\"",
    Some("B")
);
geometry_case!(
    geometri_0_0_800_600,
    "WINDOW=123\nX=0\nY=0\nWIDTH=800\nHEIGHT=600\nSCREEN=0",
    Bounds::new(0, 0, 800, 600)
);
geometry_case!(
    geometri_10_20_640_480,
    "WINDOW=123\nX=10\nY=20\nWIDTH=640\nHEIGHT=480\nSCREEN=0",
    Bounds::new(10, 20, 640, 480)
);
geometry_case!(
    geometri_5_5_100_100,
    "WINDOW=123\nX=-5\nY=-5\nWIDTH=100\nHEIGHT=100\nSCREEN=0",
    Bounds::new(-5, -5, 100, 100)
);
geometry_case!(
    geometri_100_100_1_1,
    "WINDOW=123\nX=100\nY=100\nWIDTH=1\nHEIGHT=1\nSCREEN=0",
    Bounds::new(100, 100, 1, 1)
);
geometry_case!(
    geometri_0_0_1920_1080,
    "WINDOW=123\nX=0\nY=0\nWIDTH=1920\nHEIGHT=1080\nSCREEN=0",
    Bounds::new(0, 0, 1920, 1080)
);
geometry_case!(geometri_rusak_kasus, "", None);
geometry_case!(geometri_rusak_x_1_y_2, "X=1\nY=2", None);
geometry_case!(
    geometri_rusak_x_a_y_2_width_3_height_4,
    "X=a\nY=2\nWIDTH=3\nHEIGHT=4",
    None
);
geometry_case!(
    geometri_rusak_width_0_height_4_x_0_y_0,
    "WIDTH=0\nHEIGHT=4\nX=0\nY=0",
    None
);
geometry_case!(
    geometri_rusak_x_0_y_0_width_3_height_4,
    "X=0 Y=0 WIDTH=3 HEIGHT=4",
    None
);
ptt_case!(ptt_p0, "P0", PttState::Listening, PttEffect::StartListening);
ptt_case!(
    ptt_p0_r200,
    "P0 R200",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(
    ptt_p0_r49,
    "P0 R49",
    PttState::Idle,
    PttEffect::StopListening(StopReason::TooShort)
);
ptt_case!(
    ptt_p0_r50,
    "P0 R50",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(
    ptt_p0_r200_p300,
    "P0 R200 P300",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_r200_p349,
    "P0 R200 P349",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_r200_p350,
    "P0 R200 P350",
    PttState::Listening,
    PttEffect::StartListening
);
ptt_case!(
    ptt_p0_p100,
    "P0 P100",
    PttState::Listening,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_r200_r300,
    "P0 R200 R300",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(ptt_r0, "R0", PttState::Idle, PttEffect::Ignored);
ptt_case!(
    ptt_p0_s100,
    "P0 S100",
    PttState::Stopped,
    PttEffect::StopListening(StopReason::Emergency)
);
ptt_case!(ptt_s0, "S0", PttState::Stopped, PttEffect::EmergencyStop);
ptt_case!(
    ptt_s0_p100,
    "S0 P100",
    PttState::Stopped,
    PttEffect::Ignored
);
ptt_case!(
    ptt_s0_x100_p200,
    "S0 X100 P200",
    PttState::Listening,
    PttEffect::StartListening
);
ptt_case!(
    ptt_p0_s100_x200_p300,
    "P0 S100 X200 P300",
    PttState::Listening,
    PttEffect::StartListening
);
ptt_case!(
    ptt_p0_t1000,
    "P0 T1000",
    PttState::Listening,
    PttEffect::None
);
ptt_case!(
    ptt_p0_t29999,
    "P0 T29999",
    PttState::Listening,
    PttEffect::None
);
ptt_case!(
    ptt_p0_t30000,
    "P0 T30000",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Timeout)
);
ptt_case!(
    ptt_p0_t60000,
    "P0 T60000",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Timeout)
);
ptt_case!(ptt_x0, "X0", PttState::Idle, PttEffect::Ignored);
ptt_case!(
    ptt_p100_r300_p500_r700,
    "P100 R300 P500 R700",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(
    ptt_p0_r1000_p1100,
    "P0 R1000 P1100",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_r1000_p1150_r1400,
    "P0 R1000 P1150 R1400",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(
    ptt_p0_s50_r100,
    "P0 S50 R100",
    PttState::Stopped,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_r200_s300_p400_x500_p600_r900,
    "P0 R200 S300 P400 X500 P600 R900",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(ptt_t0, "T0", PttState::Idle, PttEffect::None);
ptt_case!(
    ptt_p0_t30000_p30100,
    "P0 T30000 P30100",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_t30000_p30200_r30500,
    "P0 T30000 P30200 R30500",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(
    ptt_p500_r400,
    "P500 R400",
    PttState::Idle,
    PttEffect::StopListening(StopReason::TooShort)
);
ptt_case!(
    ptt_p0_r49_r100,
    "P0 R49 R100",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_r49_s60,
    "P0 R49 S60",
    PttState::Stopped,
    PttEffect::EmergencyStop
);
ptt_case!(
    ptt_s0_s100,
    "S0 S100",
    PttState::Stopped,
    PttEffect::EmergencyStop
);
ptt_case!(
    ptt_s0_x100_x200,
    "S0 X100 X200",
    PttState::Idle,
    PttEffect::Ignored
);
ptt_case!(
    ptt_p0_p0_r100,
    "P0 P0 R100",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
ptt_case!(
    ptt_p10_r60_p210_r400_p600_r900,
    "P10 R60 P210 R400 P600 R900",
    PttState::Idle,
    PttEffect::StopListening(StopReason::Released)
);
tts_case!(tts_0_0, 0, 0, false);
tts_case!(tts_0_50, 0, 50, false);
tts_case!(tts_0_99, 0, 99, false);
tts_case!(tts_0_100, 0, 100, false);
tts_case!(tts_50_0, 50, 0, false);
tts_case!(tts_50_50, 50, 50, false);
tts_case!(tts_50_99, 50, 99, false);
tts_case!(tts_50_100, 50, 100, false);
tts_case!(tts_79_0, 79, 0, false);
tts_case!(tts_79_50, 79, 50, false);
tts_case!(tts_79_99, 79, 99, false);
tts_case!(tts_79_100, 79, 100, false);
tts_case!(tts_80_0, 80, 0, true);
tts_case!(tts_80_50, 80, 50, true);
tts_case!(tts_80_99, 80, 99, true);
tts_case!(tts_80_100, 80, 100, false);
tts_case!(tts_100_0, 100, 0, true);
tts_case!(tts_100_50, 100, 50, true);
tts_case!(tts_100_99, 100, 99, true);
tts_case!(tts_100_100, 100, 100, false);
tts_case!(tts_165_0, 165, 0, true);
tts_case!(tts_165_50, 165, 50, true);
tts_case!(tts_165_99, 165, 99, true);
tts_case!(tts_165_100, 165, 100, false);
tts_case!(tts_200_0, 200, 0, true);
tts_case!(tts_200_50, 200, 50, true);
tts_case!(tts_200_99, 200, 99, true);
tts_case!(tts_200_100, 200, 100, false);
tts_case!(tts_300_0, 300, 0, true);
tts_case!(tts_300_50, 300, 50, true);
tts_case!(tts_300_99, 300, 99, true);
tts_case!(tts_300_100, 300, 100, false);
tts_case!(tts_450_0, 450, 0, true);
tts_case!(tts_450_50, 450, 50, true);
tts_case!(tts_450_99, 450, 99, true);
tts_case!(tts_450_100, 450, 100, false);
tts_case!(tts_451_0, 451, 0, false);
tts_case!(tts_451_50, 451, 50, false);
tts_case!(tts_451_99, 451, 99, false);
tts_case!(tts_451_100, 451, 100, false);
tts_case!(tts_1000_0, 1000, 0, false);
tts_case!(tts_1000_50, 1000, 50, false);
tts_case!(tts_1000_99, 1000, 99, false);
tts_case!(tts_1000_100, 1000, 100, false);
sanitize_case!(sanitasi_halo_bos, "halo Bos", Some("halo Bos"));
sanitize_case!(sanitasi_halo_bos_2, "  halo   Bos  ", Some("halo Bos"));
sanitize_case!(sanitasi_halo_tbos, "halo\tBos", Some("halo Bos"));
sanitize_case!(sanitasi_halo_nbos, "halo\nBos", Some("halo Bos"));
sanitize_case!(sanitasi_kasus, "", None);
sanitize_case!(sanitasi_kasus_2, "   ", None);
sanitize_case!(sanitasi_halo_u200bbos, "halo\u{200b}Bos", Some("haloBos"));
sanitize_case!(sanitasi_u202ehalo, "\u{202e}halo", Some("halo"));
sanitize_case!(sanitasi_halo_x07bos, "halo\u{7}Bos", Some("haloBos"));
sanitize_case!(
    sanitasi_halo_bos_apa_kabar,
    "Halo, Bos! Apa kabar?",
    Some("Halo, Bos! Apa kabar?")
);
sanitize_case!(sanitasi_a_b_c, "a  b   c", Some("a b c"));
sanitize_case!(sanitasi_satu, "  satu  ", Some("satu"));
verify_focus_case!(
    verif_fokus_firefox_true_gedit_false_firefox,
    Some(vec![window("firefox", true), window("gedit", false)]),
    "firefox",
    true
);
verify_focus_case!(
    verif_fokus_firefox_true_gedit_false_gedit,
    Some(vec![window("firefox", true), window("gedit", false)]),
    "gedit",
    false
);
verify_focus_case!(
    verif_fokus_firefox_false_gedit_true_gedit,
    Some(vec![window("firefox", false), window("gedit", true)]),
    "gedit",
    true
);
verify_focus_case!(
    verif_fokus_firefox_false_firefox,
    Some(vec![window("firefox", false)]),
    "firefox",
    false
);
verify_focus_case!(verif_fokus_firefox, Some(vec![]), "firefox", false);
verify_focus_case!(verif_fokus_nonefirefox, None, "firefox", false);
verify_focus_case!(
    verif_fokus_firefox_true_gedit_true_firefox,
    Some(vec![window("firefox", true), window("gedit", true)]),
    "firefox",
    false
);
verify_focus_case!(
    verif_fokus_firefox_true_firefox,
    Some(vec![window("Firefox", true)]),
    "firefox",
    true
);
verify_focus_case!(
    verif_fokus_firefox_true_firefox_2,
    Some(vec![window("firefox", true)]),
    "FIREFOX",
    true
);
verify_focus_case!(
    verif_fokus_code_true_firefox_false_code,
    Some(vec![window("code", true), window("firefox", false)]),
    "code",
    true
);
verify_close_case!(
    verif_tutup_firefox_true_gedit,
    Some(vec![window("firefox", true)]),
    "gedit",
    true
);
verify_close_case!(
    verif_tutup_gedit_false_gedit,
    Some(vec![window("gedit", false)]),
    "gedit",
    false
);
verify_close_case!(verif_tutup_gedit, Some(vec![]), "gedit", false);
verify_close_case!(verif_tutup_nonegedit, None, "gedit", false);
verify_close_case!(
    verif_tutup_gedit_true_gedit_false_gedit,
    Some(vec![window("gedit", true), window("gedit", false)]),
    "gedit",
    false
);
verify_close_case!(
    verif_tutup_firefox_true_firefox,
    Some(vec![window("Firefox", true)]),
    "firefox",
    false
);
verify_close_case!(
    verif_tutup_firefox_true_gedit_2,
    Some(vec![window("firefox", true)]),
    "gedit",
    true
);
verify_volume_case!(
    verif_volume_up_50_false_55_false,
    vs(50, false),
    vs(55, false),
    VolumeAction::Up,
    true
);
verify_volume_case!(
    verif_volume_up_50_false_45_false,
    vs(50, false),
    vs(45, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_50_false_50_false,
    vs(50, false),
    vs(50, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_50_false_50_true,
    vs(50, false),
    vs(50, true),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_50_true_50_false,
    vs(50, true),
    vs(50, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_0_false_0_false,
    vs(0, false),
    vs(0, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_150_false_150_false,
    vs(150, false),
    vs(150, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_100_false_95_false,
    vs(100, false),
    vs(95, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_upnone_50_false,
    None,
    vs(50, false),
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_up_50_false_none,
    vs(50, false),
    None,
    VolumeAction::Up,
    false
);
verify_volume_case!(
    verif_volume_down_50_false_55_false,
    vs(50, false),
    vs(55, false),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_50_false_45_false,
    vs(50, false),
    vs(45, false),
    VolumeAction::Down,
    true
);
verify_volume_case!(
    verif_volume_down_50_false_50_false,
    vs(50, false),
    vs(50, false),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_50_false_50_true,
    vs(50, false),
    vs(50, true),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_50_true_50_false,
    vs(50, true),
    vs(50, false),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_0_false_0_false,
    vs(0, false),
    vs(0, false),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_150_false_150_false,
    vs(150, false),
    vs(150, false),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_100_false_95_false,
    vs(100, false),
    vs(95, false),
    VolumeAction::Down,
    true
);
verify_volume_case!(
    verif_volume_downnone_50_false,
    None,
    vs(50, false),
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_down_50_false_none,
    vs(50, false),
    None,
    VolumeAction::Down,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_50_false_55_false,
    vs(50, false),
    vs(55, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_50_false_45_false,
    vs(50, false),
    vs(45, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_50_false_50_false,
    vs(50, false),
    vs(50, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_50_false_50_true,
    vs(50, false),
    vs(50, true),
    VolumeAction::MuteToggle,
    true
);
verify_volume_case!(
    verif_volume_mutetoggle_50_true_50_false,
    vs(50, true),
    vs(50, false),
    VolumeAction::MuteToggle,
    true
);
verify_volume_case!(
    verif_volume_mutetoggle_0_false_0_false,
    vs(0, false),
    vs(0, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_150_false_150_false,
    vs(150, false),
    vs(150, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_100_false_95_false,
    vs(100, false),
    vs(95, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetogglenone_50_false,
    None,
    vs(50, false),
    VolumeAction::MuteToggle,
    false
);
verify_volume_case!(
    verif_volume_mutetoggle_50_false_none,
    vs(50, false),
    None,
    VolumeAction::MuteToggle,
    false
);
verify_typed_case!(
    verif_ketik_some_halo_to_string_halo,
    Some("halo".to_string()),
    "halo",
    true
);
verify_typed_case!(
    verif_ketik_some_halo_dunia_to_string_halo,
    Some("halo dunia".to_string()),
    "halo",
    true
);
verify_typed_case!(
    verif_ketik_some_kata_halo_to_string_halo,
    Some("kata halo".to_string()),
    "halo",
    true
);
verify_typed_case!(
    verif_ketik_some_to_string_halo,
    Some("".to_string()),
    "halo",
    false
);
verify_typed_case!(
    verif_ketik_some_lain_to_string_halo,
    Some("lain".to_string()),
    "halo",
    false
);
verify_typed_case!(verif_ketik_nonehalo, None, "halo", false);
verify_typed_case!(
    verif_ketik_some_halo_to_string_halo_2,
    Some("HALO".to_string()),
    "halo",
    false
);
verify_typed_case!(
    verif_ketik_some_halo_to_string_halo_3,
    Some("halo!".to_string()),
    "halo!",
    true
);
verify_typed_case!(
    verif_ketik_some_budi_santoso_to_string_budi_santoso,
    Some("Budi Santoso".to_string()),
    "Budi Santoso",
    true
);
verify_typed_case!(
    verif_ketik_some_budi_to_string_budi_santoso,
    Some("Budi".to_string()),
    "Budi Santoso",
    false
);
freshness_case!(segar_0_0_5000, 0, 0, 5000, true);
freshness_case!(segar_0_4999_5000, 0, 4999, 5000, true);
freshness_case!(segar_0_5000_5000, 0, 5000, 5000, true);
freshness_case!(segar_0_5001_5000, 0, 5001, 5000, false);
freshness_case!(segar_100_50_5000, 100, 50, 5000, false);
freshness_case!(segar_1000_2000_500, 1000, 2000, 500, false);
freshness_case!(segar_0_30000_30000, 0, 30000, 30000, true);
freshness_case!(segar_0_30001_30000, 0, 30001, 30000, false);
normalize_case!(normalisasi_simpan, "Simpan", "simpan");
normalize_case!(normalisasi_simpan_2, "  Simpan  ", "simpan");
normalize_case!(normalisasi_nama_lengkap, "Nama   Lengkap", "nama lengkap");
normalize_case!(normalisasi_nama_lengkap_2, "NAMA LENGKAP", "nama lengkap");
normalize_case!(normalisasi_kasus, "", "");
normalize_case!(normalisasi_kasus_2, "   ", "");
normalize_case!(normalisasi_tab_tbaru, "Tab\tBaru", "tab baru");
role_parse_case!(peran_tombol, "tombol", Some(ElementRole::Button));
role_parse_case!(peran_button, "button", Some(ElementRole::Button));
role_parse_case!(peran_kolom, "kolom", Some(ElementRole::TextField));
role_parse_case!(peran_field, "field", Some(ElementRole::TextField));
role_parse_case!(peran_checkbox, "checkbox", Some(ElementRole::Checkbox));
role_parse_case!(peran_link, "link", Some(ElementRole::Link));
role_parse_case!(peran_tautan, "tautan", Some(ElementRole::Link));
role_parse_case!(peran_menu, "menu", Some(ElementRole::MenuItem));
role_parse_case!(peran_tab, "tab", Some(ElementRole::Tab));
role_parse_case!(peran_window, "window", None);
role_parse_case!(peran_kasus, "", None);
role_parse_case!(peran_slider, "slider", None);
bounds_case!(batas_0_0_100_30, 0, 0, 100, 30, true);
bounds_case!(batas_10_10_1_1, 10, 10, 1, 1, true);
bounds_case!(batas_50_50_200_200, -50, -50, 200, 200, true);
bounds_case!(batas_0_0_0_30, 0, 0, 0, 30, false);
bounds_case!(batas_0_0_100_0, 0, 0, 100, 0, false);
bounds_case!(batas_0_0_16384_10, 0, 0, 16384, 10, true);
bounds_case!(batas_0_0_16385_10, 0, 0, 16385, 10, false);
bounds_case!(batas_100_200_640_480, 100, 200, 640, 480, true);
spoken_case!(
    lisan_daftar_jendela_2_firefox,
    "Daftar jendela (2):\n- [firefox] Judul Rahasia",
    "Rahasia"
);
spoken_case!(
    lisan_jendela_aktif_firefox_judul,
    "Jendela aktif: [firefox] Judul Rahasia",
    "Rahasia"
);
// Rincian daftar elemen dibacakan utuh (perintah Bos).
spoken_case!(
    lisan_daftar_elemen_3_tombol_si,
    "Daftar elemen (3):\n- tombol Simpan",
    "di layar"
);
spoken_case!(
    lisan_selesai_tombol_simpan_diaktif,
    "Selesai: tombol Simpan diaktifkan. Terverifikasi: x",
    "di layar"
);
spoken_case!(
    lisan_selesai_teks_diketik_di_kolom,
    "Selesai: teks diketik di kolom Nama. Terverifikasi: x",
    "di layar"
);
spoken_case!(
    lisan_selesai_tangkapan_layar_tersi,
    "Selesai: tangkapan layar tersimpan di rahasia.png (4x3, 10 byte).",
    "rahasia"
);
spoken_case!(
    lisan_isi_catatan_txt_isi_rahasia,
    "Isi catatan.txt:\nISI RAHASIA",
    "RAHASIA"
);
spoken_case!(
    lisan_notifikasi_teks_perintah_ha,
    "Notifikasi (teks perintah): halo rahasia",
    "rahasia"
);
identity_case!(identitas_app, |e: &mut ElementSnapshot| e.app =
    "gedit".to_string());
identity_case!(identitas_window, |e: &mut ElementSnapshot| e.window_id =
    "101".to_string());
identity_case!(identitas_element_id, |e: &mut ElementSnapshot| e
    .element_id =
    "e9".to_string());
identity_case!(identitas_role, |e: &mut ElementSnapshot| e.role =
    ElementRole::Link);
identity_case!(identitas_name, |e: &mut ElementSnapshot| e.name =
    "Batal".to_string());
identity_case!(identitas_bounds, |e: &mut ElementSnapshot| e.bounds =
    Bounds::new(99, 20, 100, 30));
identity_case!(identitas_bounds_none, |e: &mut ElementSnapshot| e.bounds =
    None);
identity_case!(identitas_bounds_size, |e: &mut ElementSnapshot| e.bounds =
    Bounds::new(10, 20, 101, 30));
classify_case!(
    klasifikasi_action_listwindows,
    Action::ListWindows,
    "SEPELE"
);
classify_case!(
    klasifikasi_action_activewindow,
    Action::ActiveWindow,
    "SEPELE"
);
classify_case!(
    klasifikasi_action_volumestatus,
    Action::VolumeStatus,
    "SEPELE"
);
classify_case!(
    klasifikasi_action_listelements,
    Action::ListElements,
    "SEPELE"
);
classify_case!(
    klasifikasi_action_screenshot_path_layar_png_i,
    Action::Screenshot {
        path: "layar.png".into()
    },
    "BERISIKO"
);
classify_case!(
    klasifikasi_action_activateelement_role_elementr,
    Action::ActivateElement {
        role: ElementRole::Button,
        name: "Simpan".into(),
        identity: None,
        grounding_fingerprint: None
    },
    "BERISIKO"
);
classify_case!(
    klasifikasi_action_activateelement_role_elementr_2,
    Action::ActivateElement {
        role: ElementRole::Button,
        name: "Simpan".into(),
        identity: Some(identity_for("Simpan")),
        grounding_fingerprint: None
    },
    "BERISIKO"
);
classify_case!(
    klasifikasi_action_typeinelement_name_nama_int,
    Action::TypeInElement {
        name: "Nama".into(),
        text: "halo".into(),
        identity: None,
        grounding_fingerprint: None
    },
    "BERISIKO"
);
classify_case!(
    klasifikasi_action_typeinelement_name_nama_int_2,
    Action::TypeInElement {
        name: "Nama".into(),
        text: "halo".into(),
        identity: Some(identity_for("Nama")),
        grounding_fingerprint: None
    },
    "BERISIKO"
);

// Verifikasi aktivasi: bukti kuat (hilang/aktif/keterlihatan/isi)
// terverifikasi; fokus berubah saja bukti lemah dan keadaan sama
// persis tidak terverifikasi.
macro_rules! verify_activate_case {
    ($name:ident, $change:expr, $verified:expr) => {
        #[test]
        fn $name() {
            let before = element(
                0,
                "firefox",
                ElementRole::Button,
                "Simpan",
                true,
                true,
                false,
                "activate",
            );
            let after: Option<Vec<ElementSnapshot>> = $change(&before);
            assert_eq!(
                verify_activate(&before, after.as_deref()).is_verified(),
                $verified
            );
        }
    };
}

verify_activate_case!(
    verif_aktifkan_hilang,
    |_b: &ElementSnapshot| Some(Vec::new()),
    false
);
verify_activate_case!(
    verif_aktifkan_fokus_berubah,
    |b: &ElementSnapshot| {
        let mut e = b.clone();
        e.focused = true;
        Some(vec![e])
    },
    false
);
verify_activate_case!(
    verif_aktifkan_ambigu,
    |b: &ElementSnapshot| {
        let mut e = b.clone();
        e.enabled = false;
        Some(vec![e, b.clone()])
    },
    false
);
verify_activate_case!(
    verif_aktifkan_nonaktif,
    |b: &ElementSnapshot| {
        let mut e = b.clone();
        e.enabled = false;
        Some(vec![e])
    },
    true
);
verify_activate_case!(
    verif_aktifkan_tersembunyi,
    |b: &ElementSnapshot| {
        let mut e = b.clone();
        e.visible = false;
        Some(vec![e])
    },
    true
);
verify_activate_case!(
    verif_aktifkan_isi_berubah,
    |b: &ElementSnapshot| {
        let mut e = b.clone();
        e.value = Some("baru".to_string());
        Some(vec![e])
    },
    true
);
verify_activate_case!(
    verif_aktifkan_sama_persis,
    |b: &ElementSnapshot| Some(vec![b.clone()]),
    false
);
verify_activate_case!(
    verif_aktifkan_tidak_terbaca,
    |_b: &ElementSnapshot| None,
    false
);

#[test]
fn verif_aktifkan_hilang_konsisten_bukan_klaim_pasti() {
    let before = element(
        0,
        "firefox",
        ElementRole::Button,
        "Simpan",
        true,
        true,
        false,
        "activate",
    );
    let verdict = verify_activate(&before, Some(&[]));
    assert!(!verdict.is_verified());
    assert!(
        verdict.describe().contains("kosong"),
        "{}",
        verdict.describe()
    );
}
