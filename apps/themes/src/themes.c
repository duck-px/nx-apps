// Themes (NX Redux RU): ready-made looks - interface colours, a wallpaper and
// the light colour in one press - plus quick light colour/effect/brightness.
// The look you had before the first change is kept and can be brought back.
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "config.h"
#include "i18n.h"
#include "ui_buttonhintbar.h"
#include "ui_confirmdialog.h"
#include "ui_list.h"
#include "ui_menubar.h"
#include "ui_message.h"
#include "theme_data.h"
#include "menustyle_model.h"
#include <dirent.h>
#include <strings.h>

static bool ru;
#define L(en, r) (ru ? (r) : (en))
#define BG_PATH SDCARD_PATH "/bg.png"
#define BACKUP_DIR SHARED_USERDATA_PATH "/themes"
#define BACKUP_COLORS BACKUP_DIR "/backup-colors.txt"
#define BACKUP_BG BACKUP_DIR "/backup-bg.png"
#define BACKUP_NOBG BACKUP_DIR "/backup-nobg"
#define BACKUP_LEDS BACKUP_DIR "/backup-leds.txt"
#define CURRENT_FILE BACKUP_DIR "/current.txt"
#define BACKUP_STYLES BACKUP_DIR "/backup-styles.txt"

static SDL_Surface* screen;

static const char* led_file(char* out, size_t sz) {
	const char* dev = getenv("DEVICE");
	const char* name = "ledsettings.txt";
	if (dev && !strcmp(dev, "brickpro"))
		name = "ledsettings_brickpro.txt";
	else if (dev && !strcmp(dev, "brick"))
		name = "ledsettings_brick.txt";
	snprintf(out, sz, "%s/%s", SHARED_USERDATA_PATH, name);
	return out;
}
static int copy_file(const char* a, const char* b) {
	FILE* in = fopen(a, "rb");
	if (!in)
		return -1;
	FILE* out = fopen(b, "wb");
	if (!out) {
		fclose(in);
		return -1;
	}
	char buf[65536];
	size_t n;
	while ((n = fread(buf, 1, sizeof(buf), in)) > 0)
		fwrite(buf, 1, n, out);
	fclose(in);
	fclose(out);
	return 0;
}
static bool exists(const char* p) {
	struct stat st;
	return stat(p, &st) == 0;
}

// ------------------------------------------------------------------ lights
static void leds_save(void) {
	char path[300];
	FILE* f = fopen(led_file(path, sizeof(path)), "w");
	if (!f)
		return;
	int n = PLAT_getLedCount();
	for (int i = 0; i < n; i++) {
		LightSettings* l = &lightsDefault[i];
		fprintf(f, "[%s]\neffect=%d\ncolor1=0x%06X\ncolor2=0x%06X\nspeed=%d\nbrightness=%d\ntrigger=%d\nfilename=%s\ninbrightness=%i\n\n",
				l->name, l->effect, l->color1, l->color2, l->speed, l->brightness, l->trigger, l->filename, l->inbrightness);
	}
	fclose(f);
}
// color < 0 keeps it; effect < 0 keeps it; bright < 0 keeps it
static void leds_set(int color, int effect, int bright) {
	LEDS_initLeds();
	int n = PLAT_getLedCount();
	for (int i = 0; i < n; i++) {
		LightSettings* l = &lightsDefault[i];
		if (color >= 0)
			l->color1 = (uint32_t)color, l->color2 = (uint32_t)color;
		if (effect >= 0) {
			l->effect = effect;
			if (effect == LED_BREATHE && l->speed < 1500)
				l->speed = 2500;
		}
		if (bright >= 0)
			l->brightness = bright;
		else if (color >= 0 && l->brightness == 0)
			l->brightness = 60; // a colour chosen on dark lights should show
	}
	leds_save();
	LEDS_initLeds();
	LEDS_updateLeds(false);
}
static int leds_brightness(void) {
	LEDS_initLeds();
	return PLAT_getLedCount() > 0 ? lightsDefault[0].brightness : 0;
}
static int leds_effect(void) {
	LEDS_initLeds();
	return PLAT_getLedCount() > 0 ? lightsDefault[0].effect : 0;
}

