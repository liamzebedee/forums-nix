# Discourse Dev (Nix)

Based on [discourse/discourse](https://github.com/discourse/discourse) at commit `b9bbddfd0e858878b82c94b21662b25c0fdbbef1`.

To clone the upstream repo at this exact commit:

```bash
git clone https://github.com/discourse/discourse.git && cd discourse && git checkout b9bbddfd0e
```

## Prerequisites

- [Nix](https://nixos.org/download/) with flakes enabled

## Setup

```bash
git clone https://github.com/discourse/discourse.git && cd discourse
# copy flake.nix into the repo root (already included)

nix develop

start_services
bundle install
pnpm install
bundle exec rake db:create db:migrate

# Create admin user
bundle exec rails runner "
u = User.new(email: 'admin@example.com', username: 'admin', name: 'Admin', active: true, approved: true, admin: true)
u.password = 'supersecretpassword123'
u.save!
u.email_tokens.update_all(confirmed: true)
u.activate
"
```

## Run

```bash
nix develop
start_services
bin/ember-cli -u
```

Visit http://localhost:4200 — login with `admin@example.com` / `supersecretpassword123`.

## Stop

```bash
stop_services
```
