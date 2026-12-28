#ifndef __I18N_H__
#define __I18N_H__

// Display-time UI translation (Russian). Text is translated only where it is drawn or measured
// (GFX_renderText / GFX_measureText / GFX_renderTextWrapped and the wrap/blit helpers), so program
// logic, config values and comparisons keep the original English strings.
//
// Lookup order: exact match in the phrase table, then printf-style templates ("Connected to %s").
// Template translations refer to captured values as {1}, {2}... and pick Russian plural forms with
// {N:форма1|форма2|форма5} (by the integer in capture N).
//
// Turn translation off without reflashing: create an empty file /mnt/SDCARD/.userdata/shared/lang-en
// (checked once per process start).

#include <stddef.h>

// Translate `s`. Returns `s` itself when there is no translation, a pointer into the static table for an
// exact match, or `buf` (filled, NUL-terminated) for a template match.
const char* I18N_tr(const char* s, char* buf, size_t n);

// Same, with an internal rotating set of buffers (8 x 2 KB). Use the result before the 8th later call.
const char* I18N_trs(const char* s);

// 1 when translation is active.
int I18N_enabled(void);

// Pause translation (nests): text drawn in between stays as given. Used for physical button names drawn in a
// button's disc or pill (SELECT, START, MENU, L1...), which must match the labels printed on the device.
void I18N_pause(void);
void I18N_resume(void);

#endif
