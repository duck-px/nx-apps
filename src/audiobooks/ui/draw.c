#include "draw.h"
#include <SDL2/SDL_image.h>
#include <SDL2/SDL_ttf.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

SDL_Surface* canvas;
static char res[512], font_file[512];
static struct {
	int px;
	TTF_Font* f;
} fonts[12];
static struct {
	char name[24];
	SDL_Surface* s;
} sprites[32];
static SDL_Rect dirty[16];
static int ndirty;

SDL_Surface* Draw_new(int w, int h) {
	return SDL_CreateRGBSurfaceWithFormat(0, w, h, 32, SDL_PIXELFORMAT_RGB888);
}

bool Draw_init(SDL_Surface* screen, const char* res_dir, const char* font_path) {
	(void)screen;
	snprintf(res, sizeof(res), "%s", res_dir);
	snprintf(font_file, sizeof(font_file), "%s", font_path);
	if (!TTF_WasInit())
		TTF_Init();
	canvas = Draw_new(DW, DH);
	return canvas != NULL;
}

void Draw_quit(void) {
	for (int i = 0; i < 12; i++)
		if (fonts[i].f)
			TTF_CloseFont(fonts[i].f);
	for (int i = 0; i < 32; i++)
		SDL_FreeSurface(sprites[i].s);
	SDL_FreeSurface(canvas);
	memset(fonts, 0, sizeof(fonts));
	memset(sprites, 0, sizeof(sprites));
	canvas = NULL;
}

SDL_Surface* Draw_load(const char* name) {
	char p[600];
	snprintf(p, sizeof(p), "%s/%s.png", res, name);
	SDL_Surface* raw = IMG_Load(p);
	SDL_Surface* s = raw ? SDL_ConvertSurfaceFormat(raw, SDL_PIXELFORMAT_ARGB8888, 0) : NULL;
	SDL_FreeSurface(raw);
	if (!s)
		fprintf(stderr, "abook: no picture %s: %s\n", p, SDL_GetError());
	return s;
}

SDL_Surface* Draw_sprite(const char* name) {
	for (int i = 0; i < 32; i++) {
		if (!sprites[i].name[0]) {
			snprintf(sprites[i].name, sizeof(sprites[i].name), "%s", name);
			sprites[i].s = Draw_load(name);
		}
		if (!strcmp(sprites[i].name, name))
			return sprites[i].s;
	}
	return NULL;
}

void Draw_part(SDL_Surface* s, SDL_Rect from, int x, int y) {
	if (s)
		SDL_BlitSurface(s, &from, canvas, &(SDL_Rect){x, y, 0, 0});
}
void Draw_blit(SDL_Surface* s, int x, int y) {
	if (s)
		SDL_BlitSurface(s, NULL, canvas, &(SDL_Rect){x, y, 0, 0});
}

// ------------------------------------------------------------------ text
static TTF_Font* font(int px) {
	int i = 0;
	while (i < 11 && fonts[i].f && fonts[i].px != px)
		i++;
	if (fonts[i].f && fonts[i].px != px) {
		TTF_CloseFont(fonts[i].f);
		fonts[i].f = NULL;
	}
	if (!fonts[i].f) {
		fonts[i].px = px;
		fonts[i].f = TTF_OpenFont(font_file, px);
		if (!fonts[i].f)
			fprintf(stderr, "abook: no font %s\n", font_file);
	}
	return fonts[i].f;
}

int Draw_width(int px, const char* s) {
	int w = 0;
	TTF_Font* f = font(px);
	if (f && s[0])
		TTF_SizeUTF8(f, s, &w, NULL);
	return w;
}

int Draw_text(int px, const char* s, int x, int cy, SDL_Color c, Align a, bool shadow) {
	TTF_Font* f = font(px);
	if (!f || !s[0])
		return 0;
	SDL_Surface* t = TTF_RenderUTF8_Blended(f, s, c);
	if (!t)
		return 0;
	int w = t->w, tx = a == LEFT ? x : a == CENTRE ? x - w / 2 : x - w;
	// centre the capitals, not the line box: that is what the eye lines up
	int ty = cy - TTF_FontAscent(f) + (px * 73 + 100) / 200;
	if (shadow) {
		SDL_SetSurfaceColorMod(t, 0, 0, 0);
		SDL_SetSurfaceAlphaMod(t, 170);
		SDL_BlitSurface(t, NULL, canvas, &(SDL_Rect){tx, ty + 1, 0, 0});
		SDL_SetSurfaceAlphaMod(t, 80);
		SDL_BlitSurface(t, NULL, canvas, &(SDL_Rect){tx, ty + 2, 0, 0});
		SDL_SetSurfaceColorMod(t, 255, 255, 255);
		SDL_SetSurfaceAlphaMod(t, 255);
	}
	SDL_BlitSurface(t, NULL, canvas, &(SDL_Rect){tx, ty, 0, 0});
	SDL_FreeSurface(t);
	return w;
}

