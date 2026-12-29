// NX Redux RU: "Игровое время" (Game Tracker) — a Graphite screen over the play-activity database.
//
// Two number tiles (all time, the last 7 days), the games by time played with a bar against the most played one,
// and a tile with the selected game. X deletes the game's record after a confirmation, B leaves.
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <msettings.h>
#include <SDL2/SDL_image.h>

#include "defines.h"
#include "api.h"
#include "image_load.h"
#include "utils.h"
#include "i18n.h"
#include "ui_menubar.h"
#include "ui_quitrequest.h"
#include "caps/caps.h"
#include "ui/bento.h"
#include "../nextui/menulogo.h"

#include <sqlite3.h>
#include <gametimedb.h>

static SDL_Surface* screen;
static bool ru;
#define L(en, r) (ru ? (r) : (en))

#define ROWS 5

static PlayActivities* activities;
// what the library's list doesn't carry, by the same index
typedef struct {
	int week;		// seconds played in the last 7 days
	long long last; // when the last session began, unix time
} Extra;
static Extra* extras;
static int week_total;

// ------------------------------------------------------------------ text helpers
// 1 игра, 2 игры, 5 игр
static const char* plural(int n, const char* one, const char* few, const char* many) {
	int a = n % 100, b = n % 10;
	if (a >= 11 && a <= 14)
		return many;
	return b == 1 ? one : (b >= 2 && b <= 4) ? few : many;
}

// "18 ч 32 мин", "45 мин", "30 с"; non-breaking spaces keep a number with its unit
static void fmt_duration(int s, char* out, size_t n) {
	int h = s / 3600, m = s % 3600 / 60;
	if (h && m)
		snprintf(out, n, L("%dh\u00a0%dm", "%d\u00a0ч\u00a0%d\u00a0мин"), h, m);
	else if (h)
		snprintf(out, n, L("%dh", "%d\u00a0ч"), h);
	else if (m)
		snprintf(out, n, L("%dm", "%d\u00a0мин"), m);
	else
		snprintf(out, n, L("%ds", "%d\u00a0с"), s);
}

// "сегодня, 14:20", "вчера, 22:05", "25 декабря", "25 декабря 2025"
static void fmt_when(long long t, char* out, size_t n) {
	static const char* const mon_ru[] = {"января", "февраля", "марта", "апреля", "мая", "июня",
										 "июля", "августа", "сентября", "октября", "ноября", "декабря"};
	static const char* const mon_en[] = {"January", "February", "March", "April", "May", "June",
										 "July", "August", "September", "October", "November", "December"};
	time_t tt = (time_t)t, now = time(NULL);
	struct tm d, today, yday;
	localtime_r(&tt, &d);
	localtime_r(&now, &today);
	if (d.tm_year < 120) { // played before the console learned the date
		snprintf(out, n, "%s", L("unknown", "неизвестно"));
		return;
	}
	yday = today;
	yday.tm_mday--;
	yday.tm_hour = 12;
	yday.tm_isdst = -1;
	mktime(&yday);
	const char* mon = ru ? mon_ru[d.tm_mon] : mon_en[d.tm_mon];
	if (d.tm_year == today.tm_year && d.tm_yday == today.tm_yday)
		snprintf(out, n, L("today, %02d:%02d", "сегодня, %02d:%02d"), d.tm_hour, d.tm_min);
	else if (d.tm_year == yday.tm_year && d.tm_yday == yday.tm_yday)
		snprintf(out, n, L("yesterday, %02d:%02d", "вчера, %02d:%02d"), d.tm_hour, d.tm_min);
	else if (d.tm_year == today.tm_year)
		snprintf(out, n, "%d\u00a0%s", d.tm_mday, mon);
	else
		snprintf(out, n, "%d\u00a0%s\u00a0%d", d.tm_mday, mon, d.tm_year + 1900);
}

static int text_w(TTF_Font* f, const char* s) {
	int w = 0;
	TTF_SizeUTF8(f, s, &w, NULL);
	return w;
}

// a game's name as it is: Bento_text would look it up as an interface string ("Pause" is a phrase, but also a game)
static void draw_name(TTF_Font* f, const char* s, int x, int y, SDL_Color c) {
	SDL_Surface* t = s[0] ? TTF_RenderUTF8_Blended(f, s, c) : NULL;
	if (!t)
		return;
	SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){x, y, 0, 0});
	SDL_FreeSurface(t);
}

