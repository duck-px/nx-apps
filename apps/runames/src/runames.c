// Russian Game Titles (Duck Shop): runs apply.sh next to the program and shows the result.
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <unistd.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "i18n.h"
#include "caps/caps.h"
#include "ui/bento.h"
#include "ui_menubar.h"
#include "ui_message.h"

#define L(en, r) (ru ? (r) : (en))

static SDL_Surface* screen;
static bool ru;

// GFX_clear leaves the frame transparent, and the previous picture can show through
static void clear(void) {
	SDL_FillRect(screen, NULL, SDL_MapRGBA(screen->format, 0, 0, 0, 255));
}

static void busy(const char* title, const char* msg) {
	clear();
	UI_renderMenuBar(screen, title);
	// the searching duck above the message
	static SDL_Surface* logo = NULL;
	if (!logo)
		logo = IMG_Load(RES_PATH "/logo_search.png");
	SDL_Surface* t = GFX_renderText(font.large, msg, COLOR_WHITE);
	int lh = logo ? logo->h : 0, gap = logo ? screen->h / 40 : 0;
	int th = t ? t->h : 0, y = (screen->h - lh - gap - th) / 2;
	if (logo)
		SDL_BlitSurface(logo, NULL, screen, &(SDL_Rect){(screen->w - logo->w) / 2, y, 0, 0});
	if (t) {
		SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){(screen->w - t->w) / 2, y + lh + gap, 0, 0});
		SDL_FreeSurface(t);
	}
	GFX_flip(screen);
}

static void show_names(void) {
	const char* title = L("Russian Game Titles", "Русские названия");
	busy(title, L("Looking through your games…", "Смотрю ваши игры…"));
	int added = 0, looked = 0, dict = 0, total = 0, named = 0, missed = 0;
	FILE* p = popen("sh ./apply.sh apply 2>/dev/null", "r");
	if (p) {
		char line[256] = "";
		while (fgets(line, sizeof(line), p)) {
			int a, b, c, d = -1, e = 0, f = 0;
			int n = sscanf(line, "%d %d %d %d %d %d", &a, &b, &c, &d, &e, &f);
			if (n >= 3) {
				added = a, looked = b, dict = c;
				if (n == 6)
					total = d, named = e, missed = f;
				else
					total = b, missed = b - a;
			}
		}
		pclose(p);
	}
	(void)looked;
	int W = screen->w, H = screen->h;
	TTF_Font* big = TTF_OpenFont(RES_PATH "/font1-cyrillic.ttf", H * 64 / 768);
	TTF_Font* small = TTF_OpenFont(RES_PATH "/font1-cyrillic.ttf", H * 20 / 768);
	TTF_Font* body = TTF_OpenFont(RES_PATH "/font1-cyrillic.ttf", H * 21 / 768);
	if (!big || !small || !body) {
		UI_showMessage(screen, L("Done", "Готово"), 1500);
		return;
	}
	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_B) || PAD_justPressed(BTN_A))
			break;
		if (dirty) {
			Bento_init(screen);
			Bento_header(screen, title, L("Game titles in Russian in the lists", "Названия игр в списках — по-русски"));
			int pad = BENTO_S(24), g = BENTO_S(16), top = Bento_top();
			int colw = (W - pad * 2 - g) / 2, rx = pad + colw + g, rw = W - pad - rx;
			char n1[16], n2[16], n3[16], n4[16], dic[64];
			snprintf(n1, sizeof(n1), "%d", added);
			snprintf(n2, sizeof(n2), "%d", total);
			snprintf(n3, sizeof(n3), "%d", named + added);
			snprintf(n4, sizeof(n4), "%d", missed);
			Bento_stat(screen, pad, top, colw, BENTO_S(280), L("shown in Russian", "показаны по-русски"), n3, BENTO_ACCENT, 150);
			Bento_stat(screen, rx, top, rw, BENTO_S(136), L("games on the card", "игр на карте"), n2, BENTO_TEXT, 64);
			int hw = (rw - g) / 2;
			Bento_stat(screen, rx, top + BENTO_S(144), hw, BENTO_S(136), L("added now", "добавлено сейчас"), n1, BENTO_GREEN, 56);
			Bento_stat(screen, rx + hw + g, top + BENTO_S(144), rw - hw - g, BENTO_S(136), L("no title yet", "без названия"), n4,
					   missed ? BENTO_AMBER : BENTO_TEXT, 56);
			Bento_progress(screen, pad, top + BENTO_S(296), W - pad * 2, BENTO_S(100), L("Translated", "Переведено"),
						   total ? (float)(named + added) / (float)total : 1.0f, BENTO_GREEN);
			int by = top + BENTO_S(412), bh = Bento_bottom(screen) - by - BENTO_S(16);
			int nw = (W - pad * 2) * 62 / 100;
			if (missed)
				Bento_note(screen, pad, by, nw, bh, L("Report", "Отчёт"), "Отчёты/Без русских названий.txt",
						   L("Send it to the author: github.com/duck-px/nx-redux-ru",
							 "Отправьте автору: github.com/duck-px/nx-redux-ru"));
			else
				Bento_note(screen, pad, by, nw, bh, L("Report", "Отчёт"), L("Every game has a title", "У всех игр есть названия"), NULL);
			snprintf(dic, sizeof(dic), "%d", dict);
			Bento_stat(screen, pad + nw + g, by, W - pad * 2 - nw - g, bh, L("in the dictionary", "в словаре игр"), dic, BENTO_TEXT, 48);
			Bento_footer(screen, L("b:close", "b:закрыть"));
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
	TTF_CloseFont(big);
	TTF_CloseFont(small);
	TTF_CloseFont(body);
}

int main(void) {
	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	PWR_disableSleep();
	PWR_disableAutosleep();
	ru = I18N_enabled() != 0;

	show_names();

	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