int Draw_fit(int px, const char* s, int x, int cy, int max_w, SDL_Color c, Align a, bool shadow) {
	char b[512];
	snprintf(b, sizeof(b), "%s", s);
	size_t n = strlen(b);
	if (n > sizeof(b) - 4)
		n = sizeof(b) - 4;
	while (n > 0 && Draw_width(px, b) > max_w) {
		do
			n--;
		while (n > 0 && ((unsigned char)b[n] & 0xC0) == 0x80);
		size_t e = n;
		while (e > 0 && (b[e - 1] == ' ' || b[e - 1] == ',' || b[e - 1] == '.'))
			e--; // no "word …"
		snprintf(b + e, sizeof(b) - e, "…");
		if (Draw_width(px, b) <= max_w)
			break;
		snprintf(b, sizeof(b), "%s", s);
	}
	return n ? Draw_text(px, b, x, cy, c, a, shadow) : 0;
}

int Draw_keyWidth(const char* label) {
	// one letter or an arrow: round; START, L1: a pill
	int chars = 0;
	for (const char* p = label; *p; p++)
		chars += ((unsigned char)*p & 0xC0) != 0x80;
	return chars < 2 ? 34 : SDL_max(34, Draw_width(18, label) + 18);
}

int Draw_key(const char* label, int x, int cy) {
	SDL_Surface* k = Draw_sprite("key"); // 34x34 with its shadow, 5 px in and 3 px down in 44x44
	int w = Draw_keyWidth(label), y = cy - 17 - 3;
	if (k) {
		Draw_part(k, (SDL_Rect){0, 0, 22, 44}, x - 5, y);
		for (int i = 0; i < w - 34; i++)
			Draw_part(k, (SDL_Rect){22, 0, 1, 44}, x + 17 + i, y);
		Draw_part(k, (SDL_Rect){22, 0, 22, 44}, x + w - 17, y);
	}
	Draw_text(18, label, x + w / 2, cy, RGB(0x0A0A0C), CENTRE, false);
	return w;
}

// ------------------------------------------------------------------ to the screen
int Draw_time(int px, const char* s, int x, int cy, SDL_Color c, Align a) {
	int cell = Draw_width(px, "0"), w = 0;
	for (int pass = 0; pass < 2; pass++) {
		int at = a == RIGHT ? x - w : a == CENTRE ? x - w / 2 : x;
		for (const char* p = s; *p;) {
			char t[256];
			bool digit = *p >= '0' && *p <= '9';
			size_t n = digit ? 1 : strcspn(p, "0123456789");
			n = SDL_min(n, sizeof(t) - 1);
			memcpy(t, p, n);
			t[n] = 0;
			p += n;
			int tw = digit ? cell : Draw_width(px, t);
			if (pass && digit)
				Draw_text(px, t, at + cell / 2, cy, c, CENTRE, true);
			else if (pass)
				Draw_text(px, t, at, cy, c, LEFT, true);
			at += tw;
			if (!pass)
				w += tw;
		}
	}
	return w;
}

void Draw_pill(SDL_Rect r, uint32_t c) {
	float h = SDL_min(r.w, r.h) / 2.f;
	for (int y = SDL_max(r.y, 0); y < r.y + r.h && y < DH; y++) {
		uint32_t* o = (uint32_t*)((uint8_t*)canvas->pixels + y * canvas->pitch);
		for (int x = SDL_max(r.x, 0); x < r.x + r.w && x < DW; x++) {
			float dx = x + .5f - r.x, dy = y + .5f - r.y;
			dx = SDL_max(SDL_max(h - dx, dx - (r.w - h)), 0);
			dy = SDL_max(SDL_max(h - dy, dy - (r.h - h)), 0);
			float a = h + .5f - SDL_sqrtf(dx * dx + dy * dy);
			int k = a >= 1 ? 256 : a <= 0 ? 0 : (int)(a * 256);
			uint32_t d = o[x], rb = d & 0xFF00FF, g = d & 0x00FF00;
			rb += (((c & 0xFF00FF) - rb) * k) >> 8;
			g += (((c & 0x00FF00) - g) * k) >> 8;
			o[x] = (rb & 0xFF00FF) | (g & 0x00FF00);
		}
	}
}

