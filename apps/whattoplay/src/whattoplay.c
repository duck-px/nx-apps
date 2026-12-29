// What to Play (Duck Shop): a random game from the card, A starts it.
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <unistd.h>

#include <msettings.h>

#include "defines.h"
#include "api.h"
#include "i18n.h"
#include "ui_buttonhintbar.h"
#include "ui_menubar.h"
#include "ui_message.h"
#include "utils.h"
#include "games.h"

#define L(en, r) (ru ? (r) : (en))
#define TITLE L("What to Play", "Во что поиграть?")

static SDL_Surface* screen;
static const char* root;
static bool ru;

// GFX_clear leaves the frame transparent, and the previous picture can show through
static void clear(void) {
	SDL_FillRect(screen, NULL, SDL_MapRGBA(screen->format, 0, 0, 0, 255));
}

static void busy(const char* title, const char* msg) {
	clear();
	UI_renderMenuBar(screen, title);
	// the searching duck above the message
	static SDL_Surface* logo = NULL;
	if (!logo)
		logo = IMG_Load(RES_PATH "/logo_search.png");
	SDL_Surface* t = GFX_renderText(font.large, msg, COLOR_WHITE);
	int lh = logo ? logo->h : 0, gap = logo ? screen->h / 40 : 0;
	int th = t ? t->h : 0, y = (screen->h - lh - gap - th) / 2;
	if (logo)
		SDL_BlitSurface(logo, NULL, screen, &(SDL_Rect){(screen->w - logo->w) / 2, y, 0, 0});
	if (t) {
		SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){(screen->w - t->w) / 2, y + lh + gap, 0, 0});
		SDL_FreeSurface(t);
	}
	GFX_flip(screen);
}

static bool recently_played(const char* path) {
	FILE* f = fopen(RECENT_PATH, "r");
	if (!f)
		return false;
	char line[1024];
	bool hit = false;
	size_t rl = strlen(root);
	const char* rel = strncmp(path, root, rl) ? path : path + rl;
	for (int i = 0; i < 6 && fgets(line, sizeof(line), f); i++) {
		line[strcspn(line, "\t\r\n")] = 0;
		if (!strcmp(line, rel) || !strcmp(line, path))
			hit = true;
	}
	fclose(f);
	return hit;
}

// The game's picture the way the game lists find it: box art, then the mixed
// image, then a screenshot; a disc inside a game folder uses the folder's.
static SDL_Surface* load_art(const char* path) {
	const char* variants[] = {"boxart", "", "screenshot"};
	char folder[1024] = "";
	const char* dot = strrchr(path, '.');
	if (dot && (!strcasecmp(dot, ".cue") || !strcasecmp(dot, ".m3u"))) {
		snprintf(folder, sizeof(folder), "%s", path);
		char* sl = strrchr(folder, '/');
		if (sl)
			*sl = 0;
	}
	for (int pass = 0; pass < 2; pass++) {
		const char* rp = pass == 0 ? path : folder;
		if (!rp[0])
			continue;
		for (int v = 0; v < 3; v++) {
			char ap[1200];
			ROM_mediaArtVariantPath(rp, variants[v], ap, sizeof(ap));
			if (ROM_artExists(ap, sizeof(ap))) {
				SDL_Surface* s = IMG_Load(ap);
				if (s)
					return s;
			}
		}
	}
	char ap[1200];
	return Games_art(path, ap, sizeof(ap)) ? IMG_Load(ap) : NULL;
}

