# Comparing with Prowlarr

Prowlarr is the reference for what a Cardigann definition means. We read its definitions, so where
our engine reads one differently, ours is wrong unless there is a reason noted here.

```
make cardigann-parity                                       # every site, on made-up pages
cardigann/parity/run.py 1337x nyaasi                        # just these
cardigann/parity/run.py --live                              # public sites' real pages, fetched once and kept
cardigann/parity/run.py --ours                              # our engine again, against the last answers of Prowlarr
```

It needs Docker, Python 3 and about ten minutes for every site. It starts a throwaway Prowlarr and a small
server that both engines use as their proxy, so each gets the same page for the same site, and
compares the releases found, the requests made and the torrent fetched. The pages are made up from
each definition's own selectors, as most sites are private.

Both containers, their network and volume are removed at the end, also when a run fails. `--keep`
leaves Prowlarr up at http://127.0.0.1:9700; `make cardigann-parity-down` removes it. Results are
in `target/parity/`: `report.json` lists each difference as field, search, Prowlarr's, ours.

A fix belongs in `cardigann/src/tests/` as a test of its own, so nothing here has to run in CI.

## Differences that are meant

- A release Prowlarr can't date gets the time of the search. We leave it undated.
- We sign in before the first search and check that it worked; Prowlarr waits to be turned away.
- Prowlarr reads a date out of text that doesn't fit the definition's format; we don't guess.
- Cookies a definition sets for signing in are sent with the search as well.
- Once a page brings nothing new, we don't ask for the ones after it.
- For older encodings we go by what browsers do, where "iso-8859-1" is windows-1252.

Some sites always differ because of the made-up pages: one that fits two fields into one cell, or
that Prowlarr can't read at all, which it reports as "disabled till".
