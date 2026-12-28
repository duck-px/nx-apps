// NX Redux RU: "Аудиокниги" (Audiobooks), a reel-to-reel tape recorder for books.
//
// Player: A play/pause, B the shelf, L1/R1 chapters, LEFT/RIGHT 30 s, Y speed, X sleep timer, START the
// chapter list. Shelf: A listen, B quit, Y the order. The left reel holds what is left of the book, the
// right one what was heard; the meters show the real sound.
//
// The books come from the core (../core), the sound from the firmware's music service, which goes on
// playing when this program is closed.
#include <errno.h>
#include <limits.h>
#include <msettings.h>
#include <signal.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include "defines.h"
#include "api.h"
#include "i18n.h"
#include "deck.h"
#include "draw.h"
#include "play.h"
#include "shelf.h"

#define STATE_DIR SHARED_USERDATA_PATH "/audiobooks"
#define BOOKS_DIR SDCARD_PATH "/Audiobooks"
#define SERVICE SDCARD_PATH "/.system/bin/musicplayerd.elf"
#define FRAME_MS 40 // the reels turn slowly; more frames would only drain the battery
#define NB "\u00a0"

typedef enum { AT_SCAN, AT_EMPTY, AT_SHELF, AT_PLAYER, AT_CHAPTERS } View;

static SDL_Surface* screen;
static bool ru;
#define L(en, r) (ru ? (r) : (en))
static volatile sig_atomic_t quit;
static View view = AT_SCAN;
static Shelf shelf;
static Order order;
static int sel, top;	 // shelf
static int csel, ctop;	 // chapters
static bool dirty = true; // draw the whole view again
static IndicatorType indicator;
static char notice[2][300]; // a message over the screen: title and what to do; any key closes it
static bool scan_failed;

static void on_signal(int s) {
	(void)s;
	quit = 1;
}

// ------------------------------------------------------------------ words
static const char* plural(int n, const char* one, const char* few, const char* many) {
	int a = n % 100, b = n % 10;
	if (a >= 11 && a <= 14)
		return many;
	return b == 1 ? one : b >= 2 && b <= 4 ? few : many;
}

// "5 ч 7 мин"
static const char* hours(long long ms, char* o, size_t n) {
	int m = (int)((ms + 30000) / 60000), h = m / 60;
	if (!m && ms > 0)
		m = 1;
	if (h && m % 60)
		snprintf(o, n, L("%d" NB "h %d" NB "min", "%d" NB "ч %d" NB "мин"), h, m % 60);
	else if (h)
		snprintf(o, n, L("%d" NB "h", "%d" NB "ч"), h);
	else
		snprintf(o, n, L("%d" NB "min", "%d" NB "мин"), m);
	return o;
}

static const char* clock_of(long long ms, char* o, size_t n) {
	int s = (int)(ms / 1000);
	if (s >= 3600)
		snprintf(o, n, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60);
	else
		snprintf(o, n, "%d:%02d", s / 60, s % 60);
	return o;
}

static const char* speed_name(char* o, size_t n) {
	snprintf(o, n, "%g×", Play_speedOf(play.speed));
	char* dot = strchr(o, '.');
	if (dot && ru)
		*dot = ',';
	return o;
}

static const char* chapter_title(const Book* b, int i, char* o, size_t n) {
	if (b->ch[i].title[0])
		snprintf(o, n, "%d. %s", i + 1, b->ch[i].title);
	else
		snprintf(o, n, L("Chapter %d", "Глава %d"), i + 1);
	return o;
}

static long long left_of(const Book* b) {
	long long pos = b->kind == BOOK_AT ? Book_pos(b, b->file, b->ms) : b->kind == BOOK_DONE ? b->total : 0;
	return (long long)((b->total - pos) / Play_speedOf(play.speed));
}

static void say(const char* title, const char* what) {
	snprintf(notice[0], sizeof(notice[0]), "%s", title);
	snprintf(notice[1], sizeof(notice[1]), "%s", what);
	dirty = true;
}
static void say_failed(void) {
	if (Play_lost())
		say(L("The music service does not answer", "Музыкальная служба не отвечает"),
			L("Try again. If it does not help, restart the device.", "Попробуйте ещё раз. Не поможет — перезагрузите приставку."));
	else
		say(L("This file cannot be played", "Этот файл не открывается"),
			L("Check that it is on the card, or copy the book again.", "Проверьте, что он есть на карте, или скопируйте книгу заново."));
}

