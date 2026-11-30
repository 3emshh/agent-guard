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
{ "account": "C...", "verifier": "C...", "threshold": "C...", "guard": "C...", "sac": "C...", "agentRule": 1, "x402Rule": 2 }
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

Demo for [guard-check](../../tools/guard-check/README.md) (NOTES §12.12). `add-demo-bad-rule` deliberately breaks SPEC §2 req. 1: it puts the agent key in a `CallContract(recipient-guard)` rule, so the agent can add recipients. Remove the rule right after the check:

```
node sa.mjs add-demo-bad-rule --send      # new rule (id printed); guard-check now reports CRITICAL
node sa.mjs remove-rule <id> --send       # remove_context_rule, signed by the owner
```

Read-only checks:

```
stellar contract invoke --contract-id <account> --source deployer --network testnet --send=no -- get_context_rule --context_rule_id 1
stellar contract invoke --contract-id <guard> --source deployer --network testnet --send=no -- get_recipients --smart_account <account> --context_rule_id 1
stellar contract invoke --contract-id <sac> --source deployer --network testnet --send=no -- balance --id <address>
```

## x402 (exact scheme)

Results of the run on 2026-11-30 are in [NOTES.md](../../NOTES.md) §12.11.

`node sa.mjs x402 <rule> <to> <stroops>` pays with the x402 `exact` scheme. The facilitator is the real `ExactStellarScheme` from `@x402/stellar` 2.31.0, run in the same process with its own testnet key. There is no HTTP server and no third-party facilitator. Without `--send` the script only runs `verify`. With `--send` it also runs `settle` and checks the balances.

### Why a separate rule

The facilitator accepts only one kind of contract event in the simulation: the token's `transfer`. `simple_threshold` emits `simple_enforced`, so rule 1 always fails with `invalid_exact_stellar_payload_event_not_transfer`. recipient-guard emits no event. Rule 2 therefore has one signer (`agent2`) and recipient-guard as its only policy. With one signer, `simple_threshold` is not needed (SPEC §2).

### Steps

```
stellar keys generate facilitator --fund --network testnet
stellar keys generate agent2 --network testnet
node sa.mjs add-x402-rule 30 <X> --send
```

Check that the new rule has `id` 2, and add `"x402Rule": 2` (the real id) to `deployment.json`.

A new rule's `ContextRuleData(id)` and `SignerData(id)` start with the minimum TTL. The first payment then pays rent to extend them (444000 stroops on the first run), which is above the facilitator's fee ceiling. Extend them first. Get `<key-xdr>` as the base64 `ScVal` of `vec[Symbol("ContextRuleData"), u32(id)]`, and the same for `SignerData`:

```
stellar contract extend --id <account> --key-xdr <key-xdr> --durability persistent --ledgers-to-extend 518400 --source-account deployer --network testnet
```

Then:

```
node sa.mjs x402 2 <Y> 10000000           # verify: invalid_exact_stellar_payload_simulation_failed, diagnostic #3906
node sa.mjs x402 1 <X> 10000000           # verify: invalid_exact_stellar_payload_event_not_transfer (simple_threshold)
node sa.mjs x402 2 <X> 10000000 --send    # verify isValid, settle, balance check
```

Before calling the facilitator, the script runs the same simulation the facilitator runs. It prints `minResourceFee`, the contract events and, on failure, the contract error codes. The facilitator itself only reports `simulation_failed`.

### Settings

- `maxTransactionFeeStroops = 300000` (`X402_MAX_FEE_STROOPS` in `sa.mjs`). The default is 50000. Measured agent payments cost 14276 to 195428 stroops (resource fee up to 227873). Rent for TTL extensions accounts for almost all of that range.
- `maxTimeoutSeconds = 60`, asset is the XLM SAC, `areFeesSponsored: true`. The facilitator pays the fee.

### Limit of the x402 client

The stock client (`@x402/stellar/exact/client`) cannot sign for an OpenZeppelin smart account. It hands `signAuthEntry` to `AssembledTransaction.signAuthEntries` without a custom `authorizeEntry`, so the SDK turns the returned bytes into an ed25519 account signature. For a `C…` address that fails. `sa.mjs` follows the same client steps (`AssembledTransaction.build`, the same `maxLedger`, `signAuthEntries`), but passes its own `authorizeEntry`. That callback returns the OZ v0.8 `AuthPayload` as `signatureScVal`.

`@x402/stellar` 2.31.0 depends on `@stellar/stellar-sdk` 16.x. npm installs that copy nested under it. The scripts keep using 17.4.0.

## How `sa.mjs` signs

1. Simulate the call in `record` mode. The RPC returns one auth entry for the account.
2. `authorizeEntry` from `@stellar/stellar-sdk` computes the host's `signature_payload`. That covers both the v1 and the v2 (CAP-71) preimage.
3. The script builds `AuthDigestPreimage { account, context_rule_ids, signature_payload }` as an `ScMap` and hashes its XDR with SHA-256. The signer signs that digest with ed25519.
4. The signature is an `AuthPayload { context_rule_ids, signers: { External(verifier, pubkey): sig } }`.
5. Simulate again in `enforce` mode. This runs the real `__check_auth` and every policy on the rule. If it fails, the script prints the contract error from the diagnostic events, because the host error is always `Error(Auth, InvalidAction)`.
6. Only with `--send`: submit, wait, and print the explorer link. `pay` also checks the balances before and after.

Limit: the script handles one auth entry with one context only (no sub-invocations). That is enough for `transfer`, `add_context_rule`, `remove_context_rule`, `add_policy` and `add_recipient`.

The script does not depend on the account's WASM hash. It always uses the v0.8.0 digest.
