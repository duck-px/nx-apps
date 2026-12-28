#include "shelf.h"
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static pid_t pid;
static int fd = -1;
static char* line;
static size_t len, cap;
static int prog_done, prog_total;
static bool finished;
static Shelf next;

static void* more(void* p, int n, size_t size) { // room for one more: grows at powers of two
	if (n & (n - 1))
		return p;
	void* q = realloc(p, (n ? n * 2 : 1) * size);
	if (!q)
		abort();
	return q;
}

// ------------------------------------------------------------------ the core's lines
static int fields(char* s, char** f, int max) {
	int n = 0;
	while (n < max) {
		f[n++] = s;
		s = strchr(s, '\t');
		if (!s)
			break;
		*s++ = 0;
	}
	return n;
}

static void parse(char* s) {
	char* f[10];
	int n = fields(s, f, 10);
	Book* b = next.n ? next.v[next.n - 1] : NULL;
	if (!strcmp(f[0], "progress") && n >= 3)
		prog_done = atoi(f[1]), prog_total = atoi(f[2]);
	else if (!strcmp(f[0], "book") && n >= 9) {
		b = calloc(1, sizeof(*b));
		if (!b)
			abort();
		b->path = strdup(f[1]);
		b->title = strdup(f[2]);
		b->author = strdup(f[3]);
		b->queue = strdup(f[4]);
		b->kind = !strcmp(f[5], "at") ? BOOK_AT : !strcmp(f[5], "done") ? BOOK_DONE : BOOK_NEW;
		b->file = atoi(f[6]);
		b->ms = atoi(f[7]);
		b->recency = atoi(f[8]);
		next.v = more(next.v, next.n, sizeof(*next.v));
		next.v[next.n++] = b;
	} else if (!strcmp(f[0], "file") && n >= 3 && b) {
		b->files = more(b->files, b->nfiles, sizeof(*b->files));
		b->files[b->nfiles++] = (BookFile){strdup(f[1]), atoi(f[2]), 0};
	} else if (!strcmp(f[0], "ch") && n >= 5 && b) {
		b->ch = more(b->ch, b->nch, sizeof(*b->ch));
		b->ch[b->nch++] = (BookChapter){atoi(f[1]), atoi(f[2]), atoi(f[3]), 0, strdup(f[4])};
	} else if (!strcmp(f[0], "ok"))
		finished = true;
	else if (!strcmp(f[0], "err") && n >= 2)
		fprintf(stderr, "abook: scan: %s\n", f[1]);
}

bool Scan_start(const char* core, const char* card, const char* state) {
	Scan_stop();
	int p[2];
	if (pipe(p) != 0)
		return false;
	pid = fork();
	if (pid < 0) {
		close(p[0]);
		close(p[1]);
		pid = 0;
		return false;
	}
	if (pid == 0) {
		dup2(p[1], STDOUT_FILENO);
		close(p[0]);
		close(p[1]);
		execl(core, "abook", "scan", card, state, (char*)NULL);
		_exit(127);
	}
	close(p[1]);
	fd = p[0];
	fcntl(fd, F_SETFL, O_NONBLOCK);
	fcntl(fd, F_SETFD, FD_CLOEXEC);
	finished = false;
	len = 0;
	prog_done = prog_total = 0;
	return true;
}

ScanState Scan_step(Shelf* out) {
	if (fd < 0)
		return SCAN_FAILED;
	char buf[8192];
	ssize_t r;
	for (int k = 0; k < 64 && (r = read(fd, buf, sizeof(buf))) > 0; k++)
		for (ssize_t i = 0; i < r; i++) {
			if (len + 1 >= cap) {
				cap = cap ? cap * 2 : 4096;
				line = realloc(line, cap);
				if (!line)
					abort();
			}
			line[len++] = buf[i] == '\n' ? 0 : buf[i];
			if (buf[i] == '\n')
				parse(line), len = 0;
		}
	if (r > 0 || (r < 0 && (errno == EAGAIN || errno == EINTR)))
		return SCAN_BUSY;
	close(fd);
	fd = -1;
	waitpid(pid, NULL, 0);
	pid = 0;
	if (!finished) {
		Shelf_free(&next);
		return SCAN_FAILED;
	}
	int n = 0;
	for (int i = 0; i < next.n; i++) { // a book always has files and chapters
		Book* b = next.v[i];
		if (!b->nfiles || !b->nch)
			continue;
		if (b->file >= b->nfiles)
			b->file = b->ms = 0;
		Book_measure(b);
		next.v[n++] = b;
	}
	next.n = n;
	Shelf_sort(&next, ORDER_TITLE);
	for (int i = 0; i < n; i++)
		next.v[i]->colour = i % 6;
	*out = next;
	memset(&next, 0, sizeof(next));
	return SCAN_OK;
}