// ------------------------------------------------------------------ settings
static void load_settings(void) {
	FILE* f = fopen(STATE_DIR "/settings.txt", "r");
	int sp = 0, o = 0;
	if (f) {
		if (fscanf(f, "speed %d order %d", &sp, &o) < 1)
			sp = 0;
		fclose(f);
	}
	play.speed = sp >= 0 && sp < SPEEDS ? sp : 0;
	order = o >= 0 && o < ORDERS ? o : ORDER_RECENT;
}
static void save_settings(void) {
	FILE* f = fopen(STATE_DIR "/settings.tmp", "w");
	if (!f)
		return;
	fprintf(f, "speed %d order %d\n", play.speed, order);
	if (fclose(f) == 0)
		rename(STATE_DIR "/settings.tmp", STATE_DIR "/settings.txt");
}

// ------------------------------------------------------------------ the bars at the top and the bottom
static void top_right(char* o, size_t n) {
	if (indicator == INDICATOR_VOLUME)
		snprintf(o, n, L("Volume %d" NB "%%", "Громкость %d" NB "%%"), GetVolume() * 5);
	else if (indicator == INDICATOR_BRIGHTNESS)
		snprintf(o, n, L("Brightness %d" NB "%%", "Яркость %d" NB "%%"), GetBrightness() * 10);
	else {
		char clk[16];
		time_t t = time(NULL);
		int charging = 0, charge = 0;
		strftime(clk, sizeof(clk), "%H:%M", localtime(&t));
		PLAT_getBatteryStatusFine(&charging, &charge);
		snprintf(o, n, "%s   %s%d" NB "%%", clk, charging ? "+" : "", charge);
	}
}

static void draw_top(const char* title, const char* sub) {
	char st[64];
	top_right(st, sizeof(st));
	int right = 970 - Draw_text(21, st, 970, 26, C_SOFT, RIGHT, true) - 24;
	// a long title leaves the author at least some room, and the other way round
	int tw = Draw_width(28, title), sw = sub[0] ? Draw_width(21, sub) + 14 : 0, room = right - 54;
	if (tw + sw > room) {
		int keep = SDL_min(sw, room * 35 / 100);
		tw = SDL_min(tw, room - keep);
	}
	int w = Draw_fit(28, title, 54, 26, tw, C_TEXT, LEFT, true);
	if (sub[0])
		Draw_fit(21, sub, 54 + w + 14, 28, room - w - 14, C_SOFT, LEFT, true);
}

// "A:Пауза", "←,→:30 с": keys, then what they do. min: the label's least width, so its neighbours stay put
typedef struct {
	const char *keys, *label;
	int min;
} Hint;
static void draw_bottom(const Hint* h, int n) {
	const Hint ok = {"A", L("OK", "Понятно"), 0};
	if (notice[0][0]) // a message waits: no other key works
		h = &ok, n = 1;
	int x = 54, cy = 743;
	for (int i = 0; i < n; i++) {
		char b[32];
		snprintf(b, sizeof(b), "%s", h[i].keys);
		for (char *save = NULL, *k = strtok_r(b, ",", &save); k; k = strtok_r(NULL, ",", &save))
			x += Draw_key(PAD_buttonLabel(k), x, cy) + 10;
		x += SDL_max(h[i].min, Draw_text(20, h[i].label, x - 2, cy, C_TEXT, LEFT, true)) + 22;
	}
	Draw_text(20, "@duck_px", 970, cy, RGB(0xA5A5AE), RIGHT, true);
}

static void draw_notice(void) {
	if (!notice[0][0])
		return;
	SDL_Surface* p = Draw_sprite("deck-empty"); // its plate for messages
	int y = view == AT_CHAPTERS ? 536 : view == AT_SHELF ? 582 : 552; // between the rows, not across one
	Draw_part(p, (SDL_Rect){0, y, DW, 712 - y}, 0, y);
	Draw_text(27, notice[0], 64, 621, C_TEXT, LEFT, false);
	Draw_fit(22, notice[1], 64, 660, 896, RGB(0xE3E3E8), LEFT, false);
}

