// Reader (NX Redux RU), styled after a PocketBook 640 e-reader.
//
// Library: a grid of book covers (taken from EPUB and FB2, drawn for books
// without one) with title, author and progress; L1/R1 sort by recent, title or
// author. Reading: pages or smooth scrolling, an in-book menu (START/SELECT)
// with font, size, line spacing, margins, alignment, page colour (paper,
// white, yellow, sepia, night, black), page turn style, a table of contents
// and "go to". "PocketBook 640" mode imitates an e-ink screen: paper grain,
// 16 shades of grey, a faint ghost of the previous page and a black flash on
// a full refresh every few pages.
#include <dirent.h>
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "caps/caps.h"
#include "i18n.h"
#include "rd_book.h"

#define BOOKS_DIR SDCARD_PATH "/Books"
#define STATE_DIR SHARED_USERDATA_PATH "/reader"
#define POS_FILE STATE_DIR "/positions.txt"
#define CFG_FILE STATE_DIR "/settings2.txt"
#define LIB_FILE STATE_DIR "/library.tsv"
#define COVER_DIR STATE_DIR "/covers"
#define UI_FONT RES_PATH "/font1-cyrillic.ttf"

static SDL_Surface* screen;
static int W, H;
// NX Redux RU: below the panel's lowest backlight the reader darkens the picture itself
// (brightness steps 1-2); every flip goes through here.
static int dim_alpha = 0;
static void rd_flip(SDL_Surface* s) {
	static SDL_Surface *veil = NULL, *keep = NULL;
	if (dim_alpha > 0 && (!veil || veil->w != s->w || veil->h != s->h)) {
		if (veil)
			SDL_FreeSurface(veil);
		if (keep)
			SDL_FreeSurface(keep);
		veil = SDL_CreateRGBSurfaceWithFormat(0, s->w, s->h, 32, SDL_PIXELFORMAT_ARGB8888);
		keep = SDL_CreateRGBSurfaceWithFormat(0, s->w, s->h, s->format->BitsPerPixel, s->format->format);
		if (veil)
			SDL_FillRect(veil, NULL, SDL_MapRGBA(veil->format, 0, 0, 0, 255));
	}
	if (dim_alpha <= 0 || !veil || !keep) {
		GFX_flip(s);
		return;
	}
	// the screen keeps its own pixels (parts of it are redrawn, not all): darken a moment, flip, put back
	SDL_SetSurfaceBlendMode(s, SDL_BLENDMODE_NONE);
	SDL_BlitSurface(s, NULL, keep, NULL);
	SDL_SetSurfaceBlendMode(veil, SDL_BLENDMODE_BLEND);
	SDL_SetSurfaceAlphaMod(veil, (Uint8)dim_alpha);
	SDL_BlitSurface(veil, NULL, s, NULL);
	GFX_flip(s);
	SDL_SetSurfaceBlendMode(keep, SDL_BLENDMODE_NONE);
	SDL_BlitSurface(keep, NULL, s, NULL);
}
static bool ru;
#define L(en, r) (ru ? (r) : (en))
#define S(px) ((px) * H / 768)

// ------------------------------------------------------------------ settings
static const char* FONT_FILES[3][2] = {
	{RES_PATH "/reader/book-serif.ttf", RES_PATH "/reader/book-serif-bold.ttf"},
	{RES_PATH "/reader/book-bitter.ttf", RES_PATH "/reader/book-bitter-bold.ttf"},
	{UI_FONT, UI_FONT},
};
static const int SIZES[] = {18, 20, 22, 24, 26, 28, 30, 33, 36, 40, 44, 48};
#define N_SIZES 12
static const int SPACING[] = {100, 115, 130, 150};
static const int MARGINS[] = {40, 22, 12}; // screen width divided by
typedef struct {
	Uint8 bg[3], fg[3], dim[3];
} Scheme;
static const Scheme SCHEMES[] = {
	{{0xE9, 0xE7, 0xE1}, {0x22, 0x22, 0x22}, {0x7A, 0x79, 0x74}}, // paper
	{{0xFF, 0xFF, 0xFF}, {0x10, 0x10, 0x10}, {0x88, 0x88, 0x88}}, // white
	{{0xFA, 0xF0, 0xC4}, {0x2A, 0x24, 0x18}, {0x9A, 0x8F, 0x70}}, // yellow
	{{0xF1, 0xE3, 0xC6}, {0x4A, 0x38, 0x26}, {0x9C, 0x85, 0x66}}, // sepia
	{{0x1E, 0x1E, 0x1E}, {0xC9, 0xC9, 0xC9}, {0x6E, 0x6E, 0x6E}}, // night
	{{0x00, 0x00, 0x00}, {0xB8, 0xB8, 0xB8}, {0x5A, 0x5A, 0x5A}}, // black
};
#define N_SCHEMES 6

static struct {
	int font, size, spacing, margins, justify, scheme, scroll, turn, eink, refresh, sort;
	int bright; // NX Redux RU: the reader's own screen brightness 0-10, -1 = as in the system
} cfg = {0, 5, 1, 1, 1, 0, 0, 1, 0, 1, 0, -1};
static const int REFRESH[] = {1, 3, 5, 10};

