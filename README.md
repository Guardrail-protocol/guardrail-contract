<div align="center">

# Guardrail

### On-chain spending limits for autonomous AI agents on Stellar

**The agent proposes. The contract enforces.**

![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)
![Soroban](https://img.shields.io/badge/Soroban-SDK%2022-7D00FF)
![Rust](https://img.shields.io/badge/Rust-stable-orange)
![Tests](https://img.shields.io/badge/tests-7%20passing-brightgreen)
![Network](https://img.shields.io/badge/network-Stellar%20testnet-black)

</div>

---

## Table of contents

- [The problem](#the-problem)
- [The solution](#the-solution)
- [Controls](#controls)
- [How it works](#how-it-works)
- [Contract interface](#contract-interface)
- [Security invariants](#security-invariants)
- [Quick start](#quick-start)
- [Deploy and use on testnet](#deploy-and-use-on-testnet)
- [Errors](#errors)
- [Who is it for](#who-is-it-for)
- [Roadmap](#roadmap)
- [FAQ](#faq)
- [Contributing](#contributing)

## The problem

AI agents are starting to hold wallets: trading bots, payroll agents, tipping bots, autonomous services that pay for APIs. Today their only safety net is the prompt. A single prompt injection, a hallucinated amount or a stolen agent key can empty the wallet in one transaction, and nothing on-chain says no.

## The solution

Guardrail is a Soroban vault that holds the agent's funds. The agent can ask to spend, but money only leaves when every rule written into the contract agrees. The rules live in contract storage, so no prompt, jailbreak or compromised agent can change them.

| Without Guardrail | With Guardrail |
|-------------------|----------------|
| Agent key controls the whole balance | Agent key can only spend within caps |
| Limits live in a prompt | Limits live in contract storage |
| One bad call can drain everything | Worst case is bounded by the daily cap |
| No way to stop a runaway agent | Guardian pauses all spending in one call |
| Owner can raise limits instantly | Policy changes wait out a timelock |

## Controls

| Control | What it does |
|---------|--------------|
| **Registered agent** | Only the one agent address set at initialization can spend |
| **Per-transaction cap** | Hard ceiling on any single spend |
| **Daily cap** | Limit on total spend in each 24-hour window |
| **Recipient allowlist** | When set, only listed recipients can be paid |
| **Guardian pause** | An independent guardian freezes all spending instantly |
| **Policy timelock** | Every policy change is staged and only applies after a delay; the owner can cancel it |

## How it works

```mermaid
flowchart LR
    A[AI agent] -- "spend(recipient, amount)" --> V{Guardrail vault}
    V -- "not the registered agent" --> X1[reject]
    V -- "paused" --> X2[reject]
    V -- "amount > per-tx cap" --> X3[reject]
    V -- "daily total > daily cap" --> X4[reject]
    V -- "recipient not allowed" --> X5[reject]
    V -- "all checks pass" --> T[token transfer to recipient]
    O[Owner] -- "propose_policy" --> P[(pending policy)]
    P -- "after timelock: apply_policy" --> V
    G[Guardian] -- "set_paused(true)" --> V
```

Roles are separate on purpose: the **owner** sets policy, the **guardian** can only pause, and the **agent** can only spend. Compromising one role does not give you the others.

## Contract interface

| Function | Caller | Purpose |
|----------|--------|---------|
| `initialize(owner, guardian, agent, token, per_tx_cap, daily_cap, timelock_seconds)` | Owner | One-time setup |
| `deposit(from, amount)` | Anyone | Top up the vault |
| `spend(agent, recipient, amount)` | Registered agent | Pay a recipient, subject to every check |
| `set_paused(guardian, paused)` | Guardian | Emergency pause or resume |
| `propose_policy(owner, update)` | Owner | Stage new caps or allowlists |
| `apply_policy(caller)` | Anyone, after the timelock | Activate the staged policy |
| `cancel_pending_policy(owner)` | Owner | Drop a staged change |
| `get_per_tx_cap`, `get_daily_cap`, `get_daily_spent`, `is_paused`, `get_owner`, `get_guardian`, `get_agent` | Anyone | Read state |

## Security invariants

These are enforced on every call. Tests cover the agent check, per-transaction cap, pause and timelock; daily cap and allowlist tests are open issues.

1. Only the registered agent can spend.
2. No spend exceeds the current per-transaction cap.
3. No spend pushes the current 24-hour total past the daily cap.
4. With a non-empty allowlist, only listed recipients can be paid.
5. When paused, no spend succeeds.
6. Policy changes take effect only after the timelock.
7. Amounts must be positive.

Release builds keep `overflow-checks = true`.

## Quick start

Prerequisites: Rust stable with `wasm32-unknown-unknown`, and [stellar-cli](https://developers.stellar.org/docs/tools/cli).

```bash
git clone https://github.com/Guardrail-protocol/guardrail-contract
cd guardrail-contract
cargo test                 # 7 tests
stellar contract build     # builds the wasm
```

## Deploy and use on testnet

```bash
# 1. Create and fund a deployer
stellar keys generate deployer --network testnet --fund

# 2. Build and deploy (prints the contract ID and the next command)
SOURCE=deployer ./scripts/deploy.sh

# 3. Initialize: 100 tokens per tx, 1,000 per day, 24h timelock (7 decimals)
stellar contract invoke --id <CONTRACT_ID> --source deployer --network testnet -- initialize \
  --owner <OWNER_G...> --guardian <GUARDIAN_G...> --agent <AGENT_G...> --token <TOKEN_C...> \
  --per_tx_cap 1000000000 --daily_cap 10000000000 --timelock_seconds 86400

# 4. The agent spends
stellar contract invoke --id <CONTRACT_ID> --source agent --network testnet -- spend \
  --agent <AGENT_G...> --recipient <RECIPIENT_G...> --amount 500000000
```

## Errors

| Code | Error | Meaning |
|------|-------|---------|
| 1 | `NotOwner` | Caller is not the owner |
| 2 | `NotGuardian` | Caller is not the guardian |
| 3 | `Paused` | Spending is paused |
| 4 | `ExceedsPerTxCap` | Amount is above the per-transaction cap |
| 5 | `ExceedsDailyCap` | Amount would exceed today's cap |
| 6 | `TargetNotAllowed` | Recipient is not on the allowlist |
| 9 | `PolicyNotReady` | Timelock has not elapsed |
| 10 | `NoPendingPolicy` | Nothing to apply or cancel |
| 11 | `AlreadyInitialized` | `initialize` was already called |
| 12 | `InvalidAmount` | Amount or cap is zero or negative |
| 13 | `NotAgent` | Caller is not the registered agent |

## Who is it for

- **Agent builders** who want to give an agent a budget instead of a blank cheque.
- **Teams and DAOs** running treasury or payroll automation.
- **Wallet and infrastructure projects** that want policy-enforced accounts for bots.

## Roadmap

- [x] Registered agent, per-tx and daily caps, allowlist, guardian pause, timelocked policy
- [ ] Per-recipient daily caps
- [ ] Multiple agents per vault with separate budgets
- [ ] Agent key rotation through the timelock
- [ ] Timelocked owner withdrawal
- [ ] Events for every rejection and policy change
- [ ] Testnet deployment with a published contract ID
- [ ] Independent security review

## FAQ

**What if the agent key is stolen?** The thief is bound by the same caps and allowlist. The guardian pauses the vault, and the owner rotates the agent through the timelock.

**Can the owner bypass the caps?** No. The owner can only propose new caps, which apply after the timelock. The guardian and observers can see the pending change and react.

**Which tokens work?** Any Stellar asset contract, including USDC on Stellar.

**Does it work with my agent framework?** Yes. Anything that can sign a Stellar transaction can call `spend`.

## Contributing

Issues labelled `good first issue` are ready to pick up. Comment on the issue, open a PR, and make sure `cargo fmt` and `cargo test` pass. See the [contributing guide](https://github.com/Guardrail-protocol/guardrail-docs/blob/main/CONTRIBUTING.md).

## Ecosystem

| Repo | What |
|------|------|
| [guardrail-contract](https://github.com/Guardrail-protocol/guardrail-contract) | Soroban vault (you are here) |
| [guardrail-frontend](https://github.com/Guardrail-protocol/guardrail-frontend) | Next.js dashboard with Freighter |
| [guardrail-docs](https://github.com/Guardrail-protocol/guardrail-docs) | Design notes, contributing guide, roadmap |
| [bitscan](https://github.com/Bitscan-dev/bitscan) | Static analyzer that checks Soroban contracts for these agent-policy patterns |

## License

MIT. See [LICENSE](./LICENSE).