// ------------------------------------------------------------------ the player
static char shown[3][64]; // what the parts redrawn between the full draws show now
static void draw_times(bool force) {
	const Book* b = play.b;
	SDL_Surface* deck = Draw_sprite("deck");
	int c = Play_chapterNow();
	long long pos = Play_pos(), in = pos - b->ch[c].at, len = b->ch[c].ms;
	in = in < 0 ? 0 : in > len ? len : in;
	char s[64], t[32];
	SDL_SetSurfaceBlendMode(deck, SDL_BLENDMODE_NONE);

	int sec = (int)(pos / 1000), h = sec / 3600;
	snprintf(s, sizeof(s), "%d:%02d:%02d", h, sec / 60 % 60, sec % 60);
	if (force || strcmp(s, shown[0])) {
		snprintf(shown[0], sizeof(shown[0]), "%s", s);
		SDL_Rect r = {394, 112, 236, 70};
		Draw_part(deck, r, r.x, r.y);
		static const float at[] = {431.8f, 483.7f, 511.8f, 563.9f, 592.5f};
		char d[5][8];
		snprintf(d[0], 8, "%d", h % 1000);
		snprintf(d[1], 8, "%d", sec / 600 % 6);
		snprintf(d[2], 8, "%d", sec / 60 % 10);
		snprintf(d[3], 8, "%d", sec / 10 % 6);
		snprintf(d[4], 8, "%d", sec % 10);
		for (int i = 0; i < 5; i++)
			Draw_text(strlen(d[i]) > 2 ? 14 : strlen(d[i]) > 1 ? 20 : 28, d[i], (int)at[i], 147, C_TEXT, CENTRE, false);
		Draw_text(26, ":", 458, 146, C_DIM, CENTRE, false);
		Draw_text(26, ":", 538, 146, C_DIM, CENTRE, false);
		Draw_dirty(r);
	}

	snprintf(s, sizeof(s), "%lld/%lld", in / 1000, len / 1000);
	if (force || strcmp(s, shown[1])) {
		snprintf(shown[1], sizeof(shown[1]), "%s", s);
		SDL_Rect r = {430, 620, 296, 64};
		Draw_part(deck, r, r.x, r.y);
		SDL_Surface* bar = Draw_sprite("bar"); // 276x12, round at both ends
		int w = len > 0 ? (int)(276 * in / len) : 0;
		if (w > 0) {
			w = SDL_max(w, 12);
			Draw_part(bar, (SDL_Rect){0, 0, w - 6, 12}, 440, 627);
			Draw_part(bar, (SDL_Rect){270, 0, 6, 12}, 440 + w - 6, 627);
		}
		Draw_time(21, clock_of(in, t, sizeof(t)), 440, 667, RGB(0xE3E3E8), LEFT);
		snprintf(s, sizeof(s), "−%s", clock_of(len - in, t, sizeof(t)));
		Draw_time(21, s, 716, 667, RGB(0xE3E3E8), RIGHT);
		Draw_dirty(r);
	}

	// how long it will really take
	long long left = (long long)((b->total - pos) / Play_speedOf(play.speed));
	snprintf(s, sizeof(s), "%d%d%s", play.playing, play.ended, hours(play.ended ? 0 : left, t, sizeof(t)));
	if (force || strcmp(s, shown[2])) {
		snprintf(shown[2], sizeof(shown[2]), "%s", s);
		SDL_Rect r = {434, 196, 156, 130};
		Draw_part(deck, r, r.x, r.y);
		const char* st = play.playing ? L("Playing", "Играет") : play.ended ? L("The end", "Конец книги") : L("Paused", "Пауза");
		int w = Draw_width(21, st), x = 512 - (w + 24) / 2;
		SDL_Surface* lamp = Draw_sprite(play.playing ? "lamp-on" : "lamp-off");
		Draw_blit(lamp, x + 7 - 25, 225 - 25);
		Draw_text(21, st, x + 24, 225, C_TEXT, LEFT, true);
		if (!play.ended) {
			Draw_text(20, L("left", "осталось"), 512, 271, C_SOFT, CENTRE, true);
			Draw_text(25, t, 512, 301, C_TEXT, CENTRE, true);
		}
		Draw_dirty(r);
	}
}

