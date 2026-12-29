// See rd_book.h.
#define _GNU_SOURCE
#include "rd_book.h"
#include "rd_zip.h"
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

typedef struct {
	char* s;
	size_t n, cap;
} Buf;
static void put(Buf* b, const char* s, size_t n) {
	if (b->n + n + 1 > b->cap) {
		size_t cap = b->cap ? b->cap * 2 : 65536;
		while (cap < b->n + n + 1)
			cap *= 2;
		char* ns = realloc(b->s, cap);
		if (!ns)
			return;
		b->s = ns;
		b->cap = cap;
	}
	memcpy(b->s + b->n, s, n);
	b->n += n;
	b->s[b->n] = 0;
}
static void putc_(Buf* b, char c) { put(b, &c, 1); }
static void put_cp(Buf* b, unsigned cp) {
	char u[4];
	int n;
	if (cp < 0x80)
		u[0] = (char)cp, n = 1;
	else if (cp < 0x800)
		u[0] = (char)(0xC0 | cp >> 6), u[1] = (char)(0x80 | (cp & 63)), n = 2;
	else if (cp < 0x10000)
		u[0] = (char)(0xE0 | cp >> 12), u[1] = (char)(0x80 | ((cp >> 6) & 63)), u[2] = (char)(0x80 | (cp & 63)), n = 3;
	else
		u[0] = (char)(0xF0 | cp >> 18), u[1] = (char)(0x80 | ((cp >> 12) & 63)), u[2] = (char)(0x80 | ((cp >> 6) & 63)),
		u[3] = (char)(0x80 | (cp & 63)), n = 4;
	put(b, u, (size_t)n);
}

static int valid_utf8(const unsigned char* s, size_t n) {
	size_t i = 0;
	while (i < n) {
		unsigned char c = s[i];
		int k = c < 0x80 ? 0 : (c >> 5) == 6 ? 1 : (c >> 4) == 14 ? 2 : (c >> 3) == 30 ? 3 : -1;
		if (k < 0 || i + (size_t)k >= n + (k ? 0 : 1))
			return 0;
		for (int j = 1; j <= k; j++)
			if ((s[i + j] & 0xC0) != 0x80)
				return 0;
		i += (size_t)k + 1;
	}
	return 1;
}
// Windows-1251 upper half -> Unicode
static const unsigned short CP1251[128] = {
	0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
	0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x0020, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
	0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
	0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457};
static char* to_utf8(const char* s, size_t n, size_t* out_n, int force1251) {
	if (n >= 3 && (unsigned char)s[0] == 0xEF && (unsigned char)s[1] == 0xBB && (unsigned char)s[2] == 0xBF)
		s += 3, n -= 3; // BOM
	Buf b = {0};
	if (!force1251 && valid_utf8((const unsigned char*)s, n)) {
		put(&b, s, n);
	} else {
		for (size_t i = 0; i < n; i++) {
			unsigned char c = (unsigned char)s[i];
			if (c < 0x80)
				putc_(&b, (char)c);
			else if (c >= 0xC0)
				put_cp(&b, 0x0410 + (c - 0xC0)); // А..я
			else
				put_cp(&b, CP1251[c - 0x80]);
		}
	}
	if (!b.s)
		put(&b, "", 0);
	*out_n = b.n;
	return b.s;
}

