#define _GNU_SOURCE
// "Cheats for my games": instead of the whole database, look at the games on the card and
// fetch only their .cht files from the libretro-database repository on GitHub:
//   1. cheats.idx next to the app lists every cheat file of the database and the commit it
//      was made from (scripts/cheats.py), so nothing has to be asked over the network,
//   2. each game is matched by its title (tags, regions and "The" ignored),
//   3. matches come from raw.githubusercontent.com at that commit (no limit on requests).
// Games with no cheat file are written to Отчёты/Без читов.txt. Every file added
// goes into the manifest, so "Remove" takes them away like the full database.
#include "cheatdb_mine.h"

#include <ctype.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include "defines.h"
#include "arcade_names.h"
#include "wget_fetch.h"

#define RAW_CHT "https://raw.githubusercontent.com/libretro/libretro-database/"

// the folder a console tag reads its cheats from (as minarch does)
static const char* cheat_tag(const char* tag) {
	static const struct {
		const char *from, *to;
	} alias[] = {{"MGBA", "GBA"}, {"SUPA", "SFC"},	  {"PSX", "PS"},	{"GPGX", "MD"},	  {"DCX", "DC"},
				 {"CPS1", "FBN"}, {"CPS2", "FBN"},	  {"CPS3", "FBN"},	{"NEOGEO", "FBN"}, {"MAME", "FBN"}};
	for (size_t i = 0; i < sizeof(alias) / sizeof(alias[0]); i++)
		if (!strcasecmp(tag, alias[i].from))
			return alias[i].to;
	return tag;
}
static const char* repo_folder(const char* tag) {
	for (int i = 0; i < CHEATDB_MAP_COUNT; i++)
		if (!strcasecmp(CHEATDB_MAP[i].tag, tag))
			return CHEATDB_MAP[i].folder;
	return NULL;
}

// "The Legend of Zelda - A Link to the Past (USA) [!].sfc" -> "legendofzeldaalinktothepast"
// A title as a matching key: lower-case letters and digits only, words joined.
// Tags in brackets are cut; "the", "disney's" and similar filler words are
// dropped, "and" and "&" too; Roman numerals become digits ("III" = "3").
static void norm(const char* in, char* out, size_t sz) {
	char t[512];
	snprintf(t, sizeof(t), "%s", in);
	char* dot = strrchr(t, '.');
	if (dot && strlen(dot) <= 6)
		*dot = 0;
	for (char* p = t; *p; p++)
		if (*p == '(' || *p == '[') {
			*p = 0;
			break;
		}
	static const char* drop[] = {"the", "disney", "disneys", "a", "s", "and", NULL};
	size_t o = 0;
	const char* p = t;
	while (*p && o + 1 < sz) {
		while (*p && !isalnum((unsigned char)*p))
			p++;
		if (!*p)
			break;
		char w[64];
		size_t n = 0;
		while (*p && isalnum((unsigned char)*p) && n + 1 < sizeof(w))
			w[n++] = (char)tolower((unsigned char)*p++);
		w[n] = 0;
		bool skip = false;
		for (int i = 0; drop[i]; i++)
			if (!strcmp(w, drop[i]))
				skip = true;
		if (skip)
			continue;
		if (!strcmp(w, "ii"))
			snprintf(w, sizeof(w), "2");
		else if (!strcmp(w, "iii"))
			snprintf(w, sizeof(w), "3");
		else if (!strcmp(w, "iv"))
			snprintf(w, sizeof(w), "4");
		for (size_t i = 0; w[i] && o + 1 < sz; i++)
			out[o++] = w[i];
	}
	out[o] = 0;
}

static void enc(const char* in, char* out, size_t sz) {
	size_t o = 0;
	for (const unsigned char* p = (const unsigned char*)in; *p && o + 4 < sz; p++) {
		if (isalnum(*p) || strchr("-_.~", *p))
			out[o++] = (char)*p;
		else
			o += (size_t)snprintf(out + o, sz - o, "%%%02X", *p);
	}
	out[o] = 0;
}

