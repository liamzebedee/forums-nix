# Hacker News (Anarki)

Local HN instance via Nix.

## Run

```bash
nix --extra-experimental-features 'nix-command flakes' develop --command ./run.sh
```

Or enter the shell first:

```bash
nix --extra-experimental-features 'nix-command flakes' develop
./run.sh          # admin: "admin", port: 8070
./run.sh myuser 9000  # custom admin + port
```

Visit http://localhost:8070, click "login", create your admin account.