// ------------------------------------------------------------------ backup
static void backup_once(void) {
	mkdir(BACKUP_DIR, 0755);
	if (exists(BACKUP_COLORS))
		return;
	FILE* f = fopen(BACKUP_COLORS, "w");
	if (f) {
		for (int i = 1; i <= 7; i++)
			fprintf(f, "%08X\n", CFG_getColor(i));
		fclose(f);
	}
	if (exists(BG_PATH))
		copy_file(BG_PATH, BACKUP_BG);
	else {
		FILE* m = fopen(BACKUP_NOBG, "w");
		if (m)
			fclose(m);
	}
	char lp[300];
	copy_file(led_file(lp, sizeof(lp)), BACKUP_LEDS);
}
// The main menu's layouts: Grid and Carousel draw on black with only the accent colour, so a theme's
// wallpaper and full colours show in List.
static bool menu_is_list(void) {
	if (CFG_getHomeStyle() != HOME_STYLE_LIST)
		return false;
	for (int c = 0; c < MENU_CAT_COUNT; c++)
		if (CFG_getMenuStyle(c) != MENU_STYLE_LIST)
			return false;
	return true;
}
static void menu_to_list(void) {
	mkdir(BACKUP_DIR, 0755);
	if (!exists(BACKUP_STYLES)) {
		FILE* f = fopen(BACKUP_STYLES, "w");
		if (f) {
			fprintf(f, "%d", CFG_getHomeStyle());
			for (int c = 0; c < MENU_CAT_COUNT; c++)
				fprintf(f, " %d", CFG_getMenuStyle(c));
			fprintf(f, "\n");
			fclose(f);
		}
	}
	CFG_setHomeStyle(HOME_STYLE_LIST);
	for (int c = 0; c < MENU_CAT_COUNT; c++)
		CFG_setMenuStyle(c, MENU_STYLE_LIST);
}
static void restore_styles(void) {
	FILE* f = fopen(BACKUP_STYLES, "r");
	if (!f)
		return;
	int v;
	if (fscanf(f, "%d", &v) == 1)
		CFG_setHomeStyle(v);
	for (int c = 0; c < MENU_CAT_COUNT; c++)
		if (fscanf(f, "%d", &v) == 1)
			CFG_setMenuStyle(c, v);
	fclose(f);
	unlink(BACKUP_STYLES);
}

// Back to tiles: the layouts from before, or the stock ones when none were saved.
static void menu_to_tiles(void) {
	if (exists(BACKUP_STYLES)) {
		restore_styles();
		return;
	}
	CFG_setHomeStyle(HOMESTYLE_DEFAULT);
	for (int c = 0; c < MENU_CAT_COUNT; c++)
		CFG_setMenuStyle(c, CFG_DEFAULT_MENUSTYLE_FOR(c));
}

static bool restore_backup(void) {
	restore_styles();
	FILE* f = fopen(BACKUP_COLORS, "r");
	if (!f)
		return false;
	for (int i = 1; i <= 7; i++) {
		unsigned int c;
		if (fscanf(f, "%x", &c) == 1)
			CFG_setColor(i, c);
	}
	fclose(f);
	if (exists(BACKUP_BG))
		copy_file(BACKUP_BG, BG_PATH);
	else if (exists(BACKUP_NOBG))
		unlink(BG_PATH);
	char lp[300];
	if (exists(BACKUP_LEDS)) {
		copy_file(BACKUP_LEDS, led_file(lp, sizeof(lp)));
		LEDS_initLeds();
		LEDS_updateLeds(false);
	}
	unlink(BACKUP_COLORS);
	unlink(BACKUP_BG);
	unlink(BACKUP_NOBG);
	unlink(BACKUP_LEDS);
	unlink(CURRENT_FILE);
	sync();
	return true;
}
static int current_theme(void) {
	FILE* f = fopen(CURRENT_FILE, "r");
	int t = -1;
	if (f) {
		if (fscanf(f, "%d", &t) != 1)
			t = -1;
		fclose(f);
	}
	return t;
}

