#pragma once
// "Cheats for my games" (NX Redux RU): fetch only the .cht files of the games on
// the card from libretro-database on GitHub; list the rest in Отчёты/Без читов.txt.
#include "cheatdb_data.h"

typedef struct {
	int games;			 // games looked at
	int added;			 // cheat files downloaded now
	int already;		 // already had their cheat file
	int missing;		 // no cheats in the database (listed in Отчёты/Без читов.txt)
	int failed_consoles; // consoles whose list could not be fetched
	int unchecked;		 // their games (not counted above)
	char error[64];		 // "github" when GitHub could not be reached at all
} CheatdbMineResult;

// status: what is going on; pct: 0..100, or -1 for "busy".
typedef void (*CheatdbMineProgress)(const char* status, int pct, void* ud);

// roms: the card's Roms folder. 0 on success, -1 when GitHub could not be reached.
int CheatdbMine_run(const CheatdbPaths* p, const char* roms, CheatdbMineProgress cb, void* ud, CheatdbMineResult* r);
