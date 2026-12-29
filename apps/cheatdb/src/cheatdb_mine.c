#define _GNU_SOURCE
// "Cheats for my games" (NX Redux RU): instead of the whole 256 MB cheats.zip,
// look at the games on the card and fetch only their .cht files from the
// libretro-database repository on GitHub:
//   1. one api.github.com call lists the cht/ folders (and their tree ids),
//   2. one more per console with games lists that folder's files,
//   3. each game is matched by its title (tags, regions and "The" ignored),
//   4. matches come from raw.githubusercontent.com (no rate limit).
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

#include "cjson/cJSON.h"
#include "defines.h"
#include "arcade_names.h"
#include "wget_fetch.h"

#define API_CHT "https://api.github.com/repos/libretro/libretro-database/contents/cht"
#define API_TREE "https://api.github.com/repos/libretro/libretro-database/git/trees/"
#define RAW_CHT "https://raw.githubusercontent.com/libretro/libretro-database/master/cht/"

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
// dropped; Roman numerals become digits ("III" = "3"); "&" counts as "and".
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
	static const char* drop[] = {"the", "disney", "disneys", "a", "s", NULL};
	size_t o = 0;
	const char* p = t;
	while (*p && o + 1 < sz) {
		while (*p && !isalnum((unsigned char)*p) && *p != '&')
			p++;
		if (!*p)
			break;
		char w[64];
		size_t n = 0;
		if (*p == '&') {
			snprintf(w, sizeof(w), "and");
			p++;
		} else {
			while (*p && isalnum((unsigned char)*p) && n + 1 < sizeof(w))
				w[n++] = (char)tolower((unsigned char)*p++);
			w[n] = 0;
		}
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
// NX Redux RU: GitHub's API allows 60 requests an hour per address and can be
// slow over Wi-Fi, so every request is tried 3 times and each console's file
// list is kept on the card (Cheats/.index/<folder>.txt) for a week. With a
// fresh list no request is made at all; with an old one it is the fallback.
#define INDEX_MAX_AGE (7 * 24 * 3600)
static int fetch_retry(const char* url, int max, uint8_t** buf) {
	for (int t = 0; t < 3; t++) {
		int n = wget_fetch_alloc(url, max, buf);
		if (n > 0 && *buf)
			return n;
		free(*buf);
		*buf = NULL;
		sleep(2 + t * 2);
	}
	return -1;
}
static char index_dir[700];
static void index_path(const char* folder, char* out, size_t sz) {
	snprintf(out, sz, "%s/%s.txt", index_dir, folder);
}
static void listing_add(Listing* l, const char* name, int* cap) {
	char k[256];
	norm(name, k, sizeof(k));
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
// 1 = loaded and fresh, 2 = loaded but older than a week, 0 = none
static int load_index(const char* folder, Listing* l) {
	memset(l, 0, sizeof(*l));
	char path[900];
	index_path(folder, path, sizeof(path));
	struct stat st;
	if (stat(path, &st) != 0)
		return 0;
	FILE* f = fopen(path, "r");
	if (!f)
		return 0;
	char line[512];
	int cap = 0;
	while (fgets(line, sizeof(line), f)) {
		line[strcspn(line, "\r\n")] = 0;
		if (line[0])
			listing_add(l, line, &cap);
	}
	fclose(f);
	if (!l->n)
		return 0;
	return (time(NULL) - st.st_mtime) < INDEX_MAX_AGE ? 1 : 2;
}
static void save_index(const char* folder, const Listing* l) {
	char path[900], tmp[910];
	index_path(folder, path, sizeof(path));
	snprintf(tmp, sizeof(tmp), "%s.tmp", path);
	mkdir(index_dir, 0755);
	FILE* f = fopen(tmp, "w");
	if (!f)
		return;
	for (int i = 0; i < l->n; i++)
		fprintf(f, "%s\n", l->names[i]);
	fclose(f);
	rename(tmp, path);
}

static bool fetch_listing(const char* sha, Listing* l) {
	memset(l, 0, sizeof(*l));
	char url[256];
	snprintf(url, sizeof(url), "%s%s", API_TREE, sha);
	uint8_t* buf = NULL;
	int n = fetch_retry(url, 16 * 1024 * 1024, &buf);
	if (n <= 0 || !buf)
		return false;
	cJSON* root = cJSON_ParseWithLength((const char*)buf, (size_t)n);
	free(buf);
	cJSON* tree = root ? cJSON_GetObjectItem(root, "tree") : NULL;
	int cnt = tree ? cJSON_GetArraySize(tree) : 0;
	l->names = calloc((size_t)(cnt ? cnt : 1), sizeof(char*));
	l->keys = calloc((size_t)(cnt ? cnt : 1), sizeof(char*));
	for (int i = 0; i < cnt; i++) {
		cJSON* it = cJSON_GetArrayItem(tree, i);
		cJSON* path = cJSON_GetObjectItem(it, "path");
		if (!cJSON_IsString(path) || !strstr(path->valuestring, ".cht"))
			continue;
		char k[256];
		norm(path->valuestring, k, sizeof(k));
		if (!k[0])
			continue;
		l->names[l->n] = strdup(path->valuestring);
		l->keys[l->n] = strdup(k);
		l->n++;
	}
	cJSON_Delete(root);
	return tree != NULL;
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
	if (cb)
		cb("Looking at cheat lists on GitHub…", -1, ud);
	snprintf(index_dir, sizeof(index_dir), "%s/.index", p->cheats_dir);
	cJSON* top = NULL; // GitHub's folder list, fetched only when a console needs it
	bool top_tried = false;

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

	for (int ci = 0; ci < nc; ci++) {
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
		if (cb)
			cb(status, ci * 100 / nc, ud);
		// the repo folder's listing: the card's copy if fresh, else GitHub (its
		// tree id from the top listing), else the card's old copy
		Listing l;
		int cached = load_index(folder, &l);
		bool have = cached == 1;
		if (!have) {
			if (!top_tried) {
				top_tried = true;
				uint8_t* buf = NULL;
				int n = fetch_retry(API_CHT, 1024 * 1024, &buf);
				if (n > 0 && buf) {
					top = cJSON_ParseWithLength((const char*)buf, (size_t)n);
					if (!cJSON_IsArray(top)) {
						cJSON_Delete(top);
						top = NULL;
					}
				}
				free(buf);
			}
			const char* sha = NULL;
			for (int i = 0; top && i < cJSON_GetArraySize(top); i++) {
			cJSON* it = cJSON_GetArrayItem(top, i);
			cJSON* nm = cJSON_GetObjectItem(it, "name");
			cJSON* sh = cJSON_GetObjectItem(it, "sha");
				if (cJSON_IsString(nm) && cJSON_IsString(sh) && !strcmp(nm->valuestring, folder))
					sha = sh->valuestring;
			}
			Listing fresh;
			memset(&fresh, 0, sizeof(fresh));
			if (sha && fetch_listing(sha, &fresh) && fresh.n) {
				listing_free(&l);
				l = fresh;
				save_index(folder, &l);
				have = true;
			} else {
				listing_free(&fresh);
				if (cached == 2)
					have = true; // an old list still finds most games
			}
		}
		if (!have) {
			listing_free(&l);
			r->failed_consoles++;
			r->unchecked += ng;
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
		for (int g = 0; g < ng; g++) {
			r->games++;
			char key[256];
			// arcade zips are short names ("dino.zip"): match the full title
			const char* title = arcade && fbn ? ArcadeNames_get(fbn, games[g]) : NULL;
			norm(title && title[0] ? title : games[g], key, sizeof(key));
			const char* hit = key[0] ? best_match(&l, games[g], key) : NULL;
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
			if (arcade) { // named after the zip, the way the emulator looks it up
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
			snprintf(url, sizeof(url), "%s%s/%s", RAW_CHT, ef, en);
			if (cb) {
				char det[400];
				snprintf(det, sizeof(det), "%s (%d/%d) — %s", consoles[ci], ci + 1, nc, hit);
				cb(det, (ci * 100 + g * 100 / ng) / nc, ud);
			}
			if (wget_download_file(url, dest, NULL, NULL, NULL, NULL) > 0 ||
				(sleep(1), wget_download_file(url, dest, NULL, NULL, NULL, NULL) > 0)) {
				r->added++;
				if (man)
					fprintf(man, "%s\n", dest);
			} else {
				remove(dest);
				r->missing++;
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
	cJSON_Delete(top);
	if (miss)
		fclose(miss);
	if (man)
		fclose(man);
	if (cb)
		cb("", 100, ud);
	return 0;
}
