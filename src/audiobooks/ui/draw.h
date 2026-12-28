// "Аудиокниги": the canvas. Everything is laid out for 1024x768 and drawn in 32 bits; Draw_present
// copies the changed parts to the screen (dithered to 16 bits, or scaled when the screen is another size).
#ifndef ABOOK_DRAW_H
#define ABOOK_DRAW_H

#include <SDL2/SDL.h>
#include <stdbool.h>

#define DW 1024
#define DH 768
#define RGB(h) ((SDL_Color){(h) >> 16 & 255, (h) >> 8 & 255, (h) & 255, 255})
#define C_TEXT RGB(0xF5F5F7)
#define C_SOFT RGB(0xD0D0D7)
#define C_DIM RGB(0xB9B9C2)

typedef enum { LEFT, CENTRE, RIGHT } Align;

extern SDL_Surface* canvas; // 1024x768, XRGB8888

bool Draw_init(SDL_Surface* screen, const char* res_dir, const char* font_path);
void Draw_quit(void);

SDL_Surface* Draw_new(int w, int h);		   // an empty canvas-like surface
SDL_Surface* Draw_load(const char* name);	   // res/<name>.png as ARGB8888; free it yourself
SDL_Surface* Draw_sprite(const char* name);	   // the same, kept for the life of the program
void Draw_blit(SDL_Surface* s, int x, int y);  // onto the canvas
void Draw_part(SDL_Surface* s, SDL_Rect from, int x, int y);

// Text, centred vertically on cy. Returns its width; `shadow` is the soft one of the panel engravings.
int Draw_text(int px, const char* s, int x, int cy, SDL_Color c, Align a, bool shadow);
int Draw_width(int px, const char* s);
// Running time: digits of one width, so that the rest stands still.
int Draw_time(int px, const char* s, int x, int cy, SDL_Color c, Align a);
// Draw_text, cut with "…" to fit max_w.
int Draw_fit(int px, const char* s, int x, int cy, int max_w, SDL_Color c, Align a, bool shadow);
// A round key with its label; returns its width.
int Draw_key(const char* label, int x, int cy);
int Draw_keyWidth(const char* label);

void Draw_pill(SDL_Rect r, uint32_t c); // a bar with round ends

void Draw_dirty(SDL_Rect r); // this part of the canvas has changed
void Draw_dirtyAll(void);
bool Draw_present(SDL_Surface* screen); // false: nothing had changed

#endif
