# Agent hand-off

Start here when you pick up this repo in a new session. Git is the memory; a search index is only a helper that can be rebuilt.

## Pick up in this order
1. [AGENT.md](../AGENT.md): stack, commands, rules.
2. [STATUS.md](STATUS.md): which waves passed, what is blocked, and the log.
3. The next `WAVE-NN-*.md`, and the `HANDOFF-NN-wave.md` of the last passed wave.
4. `git log --oneline -15`.

## Working branch (owner, 2026-12-23)
`claude/vibrant-dirac-wkuxvk`, started from `claude/keen-hypatia-536dyp`. `main` has neither PLAN-10+ nor `engine/`. No pull request unless the owner asks.

## Run order (owner, 2026-12-23)
Wave 08, then show the owner. After that 09 to 16 and 18, stopping at any failed gate. Skip 17 until HUMAN-04 is done. Build and review with Sonnet agents.

## Optional: XERJ code search on the workstation
[XERJ](https://github.com/xerj-org/xerj) is a third-party, local search engine with an MCP server (Apache-2.0). It is a pre-release, its speed and token claims are its own, and these steps have **not been run** by us: on 2026-12-23 we only downloaded the Linux x86-64 archive and checked its checksum.

```bash
B=https://github.com/xerj-org/xerj/releases/download/v1.0.0-rc.107
curl -fLO $B/xerj-1.0.0-rc.107-x86_64-unknown-linux-gnu.tar.gz
curl -fLO $B/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
tar -xzf xerj-1.0.0-rc.107-x86_64-unknown-linux-gnu.tar.gz
install -D xerj-1.0.0-rc.107-x86_64-unknown-linux-gnu/xerj ~/.local/bin/xerj
```

Start it with authentication on (leave out the `--insecure` flag its README shows), keep the data directory outside the repo, then index:

```bash
xerj --data-dir ~/xerj-data &
```

```bash
export XERJ_API_KEY="$(cat ~/xerj-data/admin.key)"
```

```bash
xerj autoindex /path/to/DroneOS-Mission-Copilot
```

Per its README, a new semantic index downloads a model of about 90 MB; `--embed-mode lexical` skips that. `xerj init` wires it into Claude Code; read what it changes before accepting. The checksum file comes from the same release, so it catches a corrupt download, not a compromised publisher.