void Draw_dirty(SDL_Rect r) {
	SDL_Rect all = {0, 0, DW, DH};
	if (!SDL_IntersectRect(&r, &all, &r))
		return;
	if (ndirty == 16) {
		dirty[0] = all;
		ndirty = 1;
	} else
		dirty[ndirty++] = r;
}
void Draw_dirtyAll(void) {
	dirty[0] = (SDL_Rect){0, 0, DW, DH};
	ndirty = 1;
}

// 8 to 5-6-5 bits with an ordered dither: the brushed metal would show bands without it
static void to565(SDL_Surface* d, SDL_Rect r) {
	static const uint8_t bayer[4][4] = {{0, 8, 2, 10}, {12, 4, 14, 6}, {3, 11, 1, 9}, {15, 7, 13, 5}};
	for (int y = r.y; y < r.y + r.h; y++) {
		const uint32_t* s = (const uint32_t*)((uint8_t*)canvas->pixels + y * canvas->pitch);
		uint16_t* o = (uint16_t*)((uint8_t*)d->pixels + y * d->pitch);
		const uint8_t* b = bayer[y & 3];
		for (int x = r.x; x < r.x + r.w; x++) {
			uint32_t p = s[x], t = b[x & 3];
			uint32_t R = (p >> 16 & 255) + (t >> 1), G = (p >> 8 & 255) + (t >> 2), B = (p & 255) + (t >> 1);
			R = R > 255 ? 255 : R, G = G > 255 ? 255 : G, B = B > 255 ? 255 : B;
			o[x] = (uint16_t)((R >> 3) << 11 | (G >> 2) << 5 | B >> 3);
		}
	}
}

// The changed part of the canvas onto a screen of another size, `to` being where the whole canvas goes.
static void scale(SDL_Surface* screen, SDL_Rect to, SDL_Rect r) {
	int bpp = screen->format->BytesPerPixel, sx = (DW << 8) / to.w, sy = (DH << 8) / to.h;
	int x0 = SDL_max(0, r.x * to.w / DW - 1), x1 = SDL_min(to.w, (r.x + r.w) * to.w / DW + 2);
	int y0 = SDL_max(0, r.y * to.h / DH - 1), y1 = SDL_min(to.h, (r.y + r.h) * to.h / DH + 2);
	for (int y = y0; y < y1; y++) {
		int v = SDL_max(0, SDL_min(y * sy + sy / 2 - 128, (DH - 1) * 256 - 1)), fy = v & 255;
		const uint32_t* a = (const uint32_t*)((uint8_t*)canvas->pixels + (v >> 8) * canvas->pitch);
		const uint32_t* b = (const uint32_t*)((const uint8_t*)a + canvas->pitch);
		uint8_t* o = (uint8_t*)screen->pixels + (to.y + y) * screen->pitch + (to.x + x0) * bpp;
		for (int x = x0; x < x1; x++, o += bpp) {
			int u = SDL_max(0, SDL_min(x * sx + sx / 2 - 128, (DW - 1) * 256 - 1)), k = u >> 8, fx = u & 255, c[3];
			for (int i = 0; i < 3; i++) {
				int s = i * 8, p = (a[k] >> s & 255) * (256 - fx) + (a[k + 1] >> s & 255) * fx;
				int q = (b[k] >> s & 255) * (256 - fx) + (b[k + 1] >> s & 255) * fx;
				c[i] = (p * (256 - fy) + q * fy) >> 16;
			}
			uint32_t out = SDL_MapRGB(screen->format, c[2], c[1], c[0]);
			if (bpp == 2)
				*(uint16_t*)o = (uint16_t)out;
			else
				*(uint32_t*)o = out;
		}
	}
}

bool Draw_present(SDL_Surface* screen) {
	if (!ndirty)
		return false;
	SDL_SetSurfaceBlendMode(canvas, SDL_BLENDMODE_NONE);
	if (screen->w != DW || screen->h != DH) {
		// another panel or HDMI: as large as it fits, smoothed
		int w = screen->w, h = w * DH / DW;
		if (h > screen->h)
			h = screen->h, w = h * DW / DH;
		for (int i = 0; i < ndirty; i++)
			scale(screen, (SDL_Rect){(screen->w - w) / 2, (screen->h - h) / 2, w, h}, dirty[i]);
	} else
		for (int i = 0; i < ndirty; i++) {
			if (screen->format->format == SDL_PIXELFORMAT_RGB565)
				to565(screen, dirty[i]);
			else {
				SDL_Rect at = dirty[i];
				SDL_BlitSurface(canvas, &dirty[i], screen, &at);
			}
		}
	ndirty = 0;
	return true;
}