// ---- markup to text
static int tag_is(const char* t, const char* name) {
	size_t n = strlen(name);
	return !strncasecmp(t, name, n) && (t[n] == 0 || t[n] == ' ' || t[n] == '>' || t[n] == '/' || t[n] == '\t' || t[n] == '\n');
}
static const char* local(const char* t) { // strip "ns:" prefix
	const char* c = strchr(t, ':');
	const char* sp = strpbrk(t, " >/\t\n");
	return c && (!sp || c < sp) ? c + 1 : t;
}
static void entity(Buf* b, const char** pp) {
	const char* p = *pp; // at '&'
	const char* e = strchr(p, ';');
	if (!e || e - p > 10) {
		putc_(b, '&');
		*pp = p + 1;
		return;
	}
	char name[12];
	snprintf(name, sizeof(name), "%.*s", (int)(e - p - 1), p + 1);
	unsigned cp = 0;
	if (name[0] == '#')
		cp = (unsigned)(name[1] == 'x' || name[1] == 'X' ? strtoul(name + 2, NULL, 16) : strtoul(name + 1, NULL, 10));
	else {
		static const struct {
			const char* n;
			unsigned c;
		} E[] = {{"amp", '&'}, {"lt", '<'}, {"gt", '>'}, {"quot", '"'}, {"apos", '\''}, {"nbsp", 0xA0}, {"mdash", 0x2014}, {"ndash", 0x2013},
				 {"laquo", 0xAB}, {"raquo", 0xBB}, {"hellip", 0x2026}, {"ldquo", 0x201C}, {"rdquo", 0x201D}, {"lsquo", 0x2018},
				 {"rsquo", 0x2019}, {"bdquo", 0x201E}, {"copy", 0xA9}, {"shy", 0}};
		for (size_t i = 0; i < sizeof(E) / sizeof(E[0]); i++)
			if (!strcmp(name, E[i].n)) {
				cp = E[i].c;
				if (!cp) {
					*pp = e + 1;
					return;
				}
			}
	}
	if (cp)
		put_cp(b, cp == 0xA0 ? ' ' : cp);
	*pp = e + 1;
}
// Appends the readable text of one (X)HTML or FB2 document.
static void strip(Buf* b, const char* s) {
	int skip = 0; // inside binary/script/style/head/description
	int last_nl = 1, space = 0;
	const char* p = s;
	while (*p) {
		if (*p == '<') {
			if (!strncmp(p, "<!--", 4)) {
				const char* e = strstr(p, "-->");
				p = e ? e + 3 : p + strlen(p);
				continue;
			}
			const char* e = strchr(p, '>');
			if (!e)
				break;
			int close = p[1] == '/';
			const char* t = local(p + 1 + close);
			int self = e > p && e[-1] == '/';
			if (tag_is(t, "binary") || tag_is(t, "script") || tag_is(t, "style") || tag_is(t, "head") || tag_is(t, "description")) {
				if (!self)
					skip += close ? -1 : 1;
				if (skip < 0)
					skip = 0;
			} else if (!skip) {
				int block = tag_is(t, "p") || tag_is(t, "div") || tag_is(t, "br") || tag_is(t, "li") || tag_is(t, "tr") ||
							tag_is(t, "v") || tag_is(t, "stanza") || tag_is(t, "empty-line") || tag_is(t, "section") ||
							tag_is(t, "epigraph") || tag_is(t, "text-author") || tag_is(t, "blockquote");
				int head = tag_is(t, "title") || tag_is(t, "subtitle") || tag_is(t, "h1") || tag_is(t, "h2") || tag_is(t, "h3") ||
						   tag_is(t, "h4");
				if (block || head) {
					if (!last_nl)
						putc_(b, '\n');
					last_nl = 1;
					space = 0;
					if (head && !close)
						putc_(b, RD_HEAD);
					if (tag_is(t, "empty-line"))
						putc_(b, '\n');
				}
			}
			p = e + 1;
			continue;
		}
		if (skip) {
			p++;
			continue;
		}
		if (*p == '&') {
			if (space && !last_nl)
				putc_(b, ' ');
			space = 0;
			entity(b, &p);
			last_nl = 0;
			continue;
		}
		if (isspace((unsigned char)*p)) {
			space = 1;
			p++;
			continue;
		}
		if (space && !last_nl)
			putc_(b, ' ');
		space = 0;
		putc_(b, *p++);
		last_nl = 0;
	}
	if (!last_nl)
		putc_(b, '\n');
}
// text between <tag ...> and </tag> (first match, namespaces ignored), entities decoded
static void field(const char* s, const char* tag, char* out, size_t sz) {
	out[0] = 0;
	const char* p = s;
	while ((p = strchr(p, '<'))) {
		if (p[1] != '/' && tag_is(local(p + 1), tag)) {
			const char* gt = strchr(p, '>');
			if (!gt)
				return;
			const char* end = strstr(gt, "</");
			if (!end)
				return;
			Buf b = {0};
			char* tmp = strndup(gt + 1, (size_t)(end - gt - 1));
			strip(&b, tmp);
			free(tmp);
			if (b.s) {
				size_t n = b.n;
				while (n && (b.s[n - 1] == '\n' || b.s[n - 1] == ' '))
					b.s[--n] = 0;
				snprintf(out, sz, "%s", b.s[0] == RD_HEAD ? b.s + 1 : b.s);
				free(b.s);
			}
			return;
		}
		p++;
	}
}

static int ends(const char* s, const char* suf) {
	size_t a = strlen(s), b = strlen(suf);
	return a >= b && !strcasecmp(s + a - b, suf);
}
int RdBook_isBook(const char* n) {
	return ends(n, ".txt") || ends(n, ".fb2") || ends(n, ".fb2.zip") || ends(n, ".epub");
}

