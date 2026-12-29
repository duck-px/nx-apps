#pragma once
// Include after api.h and before ui/bento.h (see caps.c).
#include "api.h"

// GFX_buttonIcon with the letter printed on the cap.
SDL_Surface* caps_icon(const char* file, int h, int black);
#define GFX_buttonIcon caps_icon

// The letters of the face buttons inside a sentence ("X: as in system"), as printed on the caps.
const char* caps_text(const char* text);
