# Plugins

SENZO's **Plugins** tab installs Nuvio-compatible provider repositories. It
replaces the old sidebar entry for Direct Sources; the Direct Sources provider
subsystem remains in the codebase, but it is no longer exposed as a separate
navigation tab.

SENZO ships with its own repository,
[`senzo-plugin`](https://github.com/Sensei002/senzo-plugin), built in on both
desktop and Android. It is always listed, is marked **Built in**, and cannot be
removed with the remove action; its providers keep their own switches, so the
sources a viewer does not want are turned off individually.

## Repository format

A repository is an HTTPS URL to a manifest. The manifest lists individual
provider scripts:

```json
{
  "name": "Example-Repository",
  "version": "1.0.0",
  "scrapers": [
    {
      "id": "example",
      "name": "Example",
      "description": "Example provider",
      "version": "1.0.0",
      "filename": "providers/example.js",
      "supportedTypes": ["movie", "tv"],
      "enabled": true,
      "hasSettings": false,
      "contentLanguage": ["en"],
      "formats": ["mp4"]
    }
  ]
}
```

The built-in repository is
`https://raw.githubusercontent.com/Sensei002/senzo-plugin/refs/heads/main/manifest.json`.
It is added back on every start when it is missing, matched by manifest URL, and
any repository that used to be installed by default but is no longer shipped is
dropped together with its providers.

Adding a repository by URL is still supported, and repositories added that way
are removable in the usual way.

## Behaviour

- Installing a repository fetches and validates its manifest. It never runs a
  provider script during installation.
- Providers are listed with their repository, version, supported types and
  formats. Each provider has its own switch; a provider disabled in its
  manifest cannot be enabled locally.
- Refreshing preserves the user's enabled/disabled choices by stable provider
  key. Removing a repository removes its providers.
- Repository and provider URLs must be public HTTPS hosts. Local/private
  addresses, redirects to private addresses, oversized manifests and
  oversized scripts are rejected.
- A provider **Test** loads the script in the sandbox and verifies that it
  exports a usable `getStreams` function. It does not call `getStreams`.
- Providers with settings expose a JSON field in their row. The JSON is passed
  to the script as `SCRAPER_SETTINGS`.

## Execution

When the details page selects a movie or episode, SENZO resolves a TMDB id,
loads the enabled providers' scripts in parallel (bounded concurrency), and
runs `getStreams(tmdbId, mediaType, season, episode)` in a QuickJS runtime.
Results are merged into the normal stream drawer under the **Plugins** filter
and are tagged with their provider name and a `PLUGIN` badge. Direct URLs use
the existing MPV/streaming-server playback path; `infoHash` results use the
existing torrent path.

Provider scripts are also fetched in the background as soon as the Plugins tab
is opened and after a repository is refreshed, so the first search of a session
does not pay for the download. A provider's sources are shown the moment that
provider answers instead of waiting for the slowest one in the repository, and
on Android a high-bitrate source starts after the same short buffer as any
other.

The runtime provides the compatibility surface Nuvio providers use: `fetch`,
`AbortController`, timers, `URL`/`URLSearchParams`, base64, `TextEncoder`/
`TextDecoder`, `crypto-js`, a WebCrypto subset, `Buffer`, and a Cheerio-compatible
HTML selector facade backed by `scraper`/`html5ever`. `api.themoviedb.org`
requests are rewritten to SENZO's metadata gateway; the script's placeholder
`TMDB_API_KEY` is never sent and is stripped from the request.

### Sandbox limits

- One QuickJS runtime per provider query, created on a blocking worker thread.
- 128 MB memory limit, 2 MB stack limit, 60-second execution deadline.
- On desktop at most sixteen providers run at once, and provider scripts are
  warmed up four at a time. On Android up to 32 providers run in one wave, each
  in its own QuickJS runtime. Response bodies are capped at 12 MB; provider
  scripts at 4 MB.
- No filesystem, database, credential-store, process, or UI access. Only the
  explicit `__senzo_*` native bridges are exposed.
- Provider HTTP requests must be public HTTP/HTTPS hosts. DNS is checked before
  each request and each redirect; private, loopback, link-local, CGNAT and
  documentation addresses are rejected.
- Provider display fields and headers are sanitized. URLs are limited to
  HTTP/HTTPS or torrent hashes; `javascript:`, `data:` and other schemes are
  discarded.

### Limitations

- Providers that depend on WebAssembly are rejected by this build.
- WebCrypto RSA/ECDSA signatures are not available; HMAC, PBKDF2, AES-CBC,
  AES-GCM and AES-ECB are available.
- Provider scripts that call the unsupported TMDB `/find` gateway route fall
  back to SENZO's title/year resolution where possible.
- Some providers require their own settings JSON; use the provider row editor.

SENZO never hosts provider content and never bypasses logins, paywalls, DRM or
CAPTCHAs. Only enable providers and repositories you trust: a provider has
network access while it runs, even though it cannot read local SENZO data.
