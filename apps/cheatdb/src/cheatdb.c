#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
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

#define TITLE "Cheat Database"
// Truncation buffer for a rendered row's text. Matches options.c's row buffer.
#define ROW_TEXT_MAX 256

static SDL_Surface* screen = NULL;
static CheatdbPaths P;
static bool ru;
#define L(en, r) (ru ? (r) : (en))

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

// "12,4 из 36,8 МБ": moves while the percent still stands
static void fmt_done(long long have, long long all, char* out, size_t n) {
	snprintf(out, n, L("%.1f of %.1f\u00a0MB", "%.1f из\u00a0%.1f\u00a0МБ"), have / 1048576.0, all / 1048576.0);
	for (char* c = out; ru && *c; c++)
		if (*c == '.')
			*c = ',';
}

// Seconds without a single byte after which the server counts as silent
#define SILENT_S 40

// Returns true on a completed install, false on cancel/failure (message shown).
static bool do_download(void) {
	char commit[64], sum[80], url[200];
	if (!Cheatdb_commit(commit, sizeof(commit)) || !Cheatdb_checksum(sum, sizeof(sum))) {
		UI_showMessage(screen, L("The app is incomplete. Install it anew in Duck Shop.", "Приложение установлено не полностью. Поставьте его заново в\u00a0Утиной лавке."), 3500);
		return false;
	}
	if (!enough_space()) {
		UI_showMessage(screen, L("Not enough space: 300 MB must be free.", "Мало места: нужно 300\u00a0МБ."), 3000);
		return false;
	}
	char tmpcmd[1100];
	snprintf(tmpcmd, sizeof(tmpcmd), "rm -rf '%s'; mkdir -p '%s'", P.tmpdir, P.tmpdir);
	system(tmpcmd);

	snprintf(url, sizeof(url), CHEATDB_RELEASES "%.8s/cheats.zip", commit);
	if (!wget_job_start(&dl, url, P.zip, -1)) {
		UI_showMessage(screen, "Download failed to start", 3000);
		return false;
	}

	bool dirty = true, silent = false;
	IndicatorType ind = INDICATOR_NONE;
	Uint32 began = SDL_GetTicks();
	while (!dl.done) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_B))
			dl.cancel = true;
		struct stat st;
		long long have = stat(P.zip, &st) == 0 ? (long long)st.st_size : 0;
		if (have == 0 && !dl.cancel && SDL_GetTicks() - began > SILENT_S * 1000)
			silent = dl.cancel = true;
		char detail[96];
		if (have > 0)
			fmt_done(have, SDL_max(have, CHEATDB_ZIP_BYTES), detail, sizeof(detail));
		else
			snprintf(detail, sizeof(detail), "%s", L("Connecting to GitHub…", "Соединяюсь с\u00a0GitHub…"));
		render_progress(L("Downloading all cheats", "Скачиваю все читы"), dl.progress, detail, 1);
	}
	wget_job_join(&dl);
	if (dl.cancel || dl.result < 0) {
		remove_tmpdir();
		fprintf(stderr, "cheatdb: %s: %s\n", silent ? "no answer" : dl.cancel ? "cancelled" : "download failed", url);
		if (silent || !dl.cancel)
			UI_showMessage(screen, L("GitHub does not answer. Check Wi-Fi and try again.", "GitHub не\u00a0отвечает. Проверьте Wi-Fi и\u00a0попробуйте ещё раз."), 4000);
		return false;
	}

	render_progress(L("Checking the archive", "Проверяю архив"), 100, "", 0);
	if (!Cheatdb_verify(&P, sum)) {
		remove_tmpdir();
		fprintf(stderr, "cheatdb: checksum does not match: %s\n", url);
		UI_showMessage(screen, L("The archive is damaged. Try once more.", "Архив скачался с\u00a0ошибкой. Попробуйте ещё раз."), 3500);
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
	Cheatdb_writeDbVersion(&P, commit);
	remove_tmpdir();
	UI_showMessage(screen, L("Done. Open the game anew: MENU > Cheats.", "Готово. Откройте игру заново: MENU → Читы."), 3000);
	return true;
}

static void do_remove(void) {
	if (!UI_confirmModal(screen, "Remove cheat database?", "Hand-made cheats are kept.", NULL, true, true))
		return;
	Cheatdb_removeAll(&P);
	UI_showMessage(screen, "Cheat database removed", 2000);
}


// ---- cheats for my games -------------------------------------------------------
static bool mine_progress(const char* status, int pct, void* ud) {
	(void)ud;
	PAD_poll();
	if (PAD_justPressed(BTN_B))
		return false;
	render_progress("Finding cheats for your games...", pct, status, 1);
	return true;
}
static void do_mine(void) {
	CheatdbMineResult r;
	const char* sd = getenv("SDCARD_PATH") ? getenv("SDCARD_PATH") : "/mnt/SDCARD";
	char roms[600];
	snprintf(roms, sizeof(roms), "%s/Roms", sd);
	if (CheatdbMine_run(&P, roms, mine_progress, NULL, &r) != 0) {
		UI_showMessage(screen, L("The app is incomplete. Install it anew in Duck Shop.", "Приложение установлено не полностью. Поставьте его заново в\u00a0Утиной лавке."), 3500);
		return;
	}
	if (r.offline && !r.added) {
		UI_showMessage(screen, L("GitHub does not answer. Check Wi-Fi and try again.", "GitHub не\u00a0отвечает. Проверьте Wi-Fi и\u00a0попробуйте ещё раз."), 4000);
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
			const char* note = r.stopped || r.failed ? L("Not everything was downloaded. Refresh to go on.", "Скачалось не\u00a0всё. Нажмите «Обновить», чтобы продолжить.")
													 : L("Open the game anew: MENU > Cheats.", "Откройте игру заново: MENU → Читы.");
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
	char sum[80];
	bool all = Cheatdb_checksum(sum, sizeof(sum)); // the whole archive can be had
	char* btns[] = {"A", "MY GAMES", all ? "X" : "B", all ? "ALL" : "EXIT", all ? "B" : NULL, "EXIT", NULL};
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
		if (all && PAD_justPressed(BTN_X))
			return 2;
		if (PAD_justPressed(BTN_B))
			return 0;
		if (dirty) {
			GFX_clear(screen);
			UI_renderMenuBar(screen, TITLE);
			UI_renderEmptyStateButtons(screen, "No cheats installed yet",
									   all ? L("For your games: quick. All of them: 180 MB on the card.", "Для ваших игр быстро, все займут 180\u00a0МБ.")
										   : L("The app finds cheats for the games on the card.", "Приложение найдёт читы для игр на\u00a0карте."),
									   btns);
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
	char sum[80];
	bool all = Cheatdb_checksum(sum, sizeof(sum));
	const char* labels[] = {"Cheats for my games", all ? L("Download all cheats, 37 MB", "Скачать все читы, 37\u00a0МБ") : "Remove cheat database", "Remove cheat database"};
	int count = all ? 3 : 2, selected = 0, scroll = 0;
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
			else if (all && selected == 1)
				do_download();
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

	ru = I18N_enabled() != 0;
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
