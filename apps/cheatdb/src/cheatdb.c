#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/statvfs.h>
#include <unistd.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "i18n.h"
#include "caps/caps.h"
#include "ui/bento.h"
#include "cheatdb_data.h"
#include "cheatdb_mine.h"
#include "ui_buttonhintbar.h"
#include "ui_confirmdialog.h"
#include "ui_downloadprogress.h"
#include "ui_emptystate.h"
#include "ui_list.h"
#include "ui_menubar.h"
#include "ui_message.h"
#include "wget_fetch.h"
#include "ca_bundle.h"

#define TITLE "Cheat Database"
// Truncation buffer for a rendered row's text. Matches options.c's row buffer.
#define ROW_TEXT_MAX 256

static SDL_Surface* screen = NULL;
static CheatdbPaths P;

// ---- download-with-progress ----------------------------------------------
static WgetDownloadJob dl;
static void render_progress(const char* status, int pct, const char* detail, int cancelable) {
	GFX_clear(screen);
	UI_renderMenuBar(screen, TITLE);
	UI_renderDownloadProgress(screen, &(UIDownloadProgress){
										  .status = status, .detail = detail, .progress = pct, .show_bar = (pct >= 0)});
	if (cancelable)
		UI_renderButtonHintBar(screen, (char*[]){"B", "CANCEL", NULL});
	GFX_flip(screen);
}
static bool enough_space(void) {
	struct statvfs v;
	if (statvfs(getenv("SDCARD_PATH") ? getenv("SDCARD_PATH") : "/mnt/SDCARD", &v) != 0)
		return true;
	long free_kb = (long)((unsigned long long)v.f_bavail * v.f_frsize / 1024);
	return free_kb >= CHEATDB_NEED_KB;
}

// The download's scratch folder (the zip and its extraction) goes once the install ends, however it ends.
static void remove_tmpdir(void) {
	char rm[600];
	snprintf(rm, sizeof(rm), "rm -rf '%s'", P.tmpdir);
	system(rm);
}

// Returns true on a completed install, false on cancel/failure (message shown).
static bool do_download(void) {
	if (!enough_space()) {
		UI_showMessage(screen, "Not enough space (need ~256 MB free)", 3000);
		return false;
	}
	char tmpcmd[600];
	snprintf(tmpcmd, sizeof(tmpcmd), "rm -rf '%s'; mkdir -p '%s'", P.tmpdir, P.tmpdir);
	system(tmpcmd);

	if (!wget_job_start(&dl, CHEATDB_URL, P.zip, -1)) {
		UI_showMessage(screen, "Download failed to start", 3000);
		return false;
	}

	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	while (!dl.done) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_B))
			dl.cancel = true;
		char sp[32];
		wget_format_speed(dl.speed, sp, sizeof(sp));
		render_progress("Downloading cheat database...", dl.progress, sp, 1);
	}
	wget_job_join(&dl);
	if (dl.cancel || dl.result < 0) {
		remove_tmpdir();
		if (!dl.cancel)
			UI_showMessage(screen, "Download failed (check WiFi)", 3000);
		return false;
	}

	// verify archive
	char vcmd[700];
	if (strstr(P.unzip, "7zzs"))
		snprintf(vcmd, sizeof(vcmd), "'%s' t '%s' >/dev/null 2>&1", P.unzip, P.zip);
	else
		snprintf(vcmd, sizeof(vcmd), "'%s' -tq '%s' >/dev/null 2>&1", P.unzip, P.zip);
	if (system(vcmd) != 0) {
		remove_tmpdir();
		UI_showMessage(screen, "Downloaded archive is corrupt", 3000);
		return false;
	}

	// extract each mapped system, per-system progress
	Cheatdb_truncateManifest(&P);
	for (int i = 0; i < CHEATDB_MAP_COUNT; i++) {
		char dest[700];
		snprintf(dest, sizeof(dest), "%s/%s", P.cheats_dir, CHEATDB_MAP[i].tag);
		char status[128];
		snprintf(status, sizeof(status), "Installing %s (%d/%d)", CHEATDB_MAP[i].tag, i + 1, CHEATDB_MAP_COUNT);
		render_progress(status, (i + 1) * 100 / CHEATDB_MAP_COUNT, "", 0);
		Cheatdb_extractFolder(&P, CHEATDB_MAP[i].folder, dest);
		Cheatdb_appendManifest(&P, CHEATDB_MAP[i].folder, dest);
	}

	char lm[128];
	if (Cheatdb_remoteLastModified(nx_ca_bundle_path(), lm, sizeof(lm)) <= 0)
		snprintf(lm, sizeof(lm), "installed");
	Cheatdb_writeDbVersion(&P, lm);
	remove_tmpdir();
	UI_showMessage(screen, "Done. Open a game and see Options > Cheats.", 2500);
	return true;
}