static char* slurp(const char* path, size_t* n) {
	FILE* f = fopen(path, "rb");
	if (!f)
		return NULL;
	fseek(f, 0, SEEK_END);
	long sz = ftell(f);
	fseek(f, 0, SEEK_SET);
	if (sz < 0 || sz > 64 * 1024 * 1024) {
		fclose(f);
		return NULL;
	}
	char* s = malloc((size_t)sz + 1);
	if (s && fread(s, 1, (size_t)sz, f) != (size_t)sz) {
		free(s);
		s = NULL;
	}
	fclose(f);
	if (s) {
		s[sz] = 0;
		*n = (size_t)sz;
	}
	return s;
}

static int load_fb2(const char* raw, size_t n, RdBook* b) {
	int cp1251 = 0;
	const char* decl = strstr(raw, "encoding=");
	if (decl && decl < raw + 200 && strcasestr(decl, "1251") && strcasestr(decl, "1251") < decl + 30)
		cp1251 = 1;
	size_t un;
	char* u = to_utf8(raw, n, &un, cp1251);
	char first[128], last[128];
	const char* ti = strstr(u, "title-info");
	field(ti ? ti : u, "book-title", b->title, sizeof(b->title));
	field(ti ? ti : u, "first-name", first, sizeof(first));
	field(ti ? ti : u, "last-name", last, sizeof(last));
	snprintf(b->author, sizeof(b->author), "%s%s%s", first, first[0] && last[0] ? " " : "", last);
	Buf t = {0};
	const char* body = strstr(u, "<body");
	strip(&t, body ? body : u);
	free(u);
	b->text = t.s;
	b->len = t.n;
	return b->text ? 0 : -1;
}

static void url_decode(char* s) {
	char* o = s;
	for (; *s; s++) {
		if (*s == '%' && isxdigit((unsigned char)s[1]) && isxdigit((unsigned char)s[2])) {
			char h[3] = {s[1], s[2], 0};
			*o++ = (char)strtol(h, NULL, 16);
			s += 2;
		} else
			*o++ = *s;
	}
	*o = 0;
}
static int attr(const char* tag_start, const char* name, char* out, size_t sz) {
	const char* gt = strchr(tag_start, '>');
	char pat[40];
	snprintf(pat, sizeof(pat), "%s=", name);
	const char* p = tag_start;
	while ((p = strstr(p, pat)) && (!gt || p < gt)) {
		if (p == tag_start || isspace((unsigned char)p[-1])) {
			char q = p[strlen(pat)];
			if (q == '"' || q == '\'') {
				const char* v = p + strlen(pat) + 1;
				const char* e = strchr(v, q);
				if (e) {
					snprintf(out, sz, "%.*s", (int)(e - v), v);
					return 1;
				}
			}
		}
		p++;
	}
	out[0] = 0;
	return 0;
}
static int load_epub(RdZip* z, RdBook* b) {
	char* cont = RdZip_read(z, "META-INF/container.xml", NULL);
	char opf_path[512] = "";
	if (cont) {
		const char* r = cont;
		while ((r = strstr(r, "<rootfile")) && r[9] != ' ' && r[9] != '\t' && r[9] != '\n')
			r++; // skip <rootfiles>
		if (r)
			attr(r, "full-path", opf_path, sizeof(opf_path));
		free(cont);
	}
	char* opf = opf_path[0] ? RdZip_read(z, opf_path, NULL) : NULL;
	if (!opf)
		return -1;
	field(opf, "title", b->title, sizeof(b->title));
	field(opf, "creator", b->author, sizeof(b->author));
	char base[512];
	snprintf(base, sizeof(base), "%s", opf_path);
	char* sl = strrchr(base, '/');
	if (sl)
		sl[1] = 0;
	else
		base[0] = 0;
	Buf t = {0};
	const char* sp = strstr(opf, "<spine");
	const char* p = sp;
	while (p && (p = strstr(p, "<itemref"))) {
		char idref[256];
		attr(p, "idref", idref, sizeof(idref));
		p++;
		// find manifest item with this id
		const char* m = opf;
		while ((m = strstr(m, "<item"))) {
			char id[256];
			if (m[5] != ' ' && m[5] != '\t' && m[5] != '\n') {
				m++;
				continue;
			}
			attr(m, "id", id, sizeof(id));
			if (!strcmp(id, idref)) {
				char href[512], full[1100];
				attr(m, "href", href, sizeof(href));
				url_decode(href);
				snprintf(full, sizeof(full), "%s%s", base, href);
				char* doc = RdZip_read(z, full, NULL);
				if (doc) {
					size_t un;
					char* u = to_utf8(doc, strlen(doc), &un, 0);
					const char* body = strstr(u, "<body");
					strip(&t, body ? body : u);
					free(u);
					free(doc);
				}
				break;
			}
			m++;
		}
	}
	free(opf);
	b->text = t.s;
	b->len = t.n;
	return b->text ? 0 : -1;
}

