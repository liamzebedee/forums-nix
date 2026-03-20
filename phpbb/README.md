# phpBB Forum (Nix)

Local phpBB 3.3.14 setup using Nix. No Docker.

## Prerequisites

- [Nix](https://nixos.org/download/) package manager

## Setup

```bash
# Install Nix (if not already installed)
curl -L https://nixos.org/nix/install | sh

# Start everything (MySQL, PHP-FPM, Nginx)
nix-shell --run ./start.sh

# In another terminal, install phpBB
nix-shell --run "cd phpbb && php install/phpbbcli.php install ../install-config.yml"

# Post-install: remove installer, lock config
rm -rf phpbb/install
chmod 644 phpbb/config.php
```

## Access

- **Forum**: http://localhost:8080
- **Admin panel**: http://localhost:8080/adm/
- **Login**: `admin` / `adminadmin`

## What `start.sh` does

1. Downloads phpBB 3.3.14 (if not present)
2. Initializes and starts MySQL (port 3307, socket at `.data/mysql.sock`)
3. Creates `phpbb` database and user
4. Starts PHP-FPM
5. Starts Nginx on port 8080

Ctrl+C stops all services.

## Files

- `shell.nix` — Nix environment (PHP 8.3, MySQL 8.0, Nginx)
- `start.sh` — Starts all services
- `install-config.yml` — phpBB CLI installer config
- `.data/` — Runtime data (MySQL, logs, sockets) — gitignored
