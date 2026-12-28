#include "deck.h"
#include "draw.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

// A reel is drawn in a 400x400 box, big enough for its shadow, which lies 9 px lower.
#define BOX 400
#define BOX_Y (REEL_Y - 200 + 9)
#define HUB_Y (REEL_Y - BOX_Y) // the axle inside the box
#define REEL_R0 176
#define TAPE_MIN 66.f
#define TAPE_MAX 152.f
#define TAPE_RGB 0x6B3E27
#define TAPE_LIT 0xB98263
#define PIN_Y 498
#define RUN_Y 516
#define RAD (float)(M_PI / 180)
#define LIGHTS 256

static SDL_Surface *reel, *shadow, *pack; // reel: colours multiplied by alpha, 1 px of margin
static SDL_Surface *back, *taped;		  // the panel; the panel with the tape on it
static uint32_t* under[2];				  // behind each reel: colour, and in the top byte how much of the reel's shadow shows
static uint8_t* light_at;				  // the light on a reel does not turn with it: which of LIGHTS by the angle
static uint8_t light[LIGHTS][256];
static float angle[2], wound[2] = {-1, -1};
static bool threaded;
static SDL_Thread* helper; // draws the right reel on a second core
static SDL_sem *go, *ready;
static bool leaving;
static int help(void* arg);

float Deck_radius(float full) {
	full = full < 0 ? 0 : full > 1 ? 1 : full;
	return sqrtf(TAPE_MIN * TAPE_MIN + full * (TAPE_MAX * TAPE_MAX - TAPE_MIN * TAPE_MIN));
}

static uint32_t* row(SDL_Surface* s, int y) { return (uint32_t*)((uint8_t*)s->pixels + y * s->pitch); }

static uint32_t mix(uint32_t d, uint32_t c, float a) {
	int k = (int)(a * 256 + 0.5f);
	uint32_t rb = d & 0xFF00FF, g = d & 0x00FF00;
	rb += (((c & 0xFF00FF) - rb) * k) >> 8;
	g += (((c & 0x00FF00) - g) * k) >> 8;
	return (d & 0xFF000000) | (rb & 0xFF00FF) | (g & 0x00FF00);
}

// The glare: white and dark sectors around the axle, laid over like the "overlay" blend.
static void make_light(void) {
	static const float stops[][3] = {{0, 1, .75f}, {.14f, 0, .28f}, {.34f, 0, .40f}, {.50f, 1, .50f}, {.63f, 0, .40f}, {.86f, 0, .28f}, {1.001f, 1, .75f}};
	for (int i = 0; i < LIGHTS; i++) {
		float t = (i + .5f) / LIGHTS;
		int k = 0;
		while (t >= stops[k + 1][0])
			k++;
		const float *p = stops[k], *q = stops[k + 1];
		float f = (t - p[0]) / (q[0] - p[0]), a = p[2] + (q[2] - p[2]) * f;
		float c = (p[1] * p[2] + (q[1] * q[2] - p[1] * p[2]) * f) / a;
		for (int v = 0; v < 256; v++) {
			float b = v / 255.f, o = b < .5f ? 2 * b * c : 1 - 2 * (1 - b) * (1 - c);
			light[i][v] = (uint8_t)((b + a * (o - b)) * 255 + .5f);
		}
	}
	for (int y = 0; y < BOX; y++)
		for (int x = 0; x < BOX; x++) {
			float dx = x + .5f - 200, dy = y + .5f - HUB_Y;
			float t = (atan2f(dx, -dy) / RAD + 24) / 360; // clockwise from the top
			t -= floorf(t);
			light_at[y * BOX + x] = (uint8_t)(t * LIGHTS);
		}
}

