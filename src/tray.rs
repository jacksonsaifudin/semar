//! Inti tray SEMAR: keadaan, menu, dan aksi yang sah.
//!
//! Tray adalah wajah SEMAR yang selalu siap: ikon menunjukkan
//! keadaan (diam/mendengar/berhenti) dan menu
//! hanya memuat aksi yang memang ada di SEMAR. Modul ini memegang
//! modelnya secara murni supaya kulit tray apa pun (HUD hari ini,
//! cangkang desktop kelak) menampilkan hal yang sama dan tidak bisa
//! mengarang aksi baru: setiap pilihan menu dipetakan ke perintah
//! atau kendali yang sudah melewati gerbang yang sama.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    Idle,
    Listening,
    Stopped,
}

impl TrayState {
    /// Keadaan dari fakta mesin: berhenti darurat menang atas
    /// segalanya, lalu mendengar. Tidak ada keadaan menunggu izin.
    pub fn derive(stopped: bool, listening: bool) -> Self {
        if stopped {
            TrayState::Stopped
        } else if listening {
            TrayState::Listening
        } else {
            TrayState::Idle
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            TrayState::Idle => "Semar diam, siap dipanggil",
            TrayState::Listening => "Semar mendengar",
            TrayState::Stopped => "Semar berhenti darurat",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            TrayState::Idle => "gunungan",
            TrayState::Listening => "gunungan-nyala",
            TrayState::Stopped => "gunungan-merah",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenHud,
    Talk,
    EmergencyStop,
    Reset,
    Status,
    Quit,
}

impl TrayAction {
    pub fn label(&self) -> &'static str {
        match self {
            TrayAction::OpenHud => "Buka SEMAR",
            TrayAction::Talk => "Bicara ke SEMAR",
            TrayAction::EmergencyStop => "Berhenti darurat",
            TrayAction::Reset => "Reset",
            TrayAction::Status => "Status",
            TrayAction::Quit => "Keluar",
        }
    }

    /// Aksi tray yang diterjemahkan menjadi perintah SEMAR biasa;
    /// sisanya kendali antarmuka (buka HUD/bicara/keluar).
    pub fn command(&self) -> Option<&'static str> {
        match self {
            TrayAction::EmergencyStop => Some("berhenti"),
            TrayAction::Reset => Some("reset"),
            TrayAction::Status => Some("status"),
            _ => None,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "open" => Some(TrayAction::OpenHud),
            "talk" => Some(TrayAction::Talk),
            "stop" => Some(TrayAction::EmergencyStop),
            "reset" => Some(TrayAction::Reset),
            "status" => Some(TrayAction::Status),
            "quit" => Some(TrayAction::Quit),
            _ => None,
        }
    }
}

/// Menu tray sesuai keadaan: Reset hanya saat berhenti, Berhenti
/// hanya saat aktif, Bicara tidak saat berhenti darurat.
pub fn tray_menu(state: TrayState) -> Vec<TrayAction> {
    let mut menu = vec![TrayAction::OpenHud];
    if state != TrayState::Stopped {
        menu.push(TrayAction::Talk);
    }
    menu.push(TrayAction::Status);
    if state == TrayState::Stopped {
        menu.push(TrayAction::Reset);
    } else {
        menu.push(TrayAction::EmergencyStop);
    }
    menu.push(TrayAction::Quit);
    menu
}

/// Ringkasan tray satu baris untuk CLI/log (tanpa data sensitif).
pub fn tray_summary(state: TrayState, voice_profile: bool) -> String {
    format!(
        "{} | tanpa izin | sidik suara: {}",
        state.label(),
        if voice_profile { "terdaftar" } else { "belum" }
    )
}