// cut a line to a width, with "…"
static void fit(TTF_Font* f, const char* s, int w, char* out, size_t n) {
	snprintf(out, n, "%s", s);
	if (text_w(f, out) <= w)
		return;
	size_t len = strlen(out);
	if (len > n - 4)
		len = n - 4; // room for the "…"
	while (len > 0) {
		do
			len--;
		while (len > 0 && ((unsigned char)out[len] & 0xC0) == 0x80);
		while (len > 0 && out[len - 1] == ' ')
			len--;
		snprintf(out + len, n - len, "…");
		if (text_w(f, out) <= w)
			return;
	}
}

static void game_name(int i, char* out, size_t n) {
	char buf[1024], raw[512];
	snprintf(raw, sizeof(raw), "%s", activities->play_activity[i]->rom->name);
	cleanName(buf, raw);
	snprintf(out, n, "%s", buf[0] ? buf : raw);
}

// ------------------------------------------------------------------ data
static void free_data(void) {
	if (activities)
		free_play_activities(activities);
	activities = NULL;
	free(extras);
	extras = NULL;
}

static void load_data(void) {
	free_data();
	activities = play_activity_find_all();
	week_total = 0;
	int n = activities->count;
	extras = calloc(n ? n : 1, sizeof(Extra));
	if (!extras || !n)
		return;
	// the last 7 calendar days, today included; a session that began earlier counts from the first midnight on
	time_t now = time(NULL);
	struct tm tm;
	localtime_r(&now, &tm);
	tm.tm_mday -= 6;
	tm.tm_hour = tm.tm_min = tm.tm_sec = 0;
	tm.tm_isdst = -1;
	long long from = (long long)mktime(&tm);
	sqlite3* db = play_activity_db_open();
	if (!db)
		return;
	sqlite3_stmt* st = NULL;
	if (sqlite3_prepare_v2(db,
						   "SELECT rom_id, MAX(created_at), "
						   "SUM(CASE WHEN created_at <= ?2 AND created_at + play_time > ?1 "
						   "THEN MIN(play_time, created_at + play_time - ?1) ELSE 0 END) "
						   "FROM play_activity GROUP BY rom_id;",
						   -1, &st, NULL) == SQLITE_OK) {
		sqlite3_bind_int64(st, 1, from);
		sqlite3_bind_int64(st, 2, (long long)now);
		while (sqlite3_step(st) == SQLITE_ROW) {
			int id = sqlite3_column_int(st, 0);
			for (int i = 0; i < n; i++)
				if (activities->play_activity[i]->rom->id == id) {
					extras[i].last = sqlite3_column_int64(st, 1);
					extras[i].week = sqlite3_column_int(st, 2);
					week_total += extras[i].week;
					break;
				}
		}
	}
	sqlite3_finalize(st);
	play_activity_db_close(db);
}