bool Deck_init(void) {
	SDL_Surface* r = Draw_load("reel");
	shadow = Draw_load("reel-shadow");
	pack = Draw_load("pack");
	back = Draw_new(DW, DH);
	taped = Draw_new(DW, DH);
	light_at = malloc(BOX * BOX);
	under[0] = malloc(BOX * BOX * 4);
	under[1] = malloc(BOX * BOX * 4);
	reel = SDL_CreateRGBSurfaceWithFormat(0, 354, 354, 32, SDL_PIXELFORMAT_ARGB8888);
	if (!r || !shadow || !pack || !back || !taped || !light_at || !under[0] || !under[1] || !reel || r->w != 352 ||
		shadow->w != BOX || pack->w != 316)
		return false;
	SDL_FillRect(reel, NULL, 0);
	for (int y = 0; y < 352; y++) {
		uint32_t *s = row(r, y), *d = row(reel, y + 1) + 1;
		for (int x = 0; x < 352; x++) {
			uint32_t p = s[x], a = p >> 24;
			d[x] = a << 24 | ((p >> 16 & 255) * a / 255) << 16 | ((p >> 8 & 255) * a / 255) << 8 | (p & 255) * a / 255;
		}
	}
	SDL_FreeSurface(r);
	make_light();
	angle[1] = 40;
	go = SDL_CreateSemaphore(0);
	ready = SDL_CreateSemaphore(0);
	helper = go && ready ? SDL_CreateThread(help, "reel", NULL) : NULL;
	return true;
}

void Deck_quit(void) {
	if (helper) {
		leaving = true;
		SDL_SemPost(go);
		SDL_WaitThread(helper, NULL);
	}
	SDL_DestroySemaphore(go);
	SDL_DestroySemaphore(ready);
	SDL_FreeSurface(reel);
	SDL_FreeSurface(shadow);
	SDL_FreeSurface(pack);
	SDL_FreeSurface(back);
	SDL_FreeSurface(taped);
	free(light_at);
	free(under[0]);
	free(under[1]);
}

// ------------------------------------------------------------------ the tape
// A smooth line through n points.
static void line(SDL_Surface* s, const float (*p)[2], int n, float width, uint32_t c, float op) {
	float x0 = 1e9f, y0 = 1e9f, x1 = -1e9f, y1 = -1e9f, h = width / 2;
	for (int i = 0; i < n; i++) {
		x0 = fminf(x0, p[i][0]), x1 = fmaxf(x1, p[i][0]);
		y0 = fminf(y0, p[i][1]), y1 = fmaxf(y1, p[i][1]);
	}
	int ya = SDL_max(0, (int)(y0 - h - 1)), yb = SDL_min(s->h - 1, (int)(y1 + h + 1));
	int xa = SDL_max(0, (int)(x0 - h - 1)), xb = SDL_min(s->w - 1, (int)(x1 + h + 1));
	for (int y = ya; y <= yb; y++) {
		uint32_t* o = row(s, y);
		for (int x = xa; x <= xb; x++) {
			float px = x + .5f, py = y + .5f, best = 1e9f;
			for (int i = 0; i + 1 < n; i++) {
				float ax = p[i][0], ay = p[i][1], bx = p[i + 1][0] - ax, by = p[i + 1][1] - ay;
				float t = ((px - ax) * bx + (py - ay) * by) / (bx * bx + by * by + 1e-6f);
				t = t < 0 ? 0 : t > 1 ? 1 : t;
				float dx = px - ax - t * bx, dy = py - ay - t * by, d = dx * dx + dy * dy;
				if (d < best)
					best = d;
			}
			float a = h + .5f - sqrtf(best);
			if (a > 0)
				o[x] = mix(o[x], c, (a > 1 ? 1 : a) * op);
		}
	}
}

