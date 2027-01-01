# Integrated Playwright E2E Suite

End-to-end UI smoke and layout verification across all 7 integrated modules (`chat`, `memory`, `library`, `models`, `machines`, `market`, `account`) against the built `web/dist` served by Vite preview, using local Microsoft Edge (`channel: 'msedge'`) and deterministic mocked `/api/*` responses matching `docs/api.md`.

## Projects

- `desktop-light`: `1280×800`, light theme (`data-theme="light"`)
- `mobile-dark`: `390×844`, dark theme (`data-theme="dark"`)

## Assertions per Page

- No `pageerror` or unexpected `console.error`
- No unmocked `/api/*` calls
- No horizontal overflow (`document.documentElement.scrollWidth <= window.innerWidth + 1`)
- Expected headings, controls, and mocked content are visible
- Screenshots saved to `web/e2e/shots/` (gitignored)

## Running

Microsoft Edge is used unless `PLAYWRIGHT_CHANNEL` names another browser. The pages are tested as built, so build first:

```sh
npm ci --prefix web && npm run build --prefix web
npm run e2e --prefix web
```