// ------------------------------------------------------------------ pictures
// src scaled to fit w x h, every source pixel averaged (SDL_BlitScaled skips pixels when it shrinks)
static SDL_Surface* scale_fit(SDL_Surface* src, int w, int h) {
	if (src->w < 1 || src->h < 1 || w < 1 || h < 1)
		return NULL;
	int dw = w, dh = (int)((long long)src->h * w / src->w);
	if (dh > h)
		dh = h, dw = (int)((long long)src->w * h / src->h);
	dw = dw < 1 ? 1 : dw;
	dh = dh < 1 ? 1 : dh;
	SDL_Surface* in = SDL_ConvertSurfaceFormat(src, SDL_PIXELFORMAT_ARGB8888, 0);
	SDL_Surface* out = SDL_CreateRGBSurfaceWithFormat(0, dw, dh, 32, SDL_PIXELFORMAT_ARGB8888);
	if (!in || !out) {
		SDL_FreeSurface(in);
		SDL_FreeSurface(out);
		return NULL;
	}
	for (int y = 0; y < dh; y++) {
		int y0 = (int)((long long)y * in->h / dh), y1 = (int)((long long)(y + 1) * in->h / dh);
		if (y1 <= y0)
			y1 = y0 + 1;
		Uint32* row = (Uint32*)((Uint8*)out->pixels + y * out->pitch);
		for (int x = 0; x < dw; x++) {
			int x0 = (int)((long long)x * in->w / dw), x1 = (int)((long long)(x + 1) * in->w / dw);
			if (x1 <= x0)
				x1 = x0 + 1;
			Uint64 r = 0, g = 0, b = 0, a = 0, cnt = (Uint64)(x1 - x0) * (y1 - y0);
			for (int yy = y0; yy < y1; yy++) {
				const Uint32* p = (const Uint32*)((const Uint8*)in->pixels + yy * in->pitch);
				for (int xx = x0; xx < x1; xx++) {
					Uint32 c = p[xx], al = c >> 24;
					r += ((c >> 16) & 255) * al;
					g += ((c >> 8) & 255) * al;
					b += (c & 255) * al;
					a += al;
				}
			}
			row[x] = a ? (Uint32)(a / cnt) << 24 | (Uint32)(r / a) << 16 | (Uint32)(g / a) << 8 | (Uint32)(b / a) : 0;
		}
	}
	SDL_FreeSurface(in);
	SDL_SetSurfaceBlendMode(out, SDL_BLENDMODE_BLEND);
	return out;
}

static void blit_centred(SDL_Surface* s, int x, int y, int w, int h) {
	if (s)
		SDL_BlitSurface(s, NULL, screen, &(SDL_Rect){x + (w - s->w) / 2, y + (h - s->h) / 2, 0, 0});
}

// the last few pictures, scaled: each decode reads a full-size screenshot from the card
#define PICS 16
static struct {
	int id; // the game's rom id
	bool used;
	SDL_Surface* s; // NULL: nothing could be loaded
} pics[PICS];
static int pic_next;

static bool pic_cached(int id, SDL_Surface** out) {
	for (int i = 0; i < PICS; i++)
		if (pics[i].used && pics[i].id == id) {
			*out = pics[i].s;
			return true;
		}
	return false;
}

// the game's screenshot, else its console's logo, else a gamepad; w x h is the plate it goes on
static SDL_Surface* pic_load(const ROM* rom, int w, int h) {
	SDL_Surface *raw = rom->image_path && exists(rom->image_path) ? Image_load(rom->image_path) : NULL, *s = NULL;
	if (raw)
		s = scale_fit(raw, w, h - BENTO_S(20));
	else if (rom->file_path && rom->file_path[0] != '/') {
		char folder[MAX_PATH], file[MAX_PATH], path[MAX_PATH + 256];
		snprintf(folder, sizeof(folder), "%s/%.*s", ROMS_PATH, (int)strcspn(rom->file_path, "/"), rom->file_path);
		if (MenuLogo_fileFor(folder, file, sizeof(file))) {
			snprintf(path, sizeof(path), "%s%s", file[0] == '/' ? "" : RES_PATH "/menu/", file);
			raw = IMG_Load(path);
			if (raw)
				s = scale_fit(raw, w - BENTO_S(140), h - BENTO_S(76));
		}
	}
	if (!s) {
		SDL_FreeSurface(raw);
		raw = IMG_Load(RES_PATH "/menu/menu_icon_emulator.png");
		if (raw)
			s = scale_fit(raw, w, h - BENTO_S(76));
	}
	SDL_FreeSurface(raw);
	SDL_FreeSurface(pics[pic_next].s);
	pics[pic_next].id = rom->id;
	pics[pic_next].used = true;
	pics[pic_next].s = s;
	pic_next = (pic_next + 1) % PICS;
	return s;
}

static void free_pics(void) {
	for (int i = 0; i < PICS; i++)
		SDL_FreeSurface(pics[i].s);
	memset(pics, 0, sizeof(pics));
}