int RdBook_load(const char* path, RdBook* b) {
	memset(b, 0, sizeof(*b));
	int rc = -1;
	if (ends(path, ".epub")) {
		RdZip* z = RdZip_open(path);
		rc = z ? load_epub(z, b) : -1;
		RdZip_close(z);
	} else if (ends(path, ".fb2.zip")) {
		RdZip* z = RdZip_open(path);
		for (int i = 0; z && i < RdZip_count(z); i++)
			if (ends(RdZip_name(z, i), ".fb2")) {
				size_t n;
				char* raw = RdZip_readIndex(z, i, &n);
				if (raw) {
					rc = load_fb2(raw, n, b);
					free(raw);
				}
				break;
			}
		RdZip_close(z);
	} else {
		size_t n;
		char* raw = slurp(path, &n);
		if (!raw)
			return -1;
		if (ends(path, ".fb2"))
			rc = load_fb2(raw, n, b);
		else {
			size_t un;
			char* u = to_utf8(raw, n, &un, 0);
			// normalise line ends; keep blank-line paragraphs
			Buf t = {0};
			for (size_t i = 0; i < un; i++)
				if (u[i] != '\r')
					putc_(&t, u[i]);
			free(u);
			b->text = t.s;
			b->len = t.n;
			rc = b->text ? 0 : -1;
		}
		free(raw);
	}
	if (!b->title[0]) {
		const char* base = strrchr(path, '/');
		snprintf(b->title, sizeof(b->title), "%s", base ? base + 1 : path);
		char* dot = strstr(b->title, ".fb2");
		if (!dot)
			dot = strrchr(b->title, '.');
		if (dot)
			*dot = 0;
	}
	return rc;
}
void RdBook_free(RdBook* b) {
	free(b->text);
	memset(b, 0, sizeof(*b));
}

// ------------------------------------------------------------------ metadata

static int b64v(int c) {
	if (c >= 'A' && c <= 'Z')
		return c - 'A';
	if (c >= 'a' && c <= 'z')
		return c - 'a' + 26;
	if (c >= '0' && c <= '9')
		return c - '0' + 52;
	if (c == '+' || c == '-')
		return 62;
	if (c == '/' || c == '_')
		return 63;
	return -1;
}
static unsigned char* b64_decode(const char* s, const char* end, size_t* out_n) {
	unsigned char* o = malloc((size_t)(end - s) * 3 / 4 + 4);
	if (!o)
		return NULL;
	size_t n = 0;
	unsigned acc = 0;
	int bits = 0;
	for (; s < end; s++) {
		int v = b64v((unsigned char)*s);
		if (v < 0)
			continue; // whitespace, '='
		acc = (acc << 6) | (unsigned)v;
		bits += 6;
		if (bits >= 8) {
			bits -= 8;
			o[n++] = (unsigned char)(acc >> bits);
		}
	}
	*out_n = n;
	return o;
}

// FB2: <coverpage><image l:href="#id"/> -> <binary id="id">base64</binary>
static void fb2_meta(const char* raw, size_t n, RdMeta* m) {
	const char* dend = strstr(raw, "</description>");
	size_t dn = dend ? (size_t)(dend - raw) + 14 : (n < 65536 ? n : 65536);
	int cp1251 = 0;
	const char* decl = strstr(raw, "encoding=");
	if (decl && decl < raw + 200 && strcasestr(decl, "1251") && strcasestr(decl, "1251") < decl + 30)
		cp1251 = 1;
	size_t un;
	char* u = to_utf8(raw, dn, &un, cp1251);
	if (u) {
		const char* ti = strstr(u, "title-info");
		char first[128], last[128];
		field(ti ? ti : u, "book-title", m->title, sizeof(m->title));
		field(ti ? ti : u, "first-name", first, sizeof(first));
		field(ti ? ti : u, "last-name", last, sizeof(last));
		snprintf(m->author, sizeof(m->author), "%s%s%s", first, first[0] && last[0] ? " " : "", last);
		free(u);
	}
	const char* cp = strstr(raw, "coverpage");
	if (!cp || (dend && cp > dend))
		return;
	const char* href = strstr(cp, "href=");
	if (!href)
		return;
	href += 5;
	char q = *href;
	if (q != '"' && q != '\'')
		return;
	href++;
	if (*href == '#')
		href++;
	const char* he = strchr(href, q);
	if (!he || he - href > 200)
		return;
	char id[256];
	snprintf(id, sizeof(id), "%.*s", (int)(he - href), href);
	const char* bin = raw;
	while ((bin = strstr(bin, "<binary"))) {
		const char* gt = strchr(bin, '>');
		if (!gt)
			break;
		char bid[256];
		attr(bin + 1, "id", bid, sizeof(bid));
		if (!strcmp(bid, id)) {
			const char* end = strstr(gt, "</binary>");
			if (end)
				m->cover = b64_decode(gt + 1, end, &m->cover_len);
			return;
		}
		bin = gt;
	}
}

