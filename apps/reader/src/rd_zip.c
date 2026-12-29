// See rd_zip.h. Reads the central directory, then inflates on demand.
#include "rd_zip.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <zlib.h>

typedef struct {
	char* name;
	uint32_t comp, size, offset;
	uint16_t method;
} Ent;
struct RdZip {
	FILE* f;
	Ent* e;
	int n;
};
static uint16_t u16(const unsigned char* p) { return (uint16_t)(p[0] | (p[1] << 8)); }
static uint32_t u32(const unsigned char* p) { return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24); }

RdZip* RdZip_open(const char* path) {
	FILE* f = fopen(path, "rb");
	if (!f)
		return NULL;
	fseek(f, 0, SEEK_END);
	long size = ftell(f);
	long back = size < 66000 ? size : 66000;
	unsigned char* tail = malloc((size_t)back);
	if (!tail) {
		fclose(f);
		return NULL;
	}
	fseek(f, size - back, SEEK_SET);
	if (fread(tail, 1, (size_t)back, f) != (size_t)back) {
		free(tail);
		fclose(f);
		return NULL;
	}
	long eocd = -1;
	for (long i = back - 22; i >= 0; i--)
		if (u32(tail + i) == 0x06054b50) {
			eocd = i;
			break;
		}
	if (eocd < 0) {
		free(tail);
		fclose(f);
		return NULL;
	}
	int n = u16(tail + eocd + 10);
	uint32_t cd_size = u32(tail + eocd + 12), cd_off = u32(tail + eocd + 16);
	free(tail);
	unsigned char* cd = malloc(cd_size ? cd_size : 1);
	RdZip* z = calloc(1, sizeof(RdZip));
	if (!cd || !z || fseek(f, cd_off, SEEK_SET) || fread(cd, 1, cd_size, f) != cd_size) {
		free(cd);
		free(z);
		fclose(f);
		return NULL;
	}
	z->f = f;
	z->e = calloc((size_t)(n ? n : 1), sizeof(Ent));
	size_t p = 0;
	for (int i = 0; i < n && p + 46 <= cd_size; i++) {
		if (u32(cd + p) != 0x02014b50)
			break;
		Ent* e = &z->e[z->n];
		e->method = u16(cd + p + 10);
		e->comp = u32(cd + p + 20);
		e->size = u32(cd + p + 24);
		uint16_t nl = u16(cd + p + 28), xl = u16(cd + p + 30), cl = u16(cd + p + 32);
		e->offset = u32(cd + p + 42);
		if (p + 46 + nl > cd_size)
			break;
		e->name = malloc(nl + 1u);
		memcpy(e->name, cd + p + 46, nl);
		e->name[nl] = 0;
		z->n++;
		p += 46u + nl + xl + cl;
	}
	free(cd);
	return z;
}
void RdZip_close(RdZip* z) {
	if (!z)
		return;
	for (int i = 0; i < z->n; i++)
		free(z->e[i].name);
	free(z->e);
	fclose(z->f);
	free(z);
}
int RdZip_count(RdZip* z) { return z ? z->n : 0; }
const char* RdZip_name(RdZip* z, int i) { return z && i >= 0 && i < z->n ? z->e[i].name : NULL; }

char* RdZip_readIndex(RdZip* z, int i, size_t* len) {
	if (!z || i < 0 || i >= z->n)
		return NULL;
	Ent* e = &z->e[i];
	if (e->size > 64u * 1024 * 1024)
		return NULL;
	unsigned char lh[30];
	if (fseek(z->f, e->offset, SEEK_SET) || fread(lh, 1, 30, z->f) != 30 || u32(lh) != 0x04034b50)
		return NULL;
	fseek(z->f, (long)e->offset + 30 + u16(lh + 26) + u16(lh + 28), SEEK_SET);
	unsigned char* comp = malloc(e->comp ? e->comp : 1);
	char* out = malloc(e->size + 1u);
	if (!comp || !out || fread(comp, 1, e->comp, z->f) != e->comp) {
		free(comp);
		free(out);
		return NULL;
	}
	int ok = 0;
	if (e->method == 0 && e->comp == e->size) {
		memcpy(out, comp, e->size);
		ok = 1;
	} else if (e->method == 8) {
		z_stream s;
		memset(&s, 0, sizeof(s));
		if (inflateInit2(&s, -MAX_WBITS) == Z_OK) {
			s.next_in = comp;
			s.avail_in = e->comp;
			s.next_out = (Bytef*)out;
			s.avail_out = e->size;
			int r = inflate(&s, Z_FINISH);
			ok = (r == Z_STREAM_END || r == Z_OK) && s.total_out == e->size;
			inflateEnd(&s);
		}
	}
	free(comp);
	if (!ok) {
		free(out);
		return NULL;
	}
	out[e->size] = 0;
	if (len)
		*len = e->size;
	return out;
}
char* RdZip_read(RdZip* z, const char* name, size_t* len) {
	for (int i = 0; z && i < z->n; i++)
		if (!strcmp(z->e[i].name, name))
			return RdZip_readIndex(z, i, len);
	for (int i = 0; z && i < z->n; i++) // EPUB paths are case-sensitive, but some books are sloppy
		if (!strcasecmp(z->e[i].name, name))
			return RdZip_readIndex(z, i, len);
	return NULL;
}
