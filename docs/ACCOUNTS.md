# SENZO accounts and cloud sync

SENZO accounts are hosted by the SENZO Supabase project. The Windows, macOS,
Linux and Android clients and the SENZO website use that project for sign-up,
sign-in, password recovery and account data. Stremio is no longer an identity
provider: it supplies add-on manifests and add-on resources only.

## What is stored where

| Data | Local copy | Cloud copy |
| --- | --- | --- |
| Session tokens | OS credential vault (`senzo-session`) on desktop; Keystore-backed private preferences on Android | Supabase Auth |
| Library, add-ons, watch progress, plugin settings | local database / files | `public.senzo_account_state.state` JSON |
| Password | never stored by SENZO | Supabase Auth (hashed) |
| Website metadata, billing, support | not in the app | SENZO website / Supabase |

Each cloud row is `(user_id, profile_key)`. The owner profile uses the stable
key `default`; additional local profiles use a normalised version of their
name. A row is private to its owner through row level security.

Guest mode stays local. Signing in does not import a Stremio account; the old
Stremio session field is removed from the saved profile before the core runtime
starts, while the local library and add-ons are kept.

## 1. Create the Supabase table

1. Open the SENZO project in the Supabase dashboard.
2. Open **SQL Editor** and run [`supabase/schema.sql`](../supabase/schema.sql).
3. Confirm that `public.senzo_account_state` has RLS enabled and four policies
   for select, insert, update and delete.

The schema is idempotent. It creates the table, an index, the owner-only RLS
policies, grants for signed-in users (the anon role gets no table access) and a
trigger that makes `updated_at` authoritative on the server.

## 2. Configure Supabase Auth

1. **Authentication > Providers > Email**: enable email/password.
2. Decide whether new addresses must confirm their email. If confirmation is
   on, the app shows "check your email" after sign-up; both clients set
   `email_redirect_to=<SENZO_WEB_URL>/auth/callback?next=/login`, so the link
   returns to the Vercel callback and then signs the user in on the website.
3. **Authentication > URL Configuration**: set the Site URL to the production
   Vercel domain, for example `https://senzo-zeta.vercel.app`.
4. Add these Redirect URLs:
   - `https://senzo-zeta.vercel.app/auth/callback` (required for confirmation and
     recovery links)
   - `https://senzo-zeta.vercel.app/reset-password`
   - the same paths on any preview/staging Vercel domain used for testing
5. **Authentication > Email Templates**: update the confirmation and recovery
   templates so they say SENZO, not Supabase or Stremio.

Password recovery from Settings posts to `/auth/v1/recover` with
`redirect_to=<SENZO_WEB_URL>/auth/callback?next=/reset-password`. The callback
exchanges the recovery token, establishes the website session, and forwards to
`/reset-password`, where the user sets the new password.

## 3. Client build configuration

The desktop app embeds these values at compile time:

| Variable | Required | Value |
| --- | --- | --- |
| `SENZO_SUPABASE_URL` | yes | `https://<project-ref>.supabase.co` (no trailing slash) |
| `SENZO_SUPABASE_ANON_KEY` | yes | Supabase anon/publishable key |
| `SENZO_WEB_URL` | no | Public website, default `https://senzo-zeta.vercel.app` |

The anon key is a public client credential. RLS is what protects account data.
The service-role key must never be embedded in a desktop or Android build.

Build locally with:

```powershell
$env:SENZO_SUPABASE_URL = 'https://<project-ref>.supabase.co'
$env:SENZO_SUPABASE_ANON_KEY = '<anon-key>'
$env:SENZO_WEB_URL = 'https://senzo-zeta.vercel.app'
cargo build --release -p senzo
```

## 4. Vercel (SENZO website)

Set these in **Vercel > Project > Settings > Environment Variables**:

| Name | Scope | Purpose |
| --- | --- | --- |
| `NEXT_PUBLIC_SUPABASE_URL` | Production, Preview | Supabase project URL |
| `NEXT_PUBLIC_SUPABASE_ANON_KEY` | Production, Preview | public anon/publishable key; the website reads it server-side |
| `NEXT_PUBLIC_SITE_URL` | Production, Preview | canonical website origin, e.g. `https://senzo-zeta.vercel.app` |
| `SUPABASE_SERVICE_ROLE_KEY` | Production only, server functions | admin tasks such as account deletion; never expose to the browser |