static const char* sleep_name(char* o, size_t n) {
	if (play.sleep == SLEEP_OFF)
		return L("off", "выкл.");
	if (play.sleep == SLEEP_CHAPTER)
		return L("chapter end", "конец главы");
	snprintf(o, n, L("%d" NB "min", "%d" NB "мин"), (play.sleep_ms + 59999) / 60000);
	return o;
}

static void draw_player(void) {
	const Book* b = play.b;
	char t[600];
	SDL_Surface* deck = Draw_sprite("deck");
	SDL_SetSurfaceBlendMode(deck, SDL_BLENDMODE_NONE);
	Draw_blit(deck, 0, 0);
	Draw_text(18, L("L", "Л"), 52, 656, RGB(0x2A1A06), LEFT, false);
	Draw_text(18, L("R", "П"), 252, 656, RGB(0x2A1A06), LEFT, false);

	draw_top(b->title, b->author);
	Draw_key("L1", 442, 586);
	Draw_key("R1", 714 - Draw_keyWidth("R1"), 586);
	int c = Play_chapterNow();
	snprintf(t, sizeof(t), L("Chapter %d of %d", "Глава %d из %d"), c + 1, b->nch);
	int w = Draw_width(23, t);
	Draw_text(w > 176 ? 19 : 23, t, 578, 586, C_TEXT, CENTRE, true); // "Глава 107 из 120"

	const char* keys[] = {PAD_buttonLabel("Y"), PAD_buttonLabel("X")};
	const char* names[] = {L("Speed", "Скорость"), L("Sleep", "Сон")};
	char v[2][32];
	speed_name(v[0], sizeof(v[0]));
	const char* values[] = {v[0], sleep_name(v[1], sizeof(v[1]))};
	for (int i = 0; i < 2; i++) {
		int cy = 589 + i * 64;
		Draw_key(keys[i], 746, cy);
		Draw_text(20, names[i], 790, cy, RGB(0xC4C4CB), LEFT, false);
		Draw_text(21, values[i], 976, cy, C_TEXT, RIGHT, false);
	}
	Hint h[] = {{"A", play.playing ? L("Pause", "Пауза") : L("Listen", "Слушать"), 92}, {"B", L("Shelf", "Полка"), 0},
				{"←,→", L("30" NB "s", "30" NB "с"), 0}, {"START", L("Chapters", "Главы"), 0}};
	draw_bottom(h, 4);

	// the roller presses the tape to the capstan only while it runs
	Deck_setBack(true, b->total ? (float)Play_pos() / b->total : 0);
	Draw_blit(Draw_sprite("pinch"), 643 - 16, (play.playing ? 518 : 524) - 16);
	Deck_draw();
	Meters_draw();
	draw_times(true);
}