// From where the tape leaves the winding, around the guide roller, to the straight run.
static void strand(int side, float r) {
	float cx = side ? REEL_R : REEL_L, px = side ? 982 : 42, py = PIN_Y;
	float f = atan2f(py - REEL_Y, px - cx), a = acosf(r / hypotf(px - cx, py - REEL_Y));
	float t = f + (side ? -a : a);
	float p[10][2] = {{cx + r * cosf(t), REEL_Y + r * sinf(t)}};
	for (int i = 0; i <= 8; i++) {
		float u = i * 90 / 8.f * RAD;
		p[i + 1][0] = side ? 964 + 18 * cosf(u) : 60 - 18 * cosf(u);
		p[i + 1][1] = PIN_Y + 18 * sinf(u);
	}
	line(taped, (const float(*)[2])p, 10, 3.5f, TAPE_RGB, 1);
}

static void make_under(int side) {
	int x0 = (side ? REEL_R : REEL_L) - 200;
	float r = wound[side];
	for (int y = 0; y < BOX; y++) {
		const uint32_t* s = row(taped, BOX_Y + y) + x0;
		uint32_t* o = under[side] + y * BOX;
		float dy = y + .5f - HUB_Y;
		for (int x = 0; x < BOX; x++) {
			uint32_t c = s[x] & 0xFFFFFF, open = 255;
			if (threaded) {
				float dx = x + .5f - 200, d2 = dx * dx + dy * dy;
				// the winding throws a short shadow down
				float ds = r + 6 - sqrtf(dx * dx + (dy - 5) * (dy - 5));
				if (ds > 0)
					c = mix(c, 0, fminf(1, ds / 12) * .7f);
				if (d2 < (r + 1) * (r + 1)) {
					float a = r - sqrtf(d2) + .5f;
					a = a > 1 ? 1 : a < 0 ? 0 : a;
					int px = x - 200 + 158, py = y - HUB_Y + 158;
					if (px >= 0 && py >= 0 && px < 316 && py < 316)
						c = mix(c, row(pack, py)[px] & 0xFFFFFF, a);
					open = (uint32_t)((1 - a) * 255);
				}
			}
			o[x] = open << 24 | c;
		}
	}
}

static void rewind_tape(void) {
	SDL_SetSurfaceBlendMode(back, SDL_BLENDMODE_NONE);
	SDL_BlitSurface(back, NULL, taped, NULL);
	if (threaded) {
		line(taped, (const float[][2]){{60, 521}, {964, 521}}, 2, 4, 0, .45f);
		strand(0, wound[0]);
		strand(1, wound[1]);
		line(taped, (const float[][2]){{60, RUN_Y}, {964, RUN_Y}}, 2, 3.5f, TAPE_RGB, 1);
		line(taped, (const float[][2]){{60, RUN_Y - 1.2f}, {964, RUN_Y - 1.2f}}, 2, 1, TAPE_LIT, 1);
	}
	make_under(0);
	make_under(1);
	// the strands at the sides and the run below; the counter and the words between the reels stay
	const SDL_Rect parts[] = {{0, BOX_Y, 394, RUN_Y - 8 - BOX_Y}, {630, BOX_Y, DW - 630, RUN_Y - 8 - BOX_Y}, {0, RUN_Y - 8, DW, 18}};
	SDL_SetSurfaceBlendMode(taped, SDL_BLENDMODE_NONE);
	for (int i = 0; i < 3; i++) {
		SDL_Rect to = parts[i];
		SDL_BlitSurface(taped, &parts[i], canvas, &to);
		Draw_dirty(parts[i]);
	}
}

void Deck_setBack(bool with_tape, float heard) {
	SDL_SetSurfaceBlendMode(canvas, SDL_BLENDMODE_NONE);
	SDL_BlitSurface(canvas, NULL, back, NULL);
	threaded = with_tape;
	wound[0] = Deck_radius(1 - heard);
	wound[1] = Deck_radius(heard);
	rewind_tape();
}

void Deck_setHeard(float heard) {
	float l = Deck_radius(1 - heard), r = Deck_radius(heard);
	if (fabsf(l - wound[0]) < .25f && fabsf(r - wound[1]) < .25f)
		return;
	wound[0] = l;
	wound[1] = r;
	rewind_tape();
}

