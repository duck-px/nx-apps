#ifndef RD_BOOK_H
#define RD_BOOK_H
// Book loading for the reader (NX Redux RU): TXT (UTF-8 or Windows-1251), FB2
// (also inside .zip) and EPUB, all reduced to plain UTF-8 text. Paragraphs end
// in '\n'; a heading line starts with RD_HEAD. Pure C (zlib only).
#include <stddef.h>
#define RD_HEAD '\x01'
typedef struct {
	char* text;
	size_t len;
	char title[256];
	char author[256];
} RdBook;
int RdBook_load(const char* path, RdBook* b); // 0 on success
void RdBook_free(RdBook* b);
int RdBook_isBook(const char* name); // by extension

// For the library: title, author and the cover picture (raw JPEG/PNG bytes,
// malloc'd, NULL when the book has none). Much faster than RdBook_load.
typedef struct {
	char title[256];
	char author[256];
	unsigned char* cover;
	size_t cover_len;
} RdMeta;
int RdBook_meta(const char* path, RdMeta* m); // 0 on success
void RdMeta_free(RdMeta* m);
#endif
