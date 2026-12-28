# QA Ledger — plugin SAMP_AC_v2 (sisi server)

Clean-room: ditulis dari `pawn/sampac.inc` + README publik
Whitetigerswt/SAMP_AC_v2 (GPL-3.0, repo archived, tidak didukung
lagi, client asli hanya 0.3.7 R1) saja. Source asli tidak dibaca.

Verifikasi: `cargo test -p plugin-sampac --offline` — 5 test
lulus. Belum diuji lewat host/Pawn asli; lapisan gateway tipis di
atas `SampAcStore` yang teruji langsung.

## Native (6 gateway persis .inc, 25 makro fungsi) / forward (10)

| Kelompok | Item | Status |
|---|---|---|
| Gateway | ac_gateway_param0..4, ac_gateway_param3_str | terdaftar persis .inc; fungsi tak dikenal = 0; param4 tidak dipakai makro mana pun di .inc |
| Getter state | CanPlayerEnableAC, GetPlayerFPSLimit, GetPlayerCrouchBug (default 9999), GetPlayerSwitchReload (default aktif), GetPlayerUnlimitedSprint, GetPlayerMacroLimits, GetPlayerSprintLimit, GetPlayerSprintOnAllSurfaces, GetPlayerVehicleBlips | membaca nilai terakhir yang di-set; default selain crouch/switch tidak disebut .inc, dipilih mati/0 |
| Setter client | SetPlayerCanEnableAC, TogglePlayerSwitchReload, SetPlayerFPSLimit, SetPlayerCrouchBug (1..9999 tervalidasi), TogglePlayerUnlimitedSprint, TogglePlayerMacroLimits, SetPlayerSprintLimit, TogglePlayerSprintOnAllSurfaces, TogglePlayerVehicleBlips | state disimpan, **return 0** = tidak terkirim ke client (client BELUM) |
| Client nyata | IsPlayerUsingSampAC, GetPlayerHardwareID, AC_IsPlayerBanned, AC_GetPlayerBanStatus, MD5_Memory | jujur tanpa client: 0 / kosong / 0 / AC_BANSTATUS_UNKNOWN (-1) / permintaan tercatat return 0; terisi hanya lewat injeksi laporan client |
| Server | IsACEnabled, IsACPluginLoaded (makro .inc) | state config `/actoggle` default aktif; makro tetap benar karena IsPlayerUsingSampAC(9999)=0 |
| Forward | AC_OnMD5Calculated, AC_OnFileExecuted, AC_OnPacketTampering, AC_OnImgFileModifed, AC_OnFileCalculated, AC_OnPlayerPause, AC_OnScreenshotTaken, AC_OnHardwareIDCalculated, AC_OnBanStatusRetrieved, AC_OnVerificationFail | diteruskan ke Pawn hanya lewat injeksi `handle_*`; tidak terpicu dari client nyata |

## BELUM / batas client

- **Anti-cheat client BELUM seluruhnya**: verifikasi file
  game/proses/DLL terinjeksi, hook DirectX/network, integritas
  packet, analisis thread, Enigma — semua di client mod, di luar
  server. Tidak ada deteksi cheat, verifikasi authenticity, ban
  database, atau auto-kick `main_ac_checks` nyata.
- Packet custom ke client mod tidak dikirim; setter return 0.
- Uji host/Pawn asli belum.