// ------------------------------------------------------------------ the reels
void Deck_turn(float dt, float speed) {
	for (int i = 0; i < 2; i++)
		angle[i] = fmodf(angle[i] - 9000 * speed * dt / wound[i], 360);
}

// Four neighbours mixed in 8-bit steps, two channels at a time.
static inline uint32_t sample(const uint32_t* p, int pitch, int fx, int fy) {
	const uint32_t M = 0xFF00FF;
	uint32_t a = p[0], b = p[1], c = p[pitch], d = p[pitch + 1];
	uint32_t rb1 = (a & M) * 256 + ((b & M) - (a & M)) * fx, ag1 = (a >> 8 & M) * 256 + ((b >> 8 & M) - (a >> 8 & M)) * fx;
	uint32_t rb2 = (c & M) * 256 + ((d & M) - (c & M)) * fx, ag2 = (c >> 8 & M) * 256 + ((d >> 8 & M) - (c >> 8 & M)) * fx;
	rb1 = rb1 >> 8 & M, ag1 = ag1 >> 8 & M, rb2 = rb2 >> 8 & M, ag2 = ag2 >> 8 & M;
	return ((rb1 * 256 + (rb2 - rb1) * fy) >> 8 & M) | ((ag1 * 256 + (ag2 - ag1) * fy) & 0xFF00FF00);
}

static void draw_reel(int side) {
	int x0 = (side ? REEL_R : REEL_L) - 200;
	int c = (int)lroundf(cosf(angle[side] * RAD) * 65536), s = (int)lroundf(sinf(angle[side] * RAD) * 65536);
	const uint32_t* rp = reel->pixels;
	int rw = reel->pitch / 4;
	const uint32_t* sp = shadow->pixels;
	int sw = shadow->pitch / 4;
	for (int y = 0; y < BOX; y++) {
		uint32_t* o = row(canvas, BOX_Y + y) + x0;
		const uint32_t* u = under[side] + y * BOX;
		const uint8_t* la = light_at + y * BOX;
		// halves of this row covered by the shadow's circle and by the reel's
		int sy2 = 2 * y + 1 - 400, ry2 = 2 * y + 1 - 2 * HUB_Y;
		int sh = 200 * 200 - sy2 * sy2 / 4, rh = REEL_R0 * REEL_R0 - ry2 * ry2 / 4;
		sh = sh > 0 ? (int)sqrtf(sh) : 0;
		rh = rh > 0 ? (int)sqrtf(rh) + 1 : 0;
		int from = 200 - SDL_max(sh, rh), to = 400 - from;
		from = SDL_max(from, 0), to = SDL_min(to, BOX);
		// source positions, 16.16; the picture turned by +angle means looking back by -angle
		int dx2 = 2 * from + 1 - 400;
		int sx = (int)(((int64_t)c * dx2 + (int64_t)s * sy2) / 2) + (200 << 16), sy = (int)(((int64_t)-s * dx2 + (int64_t)c * sy2) / 2) + (200 << 16);
		int rx = (int)(((int64_t)c * dx2 + (int64_t)s * ry2) / 2) + (177 << 16) - 32768, ry = (int)(((int64_t)-s * dx2 + (int64_t)c * ry2) / 2) + (177 << 16) - 32768;
		for (int x = from; x < to; x++, sx += c, sy -= s, rx += c, ry -= s) {
			uint32_t p = u[x], r = 0;
			bool on = x >= 200 - rh && x < 200 + rh;
			if (on) {
				int ix = rx >> 16, iy = ry >> 16;
				if (ix >= 0 && iy >= 0 && ix < 353 && iy < 353)
					r = sample(rp + iy * rw + ix, rw, rx >> 8 & 255, ry >> 8 & 255);
			}
			uint32_t ra = r >> 24;
			if (ra < 255) {
				uint32_t k = p >> 24;
				if (k) {
					int ix = sx >> 16, iy = sy >> 16;
					if (ix >= 0 && iy >= 0 && ix < BOX && iy < BOX)
						k = 256 - ((sp[iy * sw + ix] & 255) * (k + 1) >> 8);
					else
						k = 256;
				} else
					k = 256;
				k = k * (256 - ra - (ra >> 7)) >> 8;
				r += ((p & 0xFF00FF) * k >> 8 & 0xFF00FF) + ((p >> 8 & 0xFF) * k & 0xFF00);
			}
			if (on) {
				const uint8_t* l = light[la[x]];
				r = l[r >> 16 & 255] << 16 | l[r >> 8 & 255] << 8 | l[r & 255];
			}
			o[x] = r;
		}
	}
}