#define CLAMP(v, lo, hi) ((v) < (lo) ? (lo) : (v) > (hi) ? (hi) : (v))
static void load_cfg(void) {
	FILE* f = fopen(CFG_FILE, "r");
	if (f) {
		char k[32];
		int v;
		while (fscanf(f, "%31s %d", k, &v) == 2) {
#define K(name)              \
	if (!strcmp(k, #name)) \
		cfg.name = v;
			K(font) K(size) K(spacing) K(margins) K(justify) K(scheme) K(scroll) K(turn) K(eink) K(refresh) K(sort) K(bright)
#undef K
		}
		fclose(f);
	}
	cfg.font = CLAMP(cfg.font, 0, 2);
	cfg.size = CLAMP(cfg.size, 0, N_SIZES - 1);
	cfg.spacing = CLAMP(cfg.spacing, 0, 3);
	cfg.margins = CLAMP(cfg.margins, 0, 2);
	cfg.justify = CLAMP(cfg.justify, 0, 1);
	cfg.scheme = CLAMP(cfg.scheme, 0, N_SCHEMES - 1);
	cfg.scroll = CLAMP(cfg.scroll, 0, 1);
	cfg.turn = CLAMP(cfg.turn, 0, 2);
	cfg.eink = CLAMP(cfg.eink, 0, 1);
	cfg.refresh = CLAMP(cfg.refresh, 0, 3);
	cfg.sort = CLAMP(cfg.sort, 0, 2);
	cfg.bright = CLAMP(cfg.bright, -1, 12);
}
static void save_cfg(void) {
	mkdir(STATE_DIR, 0755);
	FILE* f = fopen(CFG_FILE, "w");
	if (!f)
		return;
	fprintf(f, "font %d\nsize %d\nspacing %d\nmargins %d\njustify %d\nscheme %d\nscroll %d\nturn %d\neink %d\nrefresh %d\nsort %d\nbright %d\n",
			cfg.font, cfg.size, cfg.spacing, cfg.margins, cfg.justify, cfg.scheme, cfg.scroll, cfg.turn, cfg.eink,
			cfg.refresh, cfg.sort, cfg.bright);
	fclose(f);
}

// positions: "<offset> <percent>\t<path>", most recently read first
static long pos_get(const char* path, int* pct, int* rank) {
	FILE* f = fopen(POS_FILE, "r");
	long off = 0;
	if (pct)
		*pct = -1;
	if (rank)
		*rank = 1 << 30;
	if (!f)
		return 0;
	char line[1200];
	for (int i = 0; fgets(line, sizeof(line), f); i++) {
		line[strcspn(line, "\r\n")] = 0;
		char* tab = strchr(line, '\t');
		if (tab && !strcmp(tab + 1, path)) {
			int p = 0;
			sscanf(line, "%ld %d", &off, &p);
			if (pct)
				*pct = p;
			if (rank)
				*rank = i;
			break;
		}
	}
	fclose(f);
	return off;
}
static void pos_set(const char* path, long off, int pct) {
	mkdir(STATE_DIR, 0755);
	char** keep = calloc(500, sizeof(char*));
	int n = 0;
	FILE* f = fopen(POS_FILE, "r");
	if (f && keep) {
		char line[1200];
		while (fgets(line, sizeof(line), f) && n < 499) {
			line[strcspn(line, "\r\n")] = 0;
			char* tab = strchr(line, '\t');
			if (tab && strcmp(tab + 1, path))
				keep[n++] = strdup(line);
		}
	}
	if (f)
		fclose(f);
	f = fopen(POS_FILE ".tmp", "w");
	if (f) {
		fprintf(f, "%ld %d\t%s\n", off, pct, path);
		for (int i = 0; i < n; i++)
			fprintf(f, "%s\n", keep[i]);
		fclose(f);
		rename(POS_FILE ".tmp", POS_FILE);
	}
	for (int i = 0; i < n; i++)
		free(keep[i]);
	free(keep);
}

// ------------------------------------------------------------------ drawing helpers
static TTF_Font* ui_font(int px) {
	static TTF_Font* cache[16];
	static int sizes[16];
	for (int i = 0; i < 16; i++)
		if (cache[i] && sizes[i] == px)
			return cache[i];
	for (int i = 0; i < 16; i++)
		if (!cache[i]) {
			cache[i] = TTF_OpenFont(UI_FONT, px);
			sizes[i] = px;
			return cache[i];
		}
	return cache[0];
}
static SDL_Color col(const Uint8* c) { return (SDL_Color){c[0], c[1], c[2], 255}; }
static Uint32 map(SDL_Surface* s, const Uint8* c) { return SDL_MapRGB(s->format, c[0], c[1], c[2]); }
static SDL_Surface* new_surface(int w, int h) {
	return SDL_CreateRGBSurfaceWithFormat(0, w > 0 ? w : 1, h > 0 ? h : 1, 32, SDL_PIXELFORMAT_ARGB8888);
}
static void fill(SDL_Surface* s, int x, int y, int w, int h, Uint8 r, Uint8 g, Uint8 b) {
	SDL_FillRect(s, &(SDL_Rect){x, y, w, h}, SDL_MapRGB(s->format, r, g, b));
}

// Text, cut with "…" to fit max_w. align: 0 left, 1 centre, 2 right (x is the anchor). Returns its width.
static int draw_text(SDL_Surface* dst, TTF_Font* f, const char* s, int x, int y, int max_w, SDL_Color c, int align) {
	if (!f || !s || !*s)
		return 0;
	char buf[600];
	snprintf(buf, sizeof(buf), "%s", s);
	int w = 0;
	TTF_SizeUTF8(f, buf, &w, NULL);
	if (max_w > 0 && w > max_w) {
		size_t n = strlen(buf);
		while (n > 0) {
			n--;
			while (n > 0 && ((unsigned char)buf[n] & 0xC0) == 0x80)
				n--;
			snprintf(buf + n, sizeof(buf) - n, "…");
			TTF_SizeUTF8(f, buf, &w, NULL);
			if (w <= max_w)
				break;
		}
	}
	SDL_Surface* t = TTF_RenderUTF8_Blended(f, buf, c);
	if (!t)
		return 0;
	int dx = align == 1 ? x - t->w / 2 : align == 2 ? x - t->w : x;
	SDL_BlitSurface(t, NULL, dst, &(SDL_Rect){dx, y, 0, 0});
	w = t->w;
	SDL_FreeSurface(t);
	return w;
}
// Word-wrapped text, at most max_lines (the last one cut with "…"). Returns the height used.
static int draw_wrapped(SDL_Surface* dst, TTF_Font* f, const char* s, int x, int y, int w, int max_lines, SDL_Color c,
						bool centre) {
	if (!f || !s)
		return 0;
	int lh = TTF_FontLineSkip(f), lines = 0;
	const char* p = s;
	while (*p && lines < max_lines) {
		while (*p == ' ')
			p++;
		const char* best = NULL;
		const char* q = p;
		while (1) {
			const char* e = q;
			while (*e && *e != ' ')
				e++;
			char buf[600];
			snprintf(buf, sizeof(buf), "%.*s", (int)(e - p), p);
			int tw = 0;
			TTF_SizeUTF8(f, buf, &tw, NULL);
			if (tw > w && best)
				break;
			best = e;
			if (!*e || tw > w)
				break;
			q = e + 1;
		}
		char line[600];
		bool last = lines == max_lines - 1;
		snprintf(line, sizeof(line), "%.*s", (int)((last ? p + strlen(p) : best) - p), p);
		draw_text(dst, f, line, centre ? x + w / 2 : x, y + lines * lh, w, c, centre ? 1 : 0);
		lines++;
		if (last)
			break;
		p = best;
	}
	return lines * lh;
}

// Area-average downscale (box filter) of an ARGB8888 surface.
static SDL_Surface* downscale(SDL_Surface* src, int dw, int dh) {
	SDL_Surface* s = SDL_ConvertSurfaceFormat(src, SDL_PIXELFORMAT_ARGB8888, 0);
	SDL_Surface* d = new_surface(dw, dh);
	if (!s || !d) {
		if (s)
			SDL_FreeSurface(s);
		return d;
	}
	SDL_LockSurface(s);
	for (int y = 0; y < dh; y++) {
		int y0 = y * s->h / dh, y1 = (y + 1) * s->h / dh;
		if (y1 <= y0)
			y1 = y0 + 1;
		Uint32* out = (Uint32*)((Uint8*)d->pixels + y * d->pitch);
		for (int x = 0; x < dw; x++) {
			int x0 = x * s->w / dw, x1 = (x + 1) * s->w / dw;
			if (x1 <= x0)
				x1 = x0 + 1;
			unsigned r = 0, g = 0, b = 0, n = 0;
			for (int yy = y0; yy < y1 && yy < s->h; yy++) {
				Uint32* in = (Uint32*)((Uint8*)s->pixels + yy * s->pitch);
				for (int xx = x0; xx < x1 && xx < s->w; xx++) {
					Uint32 p = in[xx];
					r += (p >> 16) & 255, g += (p >> 8) & 255, b += p & 255, n++;
				}
			}
			if (!n)
				n = 1;
			out[x] = 0xFF000000u | (r / n) << 16 | (g / n) << 8 | (b / n);
		}
	}
	SDL_UnlockSurface(s);
	SDL_FreeSurface(s);
	return d;
}

static void status_icons(SDL_Surface* dst, int right, int y, SDL_Color c, TTF_Font* f) {
	char clock[16], bat[16];
	time_t t = time(NULL);
	struct tm* tm = localtime(&t);
	strftime(clock, sizeof(clock), "%H:%M", tm);
	int charging = 0, charge = 0;
	PLAT_getBatteryStatusFine(&charging, &charge);
	snprintf(bat, sizeof(bat), "%s%d%%", charging ? "+" : "", charge);
	int bw = draw_text(dst, f, bat, right, y, 0, c, 2);
	draw_text(dst, f, clock, right - bw - S(18), y, 0, c, 2);
}

// ------------------------------------------------------------------ layout
typedef struct {
	uint32_t off, len;
	int32_t y; // top of the line in the whole-book column
	uint8_t head, para_end, first, h;
} Line;
typedef struct {
	Line* l;
	int n, cap;
	int total_h;
} Lines;
static void line_add(Lines* ls, uint32_t off, uint32_t len, int head, int pe, int first) {
	if (ls->n == ls->cap) {
		ls->cap = ls->cap ? ls->cap * 2 : 4096;
		ls->l = realloc(ls->l, (size_t)ls->cap * sizeof(Line));
	}
	ls->l[ls->n++] = (Line){off, len, 0, (uint8_t)head, (uint8_t)pe, (uint8_t)first, 0};
}
static int text_w(TTF_Font* f, const char* s, size_t n) {
	char buf[1024];
	if (n >= sizeof(buf))
		n = sizeof(buf) - 1;
	memcpy(buf, s, n);
	buf[n] = 0;
	int w = 0;
	TTF_SizeUTF8(f, buf, &w, NULL);
	return w;
}
static size_t utf8_back(const char* s, size_t i) {
	while (i > 0 && ((unsigned char)s[i - 1] & 0xC0) == 0x80)
		i--;
	return i > 0 ? i - 1 : 0;
}

typedef struct {
	RdBook b;
	char path[1024];
	TTF_Font *f, *fh;
	int margin, indent, width, lh, hlh, gap;
	int top_y, area_h; // where the text column sits on screen
	int status_h;
	Lines ls;
	int* page_line; // first line of each page
	int pages;
} Doc;

// Greedy word wrap of [from, to); progress() now and then.
static void layout_range(Doc* d, size_t from, size_t to, Lines* out, void (*progress)(int)) {
	const char* t = d->b.text;
	out->n = 0;
	size_t p = from;
	int space_w = text_w(d->f, " ", 1);
	while (p < to) {
		size_t e = p;
		while (e < to && t[e] != '\n')
			e++;
		int head = t[p] == RD_HEAD;
		size_t s = p + (head ? 1 : 0);
		TTF_Font* font = head ? d->fh : d->f;
		while (s < e && t[s] == ' ')
			s++;
		if (s >= e) {
			line_add(out, (uint32_t)s, 0, 0, 1, 0);
		} else {
			size_t ls = s;
			int first = !head;
			int width = d->width - (first ? d->indent : 0);
			int lw = 0;
			size_t i = s;
			while (i < e) {
				size_t ws = i;
				while (i < e && t[i] != ' ')
					i++;
				int ww = text_w(font, t + ws, i - ws);
				int add = (lw ? space_w : 0) + ww;
				if (lw && lw + add > width) {
					line_add(out, (uint32_t)ls, (uint32_t)(ws - 1 - ls), head, 0, first);
					first = 0;
					width = d->width;
					ls = ws;
					lw = ww;
				} else
					lw += add;
				while (lw > width && i - ls > 1) {
					size_t cut = i;
					while (cut > ls + 1 && text_w(font, t + ls, cut - ls) > width)
						cut = utf8_back(t, cut);
					line_add(out, (uint32_t)ls, (uint32_t)(cut - ls), head, 0, first);
					first = 0;
					width = d->width;
					ls = cut;
					lw = text_w(font, t + ls, i - ls);
				}
				if (i < e)
					i++;
			}
			line_add(out, (uint32_t)ls, (uint32_t)(e - ls), head, 1, first);
		}
		p = e + 1;
		if (progress && (out->n & 255) == 0)
			progress((int)((p - from) * 100 / (to - from ? to - from : 1)));
	}
	// heights and positions; pages break before a line that would not fit
	int y = 0;
	for (int i = 0; i < out->n; i++) {
		Line* l = &out->l[i];
		l->h = (uint8_t)(l->len == 0 && !l->head ? d->gap : l->head ? d->hlh : d->lh);
		l->y = y;
		y += l->h;
	}
	out->total_h = y;
}

static void paginate(Doc* d) {
	free(d->page_line);
	d->page_line = malloc(sizeof(int) * (size_t)(d->ls.n + 1));
	d->pages = 0;
	int i = 0;
	while (i < d->ls.n) {
		// a page never starts with a blank line
		while (i < d->ls.n - 1 && d->ls.l[i].len == 0 && !d->ls.l[i].head)
			i++;
		d->page_line[d->pages++] = i;
		int y0 = d->ls.l[i].y, j = i;
		while (j < d->ls.n && d->ls.l[j].y + d->ls.l[j].h - y0 <= d->area_h)
			j++;
		// a heading at the bottom of a page goes to the next one
		if (j > i + 1 && j < d->ls.n && d->ls.l[j - 1].head)
			j--;
		i = j > i ? j : i + 1;
	}
	if (!d->pages)
		d->page_line[d->pages++] = 0;
}
static int page_of_line(Doc* d, int line) {
	int lo = 0, hi = d->pages - 1;
	while (lo < hi) {
		int mid = (lo + hi + 1) / 2;
		if (d->page_line[mid] <= line)
			lo = mid;
		else
			hi = mid - 1;
	}
	return lo;
}
static int line_of_off(Doc* d, long off) {
	int lo = 0, hi = d->ls.n - 1;
	while (lo < hi) {
		int mid = (lo + hi + 1) / 2;
		if ((long)d->ls.l[mid].off <= off)
			lo = mid;
		else
			hi = mid - 1;
	}
	return lo < 0 ? 0 : lo;
}
static int line_at_y(Doc* d, int y) {
	int lo = 0, hi = d->ls.n - 1;
	while (lo < hi) {
		int mid = (lo + hi + 1) / 2;
		if (d->ls.l[mid].y <= y)
			lo = mid;
		else
			hi = mid - 1;
	}
	return lo < 0 ? 0 : lo;
}

static bool open_fonts(Doc* d) {
	if (d->f)
		TTF_CloseFont(d->f);
	if (d->fh)
		TTF_CloseFont(d->fh);
	int px = S(SIZES[cfg.size]);
	d->f = TTF_OpenFont(FONT_FILES[cfg.font][0], px);
	d->fh = TTF_OpenFont(FONT_FILES[cfg.font][1], px * 6 / 5);
	if (!d->f) // the book fonts are missing: fall back to the interface font
		d->f = TTF_OpenFont(UI_FONT, px);
	if (!d->fh)
		d->fh = TTF_OpenFont(UI_FONT, px * 6 / 5);
	if (!d->f || !d->fh)
		return false;
	d->margin = W / MARGINS[cfg.margins];
	d->indent = px * 3 / 2;
	d->width = W - d->margin * 2;
	d->lh = TTF_FontLineSkip(d->f) * SPACING[cfg.spacing] / 100;
	d->hlh = TTF_FontLineSkip(d->fh) * (SPACING[cfg.spacing] + 25) / 100;
	d->gap = d->lh / 2;
	d->status_h = S(34);
	d->top_y = d->margin * 2 / 3 > S(14) ? d->margin * 2 / 3 : S(14);
	d->area_h = H - d->top_y - d->status_h - S(8);
	return true;
}

// ------------------------------------------------------------------ page rendering
static SDL_Surface* paper; // background with e-ink grain, rebuilt when the colour changes
static int paper_for = -1;

static const Uint8* scheme_c(int which) { // 0 bg, 1 fg, 2 dim — greyed in e-ink mode
	static Uint8 g[3][3];
	const Uint8* c = which == 0 ? SCHEMES[cfg.scheme].bg : which == 1 ? SCHEMES[cfg.scheme].fg : SCHEMES[cfg.scheme].dim;
	if (!cfg.eink)
		return c;
	int v = (c[0] * 30 + c[1] * 59 + c[2] * 11) / 100;
	g[which][0] = g[which][1] = g[which][2] = (Uint8)v;
	return g[which];
}
static void build_paper(void) {
	int key = cfg.scheme * 2 + cfg.eink;
	if (paper && paper_for == key)
		return;
	if (paper)
		SDL_FreeSurface(paper);
	paper = new_surface(W, H);
	paper_for = key;
	const Uint8* bg = scheme_c(0);
	SDL_FillRect(paper, NULL, SDL_MapRGB(paper->format, bg[0], bg[1], bg[2]));
	if (!cfg.eink)
		return;
	// e-ink paper: fine grain plus a soft, uneven cloudiness
	SDL_LockSurface(paper);
	unsigned seed = 12345;
	float cloud[33][25];
	for (int y = 0; y < 25; y++)
		for (int x = 0; x < 33; x++) {
			seed = seed * 1103515245u + 12345u;
			cloud[x][y] = ((seed >> 16) & 255) / 255.0f - 0.5f;
		}
	for (int y = 0; y < H; y++) {
		Uint32* row = (Uint32*)((Uint8*)paper->pixels + y * paper->pitch);
		float fy = (float)y / H * 24;
		int cy = (int)fy;
		float ty = fy - cy;
		for (int x = 0; x < W; x++) {
			float fx = (float)x / W * 32;
			int cx = (int)fx;
			float tx = fx - cx;
			float c = cloud[cx][cy] * (1 - tx) * (1 - ty) + cloud[cx + 1][cy] * tx * (1 - ty) +
					  cloud[cx][cy + 1] * (1 - tx) * ty + cloud[cx + 1][cy + 1] * tx * ty;
			seed = seed * 1103515245u + 12345u;
			int n = (int)((seed >> 16) % 9) - 4 + (int)(c * 6);
			int v = CLAMP(bg[0] + n, 0, 255);
			row[x] = 0xFF000000u | (Uint32)v << 16 | (Uint32)v << 8 | (Uint32)v;
		}
	}
	SDL_UnlockSurface(paper);
}
// 16 levels of grey, like the PocketBook 640's E Ink Pearl panel.
static void posterize(SDL_Surface* s) {
	SDL_LockSurface(s);
	for (int y = 0; y < s->h; y++) {
		Uint32* row = (Uint32*)((Uint8*)s->pixels + y * s->pitch);
		for (int x = 0; x < s->w; x++) {
			Uint32 p = row[x];
			int v = (((p >> 16) & 255) * 30 + ((p >> 8) & 255) * 59 + (p & 255) * 11) / 100;
			v = (v * 15 + 127) / 255 * 17;
			row[x] = 0xFF000000u | (Uint32)v << 16 | (Uint32)v << 8 | (Uint32)v;
		}
	}
	SDL_UnlockSurface(s);
}

// Rendered lines, kept for smooth scrolling.
static SDL_Surface** lcache;
static int lcache_n;
static int* lcache_ring;
static int lcache_pos;
#define LCACHE_MAX 240
static void lcache_reset(int n) {
	if (lcache) {
		for (int i = 0; i < lcache_n; i++)
			if (lcache[i])
				SDL_FreeSurface(lcache[i]);
		free(lcache);
	}
	free(lcache_ring);
	lcache_n = n;
	lcache = calloc((size_t)(n ? n : 1), sizeof(SDL_Surface*));
	lcache_ring = malloc(sizeof(int) * LCACHE_MAX);
	for (int i = 0; i < LCACHE_MAX; i++)
		lcache_ring[i] = -1;
	lcache_pos = 0;
}

// One line, justified when it should be: the line is drawn once and its words
// are moved apart, so it costs a single text render.
static SDL_Surface* render_line(Doc* d, int i) {
	if (i < 0 || i >= d->ls.n)
		return NULL;
	if (lcache && i < lcache_n && lcache[i])
		return lcache[i];
	Line* ln = &d->ls.l[i];
	if (!ln->len)
		return NULL;
	char buf[1024];
	size_t n = ln->len < sizeof(buf) - 1 ? ln->len : sizeof(buf) - 1;
	memcpy(buf, d->b.text + ln->off, n);
	buf[n] = 0;
	TTF_Font* f = ln->head ? d->fh : d->f;
	SDL_Surface* t = TTF_RenderUTF8_Blended(f, buf, col(scheme_c(1)));
	if (!t)
		return NULL;
	int avail = d->width - (ln->first ? d->indent : 0);
	int gaps = 0;
	for (size_t k = 0; k < n; k++)
		if (buf[k] == ' ')
			gaps++;
	if (cfg.justify && !ln->head && !ln->para_end && gaps > 0 && t->w < avail && t->w > avail * 3 / 4) {
		SDL_Surface* j = new_surface(avail, t->h);
		SDL_FillRect(j, NULL, 0);
		SDL_SetSurfaceBlendMode(t, SDL_BLENDMODE_NONE);
		int extra = avail - t->w, done = 0, g = 0, from_x = 0;
		size_t ws = 0;
		for (size_t k = 0; k <= n; k++) {
			if (k < n && buf[k] != ' ')
				continue;
			// word [ws, k): its pixels run from from_x to the start of the next word
			int to_x = k < n ? text_w(f, buf, k + 1) : t->w;
			int shift = gaps ? extra * g / gaps : 0;
			(void)done;
			SDL_BlitSurface(t, &(SDL_Rect){from_x, 0, to_x - from_x, t->h}, j, &(SDL_Rect){from_x + shift, 0, 0, 0});
			from_x = to_x;
			g++;
			ws = k + 1;
		}
		(void)ws;
		SDL_FreeSurface(t);
		t = j;
	}
	if (lcache && i < lcache_n) {
		int old = lcache_ring[lcache_pos];
		if (old >= 0 && old < lcache_n && lcache[old]) {
			SDL_FreeSurface(lcache[old]);
			lcache[old] = NULL;
		}
		lcache_ring[lcache_pos] = i;
		lcache_pos = (lcache_pos + 1) % LCACHE_MAX;
		lcache[i] = t;
	}
	return t;
}
static void blit_line(Doc* d, SDL_Surface* dst, int i, int y) {
	SDL_Surface* s = render_line(d, i);
	if (!s)
		return;
	Line* ln = &d->ls.l[i];
	int x = ln->head ? (W - s->w) / 2 : d->margin + (ln->first ? d->indent : 0);
	int yy = y + (ln->head ? (d->hlh - s->h) / 2 : 0);
	SDL_BlitSurface(s, NULL, dst, &(SDL_Rect){x, yy, 0, 0});
}

static void draw_status(Doc* d, SDL_Surface* dst, int page, int pages, int pct) {
	TTF_Font* sf = ui_font(S(17));
	const Uint8* dm = scheme_c(2);
	const Uint8* fg = scheme_c(1);
	int y = H - d->status_h;
	// progress line across the page, like the reader's top bar on a PocketBook
	int lx = d->margin, lw = W - d->margin * 2;
	fill(dst, lx, y, lw, S(2) > 0 ? S(2) : 1, dm[0], dm[1], dm[2]);
	fill(dst, lx, y, lw * pct / 100, S(2) > 0 ? S(2) : 1, fg[0], fg[1], fg[2]);
	int ty = y + (d->status_h - TTF_FontHeight(sf)) / 2 + S(1);
	char mid[64];
	snprintf(mid, sizeof(mid), L("%d of %d", "%d из %d"), page + 1, pages);
	draw_text(dst, sf, mid, W / 2, ty, 0, col(dm), 1);
	draw_text(dst, sf, d->b.title, lx, ty, W / 2 - lx - S(80), col(dm), 0);
	status_icons(dst, W - d->margin, ty, col(dm), sf);
}

// A whole page into an ARGB surface.
static void compose_page(Doc* d, SDL_Surface* dst, int page) {
	build_paper();
	SDL_BlitSurface(paper, NULL, dst, NULL);
	if (page < 0 || page >= d->pages)
		return;
	int first = d->page_line[page];
	int last = page + 1 < d->pages ? d->page_line[page + 1] : d->ls.n;
	int y0 = d->ls.l[first].y;
	for (int i = first; i < last; i++)
		blit_line(d, dst, i, d->top_y + d->ls.l[i].y - y0);
	draw_status(d, dst, page, d->pages, d->pages > 1 ? page * 100 / (d->pages - 1) : 100);
	if (cfg.eink)
		posterize(dst);
}

// ------------------------------------------------------------------ page turns
static SDL_Surface *cur_pg, *next_pg, *ghost;
static int since_refresh;

static void present(SDL_Surface* s) {
	SDL_BlitSurface(s, NULL, screen, NULL);
	rd_flip(screen);
}
static float ease(float t) { return 1 - (1 - t) * (1 - t) * (1 - t); }

// Shows `to` (already composed). dir: +1 forward, -1 back, 0 no animation.
static void show_page(SDL_Surface* from, SDL_Surface* to, int dir) {
	if (cfg.eink) {
		// e-ink: a full refresh (black flash) every few pages, otherwise a quick
		// stepped partial update that leaves a faint ghost of the old page
		since_refresh++;
		bool full = dir == 0 || since_refresh >= REFRESH[cfg.refresh];
		if (full) {
			since_refresh = 0;
			if (dir) {
				SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0x10, 0x10, 0x10));
				rd_flip(screen);
				SDL_Delay(90);
				SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0xF4, 0xF4, 0xF4));
				rd_flip(screen);
				SDL_Delay(50);
			}
			if (ghost)
				SDL_FreeSurface(ghost);
			ghost = NULL;
			present(to);
		} else {
			SDL_Surface* out = new_surface(W, H);
			SDL_BlitSurface(to, NULL, out, NULL);
			SDL_Surface* old = ghost ? ghost : from;
			if (old) {
				SDL_SetSurfaceBlendMode(old, SDL_BLENDMODE_BLEND);
				SDL_SetSurfaceAlphaMod(old, 22);
				SDL_BlitSurface(old, NULL, out, NULL);
				SDL_SetSurfaceAlphaMod(old, 255);
			}
			for (int k = 1; k <= 2 && from; k++) {
				SDL_Surface* mix = new_surface(W, H);
				SDL_BlitSurface(from, NULL, mix, NULL);
				SDL_SetSurfaceBlendMode(out, SDL_BLENDMODE_BLEND);
				SDL_SetSurfaceAlphaMod(out, (Uint8)(k * 85));
				SDL_BlitSurface(out, NULL, mix, NULL);
				SDL_SetSurfaceAlphaMod(out, 255);
				posterize(mix);
				present(mix);
				SDL_FreeSurface(mix);
				SDL_Delay(35);
			}
			present(out);
			if (ghost)
				SDL_FreeSurface(ghost);
			ghost = out;
		}
		return;
	}
	if (dir == 0 || cfg.turn == 0 || !from) {
		present(to);
		return;
	}
	if (cfg.turn == 1) { // slide
		const int frames = 16;
		for (int k = 1; k <= frames; k++) {
			int off = (int)(W * ease((float)k / frames));
			SDL_Rect a = {dir > 0 ? -off : off, 0, 0, 0}, b = {dir > 0 ? W - off : off - W, 0, 0, 0};
			SDL_BlitSurface(from, NULL, screen, &a);
			SDL_BlitSurface(to, NULL, screen, &b);
			rd_flip(screen);
		}
		return;
	}
	// cfg.turn == 2: e-ink style flash without the rest of the e-ink look
	SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0x10, 0x10, 0x10));
	rd_flip(screen);
	SDL_Delay(70);
	present(to);
}

