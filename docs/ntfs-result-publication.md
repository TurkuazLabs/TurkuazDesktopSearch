<!--
Dosya Yolu: REPO_ROOT/docs/ntfs-result-publication.md
Amac: Guvenli aday secimi ve sonuc aktarim kontratini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05e current-process arama adayi, risk ve test sinirlari.
Bagimli Oldugu Katman: NTFS Path Candidate | Native Verification
-->

# Bounded NTFS current-process result publication

## Contract

The Windows library method `LiveNtfsIndex::search_current_user` is an internal
integration candidate, not a new user entry point. It requires a bound volume
root, a caught-up live catalogue and a normal non-elevated, non-impersonating
current process. Only the fixed native verifier is used in production. The
crate-private collector accepts a verifier for synthetic contract tests.

1. Stream exact name matches from compact base keys and current edits, suppressing
   shadowed baseline entries before counting them. Check cancellation even on
   scans with no matching names (every 256 entries and at traversal boundaries).
2. Count each current exact match against the work budget, including invalid
   candidates and denied access. Resolve the bounded parent chain.
3. Run the native handle walk before retaining any path. Missing, denied,
   stale, ambiguous, reparse or otherwise invalid individual candidates are omitted.
   A token/root failure, invalid catalogue, allocation failure or cancellation
   rejects the batch; a final token and cancellation check precedes return.
4. Return only whole, owned, volume-relative UTF-16 paths. No file reference,
   attributes, raw match count, denial count, rejected name, failure detail,
   budget reason or completion flag is part of the successful result.
   Fatal request errors are generic and name-free.

| Limit | Default | Maximum |
| --- | ---: | ---: |
| Query length (UTF-8 bytes) | input | 1024 |
| Verified result rows | 200 | 1000 |
| Raw current exact candidates examined | 1024 | 10000 |
| Total retained UTF-16 path units | 262144 | 1048576 |
| Candidate depth | 128 | 256 |
| Individual relative UTF-16 path units | 32760 | 32760 |

All numeric resource limits must be positive. An empty query returns no rows
on a ready catalogue. On a work, row or output-size limit the successful
result may be incomplete. The collector stops rather than returning a partial
path. A query with only denied candidates can return the same empty path list
as a query with no matches. This is not a constant-time algorithm or a
side-channel defense: time, budget exhaustion, and ordering can still reveal
information indirectly. Match traversal is bounded by the index record limit;
the candidate budget does not bound the time spent scanning nonmatches or
blocked synchronous native opens.

## Trust and integration boundary

Security owner: maintainer. Local file names and paths are sensitive data.
This layer does not expose or persist raw metadata via the result type, nor
does it introduce transport, service, elevation, logging, external crates,
or a GUI entry point. The raw catalogue and previously existing diagnostic
APIs remain sensitive internal interfaces. Never give an untrusted process
access to the catalogue, or use a caller-supplied verification decision.

The current verifier uses read-only handle-relative opens under the current
process token, rejects impersonation and elevation, checks volume and object
identities and retains ancestor handles during each candidate's check.
A returned relative path is not a durable permission or proof of current
existence; the caller must independently bind it to the same volume and
perform a fresh access check before opening or acting on it. A path can
change or its ACL can be revoked after verification, including during a
batch. Hard-link support remains deliberately conservative.

P0.05f places the common bounded relative UTF-16 shape in search-core. The normal-user GUI uses the same shape for its existing explicit folder scan; the raw NTFS library is still not linked by the GUI. See [desktop result integration](desktop-result-integration.md).
A raw-volume handle may require elevated access, so the current-process
method is NOT a solution for a privileged metadata catalogue. Before any
system-wide GUI integration, design and approve a requester-authenticated,
least-privilege publication boundary that does not hand raw metadata to
the UI, and verify it using a disposable NTFS volume and real standard-user
sessions. Service/IPC installation is not authorized by this stage.

## Acceptance

- Portable tests: match order and early stop, cancellation on nonmatching
  scans, shadow/tombstone suppression, deny-before-limit, malformed path
  omission, work and output budgets, Unicode path roundtrip, empty/invalid
  requests, pending/invalid catalogue, fatal errors and cancellation
  discard previous rows. Verifier decisions in these tests are synthetic.
- Existing native Windows tests exercise actual handle walks, ACL denial,
  root probes, link/reparse rejection, and token gate behavior in CI.
- Separate **NOT RUN** gates: actual raw-volume/current-normal-user
  end-to-end search, permission changes during publication, authenticated
  cross-user requester separation, timing side-channel analysis, GUI
  integration, native end-to-end latency and Windows runtime acceptance.

No claims about real disk or ACL-check latency follow from the synthetic
compact-index benchmark. No production release is authorized.
