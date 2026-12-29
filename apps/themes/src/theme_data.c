// See theme_data.h. Colours: 1 selected pill, 2 primary accent, 3 secondary
// accent/surfaces, 4 list text, 5 selected text, 6 hints, 7 (unused, kept).
#include "theme_data.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

#define C(rgb, a) (((uint32_t)(rgb) << 8) | (a))

const Theme THEMES[] = {
	{"Standard", "Стандартная", "The look NX Redux comes with.", "Оформление NX Redux по умолчанию.",
	 {C(0xdcdcdc, 0xff), C(0x006666, 0xff), C(0x1e2329, 0xff), C(0xdcdcdc, 0xff), C(0x000000, 0xff), C(0xdcdcdc, 0xff), C(0x000000, 0xff)},
	 WP_SOLID, 0x000000, 0x000000, 0xFFFFFF, LED_STATIC},
	// --- minimalism
	{"Minimal · Graphite", "Минимализм · Графит", "Near-black, soft grey, nothing extra.", "Почти чёрный, мягкий серый, ничего лишнего.",
	 {C(0xEDEDED, 0xff), C(0x3A3A3A, 0xff), C(0x1C1C1C, 0xff), C(0xCFCFCF, 0xff), C(0x111111, 0xff), C(0x8A8A8A, 0xff), C(0x000000, 0xff)},
	 WP_VGRAD, 0x161616, 0x0C0C0C, 0xD8D8D8, LED_BREATHE},
	{"Minimal · Paper", "Минимализм · Бумага", "A light theme, warm like paper.", "Светлая тема, тёплая, как бумага.",
	 {C(0x1E1E1E, 0xff), C(0xC9C5BC, 0xff), C(0xDAD6CE, 0xff), C(0x2A2A2A, 0xff), C(0xF5F3EE, 0xff), C(0x6E6A62, 0xff), C(0x000000, 0xff)},
	 WP_PAPER, 0xEEEBE4, 0xE2DED5, 0xFFC98A, LED_STATIC},
	{"Minimal · Night", "Минимализм · Ночь", "Deep blue, calm on the eyes in the dark.", "Глубокий синий, спокойный для глаз в темноте.",
	 {C(0xE6ECFF, 0xff), C(0x2A3557, 0xff), C(0x121A30, 0xff), C(0xC3CDEB, 0xff), C(0x0B1020, 0xff), C(0x7D89AD, 0xff), C(0x000000, 0xff)},
	 WP_NIGHT, 0x141B2E, 0x070A14, 0x3A5BFF, LED_BREATHE},
	{"Minimal · Mint", "Минимализм · Мята", "Dark green-grey with a fresh mint accent.", "Тёмный серо-зелёный и свежий мятный акцент.",
	 {C(0xBFF5E0, 0xff), C(0x1F3B33, 0xff), C(0x13221E, 0xff), C(0xCFE7DF, 0xff), C(0x0C1A16, 0xff), C(0x6E9488, 0xff), C(0x000000, 0xff)},
	 WP_VGRAD, 0x13221E, 0x09110F, 0x3CF0B4, LED_STATIC},
	// --- 80s
	{"80s · Synthwave", "80-е · Синтвейв", "Neon sunset over a grid road.", "Неоновый закат над сеткой-дорогой.",
	 {C(0xFF4FD8, 0xff), C(0x00E5FF, 0xff), C(0x2A0E4A, 0xff), C(0xFFD6FA, 0xff), C(0x1A0630, 0xff), C(0x9C86E6, 0xff), C(0x000000, 0xff)},
	 WP_SYNTH, 0x12002B, 0xFF2E97, 0xFF2EC4, LED_BREATHE},
	{"80s · Arcade", "80-е · Аркада", "Black cabinet, yellow and hot pink.", "Чёрный аркадный автомат, жёлтый и розовый неон.",
	 {C(0xFFE600, 0xff), C(0xFF2E63, 0xff), C(0x1B1B1B, 0xff), C(0x5CFFB8, 0xff), C(0x000000, 0xff), C(0xFF9F1C, 0xff), C(0x000000, 0xff)},
	 WP_ARCADE, 0x050505, 0x1A0A2A, 0xFFE600, LED_STATIC},
	{"80s · Terminal", "80-е · Терминал", "Green phosphor screen of an old computer.", "Зелёный экран старого компьютера.",
	 {C(0x33FF66, 0xff), C(0x0F3D1E, 0xff), C(0x061A0D, 0xff), C(0x33FF66, 0xff), C(0x031007, 0xff), C(0x1F9E44, 0xff), C(0x000000, 0xff)},
	 WP_CRT, 0x031007, 0x0A2A14, 0x22FF55, LED_STATIC},
	{"80s · Miami", "80-е · Майами", "Pastel turquoise and pink.", "Пастельные бирюза и розовый.",
	 {C(0xFFFFFF, 0xff), C(0xFF7EB6, 0xff), C(0x083D4A, 0xff), C(0xF0FFFE, 0xff), C(0x0A3A40, 0xff), C(0xC2F2F0, 0xff), C(0x000000, 0xff)},
	 WP_MIAMI, 0x0ABAB5, 0xFF7EB6, 0x00E0D0, LED_BREATHE},
	// --- glass and iOS
	{"Glass", "Стекло", "Frosted see-through panels over colour (glassmorphism).", "Матовые полупрозрачные панели поверх цвета (glassmorphism).",
	 {C(0xFFFFFF, 0xC8), C(0xFFFFFF, 0x40), C(0xFFFFFF, 0x26), C(0xFFFFFF, 0xff), C(0x1B1B2F, 0xff), C(0xEAEAF5, 0xff), C(0x000000, 0xff)},
	 WP_GLASS, 0x2B1D5C, 0x0E1B4D, 0xB48CFF, LED_BREATHE},
	{"iOS · Dark", "iOS · Тёмная", "Liquid glass over a soft gradient, system blue.", "«Жидкое стекло» на мягком градиенте, системный синий.",
	 {C(0xFFFFFF, 0xE6), C(0x0A84FF, 0xff), C(0x2C2C2E, 0xB3), C(0xF2F2F7, 0xff), C(0x000000, 0xff), C(0x8E8E93, 0xff), C(0x000000, 0xff)},
	 WP_IOS_DARK, 0x1B2A6B, 0x4A1F6E, 0x0A84FF, LED_STATIC},
	{"iOS · Light", "iOS · Светлая", "Bright and airy with system blue.", "Светлая и воздушная, с системным синим.",
	 {C(0x007AFF, 0xff), C(0xFFFFFF, 0xB3), C(0xFFFFFF, 0x99), C(0x1C1C1E, 0xff), C(0xFFFFFF, 0xff), C(0x6C6C70, 0xff), C(0x000000, 0xff)},
	 WP_IOS_LIGHT, 0xDCE8FF, 0xF6E3F4, 0x5AC8FA, LED_STATIC},
};
const int THEME_COUNT = (int)(sizeof(THEMES) / sizeof(THEMES[0]));

