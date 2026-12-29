// See games.h.
#define _GNU_SOURCE
#include "games.h"
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>

// "Game Boy Advance (GBA)" -> "GBA"; "" when no tag
static void folder_tag(const char* folder, char* tag, int sz) {
	tag[0] = 0;
	const char* o = strrchr(folder, '(');
	const char* c = o ? strchr(o, ')') : NULL;
	if (o && c && c > o + 1)
		snprintf(tag, (size_t)sz, "%.*s", (int)(c - o - 1), o + 1);
}
static bool is_file(const char* p) {
	struct stat st;
	return stat(p, &st) == 0 && S_ISREG(st.st_mode);
}
static bool skip_name(const char* n) {
	if (n[0] == '.')
		return true;
	const char* dot = strrchr(n, '.');
	if (!dot)
		return false;
	static const char* x[] = {".txt", ".png", ".jpg", ".cfg", ".srm", ".sav", ".state", ".xml", ".dat", ".nfo", ".pdf", ".md", NULL};
	for (int i = 0; x[i]; i++)
		if (!strcasecmp(dot, x[i]))
			return true;
	return false;
}

void Games_console(const char* path, char* out, int sz) {
	// the folder right under Roms, without its (TAG)
	const char* r = strstr(path, "/Roms/");
	const char* s = r ? r + 6 : path;
	const char* e = strchr(s, '/');
	int n = e ? (int)(e - s) : (int)strlen(s);
	char f[300];
	snprintf(f, sizeof(f), "%.*s", n, s);
	char* o = strrchr(f, '(');
	if (o && o > f) {
		*o = 0;
		size_t l = strlen(f);
		while (l && f[l - 1] == ' ')
			f[--l] = 0;
	}
	snprintf(out, (size_t)sz, "%s", f);
}

static void strip_tags(char* s) {
	char* p;
	while ((p = strchr(s, '(')) || (p = strchr(s, '['))) {
		char close = *p == '(' ? ')' : ']';
		char* e = strchr(p, close);
		if (!e)
			break;
		memmove(p, e + 1, strlen(e + 1) + 1);
	}
	size_t l = strlen(s);
	while (l && (s[l - 1] == ' ' || s[l - 1] == '_'))
		s[--l] = 0;
}

void Games_name(const char* path, char* out, int sz) {
	const char* base = strrchr(path, '/');
	base = base ? base + 1 : path;
	char dir[900];
	snprintf(dir, sizeof(dir), "%.*s", (int)(base - path - 1), path);
	char map[1000];
	snprintf(map, sizeof(map), "%s/map.txt", dir);
	FILE* f = fopen(map, "r");
	if (f) {
		char line[1024];
		size_t bl = strlen(base);
		while (fgets(line, sizeof(line), f)) {
			line[strcspn(line, "\r\n")] = 0;
			if (!strncmp(line, base, bl) && line[bl] == '\t' && line[bl + 1] && line[bl + 1] != '.') {
				char* name = line + bl + 1;
				char* tab = strchr(name, '\t');
				if (tab)
					*tab = 0;
				snprintf(out, (size_t)sz, "%s", name);
				fclose(f);
				return;
			}
		}
		fclose(f);
	}
	char n[600];
	snprintf(n, sizeof(n), "%s", base);
	char* dot = strrchr(n, '.');
	if (dot && dot != n && strlen(dot) <= 6)
		*dot = 0;
	strip_tags(n);
	snprintf(out, (size_t)sz, "%s", n);
}

bool Games_art(const char* path, char* out, int sz) {
	const char* base = strrchr(path, '/');
	if (!base)
		return false;
	char dir[900], name[600];
	snprintf(dir, sizeof(dir), "%.*s", (int)(base - path), path);
	snprintf(name, sizeof(name), "%s", base + 1);
	char p[1600];
	snprintf(p, sizeof(p), "%s/.media/%s.png", dir, name);
	if (is_file(p)) {
		snprintf(out, (size_t)sz, "%s", p);
		return true;
	}
	char* dot = strrchr(name, '.');
	if (dot)
		*dot = 0;
	snprintf(p, sizeof(p), "%s/.media/%s.png", dir, name);
	if (is_file(p)) {
		snprintf(out, (size_t)sz, "%s", p);
		return true;
	}
	return false;
}

static bool is_game_file(const char* name) {
	if (skip_name(name) || !strcmp(name, "map.txt"))
		return false;
	const char* dot = strrchr(name, '.');
	if (!dot)
		return false;
	// disc parts are reached through their cue/m3u
	static const char* parts[] = {".bin", ".img", ".sub", ".ccd", ".wav", ".mp3", ".ogg", ".part", ".crdownload", ".tmp", NULL};
	for (int i = 0; parts[i]; i++)
		if (!strcasecmp(dot, parts[i]))
			return false;
	return true;
}
static void push(char*** list, int* n, int* cap, const char* p) {
	if (*n == *cap) {
		*cap = *cap ? *cap * 2 : 256;
		*list = realloc(*list, (size_t)*cap * sizeof(char*));
	}
	(*list)[(*n)++] = strdup(p);
}
// One console folder: flat roms, plus folder games (a folder with its own same-named .cue/.m3u).
static void collect_dir(const char* dir, int depth, char*** list, int* n, int* cap) {
	DIR* d = opendir(dir);
	if (!d)
		return;
	struct dirent* e;
	while ((e = readdir(d))) {
		if (e->d_name[0] == '.')
			continue;
		char p[1200];
		snprintf(p, sizeof(p), "%s/%s", dir, e->d_name);
		struct stat st;
		if (stat(p, &st) != 0)
			continue;
		if (S_ISDIR(st.st_mode)) {
			char g[1600];
			snprintf(g, sizeof(g), "%s/%s.m3u", p, e->d_name);
			if (!is_file(g))
				snprintf(g, sizeof(g), "%s/%s.cue", p, e->d_name);
			if (is_file(g))
				push(list, n, cap, g);
			else if (depth < 2)
				collect_dir(p, depth + 1, list, n, cap);
		} else if (S_ISREG(st.st_mode) && st.st_size > 0 && is_game_file(e->d_name)) {
			// hidden with a "." name in map.txt
			char name[400];
			Games_name(p, name, sizeof(name));
			if (name[0] != '.')
				push(list, n, cap, p);
		}
	}
	closedir(d);
}
int Games_collect(const char* root, char*** out) {
	char** list = NULL;
	int n = 0, cap = 0;
	char roms[600];
	snprintf(roms, sizeof(roms), "%s/Roms", root);
	DIR* d = opendir(roms);
	if (d) {
		struct dirent* e;
		while ((e = readdir(d))) {
			if (e->d_name[0] == '.')
				continue;
			char tag[32];
			folder_tag(e->d_name, tag, sizeof(tag));
			if (!strcmp(tag, "PORTS") || !strcmp(tag, "P8") || !strcmp(tag, "PRBOOM"))
				continue; // apps and engines, not single games
			char p[900];
			snprintf(p, sizeof(p), "%s/%s", roms, e->d_name);
			collect_dir(p, 0, &list, &n, &cap);
		}
		closedir(d);
	}
	*out = list;
	return n;
}
void Games_free(char** list, int n) {
	for (int i = 0; i < n; i++)
		free(list[i]);
	free(list);
}
