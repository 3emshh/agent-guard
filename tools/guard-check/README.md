# guard-check

Read-only check of an OpenZeppelin `stellar-accounts` v0.8.0 smart account that lets an AI agent pay through recipient-guard. It reads the account's context rules and warns about setups that let the agent get around the policy.

recipient-guard cannot see how the account is configured. SPEC §2 ("Harde eisen aan de integrator") leaves that to the integrator. This tool checks those requirements from the outside.

- **Read only.** It uses RPC simulation (from the null account) and `getContractData`. It needs no secret key and never sends a transaction.
- **Testnet only** for now.

## Requirements

Node.js >= 22.12.0. Then:

```
cd tools/guard-check
npm ci
```

## Usage

```
node guard-check.mjs --account <C…> --guard <C…> --agent <hex|G…> [--agent …] [--owner <hex|G…> …] [--min-delay 17280] [--network testnet] [--json]
```

| Option | Meaning |
|---|---|
| `--account` | The smart account (`C…`). |
| `--guard` | The recipient-guard contract (`C…`). |
| `--agent` | An agent key: 32-byte ed25519 public key as 64 hex characters, or as a `G…` address. Repeat for several agents. It matches `External(<any verifier>, key)`, and for a `G…` address also `Delegated(G…)`. |
| `--owner` | Optional, repeatable, same format. With owners, every rule that reaches recipient-guard or the account must contain owner signers only. |
| `--min-delay` | Minimum recipient-guard delay in ledgers. Default 17280 (about one day). |
| `--network` | Only `testnet`. |
| `--json` | Machine-readable output (rules and findings), for example for an MCP server. |

Exit code: `1` if there is a CRITICAL or HIGH finding, `2` on a usage or RPC error, otherwise `0`.

Tests: `npm test` (no network).

## Checks

An **agent rule** is any rule that contains an agent key.

