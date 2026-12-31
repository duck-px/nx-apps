#pragma once
// "Cheats for my games" (NX Redux RU): fetch only the .cht files of the games on
// the card from libretro-database on GitHub; list the rest in Отчёты/Без читов.txt.
#include "cheatdb_data.h"

typedef struct {
	int games;	  // games looked at
	int added;	  // cheat files downloaded now
	int already;  // already had their cheat file
	int missing;  // no cheats in the database (listed in Отчёты/Без читов.txt)
	int failed;	  // there are cheats, but the download failed
	bool stopped; // not all games were looked at: the user pressed B, or
	bool offline; // several downloads in a row failed
} CheatdbMineResult;

// status: what is going on; pct: 0..100. false: stop here, what is downloaded stays.
typedef bool (*CheatdbMineProgress)(const char* status, int pct, void* ud);

// roms: the card's Roms folder. 0 on success, -1 when the app's own list is not there.
int CheatdbMine_run(const CheatdbPaths* p, const char* roms, CheatdbMineProgress cb, void* ud, CheatdbMineResult* r);