// ------------------------------------------------------------------ key hints with button icons (NX Redux RU)
// spec "a:read|l1,r1:sort": the console's button icons (res/buttons), then the text. align 0 left, 1 centre,
// 2 right of x. dark: white icons for a dark background. Returns the width.
static int hints_pass(SDL_Surface* dst, const char* spec, int cx, int y, bool dark, SDL_Color c) {
	TTF_Font* f = ui_font(S(18));
	int ih = S(26), gap = S(6), sep = S(26), total = 0, items = 0;
	char buf[256];
	snprintf(buf, sizeof(buf), "%s", spec);
	char* save1;
	for (char* item = strtok_r(buf, "|", &save1); item; item = strtok_r(NULL, "|", &save1)) {
		char* colon = strchr(item, ':');
		if (!colon)
			continue;
		*colon = 0;
		if (items++)
			total += sep;
		char* save2;
		for (char* ic = strtok_r(item, ",", &save2); ic; ic = strtok_r(NULL, ",", &save2)) {
			SDL_Surface* s = GFX_buttonIcon(ic, ih, dark ? 0 : 1);
			if (!s)
				continue;
			if (dst)
				SDL_BlitSurface(s, NULL, dst, &(SDL_Rect){cx + total, y, 0, 0});
			total += s->w + gap;
		}
		int tw = 0;
		TTF_SizeUTF8(f, colon + 1, &tw, NULL);
		if (dst)
			draw_text(dst, f, colon + 1, cx + total, y + (ih - TTF_FontHeight(f)) / 2, 0, c, 0);
		total += tw;
	}
	return total;
}
static int draw_hints(SDL_Surface* dst, const char* spec, int x, int y, int align, bool dark, SDL_Color c) {
	int w = hints_pass(NULL, spec, 0, 0, dark, c);
	if (dst)
		hints_pass(dst, spec, align == 1 ? x - w / 2 : align == 2 ? x - w : x, y, dark, c);
	return w;
}