// ------------------------------------------------------------------ the shelf
#define ROWS 6
static void draw_shelf(void) {
	Draw_blit(Draw_sprite("panel"), 0, 0);
	char t[600], d[64];
	if (shelf.n > ROWS)
		snprintf(t, sizeof(t), L("%d of %d", "%d из %d"), sel + 1, shelf.n);
	else
		snprintf(t, sizeof(t), "%d %s", shelf.n, ru ? plural(shelf.n, "книга", "книги", "книг") : shelf.n == 1 ? "book" : "books");
	draw_top(L("Audiobooks", "Аудиокниги"), t);
	for (int i = 0; i < ROWS && top + i < shelf.n; i++) {
		const Book* b = shelf.v[top + i];
		bool on = top + i == sel;
		int x = on ? 20 : 44, y = 70 + i * 105;
		snprintf(t, sizeof(t), "box%d", b->colour + 1);
		SDL_Surface* box = Draw_sprite(t);
		if (box) {
			Uint8 k = on ? 255 : 209;
			SDL_SetSurfaceColorMod(box, k, k, k);
			Draw_blit(box, x - 16, y - 16);
		}
		if (on)
			Draw_blit(Draw_sprite("ring"), -5 + x - 20, y - 24);
		hours(b->kind == BOOK_NEW ? (long long)(b->total / Play_speedOf(play.speed)) : left_of(b), d, sizeof(d));
		bool playing = b == play.b && play.playing;
		if (b->kind == BOOK_DONE)
			snprintf(t, sizeof(t), "%s", L("finished", "прослушана"));
		else if (b->kind == BOOK_NEW)
			snprintf(t, sizeof(t), L("not started · %s", "не начата · %s"), d);
		else
			snprintf(t, sizeof(t), L("%s left", "осталось %s"), d);
		bool bar = b->kind == BOOK_AT && b->total > 0;
		int cy = y + 46, right = 940, w = Draw_text(20, t, right, bar ? cy - 9 : cy, C_TEXT, RIGHT, true);
		if (playing)
			Draw_blit(Draw_sprite("lamp-on"), right - w - 18 - 25, (bar ? cy - 9 : cy) - 25), w += 26;
		if (bar) {
			int done = (int)(200 * Book_pos(b, b->file, b->ms) / b->total);
			SDL_Rect r = {right - 200, cy + 14, 200, 8};
			Draw_pill(r, 0x0C0A0A);
			r.w = SDL_max(r.h, SDL_min(200, done));
			Draw_pill(r, 0xF5F5F7);
			w = SDL_max(w, 200);
		}
		int room = right - w - 28 - (x + 104);
		bool two = b->author[0];
		Draw_fit(26, b->title, x + 104, two ? cy - 14 : cy, room, C_TEXT, LEFT, true);
		if (two)
			Draw_fit(20, b->author, x + 104, cy + 17, room, C_TEXT, LEFT, true);
	}
	static const char* names[2][ORDERS] = {{"Recent first", "By title", "By author"}, {"Сначала недавние", "По названию", "По автору"}};
	Hint h[] = {{"A", L("Listen", "Слушать"), 0}, {"B", L("Quit", "Выйти"), 0}, {"↑,↓", L("Choose", "Выбор"), 0}, {"Y", names[ru][order], 0}};
	draw_bottom(h, 4);
}

// ------------------------------------------------------------------ the chapters
#define CROWS 8
static void draw_chapters(void) {
	const Book* b = play.b;
	int cur = Play_chapterNow();
	char t[600], d[64], tm[32];
	Draw_blit(Draw_sprite("panel"), 0, 0);
	draw_top(L("Chapters", "Главы"), b->title);
	for (int i = 0; i < CROWS && ctop + i < b->nch; i++) {
		int k = ctop + i, y = 72 + i * 79, cy = y + 32;
		if (k == csel)
			Draw_blit(Draw_sprite("row-on"), 36 - 24, y - 24);
		else
			Draw_blit(Draw_sprite("row"), 36 - 8, y - 8);
		int right = 936 - Draw_text(22, hours(b->ch[k].ms, d, sizeof(d)), 936, cy, RGB(0xE3E3E8), RIGHT, false) - 24;
		char now[80] = "";
		if (k == cur && !play.ended)
			snprintf(now, sizeof(now), "%s, %s", play.playing ? L("Playing", "Играет") : L("Paused", "Пауза"),
					 clock_of(Play_pos() - b->ch[k].at, tm, sizeof(tm)));
		else if (k < cur || play.ended)
			snprintf(now, sizeof(now), "%s", L("heard", "прослушана"));
		int nw = now[0] ? Draw_width(20, now) + 32 : 0;
		int w = Draw_fit(24, chapter_title(b, k, t, sizeof(t)), 60, cy, right - 60 - (nw ? nw + 20 : 0), C_TEXT, LEFT, false);
		int nx = 60 + SDL_max(w, 160) + 20;
		if (nx + nw > right)
			nx = right - nw;
		if (k == cur && !play.ended) {
			Draw_blit(Draw_sprite(play.playing ? "lamp-on" : "lamp-off"), nx + 7 - 25, cy - 25);
			Draw_time(20, now, nx + 24, cy, C_TEXT, LEFT);
		} else if (now[0])
			Draw_text(20, now, nx, cy, C_DIM, LEFT, false);
	}
	if (b->nch > CROWS) { // the scroll bar
		int H = 617, h = SDL_max(40, H * CROWS / b->nch), y = 72 + (H - h) * ctop / (b->nch - CROWS);
		Draw_pill((SDL_Rect){978, 72, 10, H}, 0x0C0C0E);
		SDL_Surface* s = Draw_sprite("scroll"); // 10x40 with round ends
		Draw_part(s, (SDL_Rect){0, 0, 10, 10}, 978, y);
		for (int i = 10; i < h - 10; i++)
			Draw_part(s, (SDL_Rect){0, 20, 10, 1}, 978, y + i);
		Draw_part(s, (SDL_Rect){0, 30, 10, 10}, 978, y + h - 10);
	}
	Hint h[] = {{"A", L("Listen", "Слушать"), 0}, {"B", L("Back", "Назад"), 0}, {"↑,↓", L("Choose", "Выбор"), 0}, {"L1,R1", L("Page", "Страница"), 0}};
	draw_bottom(h, b->nch > CROWS ? 4 : 3);
}

