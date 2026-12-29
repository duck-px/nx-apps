#ifndef GAMES_H
#define GAMES_H
// The games on the card (paths under Roms), their names, consoles and pictures. No SDL here.
#include <stdbool.h>

int Games_collect(const char* root, char*** out); // returns how many; free with Games_free
void Games_free(char** list, int n);
void Games_name(const char* path, char* out, int sz);	 // map.txt name, else the file name without tags
void Games_console(const char* path, char* out, int sz); // "Game Boy Advance"
bool Games_art(const char* path, char* out, int sz);
#endif