typedef struct {
	char** names; // the folder's .cht file names
	char** keys;  // their normalized titles
	int n;
} Listing;
static void listing_free(Listing* l) {
	for (int i = 0; i < l->n; i++) {
		free(l->names[i]);
		free(l->keys[i]);
	}
	free(l->names);
	free(l->keys);
	memset(l, 0, sizeof(*l));
}
static void listing_put(Listing* l, const char* name, const char* title, int* cap) {
	char k[256];
	norm(title, k, sizeof(k));
	if (!k[0])
		return;
	if (l->n >= *cap) {
		*cap = *cap ? *cap * 2 : 256;
		l->names = realloc(l->names, sizeof(char*) * (size_t)*cap);
		l->keys = realloc(l->keys, sizeof(char*) * (size_t)*cap);
	}
	l->names[l->n] = strdup(name);
	l->keys[l->n] = strdup(k);
	l->n++;
}
// A file may carry the names of several regions: "Bare Knuckle _ Streets of Rage (World).cht"
// is found by either. "(Rumbles)" files only shake the console, they are no cheats.
static void listing_add(Listing* l, const char* name, int* cap) {
	if (strstr(name, "(Rumbles)"))
		return;
	listing_put(l, name, name, cap);
	if (!strstr(name, " _ "))
		return;
	char t[512];
	snprintf(t, sizeof(t), "%s", name);
	char* e = strchr(t, '(');
	if (e)
		*e = 0;
	for (char* p = t; p;) {
		char* next = strstr(p, " _ ");
		if (next)
			*next = 0, next += 3;
		listing_put(l, name, p, cap);
		p = next;
	}
}
// The files of one folder: the lines of cheats.idx between "=<folder>" and the next "="
static bool load_index(const char* folder, Listing* l) {
	memset(l, 0, sizeof(*l));
	FILE* f = fopen(CHEATDB_INDEX, "r");
	if (!f)
		return false;
	char line[512];
	int cap = 0;
	bool in = false;
	while (fgets(line, sizeof(line), f)) {
		line[strcspn(line, "\r\n")] = 0;
		if (line[0] == '=') {
			if (in)
				break;
			in = !strcmp(line + 1, folder);
		} else if (in && line[0])
			listing_add(l, line, &cap);
	}
	fclose(f);
	return l->n > 0;
}

// The cheat file for a game: same title; among several, the one whose region
// matches the game's file name, else a USA/World one, else the first.
static const char* best_match(const Listing* l, const char* game_file, const char* key) {
	const char* first = NULL;
	const char* usa = NULL;
	for (int i = 0; i < l->n; i++) {
		if (strcmp(l->keys[i], key))
			continue;
		const char* name = l->names[i];
		if (!first)
			first = name;
		static const char* regions[] = {"USA", "Europe", "Japan", "World"};
		static const char* codes[] = {"(U)", "(E)", "(J)", "(W)"};
		for (int r = 0; r < 4; r++)
			if (strstr(game_file, codes[r]) && strstr(name, regions[r]))
				return name;
		if (!usa && (strstr(name, "USA") || strstr(name, "World")))
			usa = name;
	}
	if (usa || first)
		return usa ? usa : first;
	// NX Redux RU: no exact title: a listed title that starts with this one and
	// only adds a subtitle ("Double Dragon 3" -> "Double Dragon 3 The Sacred
	// Stones"), never a number ("Adventure Island" is not "Adventure Island 2")
	size_t kl = strlen(key);
	if (kl < 8)
		return NULL;
	const char* best = NULL;
	size_t best_len = 0;
	for (int i = 0; i < l->n; i++) {
		const char* k = l->keys[i];
		if (strncmp(k, key, kl) || isdigit((unsigned char)k[kl]))
			continue;
		size_t len = strlen(k);
		if (!best || len < best_len)
			best = l->names[i], best_len = len;
	}
	return best;
}

static const char* exact_match(const Listing* l, const char* key) {
	for (int i = 0; i < l->n; i++)
		if (!strcmp(l->keys[i], key))
			return l->names[i];
	return NULL;
}

