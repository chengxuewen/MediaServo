# VisiaEngine -- external reference profile (agent toolchain port)

> Donor: `.refinfo/VisiaEngine` @ `c662a0e` (MIT OR Apache-2.0).
> Ported 2026-10-30 as behavior-1:1 adaptations. Paths, pins, host envelopes and
> the two-root contract differ on purpose; the ledger below is the attribution
> surface required by the donor's MIT option.

| Donor | Destination | Mode | Batch |
|---|---|---|---|
| `scripts/agent_common.py` | `scripts/agents/common.py` | adapt | P1-2 |
| `scripts/agent-links.py` + `skills-links.py` + `memory-aggregate.py` + `constraints-index.py` | `scripts/agents/cli.py` | adapt (merged, two-root) | P1-2 |
| `scripts/gate-mcp.py` | `scripts/agents/gate_mcp.py` | adapt | P1-1a |
| `scripts/mcp-serve.mjs` | `scripts/agents/mcp-serve.mjs` | adapt (install root `scripts/agents`) | P1-1a |
| `scripts/mcp-launch.sh` | `scripts/agents/mcp-launch.sh` | adapt (root `../..`, node resolution) | P1-1a |
| `scripts/agent-targets.json` | `.agents/targets.json` | adapt (two-root schema) | P1-3 |
| `.githooks/pre-commit` | `.githooks/pre-commit` | adapt (pixi + generated_tracked staging) | P1-5 |

Not ported:

- `rules-links.py` / `skills-links.py` mdc+copy modes -- deferred (S2=B).
- `book-build.py` / `book-check.py` / `book-i18n.py` -- P5 (English-only book; H6).

## Book toolchain (P5)

| Donor | Destination | Mode | Batch |
|---|---|---|---|
| `scripts/book-build.py` | `scripts/book/book-build.py` | adapt (drop graph/browser; add toc coverage + CJK=0) | P5 |
| `scripts/book-check.py` | `scripts/book/book-check.py` | adapt (same scope) | P5 |
| `book/toc.toml` schema + append-all | `book/toc.toml` + builder | adapt | P5 |
| `book/web/mermaid-init.js` + `vendor/mermaid.min.js` | `book/web/` | copy (license kept) | P5 |

Not ported: `scripts/book-i18n.py`, `book/po/**` (English-only ruling U1=C).

## Agent skills (agent-subagent-layer)

| Donor | Destination | Mode | Batch |
|---|---|---|---|
| `.agents/skills/repo-audit/SKILL.md` | `.agents/skills/repo-audit/SKILL.md` | adapt (gate names/surfaces mapped to this repo; 3 donor self-refs removed; donor PIT citations dropped; scan team 6->4 per team cap; CSR guard added) | B1b-1 |

`ecosystem-scan` retired as tombstone (status: inoperative, superseded by repo-audit); tombstone deleted in B8 (R2). The B8 skills `ui-ux-review` / `design-system` are newly authored, not donor ports (no attribution row needed).

| `.agents/skills/mechanism-porting/SKILL.md` | `.agents/skills/mechanism-porting/SKILL.md` | authored in-repo (no donor; operationalizes repo-audit 2C pattern-card execution + P-5 guardrails) | B11 |
| `.agents/skills/decision-lenses/SKILL.md` (proposal text supplied by the user, donor repo unidentified) | `.agents/skills/decision-lenses/SKILL.md` | mechanism only (three default-on lenses + evidence-caliber column); rewritten to fit: English body, donor trigger markers and donor decision refs dropped, Where-it-applies remapped to this repo's skills; adjudication-walkthrough rule 5 + TRIGGERS row + boundary note wired | framebus-topic-namespace closeout (user-ruled A) |

| `local-figma` MCP (plugin bridge) | pin registry (npm) → bin `cursor-talk-to-figma-mcp@0.3.5` (MIT, ~7k stars) | authored wiring (mechanism: zero-auth plugin bridge over local WebSocket 3055; replaces the Framelink API-key pin, B12 ruling 11-13) | B12 |

| `.agents/rules/web/design-quality.md` de-slop sections (direction lines, AI-look tells, nine-step pass, template test) | adapted from heydamir/unslop (CC BY 4.0, https://github.com/heydamir/unslop), rewritten to this repo's token vocabulary; analysis thread user-adjudicated (4x A, one by one) | r47 |