// ------------------------------------------------------------------ nothing to play yet
static void draw_empty(void) {
	char t[200];
	int done = 0, total = 0;
	Draw_blit(Draw_sprite("deck-empty"), 0, 0);
	Scan_progress(&done, &total);
	draw_top(L("Audiobooks", "Аудиокниги"), view == AT_EMPTY && !scan_failed ? L("no books", "нет книг") : "");
	const char* title;
	const char* text = t;
	if (view == AT_SCAN) {
		title = L("Threading the tape…", "Плёнка заправляется…");
		if (total)
			snprintf(t, sizeof(t), L("Measuring the books: file %d of %d. Next time it will be quicker.", "Подсчёт длительности: файл %d из %d. В следующий раз будет быстрее."), done + 1, total);
		else
			snprintf(t, sizeof(t), "%s", L("Looking for books on the card.", "Поиск книг на карте."));
	} else if (scan_failed) {
		title = L("The books could not be read", "Не удалось прочитать книги");
		text = L("Check that the card has free space, then press “Refresh”.", "Проверьте, есть ли на карте свободное место, и нажмите «Обновить».");
	} else {
		title = L("No tape", "Плёнка не заправлена");
		text = L("Copy a folder with a book to Audiobooks on the card, then press “Refresh”.",
				 "Скопируйте папку с книгой на карту, в Audiobooks, и нажмите «Обновить».");
	}
	Draw_text(27, title, 64, 621, C_TEXT, LEFT, false);
	Draw_fit(22, text, 64, 660, 896, RGB(0xE3E3E8), LEFT, false);
	Hint h[] = {{"A", L("Refresh", "Обновить"), 0}, {"B", L("Quit", "Выйти"), 0}};
	if (view == AT_SCAN)
		draw_bottom(h + 1, 1);
	else
		draw_bottom(h, 2);
	Deck_setBack(false, 0);
	Draw_blit(Draw_sprite("pinch"), 643 - 16, 524 - 16);
	Deck_draw();
}

// ------------------------------------------------------------------ moving between them
static void go(View v) {
	view = v;
	dirty = true;
}

static void show_row(int* first, int row, int rows, int n) {
	if (row < *first)
		*first = row;
	if (row >= *first + rows)
		*first = row - rows + 1;
	if (*first > n - rows)
		*first = n - rows;
	if (*first < 0)
		*first = 0;
}

static void to_shelf(void) {
	const Book* keep = play.b;
	if (keep) { // what plays is the most recent
		for (int i = 0; i < shelf.n; i++)
			if (shelf.v[i] != keep && shelf.v[i]->recency <= keep->recency)
				shelf.v[i]->recency++;
		play.b->recency = 0;
	}
	Shelf_sort(&shelf, order);
	if (keep)
		sel = Shelf_index(&shelf, keep);
	show_row(&top, sel, ROWS, shelf.n);
	go(shelf.n ? AT_SHELF : AT_EMPTY);
}

static void to_chapters(void) {
	csel = play.ended ? 0 : Play_chapterNow();
	ctop = csel - CROWS / 2 + 1;
	show_row(&ctop, csel, CROWS, play.b->nch);
	go(AT_CHAPTERS);
}

static void scan(void) {
	mkdir(BOOKS_DIR, 0755); // so that there is a place to copy the first book to
	mkdir(STATE_DIR, 0755);
	scan_failed = !Scan_start("./abook", SDCARD_PATH, STATE_DIR);
	go(scan_failed ? AT_EMPTY : AT_SCAN);
}

