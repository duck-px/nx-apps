// Settings has the button layout Xbox: it swaps A/B and X/Y, and the hints name the printed caps. In the firmware
// the apps are built with (scripts/native/sdk.env, ru38) the icons of the bottom line did not follow that, so "X remove"
// stood for the button with Y on it. caps.h puts caps_icon in place of GFX_buttonIcon:
// it translates the icon's name first.
//
// Delete this folder and its `include` lines when RU_COMMIT moves to a firmware newer than ru40: it does the same itself.
#include <ctype.h>
#include <stdio.h>
#include <string.h>
#include "api.h"
#include "caps.h"

#undef GFX_buttonIcon // here the firmware's own

SDL_Surface* caps_icon(const char* file, int h, int black) {
	char face[2] = {0, 0};
	if (file && file[0] && !file[1]) {
		char up[2] = {(char)toupper((unsigned char)file[0]), 0};
		face[0] = (char)tolower((unsigned char)PAD_buttonLabel(up)[0]);
		file = face;
	}
	return GFX_buttonIcon(file, h, black);
}

const char* caps_text(const char* text) {
	static char out[400];
	snprintf(out, sizeof(out), "%s", text);
	for (char* c = out; *c; c++) {
		if (!strchr("ABXY", *c) || (c > out && !strchr(" («", c[-1])) || (c[1] && !strchr(" .,:;)", c[1])))
			continue;
		char one[2] = {*c, 0};
		*c = PAD_buttonLabel(one)[0];
	}
	return out;
}