// ------------------------------------------------------------------ brightness (NX Redux RU)
// The reader keeps its own backlight level: set while the reader is open (and again
// after sleep), the system level comes back on exit. The system setting is not changed.
// The reader's own scale, 12 even steps (even to the eye: each about 1.8x the last): 12 is the panel's
// brightest, 3 its dimmest backlight, and 2 and 1 go darker still by darkening the picture itself.
#define BRIGHT_MAX 12
static int bright_raw(int lvl) {
	static const int raw[BRIGHT_MAX + 1] = {0, 1, 1, 1, 2, 3, 6, 12, 22, 40, 75, 138, 255};
	return raw[CLAMP(lvl, 1, BRIGHT_MAX)];
}
static int bright_dim(int lvl) { // alpha of the black veil
	return lvl <= 1 ? 140 : lvl == 2 ? 80 : 0;
}
static int sys_level(void) { // the system brightness on the reader's scale (nearest step)
	int want = scaleBrightness(GetBrightness()), best = 3;
	for (int l = 3; l <= BRIGHT_MAX; l++)
		if (abs(bright_raw(l) - want) < abs(bright_raw(best) - want))
			best = l;
	return best;
}
static void apply_brightness(void) {
	if (cfg.bright > 0) {
		SetRawBrightness(bright_raw(cfg.bright));
		dim_alpha = bright_dim(cfg.bright);
	} else {
		SetRawBrightness(scaleBrightness(GetBrightness()));
		dim_alpha = 0;
	}
}
static void restore_brightness(void) {
	dim_alpha = 0;
	SetRawBrightness(scaleBrightness(GetBrightness()));
}
static void bright_text(char* out, int sz) {
	if (cfg.bright <= 0)
		snprintf(out, (size_t)sz, "%s", L("As in system", "Как в системе"));
	else
		snprintf(out, (size_t)sz, "%d / %d", cfg.bright, BRIGHT_MAX);
}
static void bright_step(int dx) {
	int v = cfg.bright > 0 ? cfg.bright : sys_level();
	cfg.bright = CLAMP(v + dx, 1, BRIGHT_MAX);
	apply_brightness();
}

// ------------------------------------------------------------------ controls (NX Redux RU)
// Button icons (res/buttons/black) and what they do, with the brightness on top.
static void keys_row(int x, int y, int h, const char* icons, const char* text, SDL_Color c) {
	char buf[96];
	snprintf(buf, sizeof(buf), "%s", icons);
	int ix = x;
	for (char* t = strtok(buf, ","); t; t = strtok(NULL, ",")) {
		SDL_Surface* ic = GFX_buttonIcon(t, h, 1);
		if (ic) {
			SDL_BlitSurface(ic, NULL, screen, &(SDL_Rect){ix, y, 0, 0});
			ix += ic->w + S(6);
		}
	}
	TTF_Font* f = ui_font(S(20));
	draw_text(screen, f, text, x + S(170), y + (h - TTF_FontHeight(f)) / 2, W - x - S(200), c, 0);
}
static void keys_screen(bool in_book) {
	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, apply_brightness);
		if (PAD_justPressed(BTN_B) || PAD_justPressed(BTN_START) || PAD_justPressed(BTN_A))
			break;
		int dx = PAD_justRepeated(BTN_RIGHT) ? 1 : PAD_justRepeated(BTN_LEFT) ? -1 : 0;
		if (dx) {
			bright_step(dx);
			save_cfg();
			dirty = true;
		} else if (PAD_justPressed(BTN_X)) { // back to the system level
			cfg.bright = -1;
			apply_brightness();
			save_cfg();
			dirty = true;
		}
		if (!dirty) {
			GFX_sync();
			continue;
		}
		dirty = false;
		SDL_Color ink = {0x1A, 0x1A, 0x1A, 255}, grey = {0x70, 0x70, 0x6C, 255};
		SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0xF7, 0xF6, 0xF2));
		int pad = S(28), ih = S(30), rh = S(42);
		draw_text(screen, ui_font(S(30)), L("Controls and brightness", "Управление и яркость"), pad, S(18), 0, ink, 0);
		SDL_FillRect(screen, &(SDL_Rect){pad, S(66), W - pad * 2, S(2)}, SDL_MapRGB(screen->format, 0x20, 0x20, 0x20));
		// brightness bar
		char bv[64];
		bright_text(bv, sizeof(bv));
		int y = S(80);
		draw_text(screen, ui_font(S(22)), L("Reader brightness", "Яркость читалки"), pad, y, 0, ink, 0);
		draw_text(screen, ui_font(S(22)), bv, W - pad, y, 0, ink, 2);
		int bx = pad, bw = W - pad * 2, by = y + S(34), lvl = cfg.bright > 0 ? cfg.bright : sys_level();
		SDL_FillRect(screen, &(SDL_Rect){bx, by, bw, S(8)}, SDL_MapRGB(screen->format, 0xD0, 0xCF, 0xCA));
		SDL_FillRect(screen, &(SDL_Rect){bx, by, bw * lvl / BRIGHT_MAX, S(8)}, SDL_MapRGB(screen->format, 0x22, 0x22, 0x22));
		y = by + S(26);
		if (in_book) {
			keys_row(pad, y, ih, "a,r1,dpad_right", L("next page", "следующая страница"), ink), y += rh;
			keys_row(pad, y, ih, "l1,dpad_left", L("previous page", "предыдущая страница"), ink), y += rh;
			keys_row(pad, y, ih, "dpad_updown", L("page (in scrolling mode: hold to scroll)", "страница (в режиме прокрутки — держать)"), ink), y += rh;
			keys_row(pad, y, ih, "l2,r2", L("10 pages back / forward", "на 10 страниц назад / вперёд"), ink), y += rh;
			keys_row(pad, y, ih, "start,select,y", L("settings: font, colours, contents, go to", "настройки: шрифт, цвета, оглавление, переход"), ink), y += rh;
			keys_row(pad, y, ih, "b", L("back to the library (the place is kept)", "в библиотеку (место запоминается)"), ink), y += rh;
		} else {
			keys_row(pad, y, ih, "dpad", L("choose a book", "выбрать книгу"), ink), y += rh;
			keys_row(pad, y, ih, "a", L("read", "читать"), ink), y += rh;
			keys_row(pad, y, ih, "l1,r1", L("sort: recent, title, author", "сортировка: недавние, название, автор"), ink), y += rh;
			keys_row(pad, y, ih, "l2,r2", L("previous / next shelf", "предыдущая / следующая полка"), ink), y += rh;
			keys_row(pad, y, ih, "start", L("this screen", "этот экран"), ink), y += rh;
			keys_row(pad, y, ih, "b", L("exit", "выход"), ink), y += rh;
		}
		keys_row(pad, y, ih, "menu", L("tap: settings; hold: system panel", "нажать — настройки, держать — панель системы"), ink), y += rh;
		draw_hints(screen, L("dpad_leftright:brightness|x:as in system|b:back", "dpad_leftright:яркость|x:как в системе|b:назад"), W / 2,
				   H - S(40), 1, false, grey);
		rd_flip(screen);
	}
}