static float clampf(float v) { return v < 0 ? 0 : v > 1 ? 1 : v; }
static void rgbf(uint32_t c, float* r, float* g, float* b) {
	*r = ((c >> 16) & 255) / 255.f, *g = ((c >> 8) & 255) / 255.f, *b = (c & 255) / 255.f;
}
static void put(uint8_t* p, float r, float g, float b) {
	p[0] = (uint8_t)(clampf(r) * 255 + .5f), p[1] = (uint8_t)(clampf(g) * 255 + .5f), p[2] = (uint8_t)(clampf(b) * 255 + .5f);
}
static float lerp(float a, float b, float t) { return a + (b - a) * t; }
// tiny ordered noise so gradients do not band
static float dither(int x, int y) {
	static const int m[4][4] = {{0, 8, 2, 10}, {12, 4, 14, 6}, {3, 11, 1, 9}, {15, 7, 13, 5}};
	return (m[y & 3][x & 3] - 7.5f) / 255.f / 2.f;
}

typedef struct {
	float x, y, r, cr, cg, cb, a;
} Blob;
static void blobs(int w, int h, uint8_t* rgb, const Blob* bl, int n) {
	for (int y = 0; y < h; y++)
		for (int x = 0; x < w; x++) {
			uint8_t* p = rgb + ((size_t)y * w + x) * 3;
			float r = p[0] / 255.f, g = p[1] / 255.f, b = p[2] / 255.f;
			for (int i = 0; i < n; i++) {
				float dx = x / (float)w - bl[i].x, dy = (y / (float)h - bl[i].y) * h / (float)w;
				float k = expf(-(dx * dx + dy * dy) / (bl[i].r * bl[i].r)) * bl[i].a;
				r = lerp(r, bl[i].cr, k), g = lerp(g, bl[i].cg, k), b = lerp(b, bl[i].cb, k);
			}
			put(p, r + dither(x, y), g + dither(x, y), b + dither(x, y));
		}
}