// ------------------------------------------------------------------ the screen
static void draw_row(int i, int x, int y, int w, int h, bool sel) {
	Bento_rect(screen, x, y, w, h, BENTO_S(18), sel ? BENTO_TILE2 : BENTO_TILE);
	if (sel)
		Bento_rect(screen, x, y + BENTO_S(14), BENTO_S(6), h - BENTO_S(28), BENTO_S(3), BENTO_ACCENT);
	TTF_Font* f = Bento_font(24);
	int in = BENTO_S(22), ty = y + BENTO_S(12), secs = activities->play_activity[i]->play_time_total;
	char dur[64], name[512], cut[512];
	fmt_duration(secs, dur, sizeof(dur));
	int tw = Bento_text(screen, f, dur, x + w - in, ty, sel ? BENTO_TEXT : BENTO_SOFT, 2);
	game_name(i, name, sizeof(name));
	fit(f, name, w - in * 2 - tw - BENTO_S(20), cut, sizeof(cut));
	draw_name(f, cut, x + in, ty, BENTO_TEXT);
	// the bar: this game's time against the most played one (the list is sorted, so that is the first)
	int most = activities->play_activity[0]->play_time_total;
	int bw = w - in * 2, bh = BENTO_S(6), by = y + h - BENTO_S(20);
	int fw = most > 0 ? (int)((long long)bw * secs / most) : 0;
	Bento_rect(screen, x + in, by, bw, bh, bh / 2, sel ? (SDL_Color){52, 52, 62, 255} : (SDL_Color){40, 40, 48, 255});
	Bento_rect(screen, x + in, by, fw < bh ? bh : fw, bh, bh / 2, sel ? BENTO_ACCENT : BENTO_DIM);
}

static void draw_pair(int x, int y, int w, const char* label, const char* value) {
	TTF_Font* f = Bento_font(20);
	Bento_text(screen, f, label, x, y, BENTO_SOFT, 0);
	Bento_text(screen, f, value, x + w, y, BENTO_TEXT, 2);
}

// Returns false when the picture was left for later (`moving`: the d-pad is held, so the list must not wait).
static bool draw_game(int i, int x, int y, int w, int h, bool moving) {
	const PlayActivity* e = activities->play_activity[i];
	Bento_tile(screen, x, y, w, h);
	int in = BENTO_S(24), ix = x + in, iw = w - in * 2, yy = y + BENTO_S(20);
	TTF_Font* f = Bento_font(26);
	int skip = TTF_FontLineSkip(f);
	char name[512], line[512], v[64];
	game_name(i, name, sizeof(name));
	// a long name takes a second line (the list cuts it), and the picture gives up the room
	size_t cut = 0;
	bool two = text_w(f, name) > iw;
	for (size_t k = 1; two && name[k]; k++)
		if (name[k] == ' ') {
			snprintf(line, sizeof(line), "%.*s", (int)k, name);
			if (text_w(f, line) > iw)
				break;
			cut = k;
		}
	two = cut > 0;
	int ph = BENTO_S(172) - (two ? skip : 0);
	Bento_rect(screen, ix, yy, iw, ph, BENTO_S(18), BENTO_TILE2);
	SDL_Surface* s = NULL;
	bool done = pic_cached(e->rom->id, &s);
	if (!done && !moving) {
		s = pic_load(e->rom, iw, ph);
		done = true;
	}
	blit_centred(s, ix, yy, iw, ph);
	yy += ph + BENTO_S(12);
	if (two) {
		snprintf(line, sizeof(line), "%.*s", (int)cut, name);
		draw_name(f, line, ix, yy, BENTO_TEXT);
		yy += skip;
	}
	fit(f, two ? name + cut + 1 : name, iw, line, sizeof(line));
	draw_name(f, line, ix, yy, BENTO_TEXT);
	yy += skip + BENTO_S(10);

	int step = (y + h - BENTO_S(18) - yy) / 4;
	fmt_duration(extras ? extras[i].week : 0, v, sizeof(v));
	draw_pair(ix, yy, iw, L("Last 7 days", "За 7\u00a0дней"), extras && extras[i].week ? v : L("not played", "не играли"));
	snprintf(v, sizeof(v), "%d", e->play_count);
	draw_pair(ix, yy + step, iw, L("Sessions", "Запусков"), v);
	fmt_duration(e->play_time_average, v, sizeof(v));
	draw_pair(ix, yy + step * 2, iw, L("Average session", "В среднем за раз"), v);
	fmt_when(extras ? extras[i].last : 0, v, sizeof(v));
	draw_pair(ix, yy + step * 3, iw, L("Last played", "Последний раз"), v);
	return done;
}

