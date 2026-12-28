//! Plugin SAMP_AC_v2 Rust Fase 8 — sisi server saja.
//!
//! Clean-room: ditulis dari `pawn/sampac.inc` + README publik
//! Whitetigerswt/SAMP_AC_v2 saja. Source asli tidak dibaca. Repo
//! asli archived, tidak didukung lagi, dan hanya jalan di client
//! 0.3.7 R1 (README asli) — komponen anti-cheat client (verifikasi
//! file/proses/DLL, hook DirectX/network, Enigma) di luar server
//! dan **BELUM** ada di port ini. Tidak ada deteksi cheat nyata,
//! tidak ada pemain yang benar-benar terverifikasi AC.
//!
//! `.inc` asli mengekspos 6 native gateway (`ac_gateway_param*`,
//! dialiaskan ke `GetGravity`) yang dipanggil lewat 25 makro fungsi
//! `AC_*`/`IsPlayerUsingSampAC`/dst, plus 10 forward `AC_On*`.
//! Port ini mendaftarkan 6 gateway yang sama persis (backward
//! compatible: `.pwn` lama tanpa ubah) dan menyimpan state server
//! per pemain. Semantik jujur tanpa client:
//!
//! * Setter yang menurut `.inc` "mengirim aksi ke client"
//!   mengembalikan **0** (tidak terkirim) tapi nilai tetap disimpan
//!   sehingga getter membacanya balik persis seperti `.inc`
//!   menjanjikan untuk getter "value last set".
//! * `IsPlayerUsingSampAC` = 0, `AC_GetPlayerBanStatus` =
//!   `AC_BANSTATUS_UNKNOWN` (-1), `GetPlayerHardwareID` kosong —
//!   sampai laporan client diinjeksikan lewat titik injeksi
//!   [`SampAcPlugin::handle_*`] (transport packet BELUM), yang juga
//!   meneruskan 10 forward `AC_On*` ke Pawn.
//! * Default dari komentar `.inc`: crouch bug 9999, switch reload
//!   aktif. Default lain tidak disebut `.inc` (dipilih mati/0,
//!   tercatat di QA-LEDGER).
//! * `IsACPluginLoaded()` makro `.inc` membandingkan
//!   `GetGravity()` dengan `IsPlayerUsingSampAC(9999)`; pemain 9999
//!   invalid di sini mengembalikan 0, jadi makro tetap benar.

