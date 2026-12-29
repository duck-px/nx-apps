#ifndef RD_ZIP_H
#define RD_ZIP_H
// Minimal zip reader (stored and deflate entries) for EPUB and FB2.ZIP books.
#include <stddef.h>
typedef struct RdZip RdZip;
RdZip* RdZip_open(const char* path);
void RdZip_close(RdZip* z);
int RdZip_count(RdZip* z);
const char* RdZip_name(RdZip* z, int i);
// Whole entry, NUL-terminated (malloc'd), NULL on failure. *len gets the size.
char* RdZip_read(RdZip* z, const char* name, size_t* len);
char* RdZip_readIndex(RdZip* z, int i, size_t* len);
#endif