void Scan_progress(int* done, int* total) {
	*done = prog_done;
	*total = prog_total;
}

void Scan_stop(void) {
	if (fd >= 0)
		close(fd);
	fd = -1;
	if (pid > 0) {
		kill(pid, SIGTERM);
		waitpid(pid, NULL, 0);
	}
	pid = 0;
	Shelf_free(&next);
}

// ------------------------------------------------------------------ the shelf
void Shelf_free(Shelf* s) {
	for (int i = 0; i < s->n; i++) {
		Book* b = s->v[i];
		for (int k = 0; k < b->nfiles; k++)
			free(b->files[k].path);
		for (int k = 0; k < b->nch; k++)
			free(b->ch[k].title);
		free(b->files);
		free(b->ch);
		free(b->path);
		free(b->title);
		free(b->author);
		free(b->queue);
		free(b);
	}
	free(s->v);
	memset(s, 0, sizeof(*s));
}

// Russian letters in alphabetical order whatever their case; "ё" goes with "е".
static int letter(const char** p) {
	const unsigned char* s = (const unsigned char*)*p;
	if (!*s)
		return 0;
	if (s[0] >= 0xD0 && s[0] <= 0xD1 && (s[1] & 0xC0) == 0x80) {
		int c = (s[0] & 31) << 6 | (s[1] & 63);
		*p += 2;
		if (c >= 0x410 && c <= 0x42F)
			c += 32;
		return c == 0x401 || c == 0x451 ? 0x435 : c;
	}
	*p += 1;
	return *s >= 'A' && *s <= 'Z' ? *s + 32 : *s;
}
static int by_name(const char* a, const char* b) {
	for (;;) {
		int x = letter(&a), y = letter(&b);
		if (x != y)
			return x - y;
		if (!x)
			return 0;
	}
}

static Order order;
static int compare(const void* pa, const void* pb) {
	const Book *a = *(Book* const*)pa, *b = *(Book* const*)pb;
	int c = 0;
	if (order == ORDER_RECENT) // what is finished waits below the rest
		c = (a->kind == BOOK_DONE) - (b->kind == BOOK_DONE);
	if (order == ORDER_RECENT && !c)
		c = (a->recency > b->recency) - (a->recency < b->recency);
	else if (order == ORDER_AUTHOR)
		c = !a->author[0] != !b->author[0] ? !a->author[0] - !b->author[0] : by_name(a->author, b->author);
	if (!c)
		c = by_name(a->title, b->title);
	return c ? c : strcmp(a->path, b->path);
}
void Shelf_sort(Shelf* s, Order o) {
	order = o;
	if (s->n > 1)
		qsort(s->v, s->n, sizeof(*s->v), compare);
}

Book* Shelf_byFile(const Shelf* s, const char* path, int* file) {
	if (path[0])
		for (int i = 0; i < s->n; i++)
			for (int k = 0; k < s->v[i]->nfiles; k++)
				if (!strcmp(s->v[i]->files[k].path, path)) {
					*file = k;
					return s->v[i];
				}
	return NULL;
}
int Shelf_index(const Shelf* s, const Book* b) {
	for (int i = 0; i < s->n; i++)
		if (s->v[i] == b)
			return i;
	return 0;
}

// ------------------------------------------------------------------ places in a book
void Book_measure(Book* b) {
	long long at = 0;
	for (int i = 0; i < b->nfiles; i++) {
		b->files[i].at = at;
		at += b->files[i].ms;
	}
	b->total = at;
	for (int i = 0; i < b->nch; i++) {
		BookChapter* c = &b->ch[i];
		// the last chapter of a file ends where the file does
		if (i + 1 == b->nch || b->ch[i + 1].file != c->file)
			c->ms = b->files[c->file].ms > c->start ? b->files[c->file].ms - c->start : 0;
		c->at = b->files[c->file].at + c->start;
	}
}
int Book_chapterAt(const Book* b, int file, int ms) {
	int k = 0;
	for (int i = 0; i < b->nch; i++)
		if (b->ch[i].file < file || (b->ch[i].file == file && b->ch[i].start <= ms))
			k = i;
	return k;
}
long long Book_pos(const Book* b, int file, int ms) { return b->files[file].at + ms; }
void Book_find(const Book* b, long long pos, int* file, int* ms) {
	if (pos < 0)
		pos = 0;
	int f = b->nfiles - 1;
	while (f > 0 && pos < b->files[f].at)
		f--;
	*file = f;
	*ms = (int)(pos - b->files[f].at);
	if (*ms > b->files[f].ms)
		*ms = b->files[f].ms;
}