static void do_update(void) {
	render_progress("Checking for updates...", -1, "", 0);
	char remote[128];
	int n = Cheatdb_remoteLastModified(nx_ca_bundle_path(), remote, sizeof(remote));
	if (n <= 0) {
		UI_showMessage(screen, "Could not check (WiFi?)", 3000);
		return;
	}
	char cur[128] = {0};
	Cheatdb_readDbVersion(&P, cur, sizeof(cur));
	if (strcmp(remote, cur) == 0)
		UI_showMessage(screen, "Cheat database is up to date", 2500);
	else
		do_download();
}

static void do_remove(void) {
	if (!UI_confirmModal(screen, "Remove cheat database?", "Hand-made cheats are kept.", NULL, true, true))
		return;
	Cheatdb_removeAll(&P);
	UI_showMessage(screen, "Cheat database removed", 2000);
}


// ---- cheats for my games (NX Redux RU) -----------------------------------------
static void mine_progress(const char* status, int pct, void* ud) {
	(void)ud;
	PAD_poll();
	render_progress("Finding cheats for your games...", pct, status, 0);
}
static void result_card(TTF_Font* big, TTF_Font* small, int x, int y, int w, int h, int num, const char* label, SDL_Color c) {
	SDL_FillRect(screen, &(SDL_Rect){x, y, w, h}, SDL_MapRGB(screen->format, 0x1C, 0x1C, 0x21));
	char t[16];
	snprintf(t, sizeof(t), "%d", num);
	SDL_Surface* s = TTF_RenderUTF8_Blended(big, t, c);
	if (s) {
		SDL_BlitSurface(s, NULL, screen, &(SDL_Rect){x + (w - s->w) / 2, y + h / 2 - s->h + h / 10, 0, 0});
		SDL_FreeSurface(s);
	}
	s = GFX_renderText(small, label, (SDL_Color){0x9A, 0x9A, 0xA4, 255});
	if (s) {
		SDL_BlitSurface(s, NULL, screen, &(SDL_Rect){x + (w - s->w) / 2, y + h / 2 + h / 10, 0, 0});
		SDL_FreeSurface(s);
	}
}
static void do_mine(void) {
	CheatdbMineResult r;
	const char* sd = getenv("SDCARD_PATH") ? getenv("SDCARD_PATH") : "/mnt/SDCARD";
	char roms[600];
	snprintf(roms, sizeof(roms), "%s/Roms", sd);
	if (CheatdbMine_run(&P, roms, mine_progress, NULL, &r) != 0 || (r.games == 0 && r.failed_consoles > 0)) {
		UI_showMessage(screen, "GitHub did not answer. Check Wi-Fi or try again in an hour: GitHub allows only 60 requests an hour.", 4500);
		return;
	}
	int W = screen->w;
	bool dirty = true, again = false;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_B))
			break;
		if (PAD_justPressed(BTN_A)) {
			again = true;
			break;
		}
		if (dirty) {
			// NX Redux RU: Graphite bento
			Bento_init(screen);
			Bento_header(screen, TITLE, "Cheats only for the games on your card");
			int pad = BENTO_S(24), g = BENTO_S(16), top = Bento_top();
			int colw = (W - pad * 2 - g) / 2, rx = pad + colw + g, rw = W - pad - rx;
			char n1[16], n2[16], n3[16], n4[16];
			snprintf(n1, sizeof(n1), "%d", r.added);
			snprintf(n2, sizeof(n2), "%d", r.games);
			snprintf(n3, sizeof(n3), "%d", r.added + r.already);
			snprintf(n4, sizeof(n4), "%d", r.missing);
			Bento_stat(screen, pad, top, colw, BENTO_S(280), "cheats added now", n1, BENTO_ACCENT, 150);
			Bento_stat(screen, rx, top, rw, BENTO_S(136), "games checked", n2, BENTO_TEXT, 64);
			int hw = (rw - g) / 2;
			Bento_stat(screen, rx, top + BENTO_S(144), hw, BENTO_S(136), "games with cheats", n3, BENTO_GREEN, 56);
			Bento_stat(screen, rx + hw + g, top + BENTO_S(144), rw - hw - g, BENTO_S(136), "no cheats in the database", n4,
					   r.missing ? BENTO_AMBER : BENTO_TEXT, 56);
			Bento_progress(screen, pad, top + BENTO_S(296), W - pad * 2, BENTO_S(100), "Covered by cheats",
						   r.games ? (float)(r.added + r.already) / (float)r.games : 1.0f, BENTO_GREEN);
			int by = top + BENTO_S(412), bh = Bento_bottom(screen) - by - BENTO_S(16);
			int nw = (W - pad * 2) * 62 / 100, bw = W - pad * 2 - nw - g, bbh = (bh - g) / 2;
			const char* note = r.failed_consoles ? "Some consoles were not checked: GitHub did not answer. Run it again later; what is downloaded stays."
												 : "In a game: MENU > Options > Cheats.";
			Bento_note(screen, pad, by, nw, bh, "Report", r.missing ? "Отчёты/Без читов.txt" : "", note);
			Bento_button(screen, pad + nw + g, by, bw, bbh, "a", "Refresh", 1);
			Bento_button(screen, pad + nw + g, by + bbh + g, bw, bh - bbh - g, "b", "Close", 0);
			Bento_footer(screen, "a:refresh|b:close");
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
	if (again)
		do_mine();
}

