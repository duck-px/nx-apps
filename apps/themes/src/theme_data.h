#ifndef THEME_DATA_H
#define THEME_DATA_H
// Ready-made looks (NX Redux RU): interface colours, a wallpaper painted on the
// device (no image files to ship), and a matching light colour.
#include <stdint.h>

enum { WP_SOLID, WP_VGRAD, WP_NIGHT, WP_SYNTH, WP_ARCADE, WP_CRT, WP_MIAMI, WP_GLASS, WP_IOS_DARK, WP_IOS_LIGHT, WP_PAPER };
enum { LED_STATIC = 4, LED_BREATHE = 2 };

typedef struct {
	const char* name_en;
	const char* name_ru;
	const char* desc_en;
	const char* desc_ru;
	uint32_t c[7]; // colours 1..7 as 0xRRGGBBAA (alpha = opacity)
	int wallpaper;
	uint32_t wp_a, wp_b; // wallpaper colours 0xRRGGBB
	uint32_t led;		 // 0xRRGGBB
	int led_effect;
} Theme;

extern const Theme THEMES[];
extern const int THEME_COUNT;

// Paint the wallpaper of theme t into rgb (w*h*3 bytes).
void Theme_paint(const Theme* t, int w, int h, uint8_t* rgb);
#endif