static void draw_pick(const char* path, SDL_Surface* art) {
	clear();
	UI_renderMenuBar(screen, TITLE);
	int W = screen->w, H = screen->h;
	int top = SCALE1(PILL_SIZE + PADDING * 2), bottom = H - SCALE1(PILL_SIZE + PADDING * 2), pad = SCALE1(PADDING * 2);
	int box = bottom - top - pad;
	if (box > W / 2 - pad)
		box = W / 2 - pad;
	int tx = pad, tw = W - pad * 2;
	if (art) {
		double k = (double)box / (art->w > art->h ? art->w : art->h);
		SDL_Rect dst = {pad, top + (bottom - top - (int)(art->h * k)) / 2, (int)(art->w * k), (int)(art->h * k)};
		SDL_BlitScaled(art, NULL, screen, &dst);
		tx = pad * 2 + box;
		tw = W - tx - pad;
	}
	char name[400], console[300];
	Games_name(path, name, sizeof(name));
	Games_console(path, console, sizeof(console));
	int y = top + (bottom - top) / 3;
	SDL_Surface* t = GFX_renderText(font.small, console, COLOR_GRAY);
	if (t) {
		SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){tx, y, 0, 0});
		y += t->h + SCALE1(4);
		SDL_FreeSurface(t);
	}
	t = GFX_renderTextWrapped(font.large, name, COLOR_WHITE, (uint32_t)tw);
	if (t) {
		SDL_BlitSurface(t, NULL, screen, &(SDL_Rect){tx, y, 0, 0});
		SDL_FreeSurface(t);
	}
	UI_renderButtonHintBar(screen, (char*[]){"A", "PLAY", "X", "ANOTHER", "B", "EXIT", NULL});
	GFX_flip(screen);
}

static void pick(void) {
	busy(TITLE, L("Gathering your games…", "Собираю ваши игры…"));
	char** games = NULL;
	int n = Games_collect(root, &games);
	if (n == 0) {
		UI_showMessage(screen, L("No games on the card yet.", "На карте пока нет игр."), 2500);
		return;
	}
	srand((unsigned)time(NULL) ^ (unsigned)getpid());
	int cur = -1;
	SDL_Surface* art = NULL;
	bool next = true, dirty = true;
	IndicatorType ind = INDICATOR_NONE;
	while (1) {
		if (next) {
			for (int tries = 0; tries < 8; tries++) {
				int k = rand() % n;
				if (n > 1 && k == cur)
					continue;
				cur = k;
				if (!recently_played(games[cur]))
					break;
			}
			if (art)
				SDL_FreeSurface(art);
			art = load_art(games[cur]);
			next = false;
			dirty = true;
		}
		GFX_startFrame();
		PAD_poll();
		PWR_update(&dirty, &ind, NULL, NULL);
		if (UI_statusBarChanged())
			dirty = true;
		if (PAD_justPressed(BTN_B))
			break;
		if (PAD_justPressed(BTN_X) || PAD_justPressed(BTN_Y) || PAD_justPressed(BTN_RIGHT) || PAD_justPressed(BTN_LEFT) ||
			PAD_justPressed(BTN_UP) || PAD_justPressed(BTN_DOWN) || PAD_justPressed(BTN_R1) || PAD_justPressed(BTN_L1)) {
			// a quick shuffle of names so the change is visible even between two similar games
			for (int k = 0; k < 6 && n > 1; k++) {
				draw_pick(games[rand() % n], NULL);
				SDL_Delay(45);
			}
			next = true;
		}
		if (PAD_justPressed(BTN_A)) {
			// the launcher starts it as soon as this tool closes
			FILE* f = fopen(PENDING_LAUNCH_PATH, "w");
			if (f) {
				fprintf(f, "%s\n", games[cur]);
				fclose(f);
				sync();
			}
			busy(TITLE, L("Starting the game…", "Запускаю игру…"));
			break;
		}
		if (dirty) {
			draw_pick(games[cur], art);
			dirty = false;
		} else
			GFX_sync();
	}
	if (art)
		SDL_FreeSurface(art);
	Games_free(games, n);
}

int main(void) {
	root = getenv("SDCARD_PATH") ? getenv("SDCARD_PATH") : SDCARD_PATH;
	screen = GFX_init(MODE_MAIN);
	PWR_pinToCores(CPU_CORE_EFFICIENCY);
	InitSettings();
	PAD_init();
	PWR_init();
	PWR_disableSleep();
	PWR_disableAutosleep();
	ru = I18N_enabled() != 0;

	pick();

	QuitSettings();
	PWR_quit();
	PAD_quit();
	GFX_quit();
	return 0;
}
