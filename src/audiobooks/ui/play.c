#include "play.h"
#include "music_client.h"
#include "music_service_client.h"
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#define KEEP_FILE "/tmp/nx-abook-keep" // "<pid> <sleep> <ms left>" while the keeper runs
#define QUEUE_MAX 500				   // tracks the service takes in a playlist
#define REWIND_MS 3000				   // resume a little earlier, to pick up the sentence
#define FRESH_MS 4000				   // a chapter that begins by itself is no further than this when first seen

Play play;
static char core[512], card[512], state_dir[512];
static int sleep_ch = -1; // the chapter SLEEP_CHAPTER waits to end

static const float speeds[SPEEDS] = {1, 1.25f, 1.5f, 1.75f, 2, .75f};
float Play_speedOf(int i) { return speeds[i]; }

static int timer_ms(Sleep s) { return s > SLEEP_OFF && s < SLEEP_CHAPTER ? s * 15 * 60 * 1000 : 0; }

int Play_chapterNow(void) { return play.b ? Book_chapterAt(play.b, play.file, play.ms) : 0; }
long long Play_pos(void) { return play.b ? Book_pos(play.b, play.file, play.ms) : 0; }
bool Play_lost(void) { return !MusicClient_isConnected(); }

// Tell the core what the service does not write down.
static void mark(const char* what, bool wait) {
	if (!play.b)
		return;
	const char* file = play.b->files[play.file].path;
	pid_t p = fork();
	if (p == 0) {
		if (!wait && fork() != 0)
			_exit(0); // nobody waits for the grandchild
		execl(core, "abook", "mark", card, state_dir, play.b->path, file, what, (char*)NULL);
		_exit(127);
	}
	if (p > 0)
		waitpid(p, NULL, 0);
}

// The shelf shows the same place without asking the core again.
static void note(BookKind k) {
	Book* b = play.b;
	b->kind = k;
	b->file = play.file;
	b->ms = play.ms;
}

void Play_init(const char* c, const char* sd, const char* st) {
	snprintf(core, sizeof(core), "%s", c);
	snprintf(card, sizeof(card), "%s", sd);
	snprintf(state_dir, sizeof(state_dir), "%s", st);
	// a keeper left by the last run hands its timer over
	FILE* f = fopen(KEEP_FILE, "r");
	if (!f)
		return;
	int pid = 0, mode = 0, left = 0;
	if (fscanf(f, "%d %d %d", &pid, &mode, &left) == 3 && pid > 1) {
		char p[64], cmd[1024] = "";
		snprintf(p, sizeof(p), "/proc/%d/cmdline", pid);
		FILE* c2 = fopen(p, "r");
		size_t n = c2 ? fread(cmd, 1, sizeof(cmd) - 1, c2) : 0;
		if (c2)
			fclose(c2);
		// our own keeper and not somebody who got its number since
		size_t first = strnlen(cmd, n) + 1;
		if (first < n && !strcmp(cmd + first, "--keep")) {
			kill(pid, SIGTERM);
			if (mode > SLEEP_OFF && mode < SLEEPS)
				play.sleep = mode, play.sleep_ms = left;
		}
	}
	fclose(f);
	remove(KEEP_FILE);
}

bool Play_connect(const char* daemon) { return MusicClient_init(daemon) == 0; }

const int16_t* Play_samples(int* count) {
	static int16_t v[MUSIC_VIS_SAMPLE_COUNT]; // the wire struct is packed
	memcpy(v, MusicClient_snapshot()->visualization_samples, sizeof(v));
	*count = play.playing ? MUSIC_VIS_SAMPLE_COUNT : 0;
	return v;
}

// ------------------------------------------------------------------ following the service
static void stop_for_sleep(void) {
	play.sleep = SLEEP_OFF;
	play.sleep_ms = 0;
	MusicClient_pause();
	play.playing = false;
}