// ------------------------------------------------------------------ apply
static SDL_Surface* paint_surface(const Theme* t, int w, int h) {
	uint8_t* rgb = malloc((size_t)w * h * 3);
	if (!rgb)
		return NULL;
	Theme_paint(t, w, h, rgb);
	SDL_Surface* s = SDL_CreateRGBSurfaceWithFormat(0, w, h, 24, SDL_PIXELFORMAT_RGB24);
	if (s) {
		for (int y = 0; y < h; y++)
			memcpy((uint8_t*)s->pixels + (size_t)y * s->pitch, rgb + (size_t)y * w * 3, (size_t)w * 3);
	}
	free(rgb);
	return s;
}
// The user's photos for a wallpaper: Images (and one folder deep).
static char** photos;
static int nphotos;
static void scan_photos_in(const char* dir, int depth) {
	DIR* d = opendir(dir);
	if (!d)
		return;
	struct dirent* e;
	while ((e = readdir(d))) {
		if (e->d_name[0] == '.')
			continue;
		char p[1024];
		snprintf(p, sizeof(p), "%s/%s", dir, e->d_name);
		struct stat st;
		if (stat(p, &st) != 0)
			continue;
		if (S_ISDIR(st.st_mode)) {
			if (depth < 1)
				scan_photos_in(p, depth + 1);
			continue;
		}
		const char* dot = strrchr(e->d_name, '.');
		if (!dot || (strcasecmp(dot, ".png") && strcasecmp(dot, ".jpg") && strcasecmp(dot, ".jpeg") && strcasecmp(dot, ".webp") &&
					 strcasecmp(dot, ".bmp")))
			continue;
		char** np = realloc(photos, (size_t)(nphotos + 1) * sizeof(char*));
		if (!np)
			break;
		photos = np;
		photos[nphotos++] = strdup(p);
	}
	closedir(d);
}
static int cmp_str(const void* a, const void* b) {
	return strcasecmp(*(char* const*)a, *(char* const*)b);
}
static void scan_photos(void) {
	scan_photos_in(SDCARD_PATH "/Images", 0);
	if (nphotos > 1)
		qsort(photos, (size_t)nphotos, sizeof(char*), cmp_str);
}
// Fill the screen with the photo (cropped, centred), a little darker for the text. Saves bg.png.
static bool set_photo_wallpaper(const char* path) {
	SDL_Surface* src = IMG_Load(path);
	if (!src)
		return false;
	SDL_Surface* rgb = SDL_ConvertSurfaceFormat(src, SDL_PIXELFORMAT_RGB24, 0);
	SDL_FreeSurface(src);
	if (!rgb)
		return false;
	int W = screen->w, H = screen->h;
	SDL_Surface* out = SDL_CreateRGBSurfaceWithFormat(0, W, H, 24, SDL_PIXELFORMAT_RGB24);
	if (!out) {
		SDL_FreeSurface(rgb);
		return false;
	}
	double k = fmax((double)W / rgb->w, (double)H / rgb->h);
	int cw = (int)(W / k), ch = (int)(H / k);
	SDL_Rect crop = {(rgb->w - cw) / 2, (rgb->h - ch) / 2, cw, ch};
	SDL_BlitScaled(rgb, &crop, out, NULL);
	SDL_FreeSurface(rgb);
	for (int y = 0; y < H; y++) {
		uint8_t* row = (uint8_t*)out->pixels + (size_t)y * out->pitch;
		for (int x = 0; x < W * 3; x++)
			row[x] = (uint8_t)(row[x] * 0.78f);
	}
	backup_once();
	bool ok = IMG_SavePNG(out, BG_PATH) == 0;
	SDL_FreeSurface(out);
	sync();
	return ok;
}

static bool apply_theme(int idx) {
	const Theme* t = &THEMES[idx];
	backup_once();
	for (int i = 0; i < 7; i++)
		CFG_setColor(i + 1, t->c[i]);
	if (idx == 0) {
		unlink(BG_PATH); // the standard look has no wallpaper
	} else {
		SDL_Surface* s = paint_surface(t, screen->w, screen->h);
		if (!s || IMG_SavePNG(s, BG_PATH) != 0) {
			if (s)
				SDL_FreeSurface(s);
			return false;
		}
		SDL_FreeSurface(s);
	}
	leds_set((int)t->led, t->led_effect, -1);
	FILE* f = fopen(CURRENT_FILE, "w");
	if (f) {
		fprintf(f, "%d\n", idx);
		fclose(f);
	}
	sync();
	return true;
}

