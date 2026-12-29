# kobload web-v2

The kobload admin UI rebuilt on the Kobbler look: one screen that says what's going on,
plain-language history for every download, settings that fill themselves in, and the expert
tools one click away under Troubleshoot. SvelteKit 3 (adapter-static SPA), Svelte 5 runes,
TypeScript 6, Vite 8, `@koblibs/ui` from the sibling `koblibs` checkout. It runs beside the
classic `web/` until it reaches parity. Design: `redesign/kobload/DESIGN.md`; API shapes:
`redesign/kobload/api-contract.md`.

```bash
npm install
npm run dev      # http://localhost:5197, proxies /api to http://localhost:7080
npm run check    # svelte-check, zero errors and zero warnings
npm run lint     # eslint (lint:fix to apply fixes)
npm run format   # prettier --write (format:check to only check)
npm test         # vitest
npm run build    # SPA in build/, then scripts/check-bundle.mjs
```

`VITE_API_PROXY_TARGET` points the dev proxy at another API. In the dev compose stack the
`web-v2` service runs it on port 5197 against the `api` container.
`SHOTS_EMAIL=… SHOTS_PASSWORD=… node scripts/shots.mjs <outDir> /,/downloads` signs in and takes
screenshots at 390, 768, 1024, 1440 and 2560 px against the dev server (`SHOTS_BASE` to change it).
TypeScript stays on 6: svelte-check's TypeScript 7 support is still experimental.

**Deploying:** there's no image of its own. `web/Dockerfile` builds this app beside the classic
one, and `web/nginx.conf` serves whichever the `kobload_ui` cookie picks (`v2` gets this app;
anything else gets the classic one). The switch is a per-account setting
(`PUT /admin/me/preferences {ui}`): the classic app has it under Settings, Look and Feel, this one
in the account menu and on `/account`. On load each app compares the saved preference with the
cookie and, if they differ, sets the cookie and reloads. Cutover means flipping the map's default
in `web/nginx.conf`.

## How it is put together

- **Data comes straight from the API.** No mocks, no fallback data. A page's `+page.ts` loads
  with `must()` (failures become the root error page) or `maybe()` (404 means "not available":
  none, or an endpoint from the contract that isn't built yet, so the screen renders the rest).
- **`src/lib/api/`** is the client: `client.ts` (fetch with the token; `ApiError` for an error
  status, `NetworkError` when nothing answered, `isUnreachable()`), `load.ts`, `types.ts` (the
  contract's shared types) and one module per area. Fill in your area's module; don't call
  `fetch` from components. `routes.test.ts` parses the Rust router and fails if a wrapper calls
  a method and path the backend doesn't register. Contract endpoints not built yet sit in its
  `PENDING` list; once one is registered the test fails until you delete its entry.
- **Session** is a bearer token in `localStorage` under `kobload-token`, the classic app's key,
  so one sign-in serves both. A 401 clears it and goes to `/login`; a network failure or a 5xx
  shows "can't reach the server", never "signed out" (`state/session.ts`).
- **Live updates**: `state/events.svelte.ts` keeps one EventSource per stream path, shared by
  every subscriber, reconnecting with backoff, token as `?token=`. `subscribe(path, handler)`
  returns the unsubscribe; call it on destroy. The stream paths live in the API modules
  (`OVERVIEW_STREAM`, `DOWNLOADS_STREAM`, …).
- **Links** use `link()` / `route()` from `#lib/shell/link.js` (typed `resolve()`), so a link to a
  route that doesn't exist fails `npm run check`. Both return `ResolvedPathname`, which is what lets
  eslint's `svelte/no-navigation-without-resolve` pass them; paths the API sends go through
  `appPath()`, fragments through `withHash()`, and "this page without its query" is `currentPath()`.
- **Shell** (`src/lib/shell`, `routes/(app)/+layout.svelte`): full sidebar over 1100 px, icon
  sidebar from 720 to 1100 px, bottom tab bar (Home, Downloads, Streaming, Wanted, More) under
  720 px. Wanted's badge is `GET /review/count`; the top bar's speed pill reads `/overview` (its
  stream) when the API has it, else the usenet engine status. Ctrl K opens `find/FindSheet.svelte`.
  Pages render inside `<div class="page">`, capped at 1680 px and centred.

## Design rules

Everything in [`@koblibs/ui`'s design rules](../../koblibs/README.md#svelte-package-koblibsui)
applies: one primary action, a ⋯ `Menu` with the destructive item last and confirmed, one
`StatusPill` per item, plain language, 44 px targets, 12 px floor, no blur, tokens only, and
390 to 2560 px wide with no sideways page scroll. This app adds:

1. No artwork, so kind tiles (`IconTile` with the area accents) are every row's "art".
2. Teal (`--acc-down`) means live: speed, progress, streaming. Gold stays the action colour.
3. Release names are data: rows show the server's parsed `title` and `meta`; the raw name
   appears once, small, on the detail page.
4. Sentences over badges; the server writes the wording (pills, story steps, headlines).
5. Expert controls go under the `advanced` switch (`AdvancedBlock`), never removed.

## Shared pieces

Names without a path come from `@koblibs/ui`.

| Need                                                             | Use                                                                                   |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| A page's title row                                               | `<div class="page"><header class="page-head">`                                        |
| Status pill from the API                                         | `<StatusPill {...pill(item.pill)} />` with `pill` from `#lib/ui/tone.js`              |
| Any API tone (`ok/warn/err/live/neutral`) on a koblibs component | `toTone()` from `#lib/ui/tone.js` (`err`→`bad`, `live`→`busy`, `neutral`→`quiet`)     |
| `/connect/check` ticks                                           | `<CheckList items={ticks(result)} />` with `ticks` from `#lib/ui/tone.js`             |
| Load data                                                        | `must()` / `maybe()` from `#lib/api/load.js`                                          |
| Live data                                                        | `subscribe()` from `#lib/state/events.svelte.js`                                      |
| Nothing to show                                                  | `EmptyState`                                                                          |
| Dialogs and sheets                                               | `Modal` (`sheet`), `EditorSheet`; confirmations via `Confirm`                         |
| Select many                                                      | `BulkBar`, `longpress`                                                                |
| Settings rows                                                    | `SectionCard`, `SettingRow`, `Switch`, `ActionRow`, `AdvancedBlock`, `advanced`       |
| Charts                                                           | `AreaChart`, `BarChart`, `Sparkline`, `StatTile`                                      |
| Download and stream stories                                      | `StoryTimeline`, `StoryStep`                                                          |
| Scores and release names                                         | `ScoreBar`, `ReleaseName`                                                             |
| Provider catalogue                                               | `ProviderGrid`, `ProviderTile`                                                        |
| Toasts                                                           | `toasts.show()` / `toasts.error(msg, err)`                                            |
| Speed text                                                       | `formatRate()` from `#lib/shell/speed.js`; sizes and ages: `formatBytes`, `formatAge` |
| Theme and look                                                   | `prefs.setTheme()`, `switchLook()` from `#lib/shell/switch.js`                        |

## Tests

Logic goes in plain `.ts` modules next to the component that uses it, with a table-driven
`*.test.ts`. Bug fixes start with a failing test.