static int folder_tag(const char* name, char* tag, size_t sz) {
	const char* o = strrchr(name, '(');
	const char* c = o ? strchr(o, ')') : NULL;
	if (!o || !c || c - o - 1 <= 0 || (size_t)(c - o - 1) >= sz)
		return 0;
	snprintf(tag, sz, "%.*s", (int)(c - o - 1), o + 1);
	return 1;
}

static bool is_game(const char* d_name, bool is_dir) {
	if (d_name[0] == '.' || !strcasecmp(d_name, "map.txt"))
		return false;
	if (is_dir)
		return true;
	const char* dot = strrchr(d_name, '.');
	if (!dot)
		return false;
	static const char* skip[] = {".txt", ".png", ".jpg", ".cfg", ".srm", ".sav", ".state", ".bin", ".img",
								 ".sub", ".wav", ".ogg", ".flac", ".mp3", ".xml", ".nfo", ".dat", NULL};
	for (int i = 0; skip[i]; i++)
		if (!strcasecmp(dot, skip[i]))
			return false;
	return true;
}

int CheatdbMine_run(const CheatdbPaths* p, const char* roms, CheatdbMineProgress cb, void* ud, CheatdbMineResult* r) {
	memset(r, 0, sizeof(*r));
	char commit[64];
	if (!Cheatdb_commit(commit, sizeof(commit)))
		return -1;
	int failed_in_row = 0; // no connection: stop instead of waiting for every game

	char missing_path[700];
	// NX Redux RU: every report goes to one folder on the card
	snprintf(missing_path, sizeof(missing_path), "%s", SDCARD_PATH "/Отчёты/Без читов.txt");
	mkdir(p->cheats_dir, 0755);
	mkdir(SDCARD_PATH "/Отчёты", 0755);
	unlink(SDCARD_PATH "/Cheats/missing.txt"); // the old place
	FILE* miss = fopen(missing_path, "w");
	if (miss) {
		time_t t = time(NULL);
		char when[32];
		strftime(when, sizeof(when), "%d.%m.%Y %H:%M", localtime(&t));
		fprintf(miss,
				"# Игры, для которых в базе libretro нет читов (NX Redux · Русское издание+)\n"
				"# Создан: %s\n"
				"# Читы можно написать самому: Cheats/<ТЕГ>/<название игры>.cht (формат RetroArch).\n",
				when);
	}
	FILE* man = fopen(p->manifest, "a");

	DIR* rd = opendir(roms);
	struct dirent* ce;
	// consoles first, so progress can say "3 of 8"
	char consoles[128][256];
	int nc = 0;
	while (rd && (ce = readdir(rd)) && nc < 128) {
		if (ce->d_name[0] == '.')
			continue;
		char tag[32];
		if (!folder_tag(ce->d_name, tag, sizeof(tag)) || !repo_folder(cheat_tag(tag)))
			continue;
		snprintf(consoles[nc++], sizeof(consoles[0]), "%s", ce->d_name);
	}
	if (rd)
		closedir(rd);

	for (int ci = 0; ci < nc && !r->stopped; ci++) {
		char tag[32];
		folder_tag(consoles[ci], tag, sizeof(tag));
		const char* ctag = cheat_tag(tag);
		const char* folder = repo_folder(ctag);
		char cdir[700];
		snprintf(cdir, sizeof(cdir), "%s/%s", roms, consoles[ci]);
		// the console's games
		DIR* gd = opendir(cdir);
		if (!gd)
			continue;
		char** games = NULL;
		int ng = 0;
		while ((ce = readdir(gd))) {
			char gp[1200];
			snprintf(gp, sizeof(gp), "%s/%s", cdir, ce->d_name);
			struct stat st;
			bool dir = stat(gp, &st) == 0 && S_ISDIR(st.st_mode);
			if (!is_game(ce->d_name, dir))
				continue;
			games = realloc(games, sizeof(char*) * (size_t)(ng + 1));
			games[ng++] = strdup(ce->d_name);
		}
		closedir(gd);
		if (!ng) {
			free(games);
			continue;
		}
		char status[300];
		snprintf(status, sizeof(status), "%s (%d/%d)", consoles[ci], ci + 1, nc);
		if (cb && !cb(status, ci * 100 / nc, ud))
			r->stopped = true;
		Listing l;
		if (!load_index(folder, &l)) {
			listing_free(&l);
			for (int g = 0; g < ng; g++)
				free(games[g]);
			free(games);
			continue;
		}
		// NX Redux RU: cheats go where the emulator looks: Cheats/<the folder's
		// own tag> (MAME, CPS1, MGBA...), not the database's folder tag
		char dest_dir[700];
		snprintf(dest_dir, sizeof(dest_dir), "%s/%s", p->cheats_dir, tag);
		mkdir(dest_dir, 0755);
		bool arcade = !strcmp(ctag, "FBN");
		static ArcadeNames* fbn = NULL;
		if (arcade && !fbn)
			fbn = ArcadeNames_load(RES_PATH "/arcade/FBN.txt");
		bool header = false;
		for (int g = 0; g < ng && !r->stopped; g++) {
			r->games++;
			char key[256];
			// arcade zips are short names ("dino.zip"): match the full title
			const char* title = arcade && fbn ? ArcadeNames_get(fbn, games[g]) : NULL;
			norm(title && title[0] ? title : games[g], key, sizeof(key));
			const char* hit = key[0] ? best_match(&l, games[g], key) : NULL;
			if (!hit && arcade) { // the database names most arcade files after the zip too
				norm(games[g], key, sizeof(key));
				hit = key[0] ? exact_match(&l, key) : NULL;
			}
			if (!hit) {
				r->missing++;
				if (miss) {
					if (!header) {
						fprintf(miss, "\n[%s]\n", consoles[ci]);
						header = true;
					}
					fprintf(miss, "%s\n", games[g]);
				}
				continue;
			}
			char dest[1200];
			char hit_key[256];
			norm(hit, hit_key, sizeof(hit_key));
			if (arcade || strcmp(hit_key, key)) { // under another title the emulator would not find it: named after the game's file
				char stem[400];
				snprintf(stem, sizeof(stem), "%s", games[g]);
				char* d = strrchr(stem, '.');
				if (d)
					*d = 0;
				snprintf(dest, sizeof(dest), "%s/%s.cht", dest_dir, stem);
			} else
				snprintf(dest, sizeof(dest), "%s/%s", dest_dir, hit);
			struct stat st;
			if (stat(dest, &st) == 0 && st.st_size > 0) {
				r->already++;
				continue;
			}
			char ef[600], en[600], url[1400];
			enc(folder, ef, sizeof(ef));
			enc(hit, en, sizeof(en));
			snprintf(url, sizeof(url), "%s%s/cht/%s/%s", RAW_CHT, commit, ef, en);
			if (cb) {
				char det[400];
				snprintf(det, sizeof(det), "%s (%d/%d) — %s", consoles[ci], ci + 1, nc, hit);
				if (!cb(det, (ci * 100 + g * 100 / ng) / nc, ud)) {
					r->games--;
					r->stopped = true;
					break;
				}
			}
			if (wget_download_file(url, dest, NULL, NULL, NULL, NULL) > 0 ||
				(sleep(1), wget_download_file(url, dest, NULL, NULL, NULL, NULL) > 0)) {
				failed_in_row = 0;
				r->added++;
				if (man)
					fprintf(man, "%s\n", dest);
			} else {
				fprintf(stderr, "cheatdb: not downloaded: %s\n", url);
				remove(dest);
				r->failed++;
				if (++failed_in_row >= 3)
					r->stopped = r->offline = true;
				if (miss) {
					if (!header) {
						fprintf(miss, "\n[%s]\n", consoles[ci]);
						header = true;
					}
					fprintf(miss, "%s   (не скачалось)\n", games[g]);
				}
			}
		}
		listing_free(&l);
		for (int g = 0; g < ng; g++)
			free(games[g]);
		free(games);
	}
	if (miss)
		fclose(miss);
	if (man)
		fclose(man);
	if (cb)
		cb("", 100, ud);
	return 0;
}
