// Duck Shop apps: the device's side of a Rust app. The screen, buttons, sleep and power come from the firmware's
// common code, exactly as in its own apps; everything drawn comes from Rust (kit/src/device.rs) as 1024x768 RGBA.
#include <msettings.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "defines.h"
#include "api.h"
#include "config.h"
#include "i18n.h"
#include "ui_keyboard.h"
#include "display_helper.h"
#include "ffplay_engine.h"

#define W 1024
#define H 768

typedef struct { // the same in kit/src/device.rs
	uint32_t pressed, repeated, held, released;
	uint32_t accent;
	int32_t light, battery, charging, wifi, xbox, indicator, level, redraw, quit;
} NxFrame;

int app_main(void);
static SDL_Surface* screen;
static SDL_Surface* canvas; // only for a screen of another size
static volatile sig_atomic_t quit;
static IndicatorType indicator;

static void (*volatile stop_video)(void); // set while a video plays

static void on_signal(int s) {
	(void)s;
	quit = 1;
	if (stop_video)
		stop_video();
}

void nx_frame(NxFrame* f) {
	static uint32_t polled;
	static int charging, charge = -1, wifi;
	memset(f, 0, sizeof(*f));
	GFX_startFrame();
	PAD_poll();
	bool woke = false;
	IndicatorType was = indicator;
	PWR_update(&woke, &indicator, NULL, NULL);
	uint32_t now = SDL_GetTicks();
	if (charge < 0 || woke || now - polled > 5000) {
		polled = now;
		PLAT_getBatteryStatusFine(&charging, &charge);
		wifi = PWR_isOnline();
	}
	for (int id = 0; id < BTN_ID_HOME; id++) {
		int b = 1 << id;
		if (PAD_justPressed(b))
			f->pressed |= b;
		if (PAD_justRepeated(b))
			f->repeated |= b;
		if (PAD_isPressed(b))
			f->held |= b;
		if (PAD_justReleased(b))
			f->released |= b;
	}
	// MENU acts when it is let go, and not after MENU+volume
	f->pressed &= ~(uint32_t)BTN_MENU;
	if (PAD_tappedMenu(now))
		f->pressed |= BTN_MENU;
	f->light = CFG_isLight();
	f->accent = CFG_getAccent(f->light);
	f->battery = charge;
	f->charging = charging;
	f->wifi = wifi;
	f->xbox = PAD_buttonLabel("A")[0] != 'A';
	f->indicator = indicator == INDICATOR_VOLUME ? 1 : indicator == INDICATOR_BRIGHTNESS ? 2 : 0;
	f->level = f->indicator == 1 ? GetVolume() * 5 : f->indicator == 2 ? GetBrightness() * 10 : 0;
	f->redraw = woke || was != indicator;
	f->quit = quit;
}

// 8 to 5-6-5 bits with an ordered dither: soft shadows and gradients would show bands without it
static void to565(const uint8_t* rgba, SDL_Surface* d) {
	static const uint8_t bayer[4][4] = {{0, 8, 2, 10}, {12, 4, 14, 6}, {3, 11, 1, 9}, {15, 7, 13, 5}};
	for (int y = 0; y < H; y++) {
		const uint8_t* s = rgba + y * W * 4;
		uint16_t* o = (uint16_t*)((uint8_t*)d->pixels + y * d->pitch);
		const uint8_t* b = bayer[y & 3];
		for (int x = 0; x < W; x++, s += 4) {
			uint32_t t = b[x & 3], r = s[0] + (t >> 1), g = s[1] + (t >> 2), l = s[2] + (t >> 1);
			r = r > 255 ? 255 : r, g = g > 255 ? 255 : g, l = l > 255 ? 255 : l;
			o[x] = (uint16_t)((r >> 3) << 11 | (g >> 2) << 5 | l >> 3);
		}
	}
}

void nx_present(const uint8_t* rgba) {
	if (screen->w == W && screen->h == H && screen->format->format == SDL_PIXELFORMAT_RGB565)
		to565(rgba, screen);
	else {
		if (!canvas)
			canvas = SDL_CreateRGBSurfaceWithFormat(0, W, H, 16, SDL_PIXELFORMAT_RGB565);
		to565(rgba, canvas);
		int w = screen->w, h = w * H / W;
		if (h > screen->h)
			h = screen->h, w = h * W / H;
		SDL_FillRect(screen, NULL, 0);
		SDL_BlitScaled(canvas, NULL, screen, &(SDL_Rect){(screen->w - w) / 2, (screen->h - h) / 2, w, h});
	}
	GFX_flip(screen);
}

void nx_idle(void) {
	GFX_sync();
}

// the firmware's own keyboard; the text goes into `out`, false when cancelled
int nx_keyboard(const char* title, const char* initial, char* out, int size) {
	char* s = UIKeyboard_openWith(title, initial, 0);
	PAD_reset();
	if (!s)
		return 0;
	snprintf(out, size, "%s", s);
	free(s);
	return 1;
}

void nx_stay_awake(int on) {
	if (on)
		PWR_disableAutosleep();
	else
		PWR_enableAutosleep();
}

typedef struct { // the same in kit/src/device.rs
	const char *path, *title, *key;
	const char* subs[8];
	int32_t sub_count, inner_subs, start, stream;
} NxPlay;

// The firmware's ffplay over the whole screen, until it is closed. False when it could not open the input.
int nx_play(const NxPlay* p, int32_t* at, int32_t* len) {
	static FfplayConfig c;
	memset(&c, 0, sizeof(c));
	if (strlen(p->path) >= sizeof(c.path))
		return 0;
	strcpy(c.path, p->path);
	snprintf(c.title, sizeof(c.title), "%s", p->title);
	snprintf(c.decryption_key, sizeof(c.decryption_key), "%s", p->key);
	c.is_stream = p->stream;
	c.start_position_sec = p->start;
	c.screen_width = screen->w;
	for (int i = 0; i < p->sub_count && i < 8 && i < MAX_SUBTITLE_FILES; i++)
		snprintf(c.subtitle_paths[c.subtitle_count++], sizeof(c.subtitle_paths[0]), "%s", p->subs[i]);
	if (c.subtitle_count) {
		snprintf(c.subtitle_path, sizeof(c.subtitle_path), "%s", c.subtitle_paths[0]);
		c.subtitle_is_external = true;
	} else if (p->inner_subs)
		snprintf(c.subtitle_path, sizeof(c.subtitle_path), "%s", p->path);
	stop_video = FfplayEngine_signalStop;
	PWR_disableAutosleep();
	int code = FfplayEngine_play(&c);
	PWR_enableAutosleep();
	stop_video = NULL;
	SDL_Surface* s = DisplayHelper_getReinitScreen();
	if (s)
		screen = s;
	int a = 0, d = 0;
	if (!p->stream && FfplayEngine_getLastPosition(&a, &d))
		*at = a, *len = d;
	return code != -1 && code != 127 && !FfplayEngine_lastFailed();
}

int app_early(void); // a program that works without a screen this time

int main(void) {
	int early = app_early();
	if (early >= 0)
		return early;
	signal(SIGINT, on_signal);
	signal(SIGTERM, on_signal);
	signal(SIGPIPE, SIG_IGN);
	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	int r = app_main();
	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return r;
}