static void epub_meta(RdZip* z, RdMeta* m) {
	char* cont = RdZip_read(z, "META-INF/container.xml", NULL);
	char opf_path[512] = "";
	if (cont) {
		const char* r = cont;
		while ((r = strstr(r, "<rootfile")) && r[9] != ' ' && r[9] != '\t' && r[9] != '\n')
			r++;
		if (r)
			attr(r, "full-path", opf_path, sizeof(opf_path));
		free(cont);
	}
	char* opf = opf_path[0] ? RdZip_read(z, opf_path, NULL) : NULL;
	if (!opf)
		return;
	field(opf, "title", m->title, sizeof(m->title));
	field(opf, "creator", m->author, sizeof(m->author));
	// the cover: <meta name="cover" content="ID"/>, an item with properties="cover-image",
	// else an image item whose id or file name says "cover"
	char cover_id[256] = "";
	for (const char* p = opf; (p = strstr(p, "<meta")); p++) {
		char name[64];
		if (attr(p + 1, "name", name, sizeof(name)) && !strcmp(name, "cover")) {
			attr(p + 1, "content", cover_id, sizeof(cover_id));
			break;
		}
	}
	char href[512] = "", fallback[512] = "";
	for (const char* p = opf; (p = strstr(p, "<item")); p++) {
		if (p[5] != ' ' && p[5] != '\t' && p[5] != '\n')
			continue;
		char id[256], h[512], props[128], type[64];
		attr(p + 1, "id", id, sizeof(id));
		attr(p + 1, "href", h, sizeof(h));
		attr(p + 1, "properties", props, sizeof(props));
		attr(p + 1, "media-type", type, sizeof(type));
		if (strncmp(type, "image/", 6))
			continue;
		if ((cover_id[0] && !strcmp(id, cover_id)) || strstr(props, "cover-image")) {
			snprintf(href, sizeof(href), "%s", h);
			break;
		}
		if (!fallback[0] && (strcasestr(id, "cover") || strcasestr(h, "cover")))
			snprintf(fallback, sizeof(fallback), "%s", h);
	}
	if (!href[0])
		snprintf(href, sizeof(href), "%s", fallback);
	if (href[0]) {
		url_decode(href);
		char base[512], full[1100];
		snprintf(base, sizeof(base), "%s", opf_path);
		char* sl = strrchr(base, '/');
		if (sl)
			sl[1] = 0;
		else
			base[0] = 0;
		snprintf(full, sizeof(full), "%s%s", base, href);
		size_t len = 0;
		char* img = RdZip_read(z, full, &len);
		if (img) {
			m->cover = (unsigned char*)img;
			m->cover_len = len;
		}
	}
	free(opf);
}

int RdBook_meta(const char* path, RdMeta* m) {
	memset(m, 0, sizeof(*m));
	if (ends(path, ".epub")) {
		RdZip* z = RdZip_open(path);
		if (z)
			epub_meta(z, m);
		RdZip_close(z);
	} else if (ends(path, ".fb2.zip")) {
		RdZip* z = RdZip_open(path);
		for (int i = 0; z && i < RdZip_count(z); i++)
			if (ends(RdZip_name(z, i), ".fb2")) {
				size_t n;
				char* raw = RdZip_readIndex(z, i, &n);
				if (raw) {
					fb2_meta(raw, n, m);
					free(raw);
				}
				break;
			}
		RdZip_close(z);
	} else if (ends(path, ".fb2")) {
		size_t n;
		char* raw = slurp(path, &n);
		if (raw) {
			fb2_meta(raw, n, m);
			free(raw);
		}
	}
	if (!m->title[0]) {
		const char* base = strrchr(path, '/');
		snprintf(m->title, sizeof(m->title), "%s", base ? base + 1 : path);
		char* dot = strstr(m->title, ".fb2");
		if (!dot)
			dot = strrchr(m->title, '.');
		if (dot)
			*dot = 0;
	}
	return 0;
}
void RdMeta_free(RdMeta* m) {
	free(m->cover);
	m->cover = NULL;
}
