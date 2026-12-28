// Clock (Duck Shop app for NX Redux RU): a big flip clock for a stand or a desk.
// Self-contained: it needs nothing from other apps, only the firmware's fonts and libraries.
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "i18n.h"
#include "ui_buttonhintbar.h"

static bool ru;
static SDL_Surface* screen;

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
	bool was_animating = false;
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
		// one more frame when a flip ends: the cards land and the buttons come back
		if (was_animating && !animating)
			dirty = true;
		was_animating = animating;
		if (dirty || animating) {
			// solid black, not GFX_clear's transparent one: the last minute must not show through
			SDL_FillRect(screen, NULL, SDL_MapRGBA(screen->format, 0, 0, 0, 255));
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

int main(void) {
	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	PWR_disableSleep();
	PWR_disableAutosleep();
	ru = I18N_enabled() != 0;

	clock_mode();

	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