void Theme_paint(const Theme* t, int w, int h, uint8_t* rgb) {
	float ar, ag, ab, br, bg, bb;
	rgbf(t->wp_a, &ar, &ag, &ab);
	rgbf(t->wp_b, &br, &bg, &bb);
	// base: vertical gradient a -> b (solid when equal)
	for (int y = 0; y < h; y++) {
		float k = (float)y / (h - 1);
		for (int x = 0; x < w; x++)
			put(rgb + ((size_t)y * w + x) * 3, lerp(ar, br, k) + dither(x, y), lerp(ag, bg, k) + dither(x, y),
				lerp(ab, bb, k) + dither(x, y));
	}
	switch (t->wallpaper) {
	case WP_PAPER: { // faint fibres
		srand(7);
		for (int y = 0; y < h; y++)
			for (int x = 0; x < w; x++) {
				uint8_t* p = rgb + ((size_t)y * w + x) * 3;
				int n = (rand() % 7) - 3;
				for (int c = 0; c < 3; c++) {
					int v = p[c] + n;
					p[c] = (uint8_t)(v < 0 ? 0 : v > 255 ? 255 : v);
				}
			}
		break;
	}
	case WP_NIGHT: {
		Blob b[] = {{0.85f, 0.1f, 0.45f, 0.18f, 0.25f, 0.55f, 0.35f}};
		blobs(w, h, rgb, b, 1);
		srand(3);
		for (int i = 0; i < w * h / 2500; i++) { // a few stars
			int x = rand() % w, y = rand() % (h * 2 / 3);
			int v = 140 + rand() % 115;
			uint8_t* p = rgb + ((size_t)y * w + x) * 3;
			p[0] = p[1] = (uint8_t)v, p[2] = 255;
		}
		break;
	}
	case WP_SYNTH: {
		int horizon = h * 58 / 100;
		// sky: deep purple to magenta near the horizon
		for (int y = 0; y < horizon; y++) {
			float k = powf((float)y / horizon, 1.6f);
			for (int x = 0; x < w; x++)
				put(rgb + ((size_t)y * w + x) * 3, lerp(0.07f, 1.0f, k) + dither(x, y), lerp(0.0f, 0.18f, k), lerp(0.17f, 0.59f, k) + dither(x, y));
		}
		// sun: yellow->pink disc with cut stripes, its bottom at the horizon
		float cx = w / 2.f, cy = horizon - h * 0.02f, R = h * 0.26f;
		for (int y = (int)(cy - R); y < horizon; y++)
			for (int x = (int)(cx - R); x < (int)(cx + R); x++) {
				if (x < 0 || y < 0 || x >= w)
					continue;
				float d = hypotf(x - cx, y - cy);
				if (d > R)
					continue;
				float k = (y - (cy - R)) / (2 * R);
				float band = (y - (cy - R * 0.45f)) / (R * 0.55f); // stripes on the lower part
				if (band > 0) {
					float period = R * 0.16f, thick = period * (0.15f + 0.5f * band);
					if (fmodf(y - (cy - R * 0.45f), period) < thick)
						continue;
				}
				float edge = clampf((R - d) / 2.f);
				uint8_t* p = rgb + ((size_t)y * w + x) * 3;
				float r = lerp(p[0] / 255.f, 1.0f, edge), g = lerp(p[1] / 255.f, lerp(0.9f, 0.25f, k), edge),
					  b = lerp(p[2] / 255.f, lerp(0.3f, 0.6f, k), edge);
				put(p, r, g, b);
			}
		// ground: dark with a perspective grid in cyan/magenta
		for (int y = horizon; y < h; y++) {
			float z = (float)(y - horizon) / (h - horizon); // 0 at horizon .. 1 at bottom
			for (int x = 0; x < w; x++) {
				float r = 0.06f, g = 0.0f, b = 0.12f;
				float glow = expf(-z * 7.f) * 0.5f;
				r += glow, b += glow * 0.6f;
				// vertical lines converge to the centre
				float u = (x - w / 2.f) / (w / 2.f) / (z + 0.02f);
				float lu = fabsf(u * 4.f - roundf(u * 4.f));
				// horizontal lines get denser to the horizon
				float v = 1.f / (z + 0.04f);
				float lv = fabsf(v * 0.9f - roundf(v * 0.9f));
				// line width in pixels stays about 1.5 px on both families
				float px_u = 4.f / ((w / 2.f) * (z + 0.02f)); // u-units per pixel
				float px_v = 0.9f / ((z + 0.04f) * (z + 0.04f) * (h - horizon)); // v-units per pixel
				float line = fmaxf(clampf(1.f - lu / (1.5f * px_u)), clampf(1.f - lv / fminf(0.45f, 1.5f * px_v)));
				line *= clampf(z * 6.f);
				put(rgb + ((size_t)y * w + x) * 3, lerp(r, 1.0f, line * 0.85f), lerp(g, 0.25f, line), lerp(b, 0.85f, line));
			}
		}
		break;
	}
	case WP_ARCADE: {
		Blob b[] = {{0.15f, 0.2f, 0.35f, 1.0f, 0.18f, 0.39f, 0.35f}, {0.9f, 0.85f, 0.35f, 1.0f, 0.9f, 0.0f, 0.22f}};
		blobs(w, h, rgb, b, 2);
		for (int y = 0; y < h; y += 3) // scanlines
			for (int x = 0; x < w; x++) {
				uint8_t* p = rgb + ((size_t)y * w + x) * 3;
				p[0] = (uint8_t)(p[0] * 0.6f), p[1] = (uint8_t)(p[1] * 0.6f), p[2] = (uint8_t)(p[2] * 0.6f);
			}
		break;
	}
	case WP_CRT: {
		for (int y = 0; y < h; y++)
			for (int x = 0; x < w; x++) {
				float dx = (x - w / 2.f) / (w / 2.f), dy = (y - h / 2.f) / (h / 2.f);
				float vig = clampf(1.f - (dx * dx + dy * dy) * 0.45f);
				float scan = (y % 3 == 0) ? 0.55f : 1.f;
				put(rgb + ((size_t)y * w + x) * 3, 0.01f * vig, (0.03f + 0.1f * vig) * scan, 0.015f * vig);
			}
		break;
	}
	case WP_MIAMI: { // horizontal gradient turquoise -> pink, soft sun
		for (int y = 0; y < h; y++)
			for (int x = 0; x < w; x++) {
				float k = clampf((x / (float)w) * 0.7f + (y / (float)h) * 0.5f - 0.1f);
				put(rgb + ((size_t)y * w + x) * 3, lerp(ar, br, k) + dither(x, y), lerp(ag, bg, k) + dither(x, y), lerp(ab, bb, k));
			}
		Blob b[] = {{0.72f, 0.3f, 0.18f, 1.0f, 0.95f, 0.75f, 0.55f}, {0.2f, 0.9f, 0.5f, 0.05f, 0.25f, 0.35f, 0.5f}};
		blobs(w, h, rgb, b, 2);
		break;
	}
	case WP_GLASS: {
		Blob b[] = {{0.2f, 0.25f, 0.30f, 0.98f, 0.45f, 0.70f, 0.85f},
					{0.85f, 0.2f, 0.28f, 0.30f, 0.55f, 1.00f, 0.85f},
					{0.6f, 0.85f, 0.32f, 1.00f, 0.72f, 0.45f, 0.75f},
					{0.05f, 0.95f, 0.25f, 0.35f, 0.95f, 0.85f, 0.6f}};
		blobs(w, h, rgb, b, 4);
		break;
	}
	case WP_IOS_DARK: {
		Blob b[] = {{0.1f, 0.1f, 0.55f, 0.10f, 0.35f, 0.95f, 0.7f},
					{0.95f, 0.95f, 0.6f, 0.75f, 0.25f, 0.85f, 0.6f},
					{0.8f, 0.15f, 0.3f, 0.25f, 0.85f, 0.95f, 0.35f}};
		blobs(w, h, rgb, b, 3);
		for (int y = 0; y < h; y++) // darken toward the bottom for legibility
			for (int x = 0; x < w; x++) {
				uint8_t* p = rgb + ((size_t)y * w + x) * 3;
				float k = 1.f - 0.45f * (y / (float)h);
				p[0] = (uint8_t)(p[0] * k), p[1] = (uint8_t)(p[1] * k), p[2] = (uint8_t)(p[2] * k);
			}
		break;
	}
	case WP_IOS_LIGHT: {
		Blob b[] = {{0.15f, 0.15f, 0.45f, 0.62f, 0.80f, 1.0f, 0.8f}, {0.9f, 0.85f, 0.5f, 1.0f, 0.82f, 0.92f, 0.8f}, {0.85f, 0.1f, 0.3f, 0.85f, 1.0f, 0.95f, 0.6f}};
		blobs(w, h, rgb, b, 3);
		break;
	}
	default:
		break;
	}
}