// ------------------------------------------------------------------ in-book menu
enum { M_BRIGHT, M_KEYS, M_FONT, M_SIZE, M_SPACING, M_MARGINS, M_ALIGN, M_COLOUR, M_MODE, M_TURN, M_EINK, M_REFRESH, M_TOC, M_GOTO, M_N };
static const char* menu_label(int i) {
	switch (i) {
	case M_BRIGHT: return L("Screen brightness", "Яркость экрана");
	case M_KEYS: return L("Controls", "Управление");
	case M_FONT: return L("Font", "Шрифт");
	case M_SIZE: return L("Font size", "Размер шрифта");
	case M_SPACING: return L("Line spacing", "Межстрочный интервал");
	case M_MARGINS: return L("Margins", "Поля");
	case M_ALIGN: return L("Alignment", "Выравнивание");
	case M_COLOUR: return L("Page colour", "Цвет страницы");
	case M_MODE: return L("Reading mode", "Режим чтения");
	case M_TURN: return L("Page turn", "Перелистывание");
	case M_EINK: return L("PocketBook 640 screen", "Экран PocketBook 640");
	case M_REFRESH: return L("Full refresh", "Полная перерисовка");
	case M_TOC: return L("Contents", "Оглавление");
	default: return L("Go to", "Перейти к");
	}
}
static void menu_value(int i, char* out, int sz, int goto_pct) {
	switch (i) {
	case M_BRIGHT: bright_text(out, sz); break;
	case M_KEYS: snprintf(out, (size_t)sz, "→"); break;
	case M_FONT: {
		const char* n[] = {L("Serif", "С засечками"), L("Book (slab)", "Книжный"), L("Sans", "Без засечек")};
		snprintf(out, (size_t)sz, "%s", n[cfg.font]);
		break;
	}
	case M_SIZE: snprintf(out, (size_t)sz, "%d", SIZES[cfg.size]); break;
	case M_SPACING: snprintf(out, (size_t)sz, "%d%%", SPACING[cfg.spacing]); break;
	case M_MARGINS: {
		const char* n[] = {L("Narrow", "Узкие"), L("Medium", "Средние"), L("Wide", "Широкие")};
		snprintf(out, (size_t)sz, "%s", n[cfg.margins]);
		break;
	}
	case M_ALIGN: snprintf(out, (size_t)sz, "%s", cfg.justify ? L("Justified", "По ширине") : L("Left", "По левому краю")); break;
	case M_COLOUR: {
		const char* n[] = {L("Paper", "Бумага"), L("White", "Белый"), L("Yellow", "Жёлтый"),
						   L("Sepia", "Сепия"),  L("Night", "Ночь"),  L("Black", "Чёрный")};
		snprintf(out, (size_t)sz, "%s", n[cfg.scheme]);
		break;
	}
	case M_MODE: snprintf(out, (size_t)sz, "%s", cfg.scroll ? L("Scrolling", "Прокрутка") : L("Pages", "Страницы")); break;
	case M_TURN: {
		const char* n[] = {L("Instant", "Мгновенно"), L("Slide", "Сдвиг"), L("Flash", "Вспышка")};
		snprintf(out, (size_t)sz, "%s", n[cfg.turn]);
		break;
	}
	case M_EINK: snprintf(out, (size_t)sz, "%s", cfg.eink ? L("On", "Вкл") : L("Off", "Выкл")); break;
	case M_REFRESH:
		if (REFRESH[cfg.refresh] == 1)
			snprintf(out, (size_t)sz, "%s", L("Every page", "Каждая страница"));
		else
			snprintf(out, (size_t)sz, L("Every %d pages", "Каждые %d стр."), REFRESH[cfg.refresh]);
		break;
	case M_TOC: snprintf(out, (size_t)sz, "→"); break;
	default: snprintf(out, (size_t)sz, "%d%%", goto_pct); break;
	}
}
static const char* menu_desc(int i) {
	switch (i) {
	case M_EINK:
		return L("Paper grain, 16 shades of grey, a faint trace of the previous page and a black flash on a full refresh.",
				 "Зерно бумаги, 16 оттенков серого, лёгкий след прошлой страницы и чёрная вспышка при полной перерисовке.");
	case M_REFRESH: return L("How often the e-ink screen flashes to clean up.", "Как часто «электронная бумага» вспыхивает, стирая следы.");
	case M_MODE: return L("Scrolling: hold UP/DOWN for a smooth scroll.", "Прокрутка: держите ВВЕРХ/ВНИЗ — текст едет плавно.");
	case M_BRIGHT: return caps_text(L("Only in the reader; X: as in system", "Только для читалки; X — как в системе"));
	case M_KEYS: return caps_text(L("A: what each button does", "A — что делает каждая кнопка"));
	case M_TOC: return caps_text(L("A: list of chapters", "A — список глав"));
	case M_GOTO: return caps_text(L("LEFT/RIGHT choose, A jumps", "ВЛЕВО/ВПРАВО — выбрать, A — перейти"));
	default: return L("LEFT/RIGHT change", "ВЛЕВО/ВПРАВО — изменить");
	}
}

// PocketBook-style panel at the bottom; the page stays visible above it.
static void draw_menu(SDL_Surface* page, int sel, int scroll, int goto_pct) {
	SDL_BlitSurface(page, NULL, screen, NULL);
	int rows = 8, rh = S(50), ph = rh * rows + S(96);
	int py = H - ph;
	SDL_Rect panel = {0, py, W, ph};
	SDL_FillRect(screen, &panel, SDL_MapRGB(screen->format, 0xF7, 0xF6, 0xF2));
	SDL_FillRect(screen, &(SDL_Rect){0, py, W, S(3)}, SDL_MapRGB(screen->format, 0x20, 0x20, 0x20));
	TTF_Font* tf = ui_font(S(26));
	TTF_Font* rf = ui_font(S(22));
	TTF_Font* sf = ui_font(S(17));
	SDL_Color ink = {0x1A, 0x1A, 0x1A, 255}, grey = {0x70, 0x70, 0x6C, 255}, white = {255, 255, 255, 255};
	int pad = S(28);
	draw_text(screen, tf, L("Settings", "Настройки"), pad, py + S(14), 0, ink, 0);
	draw_text(screen, sf, menu_desc(sel), W - pad, py + S(22), W / 2, grey, 2);
	int y = py + S(58);
	for (int r = 0; r < rows && scroll + r < M_N; r++) {
		int i = scroll + r;
		bool on = i == sel;
		if (on)
			SDL_FillRect(screen, &(SDL_Rect){S(12), y, W - S(24), rh - S(4)}, SDL_MapRGB(screen->format, 0x22, 0x22, 0x22));
		bool dim = i == M_REFRESH && !cfg.eink;
		SDL_Color c = on ? white : dim ? grey : ink;
		int ty = y + (rh - S(4) - TTF_FontHeight(rf)) / 2;
		draw_text(screen, rf, menu_label(i), pad, ty, W / 2, c, 0);
		char v[64];
		menu_value(i, v, sizeof(v), goto_pct);
		char vv[80];
		snprintf(vv, sizeof(vv), i == M_TOC || i == M_KEYS ? "%s" : "<  %s  >", v);
		draw_text(screen, rf, vv, W - pad, ty, W / 2 - pad, c, 2);
		y += rh;
	}
	// scroll marker
	if (M_N > rows) {
		int th = rh * rows, bh = th * rows / M_N, by = py + S(58) + (th - bh) * scroll / (M_N - rows);
		SDL_FillRect(screen, &(SDL_Rect){W - S(6), by, S(3), bh}, SDL_MapRGB(screen->format, 0x90, 0x90, 0x8C));
	}
	draw_hints(screen, L("dpad_updown:choose|dpad_leftright:change|a:open|b:close", "dpad_updown:выбрать|dpad_leftright:изменить|a:открыть|b:закрыть"),
			   W / 2, H - S(38), 1, false, grey);
	rd_flip(screen);
}

// Chapters: every heading paragraph. Returns the line to jump to, or -1.
static int toc(Doc* d) {
	int n = 0, cap = 64;
	int* heads = malloc(sizeof(int) * (size_t)cap);
	for (int i = 0; i < d->ls.n; i++)
		if (d->ls.l[i].head && (i == 0 || !d->ls.l[i - 1].head)) {
			if (n == cap)
				heads = realloc(heads, sizeof(int) * (size_t)(cap *= 2));
			heads[n++] = i;
		}
	if (!n) {
		free(heads);
		return -2;
	}
	int sel = 0, scroll = 0, rows = (H - S(150)) / S(52);
	bool dirty = true;
	int result = -1;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		if (PAD_justRepeated(BTN_DOWN))
			sel = (sel + 1) % n, dirty = true;
		else if (PAD_justRepeated(BTN_UP))
			sel = (sel + n - 1) % n, dirty = true;
		else if (PAD_justRepeated(BTN_RIGHT) || PAD_justRepeated(BTN_R1))
			sel = sel + rows < n ? sel + rows : n - 1, dirty = true;
		else if (PAD_justRepeated(BTN_LEFT) || PAD_justRepeated(BTN_L1))
			sel = sel > rows ? sel - rows : 0, dirty = true;
		else if (PAD_justPressed(BTN_A)) {
			result = heads[sel];
			break;
		} else if (PAD_justPressed(BTN_B))
			break;
		if (sel < scroll)
			scroll = sel;
		if (sel >= scroll + rows)
			scroll = sel - rows + 1;
		if (dirty) {
			SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0xF7, 0xF6, 0xF2));
			SDL_Color ink = {0x1A, 0x1A, 0x1A, 255}, grey = {0x70, 0x70, 0x6C, 255}, white = {255, 255, 255, 255};
			int pad = S(28);
			draw_text(screen, ui_font(S(30)), L("Contents", "Оглавление"), pad, S(20), 0, ink, 0);
			SDL_FillRect(screen, &(SDL_Rect){pad, S(70), W - pad * 2, S(2)}, SDL_MapRGB(screen->format, 0x20, 0x20, 0x20));
			TTF_Font* rf = ui_font(S(22));
			for (int r = 0; r < rows && scroll + r < n; r++) {
				int i = scroll + r, y = S(84) + r * S(52);
				bool on = i == sel;
				if (on)
					SDL_FillRect(screen, &(SDL_Rect){S(12), y, W - S(24), S(48)}, SDL_MapRGB(screen->format, 0x22, 0x22, 0x22));
				Line* l = &d->ls.l[heads[i]];
				char t[300];
				size_t len = l->len < sizeof(t) - 1 ? l->len : sizeof(t) - 1;
				memcpy(t, d->b.text + l->off, len);
				t[len] = 0;
				char pg[24];
				snprintf(pg, sizeof(pg), "%d", page_of_line(d, heads[i]) + 1);
				int ty = y + (S(48) - TTF_FontHeight(rf)) / 2;
				int pw = draw_text(screen, rf, pg, W - pad, ty, 0, on ? white : grey, 2);
				draw_text(screen, rf, t, pad, ty, W - pad * 2 - pw - S(20), on ? white : ink, 0);
			}
			draw_hints(screen, L("dpad_updown:choose|a:go|b:back", "dpad_updown:выбрать|a:перейти|b:назад"), W / 2, H - S(40), 1, false, grey);
			rd_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
	free(heads);
	return result;
}