// The right reel is drawn on a second core: the boxes do not touch each other.
static int help(void* arg) {
	(void)arg;
	while (SDL_SemWait(go) == 0 && !leaving) {
		draw_reel(1);
		SDL_SemPost(ready);
	}
	return 0;
}

void Deck_draw(void) {
	if (helper)
		SDL_SemPost(go);
	draw_reel(0);
	if (helper)
		SDL_SemWait(ready);
	else
		draw_reel(1);
	Draw_dirty((SDL_Rect){REEL_L - 200, BOX_Y, BOX, BOX});
	Draw_dirty((SDL_Rect){REEL_R - 200, BOX_Y, BOX, BOX});
}

// ------------------------------------------------------------------ the meters
static float level[2]; // 0 at rest, 1 at +3
static bool moving;

// Where the needle stands for a level in VU, on the printed scale.
static float vu_angle(float vu) {
	static const float at[][2] = {{-40, -46}, {-20, -44}, {-10, -27}, {-7, -17}, {-5, -8}, {-3, 3}, {0, 20}, {3, 42}};
	if (vu <= at[0][0])
		return at[0][1];
	for (int i = 0; i < 7; i++)
		if (vu < at[i + 1][0])
			return at[i][1] + (at[i + 1][1] - at[i][1]) * (vu - at[i][0]) / (at[i + 1][0] - at[i][0]);
	return 42;
}

void Meters_feed(const int16_t* v, int count, bool playing, float dt) {
	moving = false;
	for (int ch = 0; ch < 2; ch++) {
		float goal = 0;
		if (playing && count > 1) {
			double sum = 0;
			for (int i = ch; i < count; i += 2)
				sum += (double)v[i] * v[i];
			// 0 VU is -16 dBFS: narrators are mastered around -20
			float rms = (float)sqrt(sum / (count / 2)) / 32768, vu = rms > 0 ? 20 * log10f(rms) + 16 : -99;
			goal = (vu_angle(vu) + 46) / 88;
		}
		float was = level[ch];
		level[ch] += (goal - level[ch]) * fminf(1, dt * 7);
		if (!playing && level[ch] < .004f)
			level[ch] = 0;
		if (fabsf(level[ch] - was) > .0005f)
			moving = true;
	}
}

bool Meters_moving(void) { return moving; }

void Meters_draw(void) {
	for (int ch = 0; ch < 2; ch++) {
		SDL_Rect r = {ch ? 232 : 32, 562, 188, 104};
		SDL_SetSurfaceBlendMode(back, SDL_BLENDMODE_NONE);
		SDL_BlitSurface(back, &r, canvas, &(SDL_Rect){r.x, r.y, 0, 0});
		float a = (-46 + level[ch] * 88) * RAD, s = sinf(a), c = cosf(a), px = r.x + 94, py = 562 + 111;
		float dark[2][2] = {{px + 13 * s, py - 13 * c}, {px + 83 * s, py - 83 * c}};
		float soft[2][2] = {{px + 2.5f * c + 13 * s, py + 2.5f * s - 13 * c}, {px + 2.5f * c + 79 * s, py + 2.5f * s - 79 * c}};
		line(canvas, (const float(*)[2])soft, 2, 3, 0x5A3A10, .35f);
		line(canvas, (const float(*)[2])dark, 2, 2.5f, 0x120C04, 1);
		Draw_dirty(r);
	}
}
