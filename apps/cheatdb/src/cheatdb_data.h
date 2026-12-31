#pragma once
#include <stdbool.h>
#include <stddef.h>

// cheats.idx, next to the app: every cheat file of the database and the commit it is from (scripts/cheats.py).
// cheats.sha256: the checksum of the whole archive, put there by the shop's build; without it there is no "all".
#define CHEATDB_INDEX "cheats.idx"
#define CHEATDB_SUM "cheats.sha256"
#define CHEATDB_RELEASES "https://github.com/duck-px/nx-apps/releases/download/cheats-"
#define CHEATDB_ZIP_BYTES 38630861LL // about: only for "12 of 37 MB"
#define CHEATDB_NEED_KB (300 * 1024) // the archive (37 MB) and what it holds, on the card's large clusters

typedef struct {
	char cheats_dir[512]; // $CHEATS_PATH, else $SDCARD_PATH/Cheats
	char state_dir[512];  // $SHARED_USERDATA_PATH/xtras
	char manifest[600];	  // state_dir/cheatdb.manifest
	char dbver[600];	  // state_dir/cheatdb.db_lastmod
	char tmpdir[512];	  // $SDCARD_PATH/.extras_tmp
	char zip[600];		  // tmpdir/cheats.zip  (or $CHEATDB_TEST_ZIP if set)
	char unzip[512];	  // $NX_EXTRAS_UNZIP, else 7zzs.aarch64
} CheatdbPaths;

typedef struct {
	const char* tag;
	const char* folder;
} CheatdbMap;
extern const CheatdbMap CHEATDB_MAP[];
extern const int CHEATDB_MAP_COUNT;

void Cheatdb_initPaths(CheatdbPaths* p);
bool Cheatdb_installed(const CheatdbPaths* p);
int Cheatdb_totalCount(const CheatdbPaths* p);
bool Cheatdb_readDbVersion(const CheatdbPaths* p, char* out, size_t n);
void Cheatdb_writeDbVersion(const CheatdbPaths* p, const char* lastmod);
void Cheatdb_truncateManifest(const CheatdbPaths* p);
int Cheatdb_extractFolder(const CheatdbPaths* p, const char* folder, const char* destdir);
int Cheatdb_appendManifest(const CheatdbPaths* p, const char* folder, const char* destdir);
void Cheatdb_removeAll(const CheatdbPaths* p);
bool Cheatdb_commit(char* out, size_t n); // the commit the index is from
bool Cheatdb_checksum(char* out, size_t n); // of the whole archive, 64 hex digits
bool Cheatdb_verify(const CheatdbPaths* p, const char* sum);
