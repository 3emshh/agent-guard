# Testnet demo: recipient-guard with a real OpenZeppelin smart account

**Testnet only.** Never point this at mainnet. No real funds.

This folder shows recipient-guard on Stellar testnet with an OpenZeppelin `stellar-accounts` v0.8.0 smart account. An agent key pays an approved address. A payment to an address that is not on the list is refused (3906). A newly added address is refused while it waits (3907) and works after the delay.

Results of the first run (2026-11-30) are in [NOTES.md](../../NOTES.md) §12.10.

## Requirements

- Node.js >= 22.12.0
- Stellar CLI 30.x (`stellar --version`)
- Rust with the `wasm32v1-none` target (to build the contracts)
- A clone of `OpenZeppelin/stellar-contracts` checked out at tag `v0.8.0`

## What gets deployed

| Contract | Source | Constructor |
|---|---|---|
| Smart account | `examples/multisig-smart-account/account` (OZ v0.8.0) | `signers: Vec<Signer>`, `policies: Map<Address, Val>`; creates one `Default` rule (id 0) |
| Ed25519 verifier | `examples/multisig-smart-account/ed25519-verifier` (OZ v0.8.0) | none |
| simple_threshold policy | `examples/multisig-smart-account/threshold-policy` (OZ v0.8.0) | none |
| recipient-guard | `contracts/recipient-guard` (this repo) | none |
| Token | native XLM Stellar Asset Contract | already on the network |

The OpenZeppelin examples are MIT licensed ("Copyright (c) 2024 OpenZeppelin"). We deploy them unchanged. No OZ code is copied into this repo.

Account setup (SPEC §2):
- Rule 0 `Default`: owner key only, no policies. This is the admin rule.
- Rule 1 `CallContract(XLM-SAC)`: agent key only, with `simple_threshold(1)` and then recipient-guard. recipient-guard is added with `add_policy` so it runs after simple_threshold (NOTES §12.8.3).
- The agent key is in no other rule.

## Keys

All keys live in the Stellar CLI keystore (`~/.config/stellar/identity/`), outside the repo. `sa.mjs` reads a secret with `stellar keys secret <name>` into memory and never prints it.

| Name | Role | Funded |
|---|---|---|
| `deployer` | Pays all fees and deploys | yes (friendbot) |
| `owner` | Signer in rule 0 | no |
| `agent` | Signer in rule 1 | no |
| `x`, `y`, `z` | Recipients | yes (friendbot) |

## Steps

The commands are on one line, so they work in PowerShell and in sh. Quote paths in PowerShell. `<clone>` is the OZ clone and `<out>` is any folder outside the repo.

### 1. Keys

```
stellar keys generate deployer --fund --network testnet
stellar keys generate x --fund --network testnet
stellar keys generate y --fund --network testnet
stellar keys generate z --fund --network testnet
stellar keys generate owner --network testnet
stellar keys generate agent --network testnet
```

### 2. Build

```
stellar contract build --manifest-path "<clone>/Cargo.toml" --package multisig-account-example --out-dir "<out>"
stellar contract build --manifest-path "<clone>/Cargo.toml" --package multisig-ed25519-verifier-example --out-dir "<out>"
stellar contract build --manifest-path "<clone>/Cargo.toml" --package multisig-threshold-policy-example --out-dir "<out>"
stellar contract build
```

The last command runs in the repo root and builds `target/wasm32v1-none/release/recipient_guard.wasm`.

### 3. Upload and deploy

Upload each WASM. The command prints its hash:

```
stellar contract upload --wasm "<out>/multisig_account_example.wasm" --source deployer --network testnet
```

Deploy the verifier, the threshold policy and recipient-guard from their hashes:

```
stellar contract deploy --wasm-hash <hash> --source deployer --network testnet
```

Deploy the account. `<owner-hex>` is the 32-byte ed25519 public key of `owner` in hex:

```
stellar contract deploy --wasm-hash <account-hash> --source deployer --network testnet -- --signers '[{"External":["<verifier-id>","<owner-hex>"]}]' --policies '{}'
```

Get the XLM SAC: `stellar contract id asset --asset native --network testnet`.

### 4. deployment.json

Create `scripts/testnet/deployment.json`. It holds only public IDs and is gitignored.

```json
{ "account": "C...", "verifier": "C...", "threshold": "C...", "guard": "C...", "sac": "C...", "agentRule": 1 }
```

### 5. Fund the account and set up rule 1

```
stellar contract invoke --contract-id <sac> --source deployer --network testnet -- transfer --from deployer --to <account> --amount 1000000000
cd scripts/testnet
npm ci
node sa.mjs add-agent-rule --send
node sa.mjs add-guard 30 <X> --send
```

`add-agent-rule` returns the new rule. Check that `id` is 1 (or set `agentRule` to the real id). `add-guard <delay_ledgers> <recipient>...` installs recipient-guard. A recipient is `ADDRESS` (id `None`) or `ADDRESS:ID` (id `Some(ID)`).

### 6. Demo

Without `--send`, every command only simulates. Nothing reaches the network.

```
node sa.mjs pay <X> 10000000 --send       # success, balance check
node sa.mjs pay <Y> 10000000              # simulation: Error(Contract, #3906)
node sa.mjs add-recipient <Z> --send      # Z is Pending(active_from)
node sa.mjs pay <Z> 10000000              # simulation: Error(Contract, #3907)
node sa.mjs pay <Z> 10000000 --send       # after active_from: success
```

Read-only checks:

```
stellar contract invoke --contract-id <account> --source deployer --network testnet --send=no -- get_context_rule --context_rule_id 1
stellar contract invoke --contract-id <guard> --source deployer --network testnet --send=no -- get_recipients --smart_account <account> --context_rule_id 1
stellar contract invoke --contract-id <sac> --source deployer --network testnet --send=no -- balance --id <address>
```

## How `sa.mjs` signs

1. Simulate the call in `record` mode. The RPC returns one auth entry for the account.
2. `authorizeEntry` from `@stellar/stellar-sdk` computes the host's `signature_payload`. That covers both the v1 and the v2 (CAP-71) preimage.
3. The script builds `AuthDigestPreimage { account, context_rule_ids, signature_payload }` as an `ScMap` and hashes its XDR with SHA-256. The signer signs that digest with ed25519.
4. The signature is an `AuthPayload { context_rule_ids, signers: { External(verifier, pubkey): sig } }`.
5. Simulate again in `enforce` mode. This runs the real `__check_auth` and every policy on the rule. If it fails, the script prints the contract error from the diagnostic events, because the host error is always `Error(Auth, InvalidAction)`.
6. Only with `--send`: submit, wait, and print the explorer link. `pay` also checks the balances before and after.

Limit: the script handles one auth entry with one context only (no sub-invocations). That is enough for `transfer`, `add_context_rule`, `add_policy` and `add_recipient`.

The script does not depend on the account's WASM hash. It always uses the v0.8.0 digest.