use samp_plugin_sdk::{export_plugin, ForwardTarget, Host, NativeCall, Plugin, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const AC_BANSTATUS_UNKNOWN: i32 = -1;
pub const AC_BANSTATUS_NOTBANNED: i32 = 0;
pub const AC_BANSTATUS_BANNED: i32 = 1;
pub const HARDWAREID_LEN: usize = 32;

fn valid_player(playerid: i32) -> bool {
    (0..1000).contains(&playerid)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AcPlayer {
    /// Hanya `true` sesudah injeksi laporan client.
    pub using_ac: bool,
    pub can_enable_ac: bool,
    pub hardware_id: String,
    pub switch_reload: bool,
    pub fps_limit: i32,
    pub crouch_bug: i32,
    pub unlimited_sprint: bool,
    pub macro_limits: bool,
    pub sprint_limit: i32,
    pub sprint_on_all_surfaces: bool,
    pub vehicle_blips: bool,
    pub ban_status: i32,
    /// Permintaan MD5_Memory tercatat: (address, size).
    pub md5_requests: Vec<(i32, i32)>,
}

impl Default for AcPlayer {
    fn default() -> Self {
        AcPlayer {
            using_ac: false,
            can_enable_ac: false,
            hardware_id: String::new(),
            // Komentar .inc: switch reload default aktif,
            // crouch bug default 9999.
            switch_reload: true,
            fps_limit: 0,
            crouch_bug: 9999,
            unlimited_sprint: false,
            macro_limits: false,
            sprint_limit: 0,
            sprint_on_all_surfaces: false,
            vehicle_blips: false,
            ban_status: AC_BANSTATUS_UNKNOWN,
            md5_requests: Vec::new(),
        }
    }
}

#[derive(Default)]
pub struct SampAcStore {
    /// State config `/actoggle` server (`IsACEnabled`); default
    /// aktif. Ini state konfigurasi, bukan bukti client terproteksi.
    pub ac_enabled: bool,
    pub players: HashMap<i32, AcPlayer>,
}

impl SampAcStore {
    pub fn new() -> Self {
        SampAcStore {
            ac_enabled: true,
            players: HashMap::new(),
        }
    }

    fn player_mut(&mut self, playerid: i32) -> Option<&mut AcPlayer> {
        if valid_player(playerid) {
            Some(self.players.entry(playerid).or_default())
        } else {
            None
        }
    }

    fn player(&self, playerid: i32) -> Option<&AcPlayer> {
        if valid_player(playerid) {
            self.players.get(&playerid)
        } else {
            None
        }
    }

    /// Gateway `ac_gateway_param0`: fungsi tanpa argumen.
    pub fn gateway0(&mut self, func: &str) -> i32 {
        match func {
            "IsACEnabled" => i32::from(self.ac_enabled),
            _ => 0,
        }
    }

    /// Gateway `ac_gateway_param1`: satu argumen cell (playerid).
    pub fn gateway1(&mut self, func: &str, playerid: i32) -> i32 {
        match func {
            "IsPlayerUsingSampAC" => {
                i32::from(self.player(playerid).is_some_and(|p| p.using_ac))
            }
            "CanPlayerEnableAC" => {
                i32::from(self.player(playerid).is_some_and(|p| p.can_enable_ac))
            }
            "GetPlayerFPSLimit" => self.player(playerid).map_or(0, |p| p.fps_limit),
            "GetPlayerCrouchBug" => self
                .player(playerid)
                .map_or(9999, |p| p.crouch_bug),
            "GetPlayerSwitchReload" => {
                // Default .inc aktif bahkan sebelum setter dipanggil.
                i32::from(self.player(playerid).is_none_or(|p| p.switch_reload))
            }
            "GetPlayerUnlimitedSprint" => {
                i32::from(self.player(playerid).is_some_and(|p| p.unlimited_sprint))
            }
            "GetPlayerMacroLimits" => {
                i32::from(self.player(playerid).is_some_and(|p| p.macro_limits))
            }
            "GetPlayerSprintLimit" => self.player(playerid).map_or(0, |p| p.sprint_limit),
            "GetPlayerSprintOnAllSurfaces" => i32::from(
                self.player(playerid)
                    .is_some_and(|p| p.sprint_on_all_surfaces),
            ),
            "GetPlayerVehicleBlips" => {
                i32::from(self.player(playerid).is_some_and(|p| p.vehicle_blips))
            }
            "AC_IsPlayerBanned" => i32::from(
                self.player(playerid)
                    .is_some_and(|p| p.ban_status == AC_BANSTATUS_BANNED),
            ),
            "AC_GetPlayerBanStatus" => self
                .player(playerid)
                .map_or(AC_BANSTATUS_UNKNOWN, |p| p.ban_status),
            _ => 0,
        }
    }

    /// Gateway `ac_gateway_param2`: (playerid, nilai). Setter
    /// menyimpan state tapi mengembalikan 0 — aksi tidak terkirim
    /// ke client mana pun (client BELUM). Nilai invalid juga 0 dan
    /// tidak disimpan.
    pub fn gateway2(&mut self, func: &str, playerid: i32, value: i32) -> i32 {
        let Some(p) = self.player_mut(playerid) else {
            return 0;
        };
        match func {
            "SetPlayerCanEnableAC" => p.can_enable_ac = value != 0,
            "TogglePlayerSwitchReload" => p.switch_reload = value != 0,
            "SetPlayerFPSLimit" => {
                if value < 0 {
                    return 0;
                }
                p.fps_limit = value;
            }
            "SetPlayerCrouchBug" => {
                // .inc: integer 1-9999.
                if !(1..=9999).contains(&value) {
                    return 0;
                }
                p.crouch_bug = value;
            }
            "TogglePlayerUnlimitedSprint" => p.unlimited_sprint = value != 0,
            "TogglePlayerMacroLimits" => p.macro_limits = value != 0,
            "SetPlayerSprintLimit" => {
                if value < 0 {
                    return 0;
                }
                p.sprint_limit = value;
            }
            "TogglePlayerSprintOnAllSurfaces" => p.sprint_on_all_surfaces = value != 0,
            "TogglePlayerVehicleBlips" => p.vehicle_blips = value != 0,
            _ => return 0,
        }
        0
    }

    /// Gateway `ac_gateway_param3`: hanya `MD5_Memory(playerid,
    /// address, size)` di .inc. Permintaan dicatat, return 0
    /// (tidak terkirim ke client; `AC_OnMD5Calculated` hanya lewat
    /// injeksi).
    pub fn gateway3(&mut self, func: &str, playerid: i32, address: i32, size: i32) -> i32 {
        if func != "MD5_Memory" || size <= 0 {
            return 0;
        }
        if let Some(p) = self.player_mut(playerid) {
            p.md5_requests.push((address, size));
        }
        0
    }

    /// Hardware ID tersimpan (kosong sampai injeksi client).
    pub fn hardware_id(&self, playerid: i32) -> String {
        self.player(playerid)
            .map(|p| p.hardware_id.clone())
            .unwrap_or_default()
    }

    // --- Titik injeksi laporan client (transport BELUM) ---

    pub fn handle_using_ac(&mut self, playerid: i32, using: bool) -> bool {
        match self.player_mut(playerid) {
            Some(p) => {
                p.using_ac = using;
                true
            }
            None => false,
        }
    }

    pub fn handle_hardware_id(&mut self, playerid: i32, hwid: &str) -> bool {
        if hwid.is_empty() || hwid.len() > HARDWAREID_LEN {
            return false;
        }
        match self.player_mut(playerid) {
            Some(p) => {
                p.hardware_id = hwid.to_owned();
                p.using_ac = true;
                true
            }
            None => false,
        }
    }

    pub fn handle_ban_status(&mut self, playerid: i32, status: i32) -> bool {
        if !matches!(
            status,
            AC_BANSTATUS_UNKNOWN | AC_BANSTATUS_NOTBANNED | AC_BANSTATUS_BANNED
        ) {
            return false;
        }
        match self.player_mut(playerid) {
            Some(p) => {
                p.ban_status = status;
                true
            }
            None => false,
        }
    }

    pub fn on_disconnect(&mut self, playerid: i32) {
        self.players.remove(&playerid);
    }
}

#[derive(Default)]
pub struct SampAcPlugin {
    store: Arc<Mutex<SampAcStore>>,
}

impl SampAcPlugin {
    fn forward(&self, host: &Host, name: &str, sig: &str, args: &[Value]) {
        let _ = host.call_forward(ForwardTarget::All, name, sig, args);
    }

    /// Injeksi `AC_OnHardwareIDCalculated(playerid, hwid[], len)`.
    pub fn handle_hardware_id(&self, host: &Host, playerid: i32, hwid: &str) -> bool {
        if !self.store.lock().unwrap().handle_hardware_id(playerid, hwid) {
            return false;
        }
        self.forward(
            host,
            "AC_OnHardwareIDCalculated",
            "isi",
            &[
                Value::Cell(playerid),
                Value::Str(hwid.to_owned()),
                Value::Cell(hwid.len() as i32),
            ],
        );
        true
    }

    /// Injeksi `AC_OnBanStatusRetrieved(playerid, status)`.
    pub fn handle_ban_status(&self, host: &Host, playerid: i32, status: i32) -> bool {
        if !self.store.lock().unwrap().handle_ban_status(playerid, status) {
            return false;
        }
        self.forward(
            host,
            "AC_OnBanStatusRetrieved",
            "ii",
            &[Value::Cell(playerid), Value::Cell(status)],
        );
        true
    }

    /// Injeksi `AC_OnMD5Calculated(playerid, address, size, md5[])`.
    pub fn handle_md5_calculated(
        &self,
        host: &Host,
        playerid: i32,
        address: i32,
        size: i32,
        md5: &str,
    ) -> bool {
        if !valid_player(playerid) || size <= 0 || md5.is_empty() {
            return false;
        }
        self.forward(
            host,
            "AC_OnMD5Calculated",
            "iiis",
            &[
                Value::Cell(playerid),
                Value::Cell(address),
                Value::Cell(size),
                Value::Str(md5.to_owned()),
            ],
        );
        true
    }

    /// Injeksi forward deteksi client lain persis `.inc`:
    /// `AC_OnFileExecuted(playerid, module[], md5[])`,
    /// `AC_OnPacketTampering(playerid)`,
    /// `AC_OnImgFileModifed(playerid, filename[], md5[])` (ejaan
    /// asli), `AC_OnFileCalculated(playerid, filename[], md5[],
    /// bool:isModified)`, `AC_OnPlayerPause(playerid, type,
    /// bool:pause)`, `AC_OnScreenshotTaken(playerid)`,
    /// `AC_OnVerificationFail(playerid)`. Nama di luar daftar
    /// ditolak. Semua hanya terpicu dari injeksi ini — deteksi
    /// client nyata BELUM.
    pub fn handle_detection(&self, host: &Host, name: &str, args: &[Value]) -> bool {
        let sig = match name {
            "AC_OnFileExecuted" | "AC_OnImgFileModifed" => "iss",
            "AC_OnFileCalculated" => "issi",
            "AC_OnPlayerPause" => "iii",
            "AC_OnPacketTampering" | "AC_OnScreenshotTaken" | "AC_OnVerificationFail" => "i",
            _ => return false,
        };
        if args.len() != sig.len() {
            return false;
        }
        self.forward(host, name, sig, args);
        true
    }
}

impl Plugin for SampAcPlugin {
    fn name(&self) -> &'static str {
        "sampac"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn on_load(&mut self, host: &Host) -> Result<(), String> {
        host.log_warn(
            "plugin-sampac: sisi server saja; anti-cheat client BELUM, \
             tidak ada deteksi/verifikasi client nyata",
        );
        let st = &self.store;
        macro_rules! reg {
            ($name:literal, $sig:literal, $body:expr) => {{
                let state = st.clone();
                host.register_native($name, $sig, move |call| {
                    let state = &state;
                    $body(call, state)
                })
                .map_err(|e| format!("{} gagal daftar: {e}", $name))?;
            }};
        }
        reg!("ac_gateway_param0", "s", |call: &mut NativeCall,
                                        state: &Arc<Mutex<SampAcStore>>| {
            state.lock().unwrap().gateway0(&call.string(0))
        });
        reg!("ac_gateway_param1", "si", |call: &mut NativeCall,
                                         state: &Arc<Mutex<SampAcStore>>| {
            state
                .lock()
                .unwrap()
                .gateway1(&call.string(0), call.cell(1))
        });
        reg!("ac_gateway_param2", "sii", |call: &mut NativeCall,
                                          state: &Arc<Mutex<SampAcStore>>| {
            state.lock().unwrap().gateway2(
                &call.string(0),
                call.cell(1),
                call.cell(2),
            )
        });
        reg!("ac_gateway_param3", "siii", |call: &mut NativeCall,
                                           state: &Arc<Mutex<SampAcStore>>| {
            state.lock().unwrap().gateway3(
                &call.string(0),
                call.cell(1),
                call.cell(2),
                call.cell(3),
            )
        });
        // .inc mendeklarasikan param4 tapi tidak ada makro yang
        // memakainya; fungsi apa pun tidak dikenal = 0.
        reg!("ac_gateway_param4", "siiii", |_call: &mut NativeCall,
                                            _state: &Arc<Mutex<SampAcStore>>| { 0 });
        reg!(
            "ac_gateway_param3_str",
            "siSi",
            |call: &mut NativeCall, state: &Arc<Mutex<SampAcStore>>| {
                if call.string(0) != "GetPlayerHardwareID" {
                    return 0;
                }
                let hwid = state.lock().unwrap().hardware_id(call.cell(1));
                let known = !hwid.is_empty();
                call.write_string(2, &hwid);
                i32::from(known)
            }
        );
        Ok(())
    }
}

export_plugin!(SampAcPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_persis_komentar_inc() {
        let mut s = SampAcStore::new();
        assert_eq!(s.gateway0("IsACEnabled"), 1);
        assert_eq!(s.gateway1("GetPlayerCrouchBug", 3), 9999);
        assert_eq!(s.gateway1("GetPlayerSwitchReload", 3), 1);
        assert_eq!(s.gateway1("IsPlayerUsingSampAC", 3), 0, "tanpa client");
        assert_eq!(s.gateway1("IsPlayerUsingSampAC", 9999), 0, "makro IsACPluginLoaded");
        assert_eq!(s.gateway1("AC_GetPlayerBanStatus", 3), AC_BANSTATUS_UNKNOWN);
        assert_eq!(s.gateway1("AC_IsPlayerBanned", 3), 0);
        assert_eq!(s.hardware_id(3), "");
    }

    #[test]
    fn setter_simpan_state_return_nol() {
        let mut s = SampAcStore::new();
        // Return 0 = tidak terkirim ke client; getter membaca balik.
        assert_eq!(s.gateway2("TogglePlayerSwitchReload", 3, 0), 0);
        assert_eq!(s.gateway1("GetPlayerSwitchReload", 3), 0);
        assert_eq!(s.gateway2("SetPlayerFPSLimit", 3, 60), 0);
        assert_eq!(s.gateway1("GetPlayerFPSLimit", 3), 60);
        assert_eq!(s.gateway2("SetPlayerCrouchBug", 3, 100), 0);
        assert_eq!(s.gateway1("GetPlayerCrouchBug", 3), 100);
        assert_eq!(s.gateway2("TogglePlayerUnlimitedSprint", 3, 1), 0);
        assert_eq!(s.gateway1("GetPlayerUnlimitedSprint", 3), 1);
        assert_eq!(s.gateway2("TogglePlayerMacroLimits", 3, 1), 0);
        assert_eq!(s.gateway1("GetPlayerMacroLimits", 3), 1);
        assert_eq!(s.gateway2("SetPlayerSprintLimit", 3, 85), 0);
        assert_eq!(s.gateway1("GetPlayerSprintLimit", 3), 85);
        assert_eq!(s.gateway2("TogglePlayerSprintOnAllSurfaces", 3, 1), 0);
        assert_eq!(s.gateway1("GetPlayerSprintOnAllSurfaces", 3), 1);
        assert_eq!(s.gateway2("TogglePlayerVehicleBlips", 3, 1), 0);
        assert_eq!(s.gateway1("GetPlayerVehicleBlips", 3), 1);
        assert_eq!(s.gateway2("SetPlayerCanEnableAC", 3, 1), 0);
        assert_eq!(s.gateway1("CanPlayerEnableAC", 3), 1);
    }

    #[test]
    fn validasi_nilai_dan_fungsi_tak_dikenal() {
        let mut s = SampAcStore::new();
        s.gateway2("SetPlayerCrouchBug", 3, 0);
        assert_eq!(s.gateway1("GetPlayerCrouchBug", 3), 9999, "0 di luar 1-9999");
        s.gateway2("SetPlayerCrouchBug", 3, 10000);
        assert_eq!(s.gateway1("GetPlayerCrouchBug", 3), 9999);
        s.gateway2("SetPlayerFPSLimit", 3, -5);
        assert_eq!(s.gateway1("GetPlayerFPSLimit", 3), 0);
        s.gateway2("SetPlayerSprintLimit", 3, -1);
        assert_eq!(s.gateway1("GetPlayerSprintLimit", 3), 0);
        assert_eq!(s.gateway0("FungsiNgawur"), 0);
        assert_eq!(s.gateway1("FungsiNgawur", 3), 0);
        assert_eq!(s.gateway2("FungsiNgawur", 3, 1), 0);
        assert_eq!(s.gateway2("SetPlayerFPSLimit", 1000, 60), 0);
        assert_eq!(s.gateway1("GetPlayerFPSLimit", 1000), 0);
    }

    #[test]
    fn md5_memory_tercatat_tidak_terkirim() {
        let mut s = SampAcStore::new();
        assert_eq!(s.gateway3("MD5_Memory", 3, 0x400000, 256), 0);
        assert_eq!(s.players[&3].md5_requests, vec![(0x400000, 256)]);
        assert_eq!(s.gateway3("MD5_Memory", 3, 0x400000, 0), 0);
        assert_eq!(s.players[&3].md5_requests.len(), 1, "size invalid tidak dicatat");
        assert_eq!(s.gateway3("Lainnya", 3, 1, 1), 0);
    }

    #[test]
    fn injeksi_client_hwid_dan_ban() {
        let mut s = SampAcStore::new();
        assert!(!s.handle_hardware_id(3, ""));
        assert!(!s.handle_hardware_id(3, &"x".repeat(HARDWAREID_LEN + 1)));
        assert!(s.handle_hardware_id(3, "abc123"));
        assert_eq!(s.hardware_id(3), "abc123");
        assert_eq!(s.gateway1("IsPlayerUsingSampAC", 3), 1);
        assert!(!s.handle_ban_status(3, 7));
        assert!(s.handle_ban_status(3, AC_BANSTATUS_BANNED));
        assert_eq!(s.gateway1("AC_IsPlayerBanned", 3), 1);
        assert_eq!(s.gateway1("AC_GetPlayerBanStatus", 3), AC_BANSTATUS_BANNED);
        s.on_disconnect(3);
        assert_eq!(s.gateway1("IsPlayerUsingSampAC", 3), 0);
        assert_eq!(s.hardware_id(3), "");
    }
}