// ------------------------------------------------------------------ preview
static void fill_rgba(SDL_Rect r, uint32_t rgba) {
	SDL_Surface* s = SDL_CreateRGBSurfaceWithFormat(0, r.w, r.h, 32, SDL_PIXELFORMAT_RGBA8888);
	if (!s)
		return;
	SDL_FillRect(s, NULL, SDL_MapRGBA(s->format, rgba >> 24, (rgba >> 16) & 255, (rgba >> 8) & 255, rgba & 255));
	SDL_SetSurfaceBlendMode(s, SDL_BLENDMODE_BLEND);
	SDL_BlitSurface(s, NULL, screen, &r);
	SDL_FreeSurface(s);
}
static SDL_Color col(uint32_t rgba) {
	return (SDL_Color){rgba >> 24, (rgba >> 16) & 255, (rgba >> 8) & 255, 255};
}
static void text(TTF_Font* f, const char* s, uint32_t c, int x, int y) {
	SDL_Surface* t = GFX_renderText(f, s, col(c));
	if (t) {
		SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){x, y, 0, 0});
		SDL_FreeSurface(t);
	}
}
// A full-screen sketch of the main menu in the theme. true = apply.
static bool preview(int idx) {
	const Theme* t = &THEMES[idx];
	SDL_Surface* bg = idx == 0 ? NULL : paint_surface(t, screen->w, screen->h);
	bool dirty = true, result = false;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_A)) {
			result = true;
			break;
		}
		if (PAD_justPressed(BTN_B))
			break;
		if (dirty) {
			GFX_clear(screen);
			if (bg)
				SDL_BlitSurface(bg, NULL, screen, NULL);
			int pad = SCALE1(PADDING * 2), ph = SCALE1(PILL_SIZE + 6), y = SCALE1(PILL_SIZE + PADDING * 3);
			text(font.small, ru ? t->name_ru : t->name_en, t->c[5], pad, SCALE1(PADDING));
			const char* rows_en[] = {"Game Boy Advance", "Super Nintendo", "PlayStation", "Settings"};
			const char* rows_ru[] = {"Game Boy Advance", "Super Nintendo", "PlayStation", "Настройки"};
			for (int i = 0; i < 4; i++) {
				const char* label = ru ? rows_ru[i] : rows_en[i];
				int tw = 0;
				GFX_measureText(font.large, label, &tw, NULL);
				SDL_Rect r = {pad, y, tw + pad * 2, ph};
				if (i == 0) {
					SDL_Rect wide = {pad, y, screen->w - pad * 2, ph};
					fill_rgba(wide, t->c[1]); // accent layer under the selection
					fill_rgba(r, t->c[0]);
					text(font.large, label, t->c[4], pad * 2, y + (ph - TTF_FontHeight(font.large)) / 2);
				} else
					text(font.large, label, t->c[3], pad * 2, y + (ph - TTF_FontHeight(font.large)) / 2);
				y += ph + SCALE1(6);
			}
			SDL_Rect bar = {pad, screen->h - ph - pad, screen->w - pad * 2, ph};
			fill_rgba(bar, t->c[2]);
			text(font.small, ru ? "A  ПРИМЕНИТЬ      B  НАЗАД" : "A  APPLY      B  BACK", t->c[5], pad * 2,
				 bar.y + (ph - TTF_FontHeight(font.small)) / 2);
			text(font.small, ru ? t->desc_ru : t->desc_en, t->c[5], pad, y + SCALE1(12));
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
	if (bg)
		SDL_FreeSurface(bg);
	return result;
}


