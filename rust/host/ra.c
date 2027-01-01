// RetroAchievements for the Rust app "retro": the firmware's own login, sync, fingerprints and downloads, without
// their screens. ratools_prefetch.c is taken as it is; what it draws is told to the app (ra_progress), and the
// app says when to stop (ra_stopped). Everything but ra_start and the settings blocks: call it from a thread.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <rcheevos/rc_api_runtime.h>
#include <rcheevos/rc_api_user.h>
#include <rcheevos/rc_consoles.h>
#include <rcheevos/rc_hash.h>
#include "api.h"
#include "config.h"
#include "ra_auth.h"
#include "ra_offline.h"
#include "ra_offline_net.h"
#include "ratools_prefetch.h"
#include "ratools_reset.h"
#include "ui_buttonhintbar.h"
#include "ui_downloadprogress.h"
#include "ui_listview.h"
#include "ui_loadingoverlay.h"
#include "ui_menubar.h"
#include "wifi.h"

void ra_progress(const char* what, const char* detail, int done, int total);
int ra_stopped(void);
void ra_console(const char* folder, const char* name, int done, int total);

static char last[2][256]; // the message a run ended with
static SDL_Surface* note_text(const char* s, int second) {
	snprintf(last[second], sizeof(last[0]), "%s", s ? s : "");
	return NULL;
}
static void note_progress(const UIDownloadProgress* i) {
	ra_progress(i->status ? i->status : "", i->detail ? i->detail : "", i->progress, 100);
}

#undef GFX_startFrame
#define GFX_startFrame() ((void)0)
#undef GFX_clear
#define GFX_clear(s) ((void)(s))
#undef GFX_flip
#define GFX_flip(s) ((void)(s))
#undef GFX_sync
#define GFX_sync() ((void)0)
#undef PAD_poll
#define PAD_poll() ((void)0)
#define PAD_justPressed(b) ((b) == BTN_A || ra_stopped())
#undef GFX_renderText
#define GFX_renderText(f, s, ...) note_text(s, &(f) == &font.small)
#define UI_renderMenuBar(s, t) ((void)(s))
#define UI_renderButtonHintBar(s, ...) ((void)(s))
#define UI_renderDownloadProgress(s, i) note_progress(i)
#include "ratools_prefetch.c"
#undef PAD_justPressed

void ra_start(void) {
	RA_Offline_init(RA_USER_DIR, SDCARD_PATH);
	RA_HashCache_init(ROMS_PATH);
}
// 1: logged in
int ra_user(char* name, int size) {
	snprintf(name, size, "%s", CFG_getRAUsername());
	return CFG_getRAAuthenticated() && *CFG_getRAToken();
}
// 0 done, 1 wrong name or password, 2 no answer
int ra_login(const char* user, const char* password) {
	RA_AuthResponse r;
	RA_AuthResult e = RA_authenticateSync(user, password, &r);
	if (e != RA_AUTH_SUCCESS)
		return e == RA_AUTH_ERROR_INVALID ? 1 : 2;
	CFG_setRAUsername(user);
	CFG_setRAPassword(""); // the token is enough from here on
	CFG_setRAToken(r.token);
	CFG_setRAAuthenticated(true);
	CFG_setRAEnable(true);
	RA_OfflineNet_cacheLogin(user, r.token); // so that a game without the network starts its session too
	return 0;
}
void ra_logout(void) {
	CFG_setRAToken("");
	CFG_setRAPassword("");
	CFG_setRAAuthenticated(false);
	RATReset_clearAccountData();
	ra_start();
}

void ra_erase(void) {
	RATReset_clearAll();
	ra_start();
}

static void on_send(int done, int total, void* u) {
	(void)u;
	ra_progress("send", "", done, total);
}
static void on_check(int done, int total, const char* label, void* u) {
	(void)u;
	ra_progress("check", label ? label : "", done, total);
}
static int on_cancel(void* u) {
	(void)u;
	return ra_stopped();
}
// out: sent, still waiting, games with news. 0 done, 1 no network, 2 the server did not take it
int ra_sync(int out[3]) {
	const char *user = CFG_getRAUsername(), *token = CFG_getRAToken();
	out[0] = out[1] = out[2] = 0;
	if (!Wifi_isConnected())
		return 1;
	if (RA_Offline_pendingCount() > 0) {
		int n = RA_OfflineNet_syncAllEx(user, token, on_send, on_cancel, NULL);
		out[1] = RA_Offline_pendingCount();
		if (n < 0)
			return 2;
		out[0] = n;
	}
	if (ra_stopped())
		return 0;
	RA_RefreshStats st = {0};
	int r = RA_OfflineNet_refreshCloud(user, token, on_check, on_cancel, NULL, &st);
	out[2] = st.games_updated;
	return r == 0 ? 0 : 2;
}
// folder NULL: all. text: the first line and the second one of the message it ended with
void ra_download(const char* folder, char* text, int size) {
	last[0][0] = last[1][0] = 0;
	rat_prefetch(NULL, folder);
	snprintf(text, size, "%s\n%s", last[0], last[1]);
}
void ra_consoles(void) {
	RAT_Console* c = NULL;
	int n = rat_collect_consoles(&c);
	for (int i = 0; i < n; i++)
		ra_console(c[i].folder, c[i].label, c[i].done, c[i].total);
	free(c);
}
// 0 on, 1 messages in a game, 2 how long, 3 how long the progress is shown, 4 the order in a game's menu
int ra_get(int what) {
	switch (what) {
	case 0: return CFG_getRAEnable();
	case 1: return CFG_getRAShowNotifications();
	case 2: return CFG_getRANotificationDuration();
	case 3: return CFG_getRAProgressNotificationDuration();
	default: return CFG_getRAAchievementSortOrder();
	}
}
void ra_set(int what, int v) {
	switch (what) {
	case 0: CFG_setRAEnable(v); break;
	case 1: CFG_setRAShowNotifications(v); break;
	case 2: CFG_setRANotificationDuration(v); break;
	case 3: CFG_setRAProgressNotificationDuration(v); break;
	default: CFG_setRAAchievementSortOrder(v);
	}
}