The current production project has the public variables on Production only. Add
them to Preview as well if preview deployments should authenticate. Redeploy
after adding or changing them. Keep `SUPABASE_SERVICE_ROLE_KEY` out of any
`NEXT_PUBLIC_` name and out of client components.

Recommended website routes:

- `/login`, `/signup` - same Supabase project as the app
- `/account` - profile, plan and "manage account"
- `/reset-password` - recovery landing page
- `/terms`, `/privacy` - pages opened by the app's legal links

## 5. GitHub Actions

Add repository **variables** (preferred) or **secrets** with the same names:

- `SENZO_SUPABASE_URL`
- `SENZO_SUPABASE_ANON_KEY`
- `SENZO_WEB_URL` (optional)

The Windows, Linux, macOS, release, Android and Clippy workflows read both
`vars` and `secrets`, so either storage works. The build fails closed: with no
URL/key the app still builds and runs, but the account form reports that SENZO
accounts are not configured in that build.

## 6. Sync behaviour

- After sign-in the app pulls the active profile's cloud row before allowing
  an upload. A sign-in that loads cloud data, or switches to a different
  account, restarts once so the running model cannot re-upload the old data.
- A different account never inherits the previous account's local library,
  add-ons, plugins or searches. The first account signed in on a device keeps
  the existing guest data, so a guest library can be adopted deliberately.
- The background loop pushes changes every 20 seconds after a 650 ms debounce.
- The server timestamp is the watermark. A local snapshot is only skipped when
  its fingerprint matches the last cloud snapshot this device applied or
  pushed, so opening the app does not rewrite the row.
- A failed pull leaves uploads disabled for that run. Offline edits are not
  silently replaced by an older local snapshot.
- Conflict handling is last-write-wins per profile. This is intentional for
  the first release; real-time collaborative merging is not implemented.
- Signing out clears the local session from the OS vault (desktop) or the
  Keystore-backed preferences file (Android) and disables sync.

## 7. Android

`android/app/build.gradle.kts` exposes the same three values as
`BuildConfig.SENZO_SUPABASE_URL`, `SENZO_SUPABASE_ANON_KEY` and
`SENZO_WEB_URL`, and the Android workflow passes them from repository
variables/secrets.

The Compose client signs in and creates accounts against the same Supabase
project. It pulls and pushes the same `senzo_account_state` row: add-ons,
library additions/removals and resume points use the owner key `default`.
Library and plugin objects written by desktop are kept opaque and merged
field-by-field, so an Android build that does not know a newer desktop field
cannot erase it.

Plugin repositories, provider enablement and provider settings are bridged
between the desktop JSON schema and Android's PluginConfig. Unknown fields are
preserved when merging, so adding a provider on one platform does not erase
desktop-only metadata.

## 8. Security checklist

- RLS is enabled and every policy checks `auth.uid() = user_id`.
- The service-role key exists only in Vercel server-side environment variables.
- The anon key is treated as public, never as an authorization boundary.
- The desktop app stores only the Supabase session in the OS vault; Android
  stores the session in a Keystore-backed private preferences file.
- Account deletion should be a server-side Vercel action using the service-role
  key, deleting the `auth.users` row; the foreign key cascades the state row.
- Rotate a leaked service-role key in Supabase immediately and redeploy Vercel.

## 9. Verification

1. Run the SQL and check RLS with two test accounts: neither can select the
   other's row.
2. Sign in on Windows, add a title to the library and install an add-on.
3. Wait for the sync interval, then sign in on macOS/Linux. The library,
   watch progress and add-ons should arrive after the one-time restart. On a
   later launch with an existing session they are applied before the runtime
   starts, without another restart.
4. Change the password from the website and confirm the app asks for the new
   password after the session expires.
5. Sign out and confirm the vault entry is gone and guest mode works offline.