void Play_poll(const Shelf* s, int max_age_ms, int dt_ms) {
	MusicClient_updateWithin(max_age_ms);
	const MusicSnapshotWire* w = MusicClient_snapshot();
	bool was_playing = play.playing;
	int f = -1;
	if (MusicClient_isConnected() && w->source == MUSIC_SOURCE_LOCAL && w->current_file[0]) {
		if (play.b && !strcmp(play.b->files[play.file].path, w->current_file))
			f = play.file;
		else {
			Book* b = Shelf_byFile(s, w->current_file, &f);
			if (!b)
				f = -1;
			else if (b != play.b) { // started from "Music", or before this program was opened
				play.b = b;
				play.file = f;
				play.loaded = false;
				sleep_ch = -1;
			}
		}
	}
	if (f < 0) {
		play.loaded = play.playing = false;
		// the queue ran out: the last file was heard to the end
		if (play.b && was_playing && MusicClient_isConnected() && w->source == MUSIC_SOURCE_NONE &&
			play.file == play.b->nfiles - 1 && play.b->files[play.file].ms - play.ms < 15000) {
			play.ended = true;
			play.ms = play.b->files[play.file].ms;
			play.sleep = SLEEP_OFF;
			note(BOOK_DONE);
			mark("done", false);
		}
		return;
	}
	Book* b = play.b;
	bool moved_on = play.loaded && f != play.file;
	bool first = !play.loaded;
	bool natural = moved_on && f == play.file + 1;
	play.loaded = true;
	play.ended = false;
	play.playing = w->state == MUSIC_STATE_PLAYING;
	play.file = f;
	play.ms = w->position_ms;
	// the player's own idea of the length is the one its position runs against
	if (w->duration_ms > 0 && abs(w->duration_ms - b->files[f].ms) > 1500) {
		b->files[f].ms = w->duration_ms;
		Book_measure(b);
	}
	if (moved_on || first) {
		// the service drops the speed with every file, and goes to an old bookmark inside the next one
		if (natural && play.ms > FRESH_MS * speeds[play.speed] && MusicClient_seek(0) == 0)
			play.ms = 0;
		if (play.playing && w->playback_speed != speeds[play.speed])
			MusicClient_setSpeed(speeds[play.speed]);
	}
	if (moved_on)
		mark("playing", false);
	note(BOOK_AT);

	if (play.sleep == SLEEP_CHAPTER) {
		int c = Play_chapterNow();
		if (sleep_ch < 0)
			sleep_ch = c;
		else if (c > sleep_ch && play.playing) {
			stop_for_sleep();
			if (MusicClient_seek(b->ch[c].start) == 0)
				play.ms = b->ch[c].start;
		}
		if (play.sleep != SLEEP_CHAPTER)
			sleep_ch = -1;
	} else if (play.sleep && play.playing) {
		play.sleep_ms -= dt_ms;
		if (play.sleep_ms <= 0)
			stop_for_sleep();
	}
}

// ------------------------------------------------------------------ commands
// The queue is written for each start: the service would take a folder in its own order (10 before 2) and
// run on into the next book when a book is a single file.
static bool load(Book* b, int file, int ms, bool go) {
	int from = file > 20 ? file - 20 : 0, to = from + QUEUE_MAX < b->nfiles ? from + QUEUE_MAX : b->nfiles;
	if (access(b->files[file].path, R_OK) != 0)
		return false; // a missing file would shift the numbers in the queue
	int index = 0;
	FILE* f = fopen(b->queue, "w");
	if (!f)
		return false;
	fputs("#EXTM3U\n", f);
	for (int i = from; i < to; i++) {
		if (access(b->files[i].path, R_OK) != 0)
			continue;
		if (i < file)
			index++;
		fprintf(f, "%s\n", b->files[i].path);
	}
	if (fclose(f) != 0)
		return false;
	if (MusicClient_loadPlaylist(b->queue, index) != 0)
		return false;
	const MusicSnapshotWire* w = MusicClient_snapshot();
	if (w->shuffle)
		MusicClient_setShuffle(false);
	if (w->repeat)
		MusicClient_setRepeat(false);
	if (w->vinyl_mode)
		MusicClient_setVinyl(0);
	play.b = b;
	play.file = file;
	play.ms = ms;
	play.loaded = true;
	play.ended = false;
	play.playing = false;
	sleep_ch = -1;
	MusicClient_seek(ms); // the service went to its own bookmark
	MusicClient_setSpeed(speeds[play.speed]);
	bool ok = !go || MusicClient_play() == 0;
	play.playing = go && ok;
	note(BOOK_AT);
	mark("playing", false);
	return ok;
}

bool Play_open(Book* b) {
	if (play.b == b && play.loaded)
		return play.playing || Play_toggle();
	bool at = b->kind == BOOK_AT;
	return load(b, at ? b->file : 0, at && b->ms > REWIND_MS ? b->ms - REWIND_MS : 0, true);
}

bool Play_toggle(void) {
	if (!play.b)
		return false;
	if (play.ended)
		return load(play.b, 0, 0, true);
	if (!play.loaded)
		return load(play.b, play.file, play.ms > REWIND_MS ? play.ms - REWIND_MS : 0, true);
	int r = play.playing ? MusicClient_pause() : MusicClient_play();
	if (r != 0)
		return false;
	play.playing = !play.playing;
	return true;
}

static bool go_to(int file, int ms, bool go) {
	sleep_ch = -1;
	if (!play.loaded || file != play.file)
		return load(play.b, file, ms, go);
	if (MusicClient_seek(ms) != 0)
		return false;
	play.ms = ms;
	if (go && !play.playing)
		return Play_toggle();
	return true;
}

bool Play_seek(long long pos) {
	if (!play.b)
		return false;
	// not past the last second: the end of the book should come by itself
	if (pos > play.b->total - 1000)
		pos = play.b->total - 1000;
	int f, ms;
	Book_find(play.b, pos, &f, &ms);
	return go_to(f, ms, play.playing);
}
bool Play_skip(int ms) { return Play_seek(Play_pos() + ms); }

