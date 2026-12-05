#define ANERI_ACREPLACE_STANDARD "standard"
#define ANERI_ACREPLACE_LEFTMOST_FIRST "leftmost-first"
#define ANERI_ACREPLACE_LEFTMOST_LONGEST "leftmost-longest"

/// One match from `/datum/acreplace/proc/find`.
/datum/acreplace_match
	/// The pattern that matched, as given to `/datum/acreplace`.
	var/pattern
	/// The text that matched. Differs from `pattern` in case when the search ignores case.
	var/match
	/// Byte position where the match starts, counting from 1.
	var/start
	/// Byte position just after the match, so `copytext(haystack, start, end)` is the match.
	var/end

/datum/acreplace_match/New(pattern, match, start, end)
	src.pattern = pattern
	src.match = match
	src.start = start
	src.end = end

/// Searches for many fixed strings at once (Aho-Corasick), and replaces them.
/// The patterns are plain text, not regex.
/// Every proc returns null once the datum is deleted.
/datum/acreplace
	parent_type = /datum/aneri

/// `replacements` is a list of patterns. Assign each pattern its replacement
/// (`list("cat" = "dog")`), or leave the list plain to only search or to delete matches.
/// `match_kind` is one of the `ANERI_ACREPLACE_*` defines. With the default, the longest match
/// wins, so "apple" is replaced as a whole even when "app" is also a pattern.
/// With `whole_words`, a match only counts when no letter, digit or underscore touches it on
/// either side, so "shion" matches in "shion's" but not in "fashion".
/datum/acreplace/New(list/replacements, match_kind = ANERI_ACREPLACE_LEFTMOST_LONGEST, ascii_case_insensitive = FALSE, whole_words = FALSE)
	var/err = ANERI_CALL(acreplace_new, src, replacements, match_kind, ascii_case_insensitive, whole_words)
	if(err)
		CRASH("failed to initialize acreplace: [err]")

/datum/acreplace/Destroy()
	if(!ANERI_CALL(acreplace_del, ANERI_KEY))
		CRASH("attempted to delete nonexistent acreplace instance")
	return ..()

/// Whether `haystack` contains any of the patterns.
/datum/acreplace/proc/is_match(haystack)
	return ANERI_CALL(acreplace_is_match, ANERI_KEY, haystack)

/// Every non-overlapping match in `haystack`, in order, as a list of `/datum/acreplace_match`.
/datum/acreplace/proc/find(haystack) as /list
	return ANERI_CALL(acreplace_find, ANERI_KEY, haystack)

/// Replaces every match in `haystack` with the replacement given for its pattern.
/datum/acreplace/proc/replace(haystack)
	return ANERI_CALL(acreplace_replace, ANERI_KEY, haystack)

/// Replaces every match in `haystack` using `replacements` for this call only, in the same
/// order as the patterns. Runtimes if the list is not exactly as long as the pattern list.
/datum/acreplace/proc/replace_with(haystack, list/replacements)
	return ANERI_CALL(acreplace_replace_with, ANERI_KEY, haystack, replacements)
