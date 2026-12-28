// Playing a book through the firmware's music service. The service plays files and remembers the place in
// each; what is above that lives here: the book as one long tape, chapters, speed, the sleep timer.
#ifndef ABOOK_PLAY_H
#define ABOOK_PLAY_H

#include "shelf.h"
#include <stdint.h>

typedef enum { SLEEP_OFF, SLEEP_15, SLEEP_30, SLEEP_45, SLEEP_60, SLEEP_CHAPTER, SLEEPS } Sleep;
#define SPEEDS 6

typedef struct {
	Book* b; // the book in the machine, NULL: none
	int file, ms;
	bool loaded; // the service holds this very file
	bool playing;
	bool ended; // the book is over
	int speed;	// index
	Sleep sleep;
	int sleep_ms; // left, for the timed ones
} Play;
extern Play play;

float Play_speedOf(int i);
bool Play_connect(const char* daemon);
void Play_init(const char* core, const char* card, const char* state);

// Ask the service what is going on (at most every max_age_ms) and follow it. dt_ms: time since the last call.
void Play_poll(const Shelf* s, int max_age_ms, int dt_ms);
const int16_t* Play_samples(int* count);

// All of these return false when the service refused; Play_lost tells whether it is gone altogether.
bool Play_open(Book* b);			 // from where the reader stopped, a finished one from the start
bool Play_toggle(void);
bool Play_seek(long long pos);		 // in the book
bool Play_skip(int ms);				 // relative
bool Play_chapter(int i, bool play); // to its beginning
bool Play_prev(void);				 // the beginning of this chapter, or the one before in its first 5 s
bool Play_next(void);
void Play_cycleSpeed(void);
void Play_cycleSleep(void);
bool Play_lost(void);

int Play_chapterNow(void);
long long Play_pos(void);

// The program is closing: keep the speed and the timer going without it, if there is anything to keep.
void Play_leave(const char* self);
int Play_keeper(int argc, char** argv); // what runs then

#endif