| Severity | Code | When | Source |
|---|---|---|---|
| CRITICAL | `AGENT_IN_DEFAULT_RULE` | Agent key in a `Default` rule | SPEC §2 req. 1-2, NOTES N-01 |
| CRITICAL | `AGENT_IN_GUARD_RULE` | Agent key in `CallContract(recipient-guard)`: the agent can add recipients or reinstall the policy without the delay | SPEC §2 req. 1, NOTES N-01 |
| CRITICAL | `AGENT_IN_ACCOUNT_RULE` | Agent key in `CallContract(account)` | SPEC §2 req. 2 |
| HIGH | `AGENT_RULE_WITHOUT_GUARD` | Agent key in any other rule that has no recipient-guard, for example after `remove_policy` | SPEC §2 req. 2 and 6, NOTES N-04 |
| HIGH | `GUARD_ON_ADMIN_RULE` | recipient-guard on a `Default`, `CallContract(account)` or `CallContract(recipient-guard)` rule. recipient-guard's own `install` refuses these (3902, 3914), so this is a safety net | SPEC §2 req. 5, NOTES N-15 |
| HIGH | `OWNER_RULE_HAS_FOREIGN_SIGNER` | With `--owner`: such a rule has a signer that is not an owner | SPEC §2 req. 1 |
| MEDIUM | `DELEGATED_SIGNER` | A `Delegated` signer in an agent rule | SPEC §2 req. 3, NOTES N-08 |
| MEDIUM | `NO_ADMIN_RULE` | No valid `Default` or `CallContract(account)` rule with signers and without agent keys: nobody can change the rules any more | NOTES §12.1, N-15 |
| MEDIUM | `ADMIN_RULE_EXPIRES_SOON` | Every such rule expires within 120960 ledgers (about 7 days) | NOTES §12.1, N-15 |
| MEDIUM | `SHORT_DELAY` | recipient-guard delay below `--min-delay` | SPEC §2 "Waar de wachttijd tegen beschermt" |
| MEDIUM | `UNCHECKED_SIGNERS` | A rule with policies of which none checks signers (no recipient-guard, no threshold): the account then requires no signatures either | SPEC §2 "Lege signerset" (OZ#975) |
| INFO | `OWNER_NOT_CHECKED` | No `--owner` given, so requirement 1 is not checked | SPEC §2 req. 1 |
| INFO | `MULTIPLE_SIGNERS` | More than one signer in an agent rule; each may pay | SPEC §2 req. 4, NOTES N-05 |
| INFO | `NOT_X402_COMPATIBLE` | A threshold, spending_limit or unknown policy on an agent rule: x402 exact verify fails with `event_not_transfer` | NOTES §12.11 |
| INFO | `LOW_TTL` | Fewer than 501120 ledgers left on `ContextRuleData`/`SignerData` of an agent rule, or on recipient-guard's `AccountContext` entry: the next use pays rent to extend them | NOTES §12.11 |
| INFO | `AGENT_RULE_EXPIRED` | An agent rule's `valid_until` has passed | OZ `storage.rs:321-322` |
| INFO | `GUARD_NOT_INSTALLED` | recipient-guard is in the rule's policies but has no data (`NotInstalled`): every payment fails | SPEC §3.6, NOTES N-16 |
| INFO | `AGENT_NOT_FOUND` | An agent key is in no rule | – |
| INFO | `RECIPIENTS` | The recipient list with `Active` or `Pending(active_from)` | SPEC §3.6 |

## How it reads the account

Everything below was checked in the `stellar-accounts` 0.8.0 source.

- `get_context_rules_count` counts the rules that exist, expired ones included. Rule IDs are never reused, so removed rules leave gaps.
- No view function returns the next ID. The tool reads `NextId` from the account's instance storage, calls `get_context_rule` for every ID below it, and skips `ContextRuleNotFound` (3000). If the number found differs from `get_context_rules_count`, it stops with an error.
- Policies: recipient-guard is the `--guard` address. Other policies are recognised by the function names in their WASM spec:
  - `get_spending_limit_data` means spending_limit;
  - `get_signer_weights` means weighted_threshold;
  - `get_threshold` means simple_threshold;
  - anything else is unknown.
- Recipients come from `get_recipients` and the delay from `get_delay_ledgers`. A recipient is `Active` from `active_from` on.

## Example output

Testnet account from NOTES §12.10, after adding a deliberately bad rule 3 (agent key in `CallContract(recipient-guard)`). Addresses are shortened here:

```
guard-check  account CAOZ…XFD4  network testnet  ledger 5996497
rules: 4 (NextId 4)
  0  Default  "multisig"  signers 1  policies []  valid_until -
  1  CallContract(CDLZ…CYSC)  "agent"  signers 1  policies [simple_threshold, recipient-guard]  valid_until -
  2  CallContract(CDLZ…CYSC)  "agent-x402"  signers 1  policies [recipient-guard]  valid_until -
  3  CallContract(recipient-guard)  "demo-bad"  signers 1  policies []  valid_until -

CRITICAL  rule 3  AGENT_IN_GUARD_RULE: An agent key is in a CallContract(recipient-guard) rule: the agent can add recipients or reinstall the policy without the delay.  [SPEC §2 req. 1; NOTES N-01]
HIGH      rule 3  OWNER_RULE_HAS_FOREIGN_SIGNER: CallContract(CCBI…UHP7) has a signer that is not an owner key.  [SPEC §2 req. 1; NOTES N-01]
MEDIUM    rule 1  SHORT_DELAY: The delay is 30 ledgers, below the minimum of 17280.  [SPEC §2 "Waar de wachttijd tegen beschermt"]
MEDIUM    rule 2  SHORT_DELAY: The delay is 30 ledgers, below the minimum of 17280.  [SPEC §2 "Waar de wachttijd tegen beschermt"]
INFO      rule 1  NOT_X402_COMPATIBLE: Policies simple_threshold (CBB4…S2R4) emit events or are unknown, so x402 exact verify fails with event_not_transfer.  [NOTES §12.11]
INFO      rule 1  RECIPIENTS: Recipients (delay 30): GCW5…XDMO Active, GC44…O7JR Active, CDRX…TLR:7 Active.  [SPEC §3.6]
INFO      rule 2  RECIPIENTS: Recipients (delay 30): GC44…O7JR Active.  [SPEC §3.6]
INFO      rule 3  LOW_TTL: Ledgers left below 501120: ContextRuleData(3) 120959; the next use of the rule pays rent to extend them.  [NOTES §12.11]

1 CRITICAL, 1 HIGH, 2 MEDIUM, 4 INFO; exit 1
```

After `remove_context_rule(3)` the run prints `rules: 3 (NextId 4)`, has no CRITICAL or HIGH, and exits 0.

## Limits and open points

- Requirement 1 says rules that reach recipient-guard are at least as strict as the admin rule. With `--owner` the tool checks that they contain owner signers only. It does not compare thresholds or policies.
- An orphaned recipient-guard entry (`PolicyRemoved` without `RecipientGuardUninstalled`, NOTES N-16) needs events or an indexer. It is not checked.
- The real risk behind `DELEGATED_SIGNER` (OZ v0.8.0 CR-01) is a contract that delegates back through CAP-71. The tool cannot see that, so it flags every `Delegated` signer on an agent rule.
- Policy recognition is by function name. `get_threshold` was confirmed on the deployed simple_threshold example. For weighted_threshold and spending_limit only the library functions were checked, not the OZ example contracts.
- The TTL of the policy contracts' own entries (for example simple_threshold's `AccountContext`) is not checked. Only the account's rule entries and recipient-guard's entry are.
- Testnet only.