// ------------------------------------------------------------------ reading
static void progress_screen(int pct) {
	PAD_poll();
	SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0xF7, 0xF6, 0xF2));
	SDL_Color ink = {0x1A, 0x1A, 0x1A, 255};
	draw_text(screen, ui_font(S(26)), L("Laying out the book…", "Раскладываю книгу по страницам…"), W / 2, H / 2 - S(50), 0, ink, 1);
	int bw = W / 2, bx = W / 4, by = H / 2;
	SDL_FillRect(screen, &(SDL_Rect){bx, by, bw, S(10)}, SDL_MapRGB(screen->format, 0xD0, 0xCF, 0xCA));
	SDL_FillRect(screen, &(SDL_Rect){bx, by, bw * pct / 100, S(10)}, SDL_MapRGB(screen->format, 0x22, 0x22, 0x22));
	rd_flip(screen);
}

static bool relayout(Doc* d) {
	if (!open_fonts(d))
		return false;
	layout_range(d, 0, d->b.len, &d->ls, progress_screen);
	paginate(d);
	lcache_reset(d->ls.n);
	return true;
}

static void read_book(const char* path) {
	Doc d;
	memset(&d, 0, sizeof(d));
	snprintf(d.path, sizeof(d.path), "%s", path);
	progress_screen(0);
	if (RdBook_load(path, &d.b) != 0 || !d.b.text || !d.b.len) {
		RdBook_free(&d.b);
		SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0xF7, 0xF6, 0xF2));
		draw_text(screen, ui_font(S(26)), L("Could not open this book", "Не удалось открыть книгу"), W / 2, H / 2, 0,
				  (SDL_Color){0x1A, 0x1A, 0x1A, 255}, 1);
		rd_flip(screen);
		SDL_Delay(1800);
		return;
	}
	long anchor = pos_get(path, NULL, NULL);
	if (!relayout(&d)) {
		RdBook_free(&d.b);
		return;
	}
	cur_pg = new_surface(W, H);
	next_pg = new_surface(W, H);
	int line = line_of_off(&d, anchor);
	int page = page_of_line(&d, line);
	double sy = d.ls.n ? d.ls.l[d.page_line[page]].y : 0; // scrolling position
	double vel = 0;
	bool dirty = true, first_frame = true;
	Uint32 hint_until = SDL_GetTicks() + 3500;
	IndicatorType ind = INDICATOR_NONE;
	since_refresh = 0;
	double target = -1; // where a page jump in scrolling mode glides to

	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, apply_brightness);
		bool open_menu = PAD_justPressed(BTN_START) || PAD_justPressed(BTN_SELECT) || PAD_justPressed(BTN_Y) ||
						 PAD_tappedMenu(SDL_GetTicks()); // a short MENU press; holding it is the system panel
		if (PAD_justPressed(BTN_B))
			break;

		if (open_menu) {
			// ---- settings panel
			int sel = 0, scroll = 0, goto_pct = d.pages > 1 ? page * 100 / (d.pages - 1) : 0;
			int before_layout = cfg.font * 10000 + cfg.size * 100 + cfg.spacing * 10 + cfg.margins + cfg.justify * 100000;
			int before_look = cfg.scheme * 10 + cfg.eink;
			if (cfg.scroll) { // the panel sits over the current screen
				page = page_of_line(&d, line_at_y(&d, (int)sy));
			}
			compose_page(&d, cur_pg, page);
			bool mdirty = true, jump = false;
			int jump_line = -1;
			while (1) {
				GFX_startFrame();
				PAD_poll();
				int dirx = PAD_justRepeated(BTN_RIGHT) ? 1 : PAD_justRepeated(BTN_LEFT) ? -1 : 0;
				if (PAD_justRepeated(BTN_DOWN))
					sel = (sel + 1) % M_N, mdirty = true;
				else if (PAD_justRepeated(BTN_UP))
					sel = (sel + M_N - 1) % M_N, mdirty = true;
				else if (PAD_justPressed(BTN_B) || PAD_justPressed(BTN_START) || PAD_justPressed(BTN_SELECT) ||
						 PAD_justPressed(BTN_Y))
					break;
				else if (sel == M_BRIGHT && PAD_justPressed(BTN_X)) {
					cfg.bright = -1;
					apply_brightness();
					mdirty = true;
				} else if (dirx || PAD_justPressed(BTN_A)) {
					int dx = dirx ? dirx : 1;
					switch (sel) {
					case M_BRIGHT: bright_step(dx); break;
					case M_KEYS:
						if (!dirx)
							keys_screen(true);
						break;
					case M_FONT: cfg.font = (cfg.font + 3 + dx) % 3; break;
					case M_SIZE: cfg.size = CLAMP(cfg.size + dx, 0, N_SIZES - 1); break;
					case M_SPACING: cfg.spacing = CLAMP(cfg.spacing + dx, 0, 3); break;
					case M_MARGINS: cfg.margins = CLAMP(cfg.margins + dx, 0, 2); break;
					case M_ALIGN: cfg.justify = !cfg.justify; break;
					case M_COLOUR: cfg.scheme = (cfg.scheme + N_SCHEMES + dx) % N_SCHEMES; break;
					case M_MODE: cfg.scroll = !cfg.scroll; break;
					case M_TURN: cfg.turn = (cfg.turn + 3 + dx) % 3; break;
					case M_EINK: cfg.eink = !cfg.eink; break;
					case M_REFRESH: cfg.refresh = (cfg.refresh + 4 + dx) % 4; break;
					case M_TOC:
						if (!dirx) {
							int l = toc(&d);
							if (l >= 0) {
								jump = true;
								jump_line = l;
							}
						}
						break;
					case M_GOTO:
						if (dirx)
							goto_pct = CLAMP(goto_pct + dirx * (PAD_isPressed(BTN_R1) ? 10 : 1), 0, 100);
						else {
							jump = true;
							jump_line = d.page_line[(int)((long)goto_pct * (d.pages - 1) / 100)];
						}
						break;
					}
					save_cfg();
					int now_look = cfg.scheme * 10 + cfg.eink;
					if (now_look != before_look) { // colours show at once
						lcache_reset(d.ls.n);
						before_look = now_look;
						compose_page(&d, cur_pg, page);
					}
					if (jump)
						break;
					mdirty = true;
				}
				if (sel < scroll)
					scroll = sel;
				if (sel >= scroll + 8)
					scroll = sel - 7;
				if (mdirty) {
					draw_menu(cur_pg, sel, scroll, goto_pct);
					mdirty = false;
				} else
					GFX_sync();
			}
			int after_layout = cfg.font * 10000 + cfg.size * 100 + cfg.spacing * 10 + cfg.margins + cfg.justify * 100000;
			if (after_layout != before_layout) {
				long keep = d.ls.n ? d.ls.l[d.page_line[page]].off : 0;
				if (!relayout(&d))
					break;
				page = page_of_line(&d, line_of_off(&d, keep));
			}
			if (jump && jump_line >= 0)
				page = page_of_line(&d, jump_line);
			sy = d.ls.l[d.page_line[page]].y;
			vel = 0;
			first_frame = true;
			since_refresh = REFRESH[cfg.refresh]; // a clean full refresh after the menu
			dirty = true;
			continue;
		}

		if (!cfg.scroll) {
			// ---- pages
			int dir = 0, to = page;
			if (PAD_justRepeated(BTN_RIGHT) || PAD_justPressed(BTN_A) || PAD_justRepeated(BTN_R1) || PAD_justRepeated(BTN_DOWN))
				to = page + 1, dir = 1;
			else if (PAD_justRepeated(BTN_LEFT) || PAD_justRepeated(BTN_L1) || PAD_justRepeated(BTN_UP))
				to = page - 1, dir = -1;
			else if (PAD_justPressed(BTN_R2))
				to = page + 10, dir = 1;
			else if (PAD_justPressed(BTN_L2))
				to = page - 10, dir = -1;
			to = CLAMP(to, 0, d.pages - 1);
			if (to != page) {
				compose_page(&d, next_pg, to);
				show_page(cur_pg, next_pg, dir);
				SDL_Surface* t = cur_pg;
				cur_pg = next_pg;
				next_pg = t;
				page = to;
			} else if (dirty || first_frame || (hint_until && SDL_GetTicks() > hint_until)) {
				if (hint_until && SDL_GetTicks() > hint_until)
					hint_until = 0;
				compose_page(&d, cur_pg, page);
				if (hint_until) {
					const char* h = L("start:settings, brightness, controls|b:library", "start:настройки, яркость, управление|b:библиотека");
					int tw = draw_hints(NULL, h, 0, 0, 0, true, (SDL_Color){0xF0, 0xF0, 0xF0, 255});
					SDL_Rect r = {(W - tw) / 2 - S(16), S(8), tw + S(32), S(40)};
					SDL_FillRect(cur_pg, &r, SDL_MapRGB(cur_pg->format, 0x22, 0x22, 0x22));
					draw_hints(cur_pg, h, W / 2, S(15), 1, true, (SDL_Color){0xF0, 0xF0, 0xF0, 255});
				}
				show_page(NULL, cur_pg, 0);
				first_frame = false;
			} else
				GFX_sync();
			dirty = false;
		} else {
			// ---- smooth scrolling: hold to glide, let go to coast to a stop
			double maxv = S(22), acc = S(1.4) > 0 ? S(1.4) : 1;
			double page_h = d.area_h * 0.92;
			int want = PAD_isPressed(BTN_DOWN) ? 1 : PAD_isPressed(BTN_UP) ? -1 : 0;
			if (PAD_justRepeated(BTN_RIGHT) || PAD_justRepeated(BTN_R1) || PAD_justPressed(BTN_A))
				target = (target >= 0 ? target : sy) + page_h;
			else if (PAD_justRepeated(BTN_LEFT) || PAD_justRepeated(BTN_L1))
				target = (target >= 0 ? target : sy) - page_h;
			else if (PAD_justPressed(BTN_R2))
				target = sy + page_h * 10;
			else if (PAD_justPressed(BTN_L2))
				target = sy - page_h * 10;
			double maxy = d.ls.total_h - d.area_h * 0.5;
			if (maxy < 0)
				maxy = 0;
			bool moving = false;
			if (want) {
				target = -1;
				vel += want * acc;
				if (vel > maxv)
					vel = maxv;
				if (vel < -maxv)
					vel = -maxv;
			} else if (target >= 0) {
				target = CLAMP(target, 0, maxy);
				double delta = target - sy;
				vel = delta * 0.22;
				if (fabs(delta) < 1) {
					sy = target;
					vel = 0;
					target = -1;
					moving = true;
				}
			} else
				vel *= 0.86;
			if (fabs(vel) < 0.3 && target < 0)
				vel = 0;
			if (vel != 0) {
				sy += vel;
				moving = true;
			}
			if (sy < 0)
				sy = 0, vel = 0;
			if (sy > maxy)
				sy = maxy, vel = 0;
			if (moving || dirty || first_frame || (hint_until && SDL_GetTicks() > hint_until)) {
				if (hint_until && SDL_GetTicks() > hint_until)
					hint_until = 0;
				build_paper();
				SDL_BlitSurface(paper, NULL, screen, NULL);
				SDL_Rect clip = {0, d.top_y, W, d.area_h};
				SDL_SetClipRect(screen, &clip);
				int top = (int)sy;
				int i = line_at_y(&d, top);
				for (; i < d.ls.n && d.ls.l[i].y < top + d.area_h; i++)
					blit_line(&d, screen, i, d.top_y + d.ls.l[i].y - top);
				SDL_SetClipRect(screen, NULL);
				int pct = maxy > 0 ? (int)(sy * 100 / maxy) : 100;
				int pg = page_of_line(&d, line_at_y(&d, top));
				draw_status(&d, screen, pg, d.pages, pct);
				if (hint_until) {
					TTF_Font* hf = ui_font(S(18));
					draw_text(screen, hf, L("Hold UP/DOWN to scroll · START settings", "Держите ВВЕРХ/ВНИЗ · START — настройки"),
							  W / 2, S(16), 0, col(scheme_c(2)), 1);
				}
				rd_flip(screen);
				first_frame = false;
				page = pg;
			} else
				GFX_sync();
			dirty = false;
		}
	}
	// remember the place: the first line on screen
	if (d.ls.n) {
		int l = d.page_line[page];
		pos_set(path, (long)d.ls.l[l].off, d.pages > 1 ? page * 100 / (d.pages - 1) : 100);
	}
	lcache_reset(0);
	free(d.ls.l);
	free(d.page_line);
	if (d.f)
		TTF_CloseFont(d.f);
	if (d.fh)
		TTF_CloseFont(d.fh);
	RdBook_free(&d.b);
	SDL_FreeSurface(cur_pg);
	SDL_FreeSurface(next_pg);
	if (ghost)
		SDL_FreeSurface(ghost);
	cur_pg = next_pg = ghost = NULL;
}