bool Play_chapter(int i, bool go) {
	if (!play.b || i < 0 || i >= play.b->nch)
		return false;
	return go_to(play.b->ch[i].file, play.b->ch[i].start, go || play.playing);
}
bool Play_prev(void) {
	int c = Play_chapterNow();
	bool back = c > 0 && Play_pos() - play.b->ch[c].at <= 5000;
	return Play_chapter(back ? c - 1 : c, false);
}
bool Play_next(void) {
	int c = Play_chapterNow();
	return c + 1 >= play.b->nch || Play_chapter(c + 1, false);
}

void Play_cycleSpeed(void) {
	play.speed = (play.speed + 1) % SPEEDS;
	if (play.loaded)
		MusicClient_setSpeed(speeds[play.speed]);
}
void Play_cycleSleep(void) {
	play.sleep = (play.sleep + 1) % SLEEPS;
	play.sleep_ms = timer_ms(play.sleep);
	sleep_ch = -1;
}

// ------------------------------------------------------------------ after the program is closed
void Play_leave(const char* self) {
	if (play.b && play.loaded) {
		// any command makes the service write the place down; the note must come after that
		MusicClient_setSpeed(speeds[play.speed]);
		mark("playing", true);
	}
	bool keep = play.b && play.loaded && play.playing && (play.sleep || play.speed);
	char a[5][24];
	if (keep) {
		int c = Play_chapterNow(), end_ms = 0x7FFFFFFF;
		if (c + 1 < play.b->nch && play.b->ch[c + 1].file == play.file)
			end_ms = play.b->ch[c + 1].start;
		snprintf(a[0], sizeof(a[0]), "%d", play.speed);
		snprintf(a[1], sizeof(a[1]), "%d", play.sleep);
		snprintf(a[2], sizeof(a[2]), "%d", play.sleep_ms);
		// files are numbered in the queue
		snprintf(a[3], sizeof(a[3]), "%d", MusicClient_snapshot()->queue_index);
		snprintf(a[4], sizeof(a[4]), "%d", end_ms);
	}
	MusicClient_quit();
	if (!keep)
		return;
	pid_t p = fork();
	if (p == 0) {
		setsid();
		if (fork() != 0)
			_exit(0);
		for (int i = 3; i < 256; i++)
			close(i);
		execl(self, self, "--keep", a[0], a[1], a[2], a[3], a[4], play.b->queue, (char*)NULL);
		_exit(127);
	}
	if (p > 0)
		waitpid(p, NULL, 0);
}

static int ask(MusicCommand cmd, const void* data, size_t n, MusicResponseWire* r) {
	int fd = MusicService_connect(NULL, 200);
	if (fd < 0)
		return MUSIC_SERVICE_TRANSPORT_ERROR;
	int st = MusicService_request(fd, cmd, data, n, r, 1000);
	MusicService_disconnect(fd); // a client that stays would keep an idle service alive
	return st;
}

int Play_keeper(int argc, char** argv) {
	if (argc != 8)
		return 2;
	int speed = atoi(argv[2]), mode = atoi(argv[3]), left = atoi(argv[4]), end_file = atoi(argv[5]), end_ms = atoi(argv[6]);
	if (speed < 0 || speed >= SPEEDS || mode < 0 || mode >= SLEEPS)
		return 2;
	int file = -1, missed = 0;
	static MusicResponseWire r;
	for (;; usleep(1000 * 1000)) {
		if (ask(MUSIC_CMD_SNAPSHOT, NULL, 0, &r) != MUSIC_STATUS_OK) {
			if (++missed > 5)
				break;
			continue;
		}
		missed = 0;
		const MusicSnapshotWire* w = &r.snapshot;
		if (w->source != MUSIC_SOURCE_LOCAL || strcmp(w->queue_path, argv[7]))
			break; // something else plays now
		int now = w->queue_index, ms = w->position_ms;
		bool on = w->state == MUSIC_STATE_PLAYING;
		if (file >= 0 && now != file) {
			MusicSpeedRequest sp = {speeds[speed]};
			MusicIntRequest zero = {0};
			static MusicResponseWire t;
			ask(MUSIC_CMD_SET_SPEED, &sp, sizeof(sp), &t);
			if (now == file + 1 && ms > FRESH_MS * speeds[speed] && ask(MUSIC_CMD_SEEK, &zero, sizeof(zero), &t) == 0)
				ms = 0;
		}
		file = now;
		if (mode && on) {
			left -= 1000;
			bool over = mode == SLEEP_CHAPTER ? now > end_file || (now == end_file && ms >= end_ms) : left <= 0;
			if (over) {
				ask(MUSIC_CMD_PAUSE, NULL, 0, &r);
				if (mode == SLEEP_CHAPTER) {
					MusicIntRequest to = {now > end_file ? 0 : end_ms};
					ask(MUSIC_CMD_SEEK, &to, sizeof(to), &r);
				}
				mode = SLEEP_OFF;
			}
		}
		if (!mode && !speed)
			break;
		FILE* f = fopen(KEEP_FILE ".tmp", "w");
		if (f) {
			fprintf(f, "%d %d %d\n", (int)getpid(), mode, left);
			fclose(f);
			rename(KEEP_FILE ".tmp", KEEP_FILE);
		}
	}
	remove(KEEP_FILE);
	return 0;
}