// ------------------------------------------------------------------ stand clock
// Flip clock for a stand or a desk: two dark cards with big digits and a split
// line, 24-hour, the cards flip when they change. Date underneath. The picture
// moves a little each minute against burn-in. Starts dim; X toggles full brightness.
static SDL_Surface* make_card(TTF_Font* f, const char* txt, int w, int h) {
	SDL_Surface* c = SDL_CreateRGBSurfaceWithFormat(0, w, h, 32, SDL_PIXELFORMAT_RGBA8888);
	if (!c)
		return NULL;
	int rad = w / 14;
	SDL_LockSurface(c);
	for (int y = 0; y < h; y++) {
		Uint32* row = (Uint32*)((uint8_t*)c->pixels + (size_t)y * c->pitch);
		// top half a touch lighter than the bottom, like a real flap
		int base = y < h / 2 ? 0x2C - y * 6 / h : 0x22 - (y - h / 2) * 6 / h;
		for (int x = 0; x < w; x++) {
			float a = 1.f;
			int cx = x < rad ? rad - x : x >= w - rad ? x - (w - rad - 1) : 0;
			int cy = y < rad ? rad - y : y >= h - rad ? y - (h - rad - 1) : 0;
			if (cx && cy) {
				float d = sqrtf((float)(cx * cx + cy * cy)) - rad;
				a = d >= 1.f ? 0.f : d <= 0.f ? 1.f : 1.f - d;
			}
			row[x] = SDL_MapRGBA(c->format, base, base, base, (Uint8)(a * 255));
		}
	}
	SDL_UnlockSurface(c);
	I18N_pause();
	SDL_Surface* t = TTF_RenderUTF8_Blended(f, txt, (SDL_Color){0xEE, 0xEE, 0xEE, 255});
	I18N_resume();
	if (t) {
		SDL_SetSurfaceBlendMode(t, SDL_BLENDMODE_BLEND);
		SDL_BlitSurface(t, NULL, c, &(SDL_Rect){(w - t->w) / 2, (h - t->h) / 2, 0, 0});
		SDL_FreeSurface(t);
	}
	// the split between the flaps, with a hinge notch on each side
	int lh = h / 90 + 2;
	SDL_FillRect(c, &(SDL_Rect){0, h / 2 - lh / 2, w, lh}, SDL_MapRGBA(c->format, 0x08, 0x08, 0x08, 255));
	SDL_FillRect(c, &(SDL_Rect){0, h / 2 - lh * 2, lh * 2, lh * 4}, SDL_MapRGBA(c->format, 0, 0, 0, 255));
	SDL_FillRect(c, &(SDL_Rect){w - lh * 2, h / 2 - lh * 2, lh * 2, lh * 4}, SDL_MapRGBA(c->format, 0, 0, 0, 255));
	SDL_SetSurfaceBlendMode(c, SDL_BLENDMODE_BLEND);
	return c;
}
// One card mid-flip: t 0..1. First the old top flap folds down to the split,
// then the new bottom flap unfolds from it.
static void draw_flip(SDL_Surface* oldc, SDL_Surface* newc, int x, int y, float t) {
	int w = newc->w, h = newc->h, half = h / 2;
	SDL_Rect top = {0, 0, w, half}, bot = {0, half, w, h - half};
	if (t >= 1.f || !oldc) {
		SDL_BlitSurface(newc, NULL, screen, &(SDL_Rect){x, y, 0, 0});
		return;
	}
	SDL_BlitSurface(newc, &top, screen, &(SDL_Rect){x, y, 0, 0}); // new top behind the falling flap
	SDL_BlitSurface(oldc, &bot, screen, &(SDL_Rect){x, y + half, 0, 0}); // old bottom until covered
	if (t < 0.5f) {
		int fh = (int)(half * (1.f - t * 2.f));
		if (fh > 0)
			SDL_BlitScaled(oldc, &top, screen, &(SDL_Rect){x, y + half - fh, w, fh});
	} else {
		int fh = (int)(half * ((t - 0.5f) * 2.f));
		if (fh > 0)
			SDL_BlitScaled(newc, &bot, screen, &(SDL_Rect){x, y + half, w, fh});
	}
}
static void clock_mode(void) {
	static const char* WD_RU[] = {"Воскресенье", "Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота"};
	static const char* MON_RU[] = {"января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"};
	int H = screen->h, W = screen->w;
	int gap = W / 30, cw = (W - gap * 5) / 2, ch = H * 62 / 100;
	if (ch > cw * 13 / 10)
		ch = cw * 13 / 10;
	TTF_Font* big = TTF_OpenFont(RES_PATH "/font1.ttf", ch * 72 / 100);
	TTF_Font* mid = TTF_OpenFont(RES_PATH "/font1-cyrillic.ttf", H / 18);
	if (!big)
		big = font.large;
	if (!mid)
		mid = font.large;
	int saved_bright = GetBrightness();
	// starts dim (a bedside clock should not glare); X brings the normal brightness
	bool dim = true, dirty = true;
	SetBrightness(1);
	char shown_h[4] = "", shown_m[4] = "";
	SDL_Surface *ch_old = NULL, *ch_new = NULL, *cm_old = NULL, *cm_new = NULL;
	uint32_t flip_h = 0, flip_m = 0;
	const uint32_t FLIP_MS = 420;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (PAD_justPressed(BTN_B))
			break;
		if (PAD_justPressed(BTN_X)) {
			dim = !dim;
			SetBrightness(dim ? 1 : saved_bright);
			dirty = true;
		}
		time_t now = time(NULL);
		struct tm tmv;
		localtime_r(&now, &tmv);
		char hh[4], mm[4];
		snprintf(hh, sizeof(hh), "%02d", tmv.tm_hour);
		snprintf(mm, sizeof(mm), "%02d", tmv.tm_min);
		uint32_t ticks = SDL_GetTicks();
		if (strcmp(hh, shown_h)) {
			if (ch_old)
				SDL_FreeSurface(ch_old);
			ch_old = ch_new;
			ch_new = make_card(big, hh, cw, ch);
			flip_h = shown_h[0] ? ticks : 0;
			snprintf(shown_h, sizeof(shown_h), "%s", hh);
			dirty = true;
		}
		if (strcmp(mm, shown_m)) {
			if (cm_old)
				SDL_FreeSurface(cm_old);
			cm_old = cm_new;
			cm_new = make_card(big, mm, cw, ch);
			flip_m = shown_m[0] ? ticks : 0;
			snprintf(shown_m, sizeof(shown_m), "%s", mm);
			dirty = true;
		}
		bool animating = (flip_h && ticks - flip_h < FLIP_MS) || (flip_m && ticks - flip_m < FLIP_MS);
		if (dirty || animating) {
			GFX_clear(screen);
			// drift a few pixels each minute against burn-in
			int dx = ((tmv.tm_min % 7) - 3) * W / 300, dy = ((tmv.tm_min % 5) - 2) * H / 250;
			int date_h = mid ? TTF_FontHeight(mid) : 0;
			int y = (H - ch - date_h - gap) / 2 + dy;
			int x1 = (W - cw * 2 - gap) / 2 + dx, x2 = x1 + cw + gap;
			float th = flip_h ? fminf(1.f, (ticks - flip_h) / (float)FLIP_MS) : 1.f;
			float tm = flip_m ? fminf(1.f, (ticks - flip_m) / (float)FLIP_MS) : 1.f;
			if (ch_new)
				draw_flip(ch_old, ch_new, x1, y, th);
			if (cm_new)
				draw_flip(cm_old, cm_new, x2, y, tm);
			char date[96];
			if (ru)
				snprintf(date, sizeof(date), "%s, %d %s", WD_RU[tmv.tm_wday], tmv.tm_mday, MON_RU[tmv.tm_mon]);
			else
				strftime(date, sizeof(date), "%A, %B %d", &tmv);
			I18N_pause();
			SDL_Surface* d = TTF_RenderUTF8_Blended(mid, date, (SDL_Color){0x9A, 0x9A, 0x9A, 255});
			I18N_resume();
			if (d) {
				SDL_BlitSurface(d, NULL, screen, &(SDL_Rect){(W - d->w) / 2 + dx, y + ch + gap, 0, 0});
				SDL_FreeSurface(d);
			}
			if (!animating)
				UI_renderButtonHintBar(screen, (char*[]){"X", dim ? "BRIGHT" : "DIM", "B", "EXIT", NULL});
			GFX_flip(screen);
			dirty = false;
		} else {
			GFX_sync();
			SDL_Delay(40);
		}
	}
	SetBrightness(saved_bright);
	SDL_Surface* all[] = {ch_old, ch_new, cm_old, cm_new};
	for (int i = 0; i < 4; i++)
		if (all[i])
			SDL_FreeSurface(all[i]);
	if (big != font.large)
		TTF_CloseFont(big);
	if (mid != font.large)
		TTF_CloseFont(mid);
}