// ------------------------------------------------------------------ library
typedef struct {
	char path[1024];
	char title[256];
	char author[256];
	char cover[64]; // file in COVER_DIR, "" when the book has none
	long mtime, size;
	int pct, rank;
	SDL_Surface* thumb;
} Book;
static Book* books;
static int nbooks;
static int TW, TH; // cover size in the grid

static unsigned hash(const char* s) {
	unsigned h = 2166136261u;
	for (; *s; s++)
		h = (h ^ (unsigned char)*s) * 16777619u;
	return h;
}

static void scan(const char* dir, int depth) {
	DIR* dd = opendir(dir);
	if (!dd)
		return;
	struct dirent* e;
	while ((e = readdir(dd))) {
		if (e->d_name[0] == '.')
			continue;
		char p[1024];
		snprintf(p, sizeof(p), "%s/%s", dir, e->d_name);
		struct stat st;
		if (stat(p, &st) != 0)
			continue;
		if (S_ISDIR(st.st_mode)) {
			if (depth < 3)
				scan(p, depth + 1);
		} else if (RdBook_isBook(e->d_name)) {
			Book* nb = realloc(books, (size_t)(nbooks + 1) * sizeof(Book));
			if (!nb)
				break;
			books = nb;
			Book* b = &books[nbooks++];
			memset(b, 0, sizeof(*b));
			snprintf(b->path, sizeof(b->path), "%s", p);
			b->mtime = (long)st.st_mtime;
			b->size = (long)st.st_size;
		}
	}
	closedir(dd);
}

// library.tsv: path, mtime, size, title, author, cover file
static void load_index(void) {
	FILE* f = fopen(LIB_FILE, "r");
	if (!f)
		return;
	char line[2600];
	while (fgets(line, sizeof(line), f)) {
		line[strcspn(line, "\r\n")] = 0;
		char* fld[6];
		int n = 0;
		char* p = line;
		while (n < 6) {
			fld[n++] = p;
			char* t = strchr(p, '\t');
			if (!t)
				break;
			*t = 0;
			p = t + 1;
		}
		if (n < 6)
			continue;
		for (int i = 0; i < nbooks; i++)
			if (!strcmp(books[i].path, fld[0]) && books[i].mtime == atol(fld[1]) && books[i].size == atol(fld[2])) {
				snprintf(books[i].title, sizeof(books[i].title), "%s", fld[3]);
				snprintf(books[i].author, sizeof(books[i].author), "%s", fld[4]);
				snprintf(books[i].cover, sizeof(books[i].cover), "%s", fld[5]);
				if (!books[i].title[0])
					snprintf(books[i].title, sizeof(books[i].title), "?");
			}
	}
	fclose(f);
}
static void save_index(void) {
	mkdir(STATE_DIR, 0755);
	FILE* f = fopen(LIB_FILE ".tmp", "w");
	if (!f)
		return;
	for (int i = 0; i < nbooks; i++)
		fprintf(f, "%s\t%ld\t%ld\t%s\t%s\t%s\n", books[i].path, books[i].mtime, books[i].size, books[i].title,
				books[i].author, books[i].cover);
	fclose(f);
	rename(LIB_FILE ".tmp", LIB_FILE);
}
static void strip_tabs(char* s) {
	for (; *s; s++)
		if (*s == '\t' || *s == '\n' || *s == '\r')
			*s = ' ';
}

// New or changed books: title, author and a cover thumbnail, with a progress screen.
static void index_books(void) {
	int todo = 0;
	for (int i = 0; i < nbooks; i++)
		if (!books[i].title[0])
			todo++;
	if (!todo)
		return;
	mkdir(STATE_DIR, 0755);
	mkdir(COVER_DIR, 0755);
	int done = 0;
	for (int i = 0; i < nbooks; i++) {
		Book* b = &books[i];
		if (b->title[0])
			continue;
		PAD_poll();
		SDL_FillRect(screen, NULL, SDL_MapRGB(screen->format, 0xF7, 0xF6, 0xF2));
		SDL_Color ink = {0x1A, 0x1A, 0x1A, 255}, grey = {0x70, 0x70, 0x6C, 255};
		char m[96];
		snprintf(m, sizeof(m), L("Preparing the library: %d of %d", "Готовлю библиотеку: %d из %d"), done + 1, todo);
		draw_text(screen, ui_font(S(26)), m, W / 2, H / 2 - S(60), 0, ink, 1);
		const char* base = strrchr(b->path, '/');
		draw_text(screen, ui_font(S(18)), base ? base + 1 : b->path, W / 2, H / 2 - S(20), W * 8 / 10, grey, 1);
		int bw = W / 2, bx = W / 4, by = H / 2 + S(20);
		SDL_FillRect(screen, &(SDL_Rect){bx, by, bw, S(10)}, SDL_MapRGB(screen->format, 0xD0, 0xCF, 0xCA));
		SDL_FillRect(screen, &(SDL_Rect){bx, by, bw * done / todo, S(10)}, SDL_MapRGB(screen->format, 0x22, 0x22, 0x22));
		rd_flip(screen);

		RdMeta m2;
		RdBook_meta(b->path, &m2);
		strip_tabs(m2.title);
		strip_tabs(m2.author);
		snprintf(b->title, sizeof(b->title), "%s", m2.title[0] ? m2.title : "?");
		snprintf(b->author, sizeof(b->author), "%s", m2.author);
		b->cover[0] = 0;
		if (m2.cover && m2.cover_len > 32) {
			SDL_RWops* rw = SDL_RWFromConstMem(m2.cover, (int)m2.cover_len);
			SDL_Surface* img = rw ? IMG_Load_RW(rw, 1) : NULL;
			if (img) {
				// thumbnails are stored at 240x360 and scaled to the grid
				SDL_Surface* t = downscale(img, 240, 360);
				char name[64], full[600];
				snprintf(name, sizeof(name), "%08x.png", hash(b->path));
				snprintf(full, sizeof(full), "%s/%s", COVER_DIR, name);
				if (t && IMG_SavePNG(t, full) == 0)
					snprintf(b->cover, sizeof(b->cover), "%s", name);
				if (t)
					SDL_FreeSurface(t);
				SDL_FreeSurface(img);
			}
		}
		RdMeta_free(&m2);
		done++;
	}
	save_index();
}

// A cover for a book without one: a coloured binding with the title.
static SDL_Surface* make_cover(Book* b) {
	static const Uint8 PAL[][3] = {{0x2E, 0x4A, 0x62}, {0x6B, 0x2E, 0x2E}, {0x2F, 0x55, 0x3E}, {0x5A, 0x3E, 0x6B},
								   {0x7A, 0x5A, 0x2A}, {0x33, 0x33, 0x38}, {0x1F, 0x5C, 0x66}, {0x6E, 0x3B, 0x52}};
	const Uint8* c = PAL[hash(b->title) % 8];
	SDL_Surface* s = new_surface(TW, TH);
	SDL_FillRect(s, NULL, SDL_MapRGB(s->format, c[0], c[1], c[2]));
	// spine shadow and a thin frame
	SDL_FillRect(s, &(SDL_Rect){0, 0, TW / 14, TH}, SDL_MapRGB(s->format, c[0] * 7 / 10, c[1] * 7 / 10, c[2] * 7 / 10));
	int m = TW / 9;
	Uint32 gold = SDL_MapRGB(s->format, 0xE8, 0xD9, 0xA8);
	SDL_FillRect(s, &(SDL_Rect){m, m, TW - m * 2, 2}, gold);
	SDL_FillRect(s, &(SDL_Rect){m, TH - m, TW - m * 2, 2}, gold);
	TTF_Font* tf = TTF_OpenFont(FONT_FILES[0][1], TW / 9);
	TTF_Font* af = TTF_OpenFont(FONT_FILES[0][0], TW / 12);
	SDL_Color light = {0xF4, 0xEE, 0xDC, 255};
	if (tf)
		draw_wrapped(s, tf, b->title, m, m + TH / 8, TW - m * 2, 5, light, true);
	if (af && b->author[0])
		draw_wrapped(s, af, b->author, m, TH - m - TTF_FontLineSkip(af) * 2 - S(6), TW - m * 2, 2,
					 (SDL_Color){0xE8, 0xD9, 0xA8, 255}, true);
	if (tf)
		TTF_CloseFont(tf);
	if (af)
		TTF_CloseFont(af);
	return s;
}
static SDL_Surface* book_thumb(Book* b) {
	if (b->thumb)
		return b->thumb;
	if (b->cover[0]) {
		char full[600];
		snprintf(full, sizeof(full), "%s/%s", COVER_DIR, b->cover);
		SDL_Surface* img = IMG_Load(full);
		if (img) {
			b->thumb = downscale(img, TW, TH);
			SDL_FreeSurface(img);
		}
	}
	if (!b->thumb)
		b->thumb = make_cover(b);
	return b->thumb;
}