// up and down with a wrap at the ends, but only on a fresh press: holding the key stops there
static bool step(int* v, int n) {
	int d = PAD_justRepeated(BTN_DOWN) ? 1 : PAD_justRepeated(BTN_UP) ? -1 : 0, to = *v + d;
	if (!d || n < 2)
		return false;
	if (to < 0 || to >= n) {
		if (!PAD_justPressed(BTN_DOWN) && !PAD_justPressed(BTN_UP))
			return false;
		to = to < 0 ? n - 1 : 0;
	}
	*v = to;
	return dirty = true;
}

static void input(void) {
	bool a = PAD_justPressed(BTN_A), b = PAD_justPressed(BTN_B), x = PAD_justPressed(BTN_X), y = PAD_justPressed(BTN_Y);
	bool l = PAD_justPressed(BTN_L1), r = PAD_justPressed(BTN_R1), start = PAD_tappedStart(SDL_GetTicks());
	if (notice[0][0]) {
		if (PAD_anyJustPressed()) {
			notice[0][0] = 0;
			dirty = true;
		}
		return;
	}
	bool ok = true;
	switch (view) {
	case AT_SCAN:
		if (b)
			quit = 1;
		break;
	case AT_EMPTY:
		if (a)
			scan();
		else if (b)
			quit = 1;
		break;
	case AT_SHELF:
		if (step(&sel, shelf.n))
			show_row(&top, sel, ROWS, shelf.n);
		else if (a) {
			ok = Play_open(shelf.v[sel]);
			if (ok)
				go(AT_PLAYER);
		} else if (b)
			quit = 1;
		else if (y) {
			const Book* keep = shelf.v[sel];
			order = (order + 1) % ORDERS;
			Shelf_sort(&shelf, order);
			sel = Shelf_index(&shelf, keep);
			show_row(&top, sel, ROWS, shelf.n);
			save_settings();
			dirty = true;
		}
		break;
	case AT_PLAYER:
		if (a)
			ok = Play_toggle(), dirty = true;
		else if (b)
			to_shelf();
		else if (l || r)
			ok = l ? Play_prev() : Play_next(), dirty = true;
		else if (PAD_justRepeated(BTN_LEFT) || PAD_justRepeated(BTN_RIGHT))
			ok = Play_skip(PAD_justRepeated(BTN_LEFT) ? -30000 : 30000), dirty = true;
		else if (y)
			Play_cycleSpeed(), save_settings(), dirty = true;
		else if (x)
			Play_cycleSleep(), dirty = true;
		else if (start)
			to_chapters();
		break;
	case AT_CHAPTERS:
		if (step(&csel, play.b->nch))
			show_row(&ctop, csel, CROWS, play.b->nch);
		else if (l || r) {
			csel += r ? CROWS : -CROWS;
			csel = csel < 0 ? 0 : csel >= play.b->nch ? play.b->nch - 1 : csel;
			ctop += r ? CROWS : -CROWS;
			show_row(&ctop, csel, CROWS, play.b->nch);
			dirty = true;
		} else if (a) {
			// the current chapter goes on from its place
			ok = csel == Play_chapterNow() && !play.ended ? play.playing || Play_toggle() : Play_chapter(csel, true);
			if (ok)
				go(AT_PLAYER);
		} else if (b || start)
			go(AT_PLAYER);
		break;
	}
	if (!ok)
		say_failed();
}

// The screen is off and the main loop stands still inside PWR_update: once a second it asks whether the
// sound still plays. The sleep timer and the chapters must go on meanwhile.
static uint32_t polled_at;
static int while_dark(void) {
	uint32_t now = SDL_GetTicks();
	Play_poll(&shelf, 0, (int)(now - polled_at));
	polled_at = now;
	return play.playing;
}

// Everything that, when it changes, changes more than the running parts of the player.
static void state_key(char* o, size_t n) {
	char st[64], sl[32];
	top_right(st, sizeof(st));
	int c = play.b ? Play_chapterNow() : 0;
	snprintf(o, n, "%s|%p|%d|%d|%d|%d|%s|%lld", st, (void*)play.b, c, play.playing, play.ended, play.speed, sleep_name(sl, sizeof(sl)),
			 view == AT_CHAPTERS ? Play_pos() / 1000 : view == AT_SHELF && play.b ? left_of(play.b) / 60000 : 0);
}

