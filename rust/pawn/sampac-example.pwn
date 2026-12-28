// Contoh backward-compatible SAMP_AC_v2 sisi server.
// Catatan: anti-cheat client BELUM ada; IsPlayerUsingSampAC
// mengembalikan 0, setter client mengembalikan 0 (tidak terkirim),
// dan forward AC_On* tidak terpicu dari client nyata.
#include <a_samp>
#include <sampac>

public OnPlayerConnect(playerid)
{
	if (IsACPluginLoaded() && IsPlayerUsingSampAC(playerid))
	{
		SetPlayerFPSLimit(playerid, 60);
		TogglePlayerSwitchReload(playerid, false);
	}
	return 1;
}

public AC_OnVerificationFail(playerid)
{
	Kick(playerid);
	return 1;
}

public AC_OnBanStatusRetrieved(playerid, status)
{
	if (status == AC_BANSTATUS_BANNED)
	{
		Kick(playerid);
	}
	return 1;
}
