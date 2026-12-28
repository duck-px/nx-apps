// The books, as the core (`abook scan`) reports them.
#ifndef ABOOK_SHELF_H
#define ABOOK_SHELF_H

#include <stdbool.h>

typedef enum { BOOK_NEW, BOOK_AT, BOOK_DONE } BookKind;

typedef struct {
	char* path;
	int ms;
	long long at; // where it begins in the book
} BookFile;

typedef struct {
	int file, start, ms;
	long long at;
	char* title; // "" means "Chapter N"
} BookChapter;

typedef struct {
	char *path, *title, *author, *queue;
	BookKind kind;
	int file, ms; // where the reader stopped
	int recency;  // 0: the last one played
	int colour;	  // of its box: by the place in the alphabet, so it does not change with the order
	BookFile* files;
	int nfiles;
	BookChapter* ch;
	int nch;
	long long total;
} Book;

typedef struct {
	Book** v; // in the order shown
	int n;
} Shelf;

typedef enum { ORDER_RECENT, ORDER_TITLE, ORDER_AUTHOR, ORDERS } Order;

// Reading runs beside the screen: Scan_start, then Scan_step every frame until it is not SCAN_BUSY.
typedef enum { SCAN_BUSY, SCAN_OK, SCAN_FAILED } ScanState;
bool Scan_start(const char* core, const char* card, const char* state);
ScanState Scan_step(Shelf* out); // fills an empty shelf on SCAN_OK
void Scan_progress(int* done, int* total);
void Scan_stop(void);

void Shelf_free(Shelf* s);
void Shelf_sort(Shelf* s, Order o);
Book* Shelf_byFile(const Shelf* s, const char* path, int* file);
int Shelf_index(const Shelf* s, const Book* b);

void Book_measure(Book* b); // offsets and the total, from the files' lengths
int Book_chapterAt(const Book* b, int file, int ms);
long long Book_pos(const Book* b, int file, int ms);
void Book_find(const Book* b, long long pos, int* file, int* ms);

#endif