static int sort_mode;
static int cmp_book(const void* a, const void* b) {
	const Book *x = a, *y = b;
	if (sort_mode == 0 && x->rank != y->rank)
		return x->rank < y->rank ? -1 : 1;
	if (sort_mode == 2) {
		int c = strcasecmp(x->author, y->author);
		if (c)
			return c;
	}
	return strcasecmp(x->title, y->title);
}
static void refresh_progress(void) {
	for (int i = 0; i < nbooks; i++)
		pos_get(books[i].path, &books[i].pct, &books[i].rank);
	sort_mode = cfg.sort;
	if (nbooks > 1)
		qsort(books, (size_t)nbooks, sizeof(Book), cmp_book);
}

#define COLS 4
#define ROWS 2
static void draw_library(int sel) {
	const Uint8 BG[3] = {0xF7, 0xF6, 0xF2};
	SDL_Color ink = {0x1A, 0x1A, 0x1A, 255}, grey = {0x76, 0x75, 0x70, 255};
	SDL_FillRect(screen, NULL, map(screen, BG));
	int pad = S(26);
	// header: title, clock and battery
	draw_text(screen, ui_font(S(30)), L("Library", "Библиотека"), pad, S(16), 0, ink, 0);
	status_icons(screen, W - pad, S(24), ink, ui_font(S(18)));
	// sort tabs
	const char* tabs[] = {L("Recent", "Недавние"), L("Title", "Название"), L("Author", "Автор")};
	int tx = pad, ty = S(64);
	TTF_Font* tabf = ui_font(S(19));
	for (int i = 0; i < 3; i++) {
		int w = draw_text(screen, tabf, tabs[i], tx, ty, 0, i == cfg.sort ? ink : grey, 0);
		if (i == cfg.sort)
			SDL_FillRect(screen, &(SDL_Rect){tx, ty + TTF_FontHeight(tabf) + S(2), w, S(3)}, map(screen, (Uint8[]){0x1A, 0x1A, 0x1A}));
		tx += w + S(28);
	}
	char cnt[48];
	snprintf(cnt, sizeof(cnt), L("%d books", "Книг: %d"), nbooks);
	draw_text(screen, tabf, cnt, W - pad, ty, 0, grey, 2);
	SDL_FillRect(screen, &(SDL_Rect){pad, S(100), W - pad * 2, 1}, map(screen, (Uint8[]){0xC8, 0xC7, 0xC2}));

	if (!nbooks) {
		draw_text(screen, ui_font(S(28)), L("No books yet", "Книг пока нет"), W / 2, H / 3, 0, ink, 1);
		draw_wrapped(screen, ui_font(S(20)),
					 L("Put FB2, EPUB or TXT files into the Books folder — File Transfer in Apps makes it easy.",
					   "Положите файлы FB2, EPUB или TXT в папку Books — удобно через «Передачу файлов» в Приложениях."),
					 W / 8, H / 3 + S(60), W * 3 / 4, 4, grey, true);
		draw_text(screen, ui_font(S(17)), caps_text(L("B exit", "B — выход")), W / 2, H - S(34), 0, grey, 1);
		rd_flip(screen);
		return;
	}
	int per = COLS * ROWS, pg = sel / per, pages = (nbooks + per - 1) / per;
	int cell_w = (W - pad * 2) / COLS;
	int grid_y = S(118), cell_h = (H - grid_y - S(50)) / ROWS;
	TTF_Font* titf = ui_font(S(18));
	TTF_Font* autf = ui_font(S(15));
	for (int k = 0; k < per; k++) {
		int i = pg * per + k;
		if (i >= nbooks)
			break;
		Book* b = &books[i];
		int cx = pad + (k % COLS) * cell_w, cy = grid_y + (k / COLS) * cell_h;
		int x = cx + (cell_w - TW) / 2, y = cy;
		// a little shadow, the cover, a heavy frame on the selected one
		SDL_FillRect(screen, &(SDL_Rect){x + S(4), y + S(4), TW, TH}, map(screen, (Uint8[]){0xD6, 0xD5, 0xD0}));
		SDL_Surface* t = book_thumb(b);
		if (t)
			SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){x, y, 0, 0});
		if (i == sel) {
			int bw = S(5);
			Uint32 k2 = map(screen, (Uint8[]){0x14, 0x14, 0x14});
			SDL_FillRect(screen, &(SDL_Rect){x - bw - S(3), y - bw - S(3), TW + (bw + S(3)) * 2, bw}, k2);
			SDL_FillRect(screen, &(SDL_Rect){x - bw - S(3), y + TH + S(3), TW + (bw + S(3)) * 2, bw}, k2);
			SDL_FillRect(screen, &(SDL_Rect){x - bw - S(3), y - S(3), bw, TH + S(6)}, k2);
			SDL_FillRect(screen, &(SDL_Rect){x + TW + S(3), y - S(3), bw, TH + S(6)}, k2);
		}
		// progress under the cover
		int py = y + TH + S(12);
		SDL_FillRect(screen, &(SDL_Rect){x, py, TW, S(4)}, map(screen, (Uint8[]){0xD6, 0xD5, 0xD0}));
		if (b->pct > 0)
			SDL_FillRect(screen, &(SDL_Rect){x, py, TW * b->pct / 100, S(4)}, map(screen, (Uint8[]){0x1A, 0x1A, 0x1A}));
		char st[32];
		if (b->pct < 0)
			snprintf(st, sizeof(st), "%s", L("New", "Новая"));
		else if (b->pct >= 100)
			snprintf(st, sizeof(st), "%s", L("Read", "Прочитана"));
		else
			snprintf(st, sizeof(st), "%d%%", b->pct);
		draw_text(screen, autf, st, x + TW, py + S(8), 0, grey, 2);
		if (b->rank == 0)
			draw_text(screen, autf, L("Reading", "Читаю"), x, py + S(8), 0, ink, 0);
		int ny = py + S(8) + TTF_FontLineSkip(autf);
		ny += draw_wrapped(screen, titf, b->title, x - S(6), ny, TW + S(12), 2, ink, false);
		draw_text(screen, autf, b->author, x - S(6), ny, TW + S(12), grey, 0);
	}
	// footer: page dots and keys
	TTF_Font* ff = ui_font(S(17));
	char pgs[32];
	snprintf(pgs, sizeof(pgs), "%d / %d", pg + 1, pages);
	draw_text(screen, ff, pgs, W - pad, H - S(36), 0, grey, 2);
	draw_hints(screen, L("a:read|l1,r1:sort|start:controls and brightness|b:exit", "a:читать|l1,r1:сортировка|start:управление и яркость|b:выход"),
			   pad, H - S(40), 0, false, grey);
	rd_flip(screen);
}

int main(int argc, char* argv[]) {
	(void)argc;
	(void)argv;
	screen = GFX_init(MODE_MAIN);
	W = screen->w;
	H = screen->h;
	PWR_pinToCores(CPU_CORE_PERFORMANCE);
	InitSettings();
	PAD_init();
	PWR_init();
	ru = I18N_enabled() != 0;
	I18N_pause(); // everything here is drawn by the reader itself, already in the right language
	mkdir(BOOKS_DIR, 0755);
	load_cfg();
	apply_brightness();
	int pad = S(26);
	TW = ((W - pad * 2) / COLS) * 62 / 100;
	TH = TW * 3 / 2;
	int max_th = (H - S(118) - S(50)) / ROWS - S(100);
	if (TH > max_th) {
		TH = max_th;
		TW = TH * 2 / 3;
	}
	scan(BOOKS_DIR, 0);
	load_index();
	index_books();
	refresh_progress();
	int sel = 0;
	bool dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	Uint32 last_min = 0;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, apply_brightness);
		Uint32 now_min = (Uint32)(time(NULL) / 60);
		if (now_min != last_min)
			dirty = true, last_min = now_min;
		if (PAD_justPressed(BTN_B))
			break;
		if (PAD_justPressed(BTN_START)) {
			keys_screen(false);
			dirty = true;
			continue;
		}
		if (nbooks) {
			int per = COLS * ROWS;
			if (PAD_justRepeated(BTN_RIGHT))
				sel = sel + 1 < nbooks ? sel + 1 : 0, dirty = true;
			else if (PAD_justRepeated(BTN_LEFT))
				sel = sel > 0 ? sel - 1 : nbooks - 1, dirty = true;
			else if (PAD_justRepeated(BTN_DOWN))
				sel = sel + COLS < nbooks ? sel + COLS : nbooks - 1, dirty = true;
			else if (PAD_justRepeated(BTN_UP))
				sel = sel - COLS >= 0 ? sel - COLS : 0, dirty = true;
			else if (PAD_justRepeated(BTN_R2))
				sel = sel + per < nbooks ? sel + per : nbooks - 1, dirty = true;
			else if (PAD_justRepeated(BTN_L2))
				sel = sel - per >= 0 ? sel - per : 0, dirty = true;
			else if (PAD_justPressed(BTN_R1) || PAD_justPressed(BTN_L1)) {
				char keep[1024];
				snprintf(keep, sizeof(keep), "%s", books[sel].path);
				cfg.sort = (cfg.sort + (PAD_justPressed(BTN_R1) ? 1 : 2)) % 3;
				save_cfg();
				refresh_progress();
				for (int i = 0; i < nbooks; i++)
					if (!strcmp(books[i].path, keep))
						sel = i;
				dirty = true;
			} else if (PAD_justPressed(BTN_A)) {
				char keep[1024];
				snprintf(keep, sizeof(keep), "%s", books[sel].path);
				read_book(keep);
				refresh_progress();
				for (int i = 0; i < nbooks; i++)
					if (!strcmp(books[i].path, keep))
						sel = i;
				dirty = true;
			}
		}
		if (dirty) {
			draw_library(sel);
			dirty = false;
		} else
			GFX_sync();
	}
	for (int i = 0; i < nbooks; i++)
		if (books[i].thumb)
			SDL_FreeSurface(books[i].thumb);
	free(books);
	restore_brightness();
	I18N_resume();
	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