// ---- empty state ----------------------------------------------------------
// Returns 1 for "my games" (A), 2 for the whole database (X), 0 to exit (B).
static int empty_screen(void) {
	char* btns[] = {"A", "MY GAMES", "X", "ALL", "B", "EXIT", NULL};
	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (UI_statusBarChanged())
			dirty = true;
		if (PAD_justPressed(BTN_A))
			return 1;
		if (PAD_justPressed(BTN_X))
			return 2;
		if (PAD_justPressed(BTN_B))
			return 0;
		if (dirty) {
			GFX_clear(screen);
			UI_renderMenuBar(screen, TITLE);
			// translated here: the letters change with the button layout
			const char* en = "A: cheats only for the games on your card (quick). X: the whole database (256 MB).";
			const char* tr = I18N_trs(en);
			char hint[400];
			snprintf(hint, sizeof(hint), "%s", caps_text(tr ? tr : en));
			UI_renderEmptyStateButtons(screen, "No cheats installed yet",
									   hint, btns);
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
}

// ---- status screen (installed) --------------------------------------------
// A small action list; the status summary is drawn in the menu bar subtitle
// area via the list title. Returns when the user backs out (B).
static void status_screen(void) {
	const char* labels[] = {"Cheats for my games", "Check for updates", "Remove cheat database"};
	int count = 3, selected = 0, scroll = 0;
	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (UI_statusBarChanged())
			dirty = true;
		if (PAD_navigateMenu(&selected, count))
			dirty = true;
		else if (PAD_justPressed(BTN_B))
			return;
		else if (PAD_justPressed(BTN_A)) {
			if (selected == 0)
				do_mine();
			else if (selected == 1)
				do_update();
			else
				do_remove();
			if (!Cheatdb_installed(&P))
				return; // removed -> back to empty state
			dirty = true;
		}
		if (dirty) {
			GFX_clear(screen);
			char title[128];
			snprintf(title, sizeof(title), "%s  -  %d cheats", TITLE, Cheatdb_totalCount(&P));
			UI_renderMenuBar(screen, title);
			ListLayout layout = UI_calcListLayout(screen);
			UI_adjustListScroll(selected, &scroll, layout.items_per_page);
			char trunc[ROW_TEXT_MAX];
			for (int i = 0; i < count; i++) {
				bool sel = (i == selected);
				MenuItemPos pos = UI_renderMenuItemPill(screen, &layout, labels[i], trunc, i, sel, 0);
				UI_renderListItemText(screen, NULL, trunc, font.large, pos.text_x, pos.text_y, layout.max_width, sel);
			}
			UI_renderButtonHintBar(screen, (char*[]){"A", "OK", "B", "BACK", NULL});
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
}

int main(int argc, char* argv[]) {
	(void)argc;
	(void)argv;
	Cheatdb_initPaths(&P);

	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	PWR_disableSleep();
	PWR_disableAutosleep();

	// Top-level: empty state until installed, then the status screen.
	while (1) {
		if (!Cheatdb_installed(&P)) {
			int choice = empty_screen();
			if (!choice)
				break; // B on empty state exits the app
			if (choice == 1) {
				do_mine();
				continue; // installed now (or still empty: the empty state again)
			}
			if (!do_download()) { // X -> the whole database; on cancel/failure,
				if (!Cheatdb_installed(&P))
					continue; // stay on empty state
			}
		} else {
			status_screen(); // B returns here
			if (!Cheatdb_installed(&P))
				continue; // removed -> empty state
			break;		  // B on status screen exits the app
		}
	}

	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
