# Guardrail: Contracts

**On-chain spending limits for autonomous AI agents on Stellar. The agent proposes. The contract enforces.**

AI agents that hold private keys are one bad prompt away from draining a wallet. Prompt-level safety can be jailbroken; code on a blockchain cannot. Guardrail is a Soroban vault that holds an agent's funds and only lets money leave under deterministic rules the agent itself cannot change.

## Why Guardrail

- **Limits that can't be talked around.** Caps live in contract storage, not in a system prompt.
- **A human kill switch.** A guardian can freeze every spend instantly.
- **No silent escalation.** Policy changes wait out a timelock before they apply, so a compromised owner key can't quietly raise limits.
- **Drop-in.** Point your agent at the vault instead of a raw wallet. Nothing else about the agent changes.

## Controls

| Control | What it does |
|---------|--------------|
| Per-transaction cap | Hard ceiling on any single spend |
| Daily volume cap | Rolling 24-hour limit on total spend |
| Target allowlist | Only listed recipients can be paid (empty means allow all) |
| Guardian pause | One call stops all spending |
| Policy timelock | Staged changes apply only after a delay, and can be cancelled |

## How it works

```
 Agent ──spend(recipient, amount)──▶ Guardrail vault ──▶ token transfer
                                      │ paused?            ✗ reject
                                      │ amount > per-tx?   ✗ reject
                                      │ 24h total > daily? ✗ reject
                                      │ recipient listed?  ✗ reject
                                      ✓ pay
 Owner    ──propose_policy──▶ (timelock) ──apply_policy──▶ new limits
 Guardian ──set_paused(true)──▶ everything stops
```

## Interface

| Function | Caller | Purpose |
|----------|--------|---------|
| `initialize` | Owner | Set owner, guardian, the one agent allowed to spend, token, caps and timelock |
| `deposit` | Anyone | Top up the vault |
| `spend` | Registered agent only | Pay a recipient, subject to every check |
| `set_paused` | Guardian | Emergency pause or resume |
| `propose_policy` | Owner | Stage new caps or allowlists |
| `apply_policy` | Anyone, after the timelock | Activate the staged policy |
| `cancel_pending_policy` | Owner | Drop a staged change |
| `get_per_tx_cap`, `get_daily_cap`, `get_daily_spent`, `is_paused`, `get_owner`, `get_guardian`, `get_agent` | Anyone | Read state |

## Invariants

1. Only the registered agent can spend.
2. No spend exceeds the current per-transaction cap.
3. No spend pushes the rolling 24-hour total past the daily cap.
4. With a non-empty allowlist, only listed targets can be paid.
5. When paused, no spend succeeds.
6. Policy changes take effect only after the timelock.

## Quick start

```bash
git clone https://github.com/Devcyprian/guardrail-contract
cd guardrail-contract
cargo test            # 7 tests
stellar contract build
```

## Deploy to testnet

```bash
stellar keys generate deployer --network testnet --fund
SOURCE=deployer ./scripts/deploy.sh
```

The script prints the contract ID and the exact `initialize` command to run next.

## Roadmap

- [x] Per-tx and daily caps, allowlist, guardian pause, timelocked policy
- [ ] Per-recipient daily caps
- [ ] Multiple agents per vault with separate budgets
- [ ] Events for every spend, rejection and policy change
- [ ] Testnet deployment with a published contract ID

See [Issues](https://github.com/Devcyprian/guardrail-contract/issues) for open work.

## Ecosystem

| Repo | What |
|------|------|
| [guardrail-contract](https://github.com/Devcyprian/guardrail-contract) | Soroban vault (you are here) |
| [guardrail-frontend](https://github.com/Devcyprian/guardrail-frontend) | Next.js dashboard with Freighter |
| [guardrail-docs](https://github.com/Devcyprian/guardrail-docs) | Design, contributing guide, roadmap |
| [bitscan](https://github.com/Devcyprian/bitscan) | Static analyzer that checks contracts for agent-policy patterns like these |

## License

MIT. See [LICENSE](./LICENSE).