static bool draw_list(int sel, int top, bool moving) {
	int n = activities->count;
	char sub[64], v[64];
	snprintf(sub, sizeof(sub), "%d %s", n, ru ? plural(n, "игра", "игры", "игр") : n == 1 ? "game" : "games");
	Bento_header(screen, L("Game Time", "Игровое время"), sub);
	int W = screen->w, pad = BENTO_S(24), gap = BENTO_S(12), y = Bento_top(), bottom = Bento_bottom(screen) - BENTO_S(16);
	int sh = BENTO_S(104), sw = (W - pad * 2 - gap) / 2;
	fmt_duration(activities->play_time_total, v, sizeof(v));
	Bento_stat(screen, pad, y, sw, sh, L("All time", "Всего"), v, BENTO_TEXT, 38);
	fmt_duration(week_total, v, sizeof(v));
	Bento_stat(screen, pad + sw + gap, y, sw, sh, L("Last 7 days", "За 7\u00a0дней"),
			   week_total ? v : L("not played", "не играли"), week_total ? BENTO_TEXT : BENTO_SOFT, 38);
	y += sh + gap;

	int rg = BENTO_S(8), rh = (bottom - y - rg * (ROWS - 1)) / ROWS, lw = BENTO_S(568);
	int rw = lw - (n > ROWS ? BENTO_S(16) : 0);
	for (int i = top; i < n && i < top + ROWS; i++)
		draw_row(i, pad, y + (i - top) * (rh + rg), rw, rh, i == sel);
	if (n > ROWS) { // where the list is
		int th = bottom - y, bw = BENTO_S(6), kh = th * ROWS / n;
		if (kh < BENTO_S(24))
			kh = BENTO_S(24);
		Bento_rect(screen, pad + lw - bw, y, bw, th, bw / 2, BENTO_TILE);
		Bento_rect(screen, pad + lw - bw, y + (th - kh) * top / (n - ROWS), bw, kh, bw / 2, BENTO_DIM);
	}
	bool done = draw_game(sel, pad + lw + gap, y, W - pad * 2 - lw - gap, bottom - y, moving);
	Bento_footer(screen, L("dpad_updown:select|x:delete record|b:exit", "dpad_updown:выбрать|x:удалить запись|b:выйти"));
	return done;
}

// one tile with a title and up to two soft lines, centred
static void draw_message(const char* title, const char* line1, const char* line2, const char* footer, bool icon) {
	Bento_header(screen, L("Game Time", "Игровое время"), NULL);
	int W = screen->w, pad = BENTO_S(24), y = Bento_top(), h = Bento_bottom(screen) - BENTO_S(16) - y, mid = y + h / 2;
	Bento_tile(screen, pad, y, W - pad * 2, h);
	SDL_Surface* raw = icon ? IMG_Load(RES_PATH "/menu/menu_icon_gametime.png") : NULL;
	if (raw) {
		int sz = BENTO_S(128);
		SDL_Surface* s = scale_fit(raw, sz, sz);
		blit_centred(s, (W - sz) / 2, mid - BENTO_S(190), sz, sz);
		SDL_FreeSurface(s);
		SDL_FreeSurface(raw);
	}
	Bento_text(screen, Bento_font(30), title, W / 2, mid - BENTO_S(44), BENTO_TEXT, 1);
	TTF_Font* f = Bento_font(20);
	Bento_text(screen, f, line1, W / 2, mid + BENTO_S(10), BENTO_SOFT, 1);
	Bento_text(screen, f, line2, W / 2, mid + BENTO_S(14) + TTF_FontLineSkip(f), BENTO_SOFT, 1);
	Bento_footer(screen, footer);
}

// waits for A (true) or B (false)
static bool ask(const char* title, const char* line1, const char* line2, const char* footer) {
	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	PAD_reset();
	while (!app_quit) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_A))
			return true;
		if (PAD_justPressed(BTN_B))
			return false;
		if (UI_statusBarChanged())
			dirty = true;
		if (!dirty) {
			GFX_sync();
			continue;
		}
		dirty = false;
		draw_message(title, line1, line2, footer, false);
		GFX_flip(screen);
	}
	return false;
}