// ------------------------------------------------------------------ menu
static const struct {
	const char* en;
	const char* ru;
	int rgb;
} LED_COLORS[] = {
	{"White", "Белый", 0xFFFFFF}, {"Warm", "Тёплый", 0xFFB060}, {"Red", "Красный", 0xFF1A1A}, {"Orange", "Оранжевый", 0xFF6A00},
	{"Yellow", "Жёлтый", 0xFFE000}, {"Green", "Зелёный", 0x22FF44}, {"Mint", "Мятный", 0x3CF0B4}, {"Cyan", "Голубой", 0x00D8FF},
	{"Blue", "Синий", 0x2050FF}, {"Purple", "Фиолетовый", 0x9B3CFF}, {"Pink", "Розовый", 0xFF2EC4},
};
#define NCOL (int)(sizeof(LED_COLORS) / sizeof(LED_COLORS[0]))

int main(int argc, char* argv[]) {
	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	PWR_disableSleep();
	PWR_disableAutosleep();
	ru = I18N_enabled() != 0;
	if (argc > 1 && !strcmp(argv[1], "clock")) {
		clock_mode();
		QuitSettings();
		PWR_quit();
		PAD_quit();
		GFX_quit();
		return 0;
	}

	// rows: themes..., light colour, light effect, light brightness, restore
	int R_WALL = THEME_COUNT, R_LIST = THEME_COUNT + 1, R_COLOR = THEME_COUNT + 2, R_EFFECT = THEME_COUNT + 3,
		R_BRIGHT = THEME_COUNT + 4, R_SOUND = THEME_COUNT + 5, R_BOOT = THEME_COUNT + 6, R_RESTORE = THEME_COUNT + 7;
	int count = THEME_COUNT + 8;
	scan_photos();
	int photo = 0;
	char photo_name[256] = "";
	int sound = 0;
	{
		FILE* f = fopen(SHARED_USERDATA_PATH "/ui-sounds", "r");
		if (f) {
			if (fscanf(f, "%d", &sound) != 1)
				sound = 0;
			fclose(f);
		}
	}
	static const char* SOUND_EN[] = {"Off", "Soft", "Retro", "Clicks"};
	static const char* SOUND_RU[] = {"Выкл", "Мягкие", "Ретро", "Щелчки"};
	int sel = current_theme() >= 0 ? current_theme() : 0, scroll = 0;
	int led_col = 0, bright = leds_brightness(), effect = leds_effect();
	bool changed = false, dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	char bright_s[16];
	while (1) {
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (UI_statusBarChanged())
			dirty = true;
		if (PAD_navigateMenu(&sel, count))
			dirty = true;
		else if (PAD_justPressed(BTN_B))
			break;
		else if (PAD_justPressed(BTN_LEFT) || PAD_justPressed(BTN_RIGHT)) {
			int d = PAD_justPressed(BTN_RIGHT) ? 1 : -1;
			if (sel == R_WALL && nphotos > 0) {
				photo = (photo + d + nphotos) % nphotos;
			} else if (sel == R_COLOR) {
				led_col = (led_col + d + NCOL) % NCOL;
				leds_set(LED_COLORS[led_col].rgb, -1, -1);
				bright = leds_brightness();
			} else if (sel == R_EFFECT) {
				effect = effect == LED_BREATHE ? LED_STATIC : LED_BREATHE;
				leds_set(-1, effect, -1);
			} else if (sel == R_LIST) {
				if (menu_is_list())
					menu_to_tiles();
				else
					menu_to_list();
			} else if (sel == R_SOUND) {
				sound = (sound + d + 4) % 4;
				FILE* f = fopen(SHARED_USERDATA_PATH "/ui-sounds", "w");
				if (f) {
					fprintf(f, "%d\n", sound);
					fclose(f);
				}
			} else if (sel == R_BOOT) {
				if (exists(SHARED_USERDATA_PATH "/boot-anim-off"))
					unlink(SHARED_USERDATA_PATH "/boot-anim-off");
				else {
					FILE* f = fopen(SHARED_USERDATA_PATH "/boot-anim-off", "w");
					if (f)
						fclose(f);
				}
			} else if (sel == R_BRIGHT) {
				bright += d * 10;
				bright = bright < 0 ? 0 : bright > 100 ? 100 : bright;
				leds_set(-1, -1, bright);
			}
			dirty = true;
		} else if (PAD_justPressed(BTN_A)) {
			if (sel < THEME_COUNT) {
				if (preview(sel)) {
					GFX_clear(screen);
					GFX_flip(screen);
					if (apply_theme(sel)) {
						changed = true;
						if (sel != 0 && !menu_is_list() &&
							UI_confirmModal(screen, L("Show the menu as a list?", "Показывать меню списком?"),
											L("Tiles show only the accent colour on black. The list shows the wallpaper and all the theme's colours.",
											  "В плитках видно только акцентный цвет на чёрном. В списке видны обои и все цвета темы."),
											NULL, true, true))
							menu_to_list();
						effect = THEMES[sel].led_effect;
						bright = leds_brightness();
						UI_showMessage(screen, L("Theme applied. It shows when you leave.", "Тема применена — увидите после выхода."), 1800);
					} else
						UI_showMessage(screen, L("Could not save the wallpaper", "Не удалось сохранить обои"), 2000);
				}
			} else if (sel == R_WALL) {
				if (nphotos == 0)
					UI_showMessage(screen, L("Put photos in the Images folder first", "Сначала положите фото в папку Images"), 2200);
				else if (set_photo_wallpaper(photos[photo])) {
					if (!menu_is_list() &&
						UI_confirmModal(screen, L("Show the menu as a list?", "Показывать меню списком?"),
										L("The wallpaper shows behind the List layout; tiles stay on black.",
										  "Обои видны в виде «Список»; плитки остаются на чёрном фоне."),
										NULL, true, true))
						menu_to_list();
					UI_showMessage(screen, L("Wallpaper set. It shows when you leave.", "Обои установлены — увидите после выхода."), 1800);
				} else
					UI_showMessage(screen, L("Could not open this picture", "Не удалось открыть картинку"), 2000);
			} else if (sel == R_LIST) {
				if (menu_is_list())
					menu_to_tiles();
				else
					menu_to_list();
			} else if (sel == R_RESTORE) {
				if (UI_confirmModal(screen, L("Bring back your own look?", "Вернуть ваше прежнее оформление?"),
									L("Colours, wallpaper and lights as before the first theme.", "Цвета, обои и подсветка — как до первой темы."), NULL, true, true)) {
					if (restore_backup()) {
						changed = true;
						bright = leds_brightness();
						effect = leds_effect();
						UI_showMessage(screen, L("Restored", "Возвращено"), 1500);
					} else
						UI_showMessage(screen, L("Nothing to restore yet", "Пока нечего возвращать"), 1800);
				}
			}
			dirty = true;
		}
		if (dirty) {
			GFX_clear(screen);
			UI_renderMenuBar(screen, "Themes");
			ListLayout layout = UI_calcListLayout(screen);
			UISettingsItem* items = calloc((size_t)count, sizeof(UISettingsItem));
			int cur = current_theme();
			for (int i = 0; i < THEME_COUNT; i++) {
				items[i].label = ru ? THEMES[i].name_ru : THEMES[i].name_en;
				items[i].value = i == cur ? L("Current", "Текущая") : NULL;
				items[i].swatch = (int)(THEMES[i].c[0] >> 8);
				items[i].desc = ru ? THEMES[i].desc_ru : THEMES[i].desc_en;
			}
			if (nphotos) {
				const char* base = strrchr(photos[photo], '/');
				snprintf(photo_name, sizeof(photo_name), "%s", base ? base + 1 : photos[photo]);
			} else
				snprintf(photo_name, sizeof(photo_name), "%s", L("No photos", "Нет фото"));
			items[R_WALL] = (UISettingsItem){L("Wallpaper from a photo", "Обои из фото"), photo_name, -1, nphotos > 1,
											 L("LEFT/RIGHT picks a photo from the Images folder, A sets it.",
											   "ВЛЕВО/ВПРАВО — выбрать фото из папки Images, A — поставить."),
											 NULL, NULL};
			items[R_LIST] = (UISettingsItem){L("Menu layout", "Вид главного меню"),
											 menu_is_list() ? L("List", "Список") : L("Tiles", "Плитки"), -1, 1,
											 L("List shows the wallpaper and every theme colour; tiles show the accent only.",
											   "В списке видны обои и все цвета темы; в плитках — только акцентный цвет."),
											 NULL, NULL};
			items[R_COLOR] = (UISettingsItem){L("Light colour", "Цвет подсветки"), ru ? LED_COLORS[led_col].ru : LED_COLORS[led_col].en,
											  LED_COLORS[led_col].rgb, 1, L("LEFT/RIGHT to try colours on the device's lights.", "ВЛЕВО/ВПРАВО — примерить цвет прямо на подсветке."), NULL, NULL};
			items[R_EFFECT] = (UISettingsItem){L("Light effect", "Эффект подсветки"),
											   effect == LED_BREATHE ? L("Breathing", "Дыхание") : L("Steady", "Постоянно"), -1, 1,
											   L("Steady light or slow breathing.", "Ровный свет или медленное «дыхание»."), NULL, NULL};
			snprintf(bright_s, sizeof(bright_s), "%d%%", bright);
			items[R_BRIGHT] = (UISettingsItem){L("Light brightness", "Яркость подсветки"), bright_s, -1, 1,
											   L("0% turns the lights off.", "0% — подсветка выключена."), NULL, NULL};
			items[R_SOUND] = (UISettingsItem){L("Interface sounds", "Звуки интерфейса"), ru ? SOUND_RU[sound] : SOUND_EN[sound], -1, 1,
											  L("Short sounds when moving around the menus. Quiet while music plays.",
												"Короткие звуки при перемещении по меню. Молчат, пока играет музыка."),
											  NULL, NULL};
			items[R_BOOT] = (UISettingsItem){L("Boot animation", "Анимация загрузки"),
											 exists(SHARED_USERDATA_PATH "/boot-anim-off") ? L("Off", "Выкл") : L("On", "Вкл"), -1, 1,
											 L("Logo with a running bar while the device starts.", "Логотип с бегущей полосой, пока приставка загружается."),
											 NULL, NULL};
			items[R_RESTORE] = (UISettingsItem){L("Bring back my look", "Вернуть как было"), NULL, -1, 0,
												L("Undo the themes: your colours, wallpaper and lights from before.",
												  "Отменить темы: ваши прежние цвета, обои и подсветка."),
												NULL, NULL};
			UI_renderSettingsPage(screen, &layout, items, count, sel, &scroll, NULL);
			free(items);
			if (sel == R_WALL)
				UI_renderButtonHintBar(screen, (char*[]){"LEFT/RIGHT", "CHANGE", "A", "OK", "B", "BACK", NULL});
			else if (sel == R_COLOR || sel == R_EFFECT || sel == R_BRIGHT || sel == R_SOUND || sel == R_BOOT || sel == R_LIST)
				UI_renderButtonHintBar(screen, (char*[]){"LEFT/RIGHT", "CHANGE", "B", "BACK", NULL});
			else
				UI_renderButtonHintBar(screen, (char*[]){"A", sel < THEME_COUNT ? "PREVIEW" : "OK", "B", "BACK", NULL});
			GFX_flip(screen);
			dirty = false;
		} else
			GFX_sync();
	}
	(void)changed;
	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
