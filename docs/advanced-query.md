<!--
Dosya Yolu: REPO_ROOT/docs/advanced-query.md
Amac: Gelismis dosya adi sorgusu, UI filtreleri ve test kontrati.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.07 aday kontrati.
Bagimli Oldugu Katman: Search Core | Desktop Folder Backend | Presentation
-->

# P0.07 advanced filename search

After explicit folder selection and scan, use the existing query field and
the two native combo controls for type and letter matching. There is no second
search entrypoint, no content scan, no network service, no additional crate,
and no history or preference persistence for queries/filters.

| Input | Meaning |
| --- | --- |
| `rapor` | Name contains the term |
| `rapor 2026` | Name contains both terms, in any order |
| `"ocak raporu"` | Name contains the literal phrase |
| `*.pdf` | Entire name matches the pattern; suffix .pdf |
| `rapor?.pdf` | One scalar after rapor, then .pdf |
| `ext:pdf,xlsx` | Regular file has either final extension |
| `2026 fatura ext:pdf,xlsx` | Both name terms and either extension |

Unquoted terms are ANDed. A term containing * or ? is an anchored whole-name
wildcard, not a regex. A star consumes zero or more Unicode scalars and a
question mark consumes one scalar of the chosen folded name, not necessarily
one grapheme or original UTF-16 unit. Quoted terms are literal substrings;
double quotes must delimit complete terms. Escapes, regex, path queries,
nested expression operators, and size/date/content filters are not added.
An unquoted colon is reserved for ext: (ASCII prefix case-insensitive);
unknown operators or malformed quotes are errors, not path operations.
One extension list per query, with optional leading dots and comma-separated
alternatives. Extension matching uses the selected case mode and the final
dot suffix; a leading-dot-only name is not an extension. Extension tokens
contain letters/digits/underscore/hyphen/plus. A folder cannot satisfy ext:
even if its name ends with .pdf; combining ext: with the folders control is
invalid. The wildcard name predicate alone may match a dotted folder when
type is all. Type-only search is allowed with a blank text field and a
specific type; blank text with all types returns no results.

Defaults are all types and Unicode lowercase (same simple name behavior as
before). Turkish mode maps I to dotless i, and capital dotted I to i, then
Unicode lowercase. Accents and diacritics are not stripped. Sensitive mode
matches the original lossy displayable name without folding. Unicode
canonical normalization, grapheme equivalence and full locale-aware Unicode
collation are not claimed. Invalid Unicode matching uses replacement
characters as before; original path units are retained for publication.

The existing portable SearchIndex substring API and folder literal search
compatibility methods remain unchanged in syntax. The native window uses
the new compiled query path. Extending the compact/raw NTFS name-query API
and whole-volume GUI remains separate work. Snapshot encoding is unchanged
because file kind is evaluated from current metadata, never inferred from
file suffix or persisted as an access grant.

## Bounds and disclosure

Limits: 512 UTF-16 query units, 16 tokens, one extension list with at most 16
alternatives (32 UTF-16 units per extension). Queries are compiled once;
Unicode and optional distinct Turkish keys are built once and stored in a single boxed UTF-8 buffer per path. Existing Unicode and Turkish queries reuse their respective precomputed keys. Common simple glob shapes use
prefix/suffix/contains fast paths; general wildcard matching is iterative,
without regex compilation or recursive/exponential backtracking. Sensitive matching obtains its original name on demand. Storing the optional Turkish variant adds key bytes for affected filenames; real peak memory and indexing costs remain to be measured. The current path index remains insertion-ordered and scans
its in-memory entries; more advanced modes are not necessarily as fast as
the compact NTFS synthetic benchmark.

Security owner: project maintainer. Query and filenames are sensitive
in-memory data, never diagnostic log records. The native folder backend
checks the same current-user containment, no-reparse, listing and file
access rules before publication; kind is read from current metadata.
The 1024-candidate, 200-result, and relative-unit budgets remain. A stopped
batch is reported as limited even with zero visible results. Counts of
denied or rejected candidates are not exposed. Results and stale replies
are bound to the selected root and exact text/type/case request; a filter
change clears results and cancels old searches. Live/cached root identity
checks are unchanged. These are not a privileged authorization boundary or
a guarantee of complete/atomic filesystem visibility.

## Acceptance

Portable parser/limits, Unicode/Turkish/sensitive, wildcard exhaustive
small dynamic-programming oracle, extension grammar, cancellation and
legacy regression tests. Synthetic folder type/extension tests verify kind
changes after indexing, request binding, type-only query, invalid
combinations and work-limit reporting. Windows hidden-window test verifies
both added controls survive theme changes and old type/case replies are
rejected. Actual normal-user interactive rendering and latency remain
separate acceptance gates.

The explicit release-profile synthetic benchmark scans 250,000 generated
in-memory paths, seven samples per predicate, verifies exact match counts
and reports median/max. Includes simple substring, combined terms/extension,
suffix wildcard, Turkish and no-match. It excludes filesystem I/O, permission
checks, UI rendering, scan time and actual Windows device performance.
