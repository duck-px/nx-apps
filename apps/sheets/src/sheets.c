// Cheat Sheets (Duck Shop app for NX Redux RU): which games have a cheat sheet, and a request
// file to hand to an AI for the rest. The sheets themselves open from the game's menu, which is
// part of the firmware. Self-contained: it needs nothing from other apps.
#include <dirent.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <unistd.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "i18n.h"
#include "caps/caps.h"
#include "ui/bento.h"
#include "ui_menubar.h"

static bool ru;
#define L(en, r) (ru ? (r) : (en))

static SDL_Surface* screen;
static const char* root;

static void busy(const char* title, const char* msg) {
	GFX_clear(screen);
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

// ---- Cheat sheets: what's missing, as a request an AI can answer -------------
// Writes Отчёты/Шпаргалки для ИИ.txt: how a cheat sheet file looks, a ready request for
// an AI chat, and every game on the card without a sheet with the exact path its
// sheet goes to. Shows how many games have one.
static bool guide_exists(const char* guides, const char* tag, const char* game) {
	char stem[400];
	snprintf(stem, sizeof(stem), "%s", game);
	char* dot = strrchr(stem, '.');
	if (dot && strlen(dot) <= 6)
		*dot = 0;
	char p[1200];
	snprintf(p, sizeof(p), "%s/%s/%s.txt", guides, tag, stem);
	if (access(p, F_OK) == 0)
		return true;
	char bare[400];
	snprintf(bare, sizeof(bare), "%s", stem);
	for (char* c = bare; *c; c++)
		if (*c == '(' || *c == '[') {
			*c = 0;
			break;
		}
	size_t n = strlen(bare);
	while (n && bare[n - 1] == ' ')
		bare[--n] = 0;
	snprintf(p, sizeof(p), "%s/%s/%s.txt", guides, tag, bare);
	return access(p, F_OK) == 0;
}

static void mode_guides(void) {
	const char* title = L("Cheat Sheets", "Шпаргалки");
	busy(title, L("Looking through your games…", "Смотрю ваши игры…"));
	char roms[600], guides[600], out[700];
	snprintf(roms, sizeof(roms), "%s/Roms", root);
	snprintf(guides, sizeof(guides), "%s/Guides", root);
	snprintf(out, sizeof(out), "%s/Отчёты", root);
	mkdir(out, 0755);
	snprintf(out, sizeof(out), "%s/Отчёты/Шпаргалки для ИИ.txt", root);
	mkdir(guides, 0755);
	{
		char old[700];
		snprintf(old, sizeof(old), "%s/my-games.txt", guides);
		unlink(old);
	}
	int total = 0, have = 0, without = 0;
	FILE* f = fopen(out, "w");
	if (f)
		fprintf(f,
				"# Шпаргалки для моих игр (NX Redux · Русское издание+)\n"
				"#\n"
				"# Как пользоваться: отправьте этот файл целиком в любой ИИ-чат (Claude, ChatGPT, Gemini)\n"
				"# вместе с просьбой ниже. Готовые файлы положите на карту по указанным путям —\n"
				"# в игре они откроются через MENU → Параметры → Шпаргалка.\n"
				"#\n"
				"# ---- Просьба для ИИ ----\n"
				"# Напиши шпаргалки на русском для игр из списка ниже. Для каждой игры — отдельный\n"
				"# текстовый файл UTF-8 с именем из строки «→ Guides/...». Формат: строки, начинающиеся\n"
				"# с «#», — заголовки разделов, остальное — обычный текст, до 60 строк на игру.\n"
				"# Разделы: # Управление, # Коды и секреты, # Советы, # Прохождение коротко.\n"
				"# Только проверенные факты; если для игры кодов нет, так и напиши.\n"
				"# ------------------------\n");
	DIR* rd = opendir(roms);
	struct dirent* ce;
	while (rd && (ce = readdir(rd))) {
		if (ce->d_name[0] == '.')
			continue;
		const char* o = strrchr(ce->d_name, '(');
		const char* c = o ? strchr(o, ')') : NULL;
		if (!o || !c || c - o - 1 <= 0 || c - o - 1 >= 32)
			continue;
		char tag[32];
		snprintf(tag, sizeof(tag), "%.*s", (int)(c - o - 1), o + 1);
		char cdir[1200];
		snprintf(cdir, sizeof(cdir), "%s/%s", roms, ce->d_name);
		DIR* gd = opendir(cdir);
		if (!gd)
			continue;
		bool header = false;
		struct dirent* ge;
		while ((ge = readdir(gd))) {
			if (ge->d_name[0] == '.' || !strcasecmp(ge->d_name, "map.txt"))
				continue;
			const char* dot = strrchr(ge->d_name, '.');
			if (dot && (!strcasecmp(dot, ".txt") || !strcasecmp(dot, ".png") || !strcasecmp(dot, ".bin") ||
						!strcasecmp(dot, ".cfg") || !strcasecmp(dot, ".sav") || !strcasecmp(dot, ".srm")))
				continue;
			total++;
			if (guide_exists(guides, tag, ge->d_name)) {
				have++;
				continue;
			}
			without++;
			if (f) {
				if (!header) {
					fprintf(f, "\n[%s]\n", ce->d_name);
					header = true;
				}
				char stem[400];
				snprintf(stem, sizeof(stem), "%s", ge->d_name);
				char* d2 = strrchr(stem, '.');
				if (d2 && strlen(d2) <= 6)
					*d2 = 0;
				fprintf(f, "%s   → Guides/%s/%s.txt\n", stem, tag, stem);
			}
		}
		closedir(gd);
	}
	if (rd)
		closedir(rd);
	// a full or read-only card: say so instead of pointing at a file that is not there
	bool saved = f != NULL && !ferror(f);
	if (f && fclose(f) != 0)
		saved = false;
	sync();

	int W = screen->w;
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
			Bento_header(screen, title, L("Tips and codes for your games, written by an AI", "Советы и коды к вашим играм от ИИ"));
			int pad = BENTO_S(24), g = BENTO_S(16), top = Bento_top();
			int colw = (W - pad * 2 - g) / 2, rx = pad + colw + g, rw = W - pad - rx;
			if (!total) {
				Bento_hero(screen, pad, top, W - pad * 2, Bento_bottom(screen) - top - BENTO_S(16), RES_PATH "/logo_search.png",
						   L("No games yet", "Игр пока нет"), BENTO_AMBER,
						   L("Put games into the Roms folder on the card,", "Положите игры в папку Roms на карте"),
						   L("then open Cheat Sheets again", "и откройте «Шпаргалки» снова"));
			} else {
				char n1[16], n2[16], n3[16];
				snprintf(n1, sizeof(n1), "%d", total);
				snprintf(n2, sizeof(n2), "%d", have);
				snprintf(n3, sizeof(n3), "%d", without);
				Bento_stat(screen, pad, top, colw, BENTO_S(236), L("without a cheat sheet", "без шпаргалки"), n3,
						   without ? BENTO_AMBER : BENTO_GREEN, 130);
				Bento_stat(screen, rx, top, rw, BENTO_S(110), L("games on the card", "игр на карте"), n1, BENTO_TEXT, 48);
				Bento_stat(screen, rx, top + BENTO_S(126), rw, BENTO_S(110), L("with a cheat sheet", "со шпаргалкой"), n2, BENTO_GREEN, 48);
				Bento_progress(screen, pad, top + BENTO_S(252), W - pad * 2, BENTO_S(92), L("Covered", "Покрытие шпаргалками"),
							   total ? (float)have / (float)total : 1.0f, BENTO_GREEN);
				int by = top + BENTO_S(360), bh = Bento_bottom(screen) - by - BENTO_S(16);
				int nw = (W - pad * 2) * 55 / 100, sw = W - pad * 2 - nw - g, sh = (bh - g) / 2;
				if (saved)
					Bento_note(screen, pad, by, nw, bh, L("Request for an AI", "Просьба для ИИ"), "Отчёты/Шпаргалки для ИИ.txt",
							   L("Give the whole file to Claude, ChatGPT or Gemini.", "Отдайте файл целиком Claude, ChatGPT или Gemini."));
				else
					Bento_note(screen, pad, by, nw, bh, L("Request for an AI", "Просьба для ИИ"), L("The file was not saved", "Файл не сохранён"),
							   L("Free some space on the card and open Cheat Sheets again.", "Освободите место на карте и откройте «Шпаргалки» снова."));
				Bento_step(screen, pad + nw + g, by, sw, sh, 1, L("Put the sheets into Guides", "Положите ответы в Guides"));
				Bento_step(screen, pad + nw + g, by + sh + g, sw, bh - sh - g, 2,
						   L("In a game: MENU > Options > Cheat Sheet", "В игре: MENU → Параметры → Шпаргалка"));
			}
			Bento_footer(screen, L("b:close", "b:закрыть"));
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
}

int main(void) {
	root = getenv("SDCARD_PATH") ? getenv("SDCARD_PATH") : SDCARD_PATH;
	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	PWR_disableSleep();
	PWR_disableAutosleep();
	ru = I18N_enabled() != 0;

	mode_guides();

	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
