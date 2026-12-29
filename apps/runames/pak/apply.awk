# NX Redux RU: Russian game titles for map.txt. Written for busybox awk:
# no multibyte regex, no `in` inside compound conditions.
# stdin: one entry per line, directories end in "/".
# -v dict=<names.tsv> -v map=<dir>/map.txt
# stdout: "<entry>\t<Russian name>" for known games map.txt does not name yet.
# stderr: "scanned N" so the log shows what was looked at.
function norm(s,    r, i, c) {
	s = tolower(s)
	r = ""
	# keep a-z 0-9, & -> " and ", apostrophes vanish, brackets cut, rest -> space
	depth = 0
	for (i = 1; i <= length(s); i++) {
		c = substr(s, i, 1)
		if (c == "(" || c == "[") { depth++; r = r " "; continue }
		if (c == ")" || c == "]") { if (depth > 0) depth--; r = r " "; continue }
		if (depth > 0) continue
		if (c == "'" || c == "`") continue
		if (c == "&") { r = r " and "; continue }
		if ((c >= "a" && c <= "z") || (c >= "0" && c <= "9")) r = r c
		else r = r " "
	}
	n = split(r, w, " ")
	r = ""
	for (i = 1; i <= n; i++) {
		if (w[i] == "the") continue
		# Roman numbers as digits, so "Adventure Island III" meets "Adventure Island 3"
		if (w[i] == "ii") w[i] = "2"
		else if (w[i] == "iii") w[i] = "3"
		else if (w[i] == "iv") w[i] = "4"
		if (r == "") r = w[i]; else r = r " " w[i]
	}
	return r
}
# Files: names.tsv, then map.txt (or /dev/null), then "-" (the entry list).
# Read as files, not with getline on a path, so odd paths cannot break it.
BEGIN { fileno = 0; nd = 0; scanned = 0 }
FNR == 1 { fileno++ }
fileno == 1 {
	line = $0
	sub(/\r$/, "", line)
	if (line == "") next
	if (substr(line, 1, 1) == "#") next
	t = index(line, "\t")
	if (t < 2) next
	k = norm(substr(line, 1, t - 1))
	if (k == "") next
	if (ru[k] == "") { ru[k] = substr(line, t + 1); nd++ }
	next
}
fileno == 2 {
	t = index($0, "\t")
	if (t > 1) have[substr($0, 1, t - 1)] = 1
	next
}
fileno >= 3 {
	name = $0
	sub(/\r$/, "", name)
	isdir = 0
	if (substr(name, length(name), 1) == "/") { name = substr(name, 1, length(name) - 1); isdir = 1 }
	if (name == "") next
	if (substr(name, 1, 1) == ".") next
	# ports are programs with their own names: not counted, not reported
	if (index(sect, "(PORTS)") > 0) next
	low = tolower(name)
	if (isdir == 0) {
		if (low ~ /\.(txt|png|jpg|jpeg|cfg|srm|sav|state|bak|xml|nfo|log|dat|bin|img|sub|ccd|wav|ogg|flac|mp3)$/) next
	}
	total++
	if (have[name] == 1) { named++; next }
	scanned++
	base = name
	if (isdir == 0) {
		d = 0
		for (i = length(base); i > 0; i--) if (substr(base, i, 1) == ".") { d = i; break }
		if (d > 1) {
			ext = substr(base, d + 1)
			if (length(ext) >= 1 && length(ext) <= 5 && ext !~ /[^A-Za-z0-9]/) base = substr(base, 1, d - 1)
		}
	}
	k = norm(base)
	v = ru[k]
	if (v != "") { print name "\t" v; next }
	# no Russian title known: listed for the author (missf, one section per console folder)
	missed++
	if (missf != "") {
		if (!header) { printf("\n[%s]\n", sect) >> missf; header = 1 }
		print base >> missf
	}
}
END { printf("dict %d scanned %d total %d named %d missed %d\n", nd, scanned, total, named, missed) > "/dev/stderr" }
