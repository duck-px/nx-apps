// The tape deck: two reels, the tape between them and the level meters.
#ifndef ABOOK_DECK_H
#define ABOOK_DECK_H

#include <SDL2/SDL.h>
#include <stdbool.h>
#include <stdint.h>

#define REEL_L 232
#define REEL_R 792
#define REEL_Y 275

bool Deck_init(void);
void Deck_quit(void);
// The still picture behind the reels has changed: take it from the canvas. threaded: with the tape.
void Deck_setBack(bool threaded, float heard); // heard: 0..1 of the book
void Deck_setHeard(float heard);
// Draw both reels where they are now, and mark them changed.
void Deck_draw(void);
// Turn them by dt seconds of playing at a speed.
void Deck_turn(float dt, float speed);
float Deck_radius(float full); // of the wound tape, by the share of the book on the reel

// Meters: feed a window of interleaved stereo samples, get the needles' next positions.
void Meters_feed(const int16_t* samples, int count, bool playing, float dt);
bool Meters_moving(void);
void Meters_draw(void);

#endif