static void draw(void) {
	switch (view) {
	case AT_SCAN:
	case AT_EMPTY:
		draw_empty();
		break;
	case AT_SHELF:
		draw_shelf();
		break;
	case AT_PLAYER:
		draw_player();
		break;
	case AT_CHAPTERS:
		draw_chapters();
		break;
	}
	draw_notice();
	Draw_dirtyAll();
}

int main(int argc, char* argv[]) {
	if (argc > 1 && !strcmp(argv[1], "--keep"))
		return Play_keeper(argc, argv);
	signal(SIGINT, on_signal);
	signal(SIGTERM, on_signal);
	signal(SIGPIPE, SIG_IGN);

	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	ru = I18N_enabled();
	I18N_pause(); // the texts here are in the right language already

	char self[PATH_MAX] = "";
	if (readlink("/proc/self/exe", self, sizeof(self) - 1) < 0)
		self[0] = 0;
	bool fine = Draw_init(screen, "res", RES_PATH "/font1-cyrillic.ttf") && Deck_init();
	if (!fine)
		fprintf(stderr, "abook: pictures are missing, reinstall the app\n");
	else {
		Play_init("./abook", SDCARD_PATH, STATE_DIR);
		load_settings();
		scan();
	}

	PWR_setScreenOffCheck(while_dark);
	uint32_t drawn_at = 0, last = SDL_GetTicks();
	bool connected = false;
	char key[256] = "", k[256];
	int seen_done = -1;
	while (fine && !quit) {
		GFX_startFrame();
		PAD_poll();
		bool woke = false;
		PWR_update(&woke, &indicator, NULL, NULL);
		if (woke)
			dirty = true;
		uint32_t now = SDL_GetTicks();

		if (view == AT_SCAN) {
			// the first look at a small library is over before a message could be read
			ScanState st = Scan_step(&shelf);
			int done, total;
			Scan_progress(&done, &total);
			if (st == SCAN_FAILED)
				scan_failed = true, go(AT_EMPTY);
			else if (st == SCAN_OK && !shelf.n)
				go(AT_EMPTY);
			else if (st == SCAN_OK) {
				connected = Play_connect(SERVICE);
				polled_at = SDL_GetTicks();
				Play_poll(&shelf, 0, 0);
				to_shelf();
				if (play.playing)
					go(AT_PLAYER);
				if (!connected)
					say_failed();
			} else if (done != seen_done) {
				seen_done = done;
				if (now - drawn_at < 150)
					seen_done = -1;
				else
					dirty = true;
			}
			if (now - last < 300 && st == SCAN_BUSY)
				dirty = false;
		} else if (shelf.n) {
			Play_poll(&shelf, view == AT_PLAYER && play.playing ? 60 : 250, (int)(now - polled_at));
			polled_at = now;
		}
		input();
		if (quit)
			break;

		state_key(k, sizeof(k));
		if (view != AT_SCAN && strcmp(k, key)) {
			snprintf(key, sizeof(key), "%s", k);
			dirty = true;
		}
		float dt = (now - drawn_at) / 1000.f;
		if (dirty) {
			dirty = false;
			drawn_at = now;
			draw();
		} else if (view == AT_PLAYER && !notice[0][0] && now - drawn_at >= FRAME_MS) {
			dt = dt > .1f ? .1f : dt;
			int count;
			const int16_t* v = Play_samples(&count);
			Meters_feed(v, count, play.playing, dt);
			if (play.playing) {
				Deck_turn(dt, Play_speedOf(play.speed));
				Deck_setHeard(play.b->total ? (float)Play_pos() / play.b->total : 0);
				Deck_draw();
			}
			if (play.playing || Meters_moving())
				Meters_draw();
			draw_times(false);
			drawn_at = now;
		}
		if (Draw_present(screen))
			GFX_flip(screen);
		else
			GFX_sync();
	}

	PWR_setScreenOffCheck(NULL);
	Scan_stop();
	if (connected)
		Play_leave(self);
	Deck_quit();
	Draw_quit();
	Shelf_free(&shelf);
	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return fine ? 0 : 1;
}