static void delete_record(int i) {
	const PlayActivity* e = activities->play_activity[i];
	int id = e->rom->id;
	char name[512], cut[512], title[640], dur[64], line[256];
	game_name(i, name, sizeof(name));
	TTF_Font* f = Bento_font(30);
	int room = screen->w - BENTO_S(24) * 2 - BENTO_S(80) - text_w(f, L("Delete the record of “”?", "Удалить запись «»?"));
	fit(f, name, room, cut, sizeof(cut)); // the name is cut, never the question
	snprintf(title, sizeof(title), L("Delete the record of “%s”?", "Удалить запись «%s»?"), cut);
	fmt_duration(e->play_time_total, dur, sizeof(dur));
	if (ru)
		snprintf(line, sizeof(line), "Сотрётся наигранное время: %s, %d\u00a0%s. Вернуть его нельзя.", dur, e->play_count,
				 plural(e->play_count, "запуск", "запуска", "запусков"));
	else
		snprintf(line, sizeof(line), "The time played goes: %s, %d\u00a0%s. It can’t be brought back.", dur, e->play_count,
				 e->play_count == 1 ? "session" : "sessions");
	if (!ask(title, line, L("The game and its saves stay.", "Сама игра и сохранения останутся."),
			 L("a:delete|b:cancel", "a:удалить|b:отмена")))
		return;
	play_activity_delete(id);
	load_data();
	for (int k = 0; k < activities->count; k++)
		if (activities->play_activity[k]->rom->id == id) {
			ask(L("The record was not deleted", "Запись не удалилась"),
				L("The card may be full or write-protected.", "Возможно, карта заполнена или защищена от записи."),
				L("Restart the console and try again.", "Перезапустите приставку и попробуйте ещё раз."), L("b:close", "b:закрыть"));
			break;
		}
}

int main(int argc, char* argv[]) {
	(void)argc;
	(void)argv;
	screen = GFX_init(MODE_MAIN);
	InitSettings();
	PAD_init();
	PWR_init();
	setup_signal_handlers();
	ru = I18N_enabled() != 0;
	Bento_init(screen);
	load_data();
	LOG_debug("found %d roms\n", activities->count);

	int sel = 0, top = 0;
	bool dirty = true, moving = false, pic_waits = false;
	IndicatorType ind = INDICATOR_NONE;
	while (!app_quit) {
		GFX_startFrame();
		PAD_poll();
		// MENU + SELECT exits (same combo as in-game and the other pak tools)
		bool quit = false;
		UI_handleQuitRequest(screen, &quit, &dirty, "Exit Game Tracker?", NULL);
		if (quit || PAD_justPressed(BTN_B))
			break;
		PWR_update(&dirty, &ind, NULL, NULL);
		if (UI_statusBarChanged())
			dirty = true;

		int n = activities->count;
		moving = false;
		if (n && (PAD_justRepeated(BTN_DOWN) || PAD_justRepeated(BTN_UP))) {
			bool down = PAD_justRepeated(BTN_DOWN);
			sel = (sel + (down ? 1 : n - 1)) % n;
			moving = !PAD_justPressed(down ? BTN_DOWN : BTN_UP); // held, not a single press
			dirty = true;
		} else if (n && PAD_justPressed(BTN_X)) {
			delete_record(sel);
			PAD_reset();
			n = activities->count;
			dirty = true;
		} else if (pic_waits && !PAD_isPressed(BTN_DOWN) && !PAD_isPressed(BTN_UP))
			dirty = true; // the d-pad was let go: now the picture
		if (!dirty) {
			GFX_sync();
			continue;
		}
		dirty = false;
		if (sel >= n)
			sel = n ? n - 1 : 0;
		if (top > n - ROWS)
			top = n > ROWS ? n - ROWS : 0;
		if (sel < top)
			top = sel;
		if (sel >= top + ROWS)
			top = sel - ROWS + 1;
		pic_waits = false;
		if (n)
			pic_waits = !draw_list(sel, top, moving);
		else
			draw_message(L("Your time in games will show here", "Здесь появится ваше время в играх"),
						 L("Start any game: it is recorded by itself.", "Запустите любую игру, и запись начнётся сама."), NULL,
						 L("b:exit", "b:выйти"), true);
		GFX_flip(screen);
	}

	free_pics();
	free_data();
	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return EXIT_SUCCESS;
}
