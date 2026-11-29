-- SENZO account state for Supabase (Postgres).
--
-- Run this once in the Supabase SQL editor for the SENZO project. The table
-- stores one portable snapshot per SENZO profile key, so the same account can
-- move library, add-ons, watch progress and plugin settings between Windows,
-- macOS, Linux and Android. The owner profile uses the stable key "default".
--
-- The desktop/mobile clients use the public anon key. Row level security
-- (RLS) is the security boundary: every row is readable and writable only
-- by its owner. Never ship the service-role key in a client build.

create table if not exists public.senzo_account_state (
    user_id    uuid        not null references auth.users (id) on delete cascade,
    profile_key text       not null check (char_length(profile_key) between 1 and 64),
    state      jsonb       not null default '{}'::jsonb,
    updated_at timestamptz not null default now(),
    primary key (user_id, profile_key)
);

create index if not exists senzo_account_state_user_updated_idx
    on public.senzo_account_state (user_id, updated_at desc);

alter table public.senzo_account_state enable row level security;

-- The anon key is public and must never read this table. Signed-in users get
-- the table privileges, while RLS keeps every row scoped to auth.uid().
revoke all on table public.senzo_account_state from anon;
grant select, insert, update, delete on table public.senzo_account_state
    to authenticated;

drop policy if exists "senzo state select own" on public.senzo_account_state;
create policy "senzo state select own"
    on public.senzo_account_state
    for select
    using (auth.uid() = user_id);

drop policy if exists "senzo state insert own" on public.senzo_account_state;
create policy "senzo state insert own"
    on public.senzo_account_state
    for insert
    with check (auth.uid() = user_id);

drop policy if exists "senzo state update own" on public.senzo_account_state;
create policy "senzo state update own"
    on public.senzo_account_state
    for update
    using (auth.uid() = user_id)
    with check (auth.uid() = user_id);

drop policy if exists "senzo state delete own" on public.senzo_account_state;
create policy "senzo state delete own"
    on public.senzo_account_state
    for delete
    using (auth.uid() = user_id);

-- Keep updated_at authoritative on the server. Clients use the returned
-- timestamp as their sync watermark, so device clock drift cannot make a
-- newer snapshot look older.
create or replace function public.senzo_touch_updated_at()
returns trigger
language plpgsql
security invoker
set search_path = public
as $$
begin
    new.updated_at = now();
    return new;
end;
$$;

drop trigger if exists senzo_account_state_touch on public.senzo_account_state;
create trigger senzo_account_state_touch
    before insert or update on public.senzo_account_state
    for each row execute function public.senzo_touch_updated_at();

-- Optional: remove rows when a Supabase auth user is deleted. The foreign
-- key above already cascades; this comment documents the expected behaviour.
