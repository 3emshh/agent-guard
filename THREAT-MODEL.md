# Threat model: recipient-guard

Internal threat model, not an external audit.

- **Template:** SDF "STRIDE Threat Model Template" and "Threat Modeling How-To Guide" (developers.stellar.org, security-docs/threat-modeling).
- **Scope:** recipient-guard v0.1 at commit `97ada90`, updated for the TTL fix in `d169063`, built on `stellar-accounts = "=0.8.0"` and `soroban-sdk = "=28.0.0"`. Testnet only. No real funds.
- **Notation:**
  - `src/` = `contracts/recipient-guard/src/`.
  - Test names are Rust test functions in `src/test/` (layer U) and `src/test/integration/` (layer I, with a real OZ smart account).
  - `SPEC §x` = [SPEC.md](SPEC.md), `NOTES §x` = [NOTES.md](NOTES.md), `N-xx` = the proposals in NOTES §12.7, `Tnn` = the SPEC §6 test list, `st:` = OZ `smart_account/storage.rs` v0.8.0 (as in NOTES).

---

## What are we working on?

### Description

recipient-guard is a policy contract for OpenZeppelin (OZ) smart accounts on Stellar. It implements the `Policy` trait of `stellar-accounts` 0.8.0 (`enforce`, `install`, `uninstall`).

- **Agent rule.** The owner attaches the policy to a context rule of type `CallContract(token)`. An AI agent signs under that rule with its own ed25519 key. With that rule the agent may do exactly one thing: call `transfer` on that token, from the account, with an amount above 0, to a recipient on the rule's allowlist (SPEC §1, §2).
- **Recipient matching.** A recipient is matched exactly on address plus muxed sub-ID (`Recipient { address, id }`, SPEC §3.3).
- **Delay.** A recipient added later with `add_recipient` becomes active only after `delay_ledgers`. During that window the owner can remove it again (SPEC §2, §3.5). The start list given at `install` is active immediately.
- **Shared deployment.** One deployed contract serves many accounts and rules. Storage is one persistent entry per `(smart_account, context_rule_id)` (SPEC §4).
- **No admin, no upgrade, no ceiling.** The contract has no admin and no upgrade function. There is no amount ceiling in v0.1; `spending_limit` can be added on the same rule (SPEC §1).

How a payment is authorized:

- The token's `transfer` calls `from.require_auth()`. The host then runs the account's `__check_auth`.
- `__check_auth` validates each context against the rule the signer selected in `AuthPayload.context_rule_ids`. It authenticates the signers and then calls `enforce` on every policy of that rule (st:629-689, NOTES §4).
- `enforce` runs checks 1-14 of SPEC §3.4 in a fixed order and panics on the first failure (`src/contract.rs`, `Policy::enforce`).

Management:

- `install`, `uninstall`, `add_recipient` and `remove_recipient` all start with `smart_account.require_auth()`. Only the account itself can call them successfully, which in practice means an owner rule of the account.
- The account calls `install` and `uninstall` when a policy is added or removed (`add_context_rule`, `add_policy`, `remove_policy`, `remove_context_rule`). The owner can also call them directly through a rule that reaches recipient-guard.

Around the contract (repo tooling, testnet only):

- `scripts/testnet/sa.mjs` signs as the smart account, and runs an x402 `exact` client plus an in-process facilitator from `@x402/stellar` 2.31.0 (NOTES §12.10, §12.11).
- `tools/guard-check` is a read-only CLI. It reads the account's context rules via RPC simulation and `getContractData`, and reports setups that break SPEC §2 (NOTES §12.12).

### Core attacker assumption

**The agent key is compromised, or the agent is prompt-injected.** The attacker can sign anything the agent key can sign, and tries to move funds to a recipient that is not allowed. The attacker does not hold an owner key. Owner keys can be phished into signing something; that is treated separately where it matters (Elevation.5).

### Data-flow diagram

```mermaid
flowchart LR
  subgraph TB_AGENT["Trust boundary A: agent runtime (assumed compromised)"]
    AGENT["Agent / LLM<br/>holds agent ed25519 key"]
    X402C["x402 client<br/>(sa.mjs x402)"]
  end

  subgraph TB_OWNER["Trust boundary B: owner"]
    OWNER["Owner / admin signer<br/>(wallet)"]
  end

  subgraph TB_SVC["Trust boundary C: off-chain services (third party or self-hosted)"]
    FAC["x402 facilitator<br/>(ExactStellarScheme verify/settle)"]
    RPC["Stellar RPC<br/>(simulate, send, getContractData)"]
  end

  subgraph TB_MON["Trust boundary D: read-only monitoring"]
    GC["guard-check CLI<br/>(no keys)"]
  end

  subgraph TB_CHAIN["Trust boundary E: Soroban host / network"]
    subgraph TB_ACC["E1: OZ smart account v0.8.0"]
      ACC["__check_auth / do_check_auth<br/>rule management"]
      ACCST[("Account storage<br/>ContextRuleData(id), SignerData(id),<br/>PolicyData, instance Count / NextId")]
    end
    subgraph TB_RG["E2: recipient-guard (this repo)"]
      RG["enforce / install / uninstall<br/>add_recipient / remove_recipient / getters"]
      RGST[("recipient-guard storage<br/>AccountContext(account, rule_id) →<br/>delay_ledgers, map Recipient → active_from")]
    end
    subgraph TB_TOK["E3: token contract (SAC)"]
      SAC["SAC transfer(from, to, amount)"]
      SACST[("Balances")]
    end
  end

  AGENT -->|"F1 payment intent (to, amount)"| X402C
  X402C -->|"F2 signed auth entry: AuthPayload{signer, rule_ids}"| FAC
  FAC -->|"F3 simulate (verify) / send (settle)"| RPC
  RPC -->|"F4 invoke SAC.transfer"| SAC
  SAC -->|"F5 from.require_auth → __check_auth(contexts, AuthPayload)"| ACC
  ACC <-->|"F6 read rule, signers, policies"| ACCST
  ACC -->|"F7 enforce(context, authenticated_signers, rule, account)"| RG
  RG <-->|"F8 read entry, extend TTL"| RGST
  SAC -->|"F9 move balance, emit transfer event"| SACST
  OWNER -->|"F10 signed admin call (admin rule)"| ACC
  ACC -->|"F11 install / uninstall (via add_policy, remove_policy, …)"| RG
  OWNER -.->|"F12 direct add_recipient / remove_recipient / uninstall<br/>(account authorizes via owner rule)"| RG
  RG -->|"F13 write entry + events"| RGST
  GC -->|"F14 simulate view calls, getContractData (read only)"| RPC
  RPC -.->|"F15 rules, recipients, TTLs, events"| GC
  RPC -.->|"F16 events (RecipientAdded, transfer, PolicyRemoved)"| OWNER
```

Notes on the diagram:

- **F2-F4 without x402.** The agent (or a relayer) can also submit through RPC directly. `sa.mjs pay` does that.
- **Boundary E.** Data enters E from A, B and C as signed transactions. Only the host's auth checks and the account's `__check_auth` decide what is authorized. recipient-guard trusts that the caller of `enforce`, `install` and `uninstall` is the account. It checks this with `require_auth`, but it trusts the `ContextRule` value the account passes (SPEC §2 req. 1).
- **What recipient-guard cannot see.** It cannot see the account's other rules (SPEC §2, "Harde eisen aan de integrator"). Everything that depends on them is an integrator requirement.

---

## What can go wrong?

STRIDE applied per flow of the diagram. The "Flows" column ties each issue to the diagram.

### Threat table

| Threat | Issues |
| - | - |
| **S**poofing | **Spoof.1** (F5, F7) - A payment is authorized with no signature at all. If a rule has at least one policy, the account no longer checks that all rule signers signed, and passes only the signers that did (st:358-364, OZ#975). A policy that ignores `authenticated_signers` then authorizes an unsigned call.<br>**Spoof.2** (F5, F7) - A `Delegated` agent signer counts as authenticated without a real signature. This happens when the delegate delegates back via CAP-71 `delegate_auth` (OZ v0.8.0 CR-01, N-08). `authenticated_signers` is then non-empty, so the empty-set check does not help.<br>**Spoof.3** (F7, F11, F12) - A third party calls `enforce`, `install`, `uninstall`, `add_recipient` or `remove_recipient` directly, claiming to act for account A.<br>**Spoof.4** (F4, F7) - Recipient impersonation through muxed IDs. The agent pays an allowlisted exchange address with the attacker's own deposit sub-ID `(A, attacker_id)`, or pays plain `A` when only `(A, 5)` is listed.<br>**Spoof.5** (F14, F15) - guard-check is fooled. A malicious or wrong RPC returns a clean picture. Or a malicious policy exports a function named `get_threshold`: guard-check then classifies it as `simple_threshold`, treats it as signer-checking, and suppresses `UNCHECKED_SIGNERS`. |
| **T**ampering | **Tamper.1** (F2, F3) - The facilitator, a relayer or RPC changes the signed payment (recipient, amount, token) or the rule selection before submission.<br>**Tamper.2** (F11, F12) - `install` and `uninstall` trust the `ContextRule` the caller passes (SPEC §2 req. 1). Anyone who can authorize the account for a call on recipient-guard can create, replace or delete the entry for **any** rule ID, with a start list that is active immediately.<br>**Tamper.3** (F12, F13) - Arithmetic: `active_from = sequence + delay_ledgers` overflows and wraps into the past, so a new recipient is active at once.<br>**Tamper.4** (F8, F13) - Cross-tenant tampering. On the shared contract, one account or rule changes or reads another's list, or a new rule inherits an old rule's list.<br>**Tamper.5** (F7, F11) - Malformed context args or start-list elements cause a host trap, or are read wrongly: `to` that is not an address, a muxed `from`, a wrong number of args, a list element that is not a `Recipient`.<br>**Tamper.6** (F4, F7) - Non-standard token. `enforce` reads `args[0..3]` as SEP-41 `transfer(from, to, amount)`. If the rule's token has a `transfer` with other semantics, the guard checks the wrong values. |
| **R**epudiation | **Repudiate.1** (F7, F16) - `enforce` emits no event (SPEC §3.4, §5). No on-chain event says that recipient-guard, and which rule, approved a payment.<br>**Repudiate.2** (F3, F7) - Rejected attempts (3904/3906/3907) leave no event. A simulation is off-chain, and a failed transaction rolls back its events. A compromised agent can probe without the owner seeing it.<br>**Repudiate.3** (F11, F12, F16) - The owner denies having changed the list. Or an `uninstall` that `try_uninstall` swallowed leaves an orphaned entry nobody notices (N-16). |
| **I**nformation Disclosure | **Info.1** (F15, F16) - The allowlist, delay and `active_from` values are public (getters and events). They reveal counterparties, exchange deposit IDs (muxed IDs), and exactly when a pending recipient becomes active.<br>**Info.2** (F3, F7) - Error-code oracle. Distinct codes (3900/3906/3907) in a free simulation tell an attacker whether an address is listed or pending.<br>**Info.3** (A, D) - Leakage of agent, owner or facilitator secret keys through repo tooling.<br>**Info.4** (F2) - The x402 facilitator sees payer, payee and amount before settlement. |
| **D**enial of Service | **DoS.1** (F3, F8) - The recipient-guard entry is archived after about 30 days without use. The same holds for recipient-guard's own contract instance and WASM code. Before this fix they were never extended, so the shared contract would archive even while in daily use (found later, AUDIT-FINDINGS-MAP rows 15 and 51). A transaction without a restore list fails with `INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED`. A simulated one auto-restores the entry (CAP-66), and the submitter pays restore rent (SPEC §4).<br>**DoS.2** (F3, F6, F8) - TTL rent spikes. On the first use of a new rule, the OZ account extends `ContextRuleData(id)` and `SignerData(id)`; later, entries are extended periodically. The fee then exceeds the x402 facilitator ceiling (`fee_exceeds_maximum`), or the facilitator pays the rent (NOTES §12.11).<br>**DoS.3** (F7, F11, F13) - Resource exhaustion through an unbounded list, or an `uninstall` that cannot finish and so blocks `remove_policy` or `remove_context_rule` (OZ v0.7.0 N-02).<br>**DoS.4** (F7, F10) - recipient-guard on an admin rule rejects every non-`transfer` context. If that is the only admin rule, the account is locked forever (N-15).<br>**DoS.5** (F7, F12) - A direct `uninstall` while the policy stays on the rule makes every agent payment fail with 3900.<br>**DoS.6** (F3) - x402 is unavailable for an agent rule whose other policies emit events during `enforce` (`simple_threshold`, `weighted_threshold`, `spending_limit`). The facilitator accepts only the token's `transfer` event (x402#3764, NOTES §12.11).<br>**DoS.7** (F3, F8) - Simulate/submit race at the TTL threshold. A payment is simulated while recipient-guard's instance and code are just above `TTL_THRESHOLD` and executed after they dropped to it. Execution then extends them, but the simulation budgeted no rent, so the transaction fails. With DoS.1.R.3 this can happen about once a day per contract, for every account that pays in that window (soroban-reviewer, 2026-11-30). |
| **E**levation of Privilege | **Elevation.1** (F5, F12) - N-01: the agent key is in a `Default` rule, a `CallContract(recipient-guard)` rule or a `CallContract(account)` rule. The agent can then add recipients, or `uninstall` and `install` with its own start list, active immediately: the delay is bypassed.<br>**Elevation.2** (F5, F7) - The agent uses its own rule for something other than "transfer to a listed recipient": `approve`, `transfer_from` or `burn` on the token; another token; recipient-guard or account management; or a mix of contexts in one auth entry.<br>**Elevation.3** (F10, F11) - N-04: after `remove_policy(recipient-guard)`, the agent rule falls back to the plain signer check. The agent can then pay anyone and `approve` (OZ v0.5.0 H-03).<br>**Elevation.4** (F10, F7) - N-05: a signer added later to the agent rule can pay immediately. recipient-guard does not pin a signer (OZ v0.5.0 M-05).<br>**Elevation.5** (F10, F12) - A phished owner signs `uninstall` + `install`, an `install` on a new rule, `remove_policy` or a rule change. None of these has a delay (SPEC §2).<br>**Elevation.6** (F4, F7) - No amount ceiling. The compromised agent sends the full token balance to one active recipient.<br>**Elevation.7** (F7) - The agent pays a pending recipient before `active_from` (off-by-one), or a removed recipient after its original delay.<br>**Elevation.8** (F5) - The agent keeps paying after the owner meant to end its access with `valid_until`. |

### Checks on the known points

The task named these points. I checked each one against SPEC and the code before using it:

- **N-01.** Holds for `Default` and `CallContract(recipient-guard)`: SPEC §2 req. 1, test T42 `t42_agent_key_in_rule_on_recipient_guard_bypasses_delay`.
  - For `CallContract(account)` the mechanism differs. That rule does **not** match contexts on recipient-guard (the account matches the contract address), so the agent cannot call `uninstall` or `install` on recipient-guard through it.
  - It can call the account's own management functions instead (`add_context_rule`, `remove_policy`, SPEC §2 req. 1, last bullet). That leads to the same result and worse: a new rule for itself, or removing the guard (Elevation.3).
  - SPEC §2 req. 2 forbids it. No repo test exercises this exact case.
- **N-04, N-05, N-08, N-15.** Match SPEC §2 req. 6, 4, 3 and 5.
  - Tests: T44, T08 (U and I), T22.
  - No test uses a `Delegated` signer at all. N-08 rests on the OZ v0.8.0 audit text, not on a test in this repo.
- **Empty `authenticated_signers`.** Gives 3903: `Policy::enforce` check 2, tests T08 and T21. OZ#998 is still unmerged according to NOTES §6. I did not re-check that on GitHub.
- **Delay and pending recipients, muxed-ID exact match, `MAX_RECIPIENTS = 20`.** Match `src/contract.rs`, `src/types.rs` and tests T02, T03, T15 and T30.
- **Archived entries and auto-restore (CAP-66).** Matches SPEC §4 and NOTES §11 "T37".
  - The SDK-28 test host does not archive; T37 shows that a read past the TTL returns the old value.
  - The network case without a restore list is **not** tested.
- **No event in `enforce`.** Matches SPEC §5 and test `t36_enforce_emits_no_event`. The x402 reason comes from NOTES §12.11.
- **TTL and fee on first use of a new rule.** Matches NOTES §12.11: 444000 stroops before extending the TTL, 16970 after. This was measured on testnet, not in a test.
- **Only `transfer` on the rule's token is checked.** Matches `enforce` checks 4-8 and tests T04 and T05. Other contracts are already rejected by the account (3002, `t05_other_token_rejected_by_account`). A mixed auth entry is rejected as a whole (T39).

---

## What are we going to do about it?

Status per treatment:

- **MITIGATED**: handled; the evidence column points to code, a test, SPEC, NOTES or a testnet transaction.
- **OPEN**: needs a new test or a change.
- **ACCEPTED RISK**: the reason is given.

### Spoofing

| Treatment | Status | Evidence / reason |
| - | - | - |
| **Spoof.1.R.1** - `enforce` rejects an empty `authenticated_signers` with `NoSigners` (3903), right after `require_auth` and before any other check. | MITIGATED | `src/contract.rs` `Policy::enforce` check 2. Tests `t08_empty_signers_rejected`, `t21_empty_signers_checked_before_recipient`, `t21_empty_signers_checked_before_not_installed`. Layer I: `t08_no_signature_rejected_by_recipient_guard_alone`, `t08_no_signature_first_failing_policy_decides`. SPEC §2 "Lege signerset", NOTES "Gevolgen" #5. |
| **Spoof.1.R.2** - The account itself rejects a wrong key, a signature over the raw payload instead of the digest, and a missing signature. | MITIGATED | Layer I: `smoke_wrong_key_rejected`, `smoke_signing_raw_payload_rejected`, `smoke_missing_signature_rejected`. |
| **Spoof.2.R.1** - The agent signer must be an `External` ed25519 key, never `Delegated`. | ACCEPTED RISK | Hard integrator requirement, SPEC §2 req. 3 (N-08). recipient-guard cannot tell how a signer was authenticated. |
| **Spoof.2.R.2** - guard-check flags every `Delegated` signer on an agent rule. | MITIGATED | `tools/guard-check/check.mjs` `DELEGATED_SIGNER`. Test "MEDIUM: Delegated signer in an agent rule" in `tools/guard-check/check.test.mjs`. |
| **Spoof.2.R.3** - Characterize a `Delegated` agent signer on the agent rule in layer I: the cases stellar-accounts 0.8.0 rejects (`DelegatedSignerIsContextContract`), and what `enforce` receives otherwise. | OPEN | No test in the repo uses a `Delegated` signer. |
| **Spoof.3.R.1** - Every state-changing function and `enforce` begin with `smart_account.require_auth()`. All storage is keyed by that `smart_account`. | MITIGATED | `src/contract.rs` (`enforce`, `install`, `uninstall`, `add_recipient`, `remove_recipient`). Tests `t18_enforce_without_account_auth_rejected`, `t27_install_without_account_auth_rejected`, `t12_uninstall_without_account_auth_rejected`, `t28_add_without_auth_rejected`, `t31_remove_without_auth_rejected`, `t11_manage_other_account_list_rejected`, `t21_auth_checked_before_empty_signers`, `t33_add_auth_checked_before_not_installed`. |
| **Spoof.4.R.1** - `to` is decoded as `MuxedAddress`, and `Recipient { address, id }` must match **exactly**. `(A, None)` and `(A, Some(n))` are separate entries. | MITIGATED | `src/contract.rs` `Policy::enforce` checks 11-12, SPEC §3.3. Layer U: `t03_plain_entry_rejects_muxed`, `t03_muxed_entry_rejects_other_id`, `t03_muxed_entry_rejects_plain_address`. Layer I: `t03_muxed_entry_matches_only_its_id`, `t03_muxed_end_to_end` (real SAC, muxed G). Testnet with muxed contract addresses `W…`: NOTES §12.10 point 4. |
| **Spoof.4.R.2** - End-to-end test on testnet with a muxed G recipient (`M…`): only the exact sub-ID is accepted. | OPEN | NOTES open question 4: `M…` tested only in the test host, not on testnet. |
| **Spoof.5.R.1** - guard-check is advisory and read-only. The user chooses the RPC (testnet only). | ACCEPTED RISK | `tools/guard-check/README.md` "Limits and open points". A wrong RPC can only produce a wrong report, never a transaction. |
| **Spoof.5.R.2** - Identify known policies by WASM hash (or flag unknown hashes) instead of only by exported function names. | OPEN | Today `policyKind` in `tools/guard-check/guard-check.mjs` matches on function names. README "Limits" names the related gap. |

### Tampering

| Treatment | Status | Evidence / reason |
| - | - | - |
| **Tamper.1.R.1** - The auth entry's signature covers the root invocation (`transfer(from, to, amount)` on the token). The OZ digest also binds the account address and `context_rule_ids` (`AuthDigestPreimage`, the fix for OZ v0.7.0 H-01). The facilitator rebuilds the envelope but cannot change the operation or the auth entry. | MITIGATED | Layer I: `smoke_signing_raw_payload_rejected`. Testnet x402 settle with facilitator-rebuilt tx `ae547a3e…`: NOTES §12.11. The facilitator's own `payTo` and amount checks: NOTES §12.11. |
| **Tamper.1.R.2** - Signature verification is done by the Soroban host and the OZ account, not by recipient-guard. | ACCEPTED RISK | Outside this contract. OZ v0.8.0 is audited (NOTES §8). |
| **Tamper.2.R.1** - Only owner signers may sit in rules that reach recipient-guard (`Default`, `CallContract(recipient-guard)`). | ACCEPTED RISK | SPEC §2 req. 1. T42 (`t42_agent_key_in_rule_on_recipient_guard_bypasses_delay`, `t42_without_misconfigured_rule_rejected`) shows the abuse and the safe case. guard-check `AGENT_IN_GUARD_RULE`, `AGENT_IN_DEFAULT_RULE`, `OWNER_RULE_HAS_FOREIGN_SIGNER`, with tests. Testnet proof: NOTES §12.12. |
| **Tamper.2.R.2** - Characterize pre-seeding. A direct `install` for a rule ID that does not exist yet (IDs are predictable from `NextId`) should make the later `add_policy` for that ID fail with `AlreadyInstalled` (3901); a direct `uninstall` should recover it. | OPEN | Follows from `install` (`has(&key)` → 3901) and from trusting `context_rule.id`. Not tested. |
| **Tamper.3.R.1** - `active_from` uses `checked_add` → `MathOverflow` (3913). `delay_ledgers` is limited to 1..=518 400 at install. | MITIGATED | `src/contract.rs` `add_recipient` and `install`. Tests `t34_add_overflow_rejected`, `t24_delay_zero_rejected`, `t24_delay_above_max_rejected`. `overflow-checks = true` (NOTES §12.2 point 3). |
| **Tamper.4.R.1** - The storage key is `AccountContext(smart_account, context_rule_id)`. Every function addresses only its own key. | MITIGATED | `src/contract.rs` `key()`. Tests `t09_other_account_same_rule_rejected`, `t10_other_rule_rejected`, `t38_uninstall_leaves_others_intact`, `t11_manage_other_account_list_rejected`. |
| **Tamper.4.R.2** - Rule IDs are never reused, so a new rule never inherits an old list. | MITIGATED | SPEC §4. Layer I: `t45_rule_ids_not_reused`. N-07. |
| **Tamper.4.R.3** - Property test: random sequences of install, add, remove and uninstall on `(A, R)` never change the entry of any other `(A', R')`. | OPEN | Today covered by example-based tests only. |
| **Tamper.5.R.1** - Every argument and list element is decoded with `try_from_val` / `try_iter`. A failure becomes `NotAllowed` (3904), never a host trap. A muxed `from` is rejected because `from` is read as `Address`. | MITIGATED | `src/contract.rs` `arg()` and `install` (`try_iter`). SPEC §5 (N-11). Tests `t20_two_args_rejected`, `t20_four_args_rejected`, `t20_to_not_address_rejected`, `t20_amount_not_i128_rejected`, `t20_from_not_address_rejected`, `t16_muxed_from_rejected`, `t25_malformed_start_list_element_rejected`. cargo-mutants: 0 missed (NOTES §12.9). |
| **Tamper.5.R.2** - Fuzz targets for `enforce` (arbitrary `Context` and `args`) and `install` (arbitrary `Vec<Val>` recipients): they always end in success or a `RecipientGuardError`, never in a host trap. | OPEN | SPEC §5 promises this. It is only covered by example tests. |
| **Tamper.6.R.1** - The owner chooses the token when creating the rule. v0.1 is specified and tested only with a SEP-41 `transfer(from, to, amount)` and the SAC. | ACCEPTED RISK | SPEC §1 ("`transfer` on the rule's token"). Tests T01-T05 layer I and testnet use the SAC only. SPEC does not yet say explicitly that the token must follow SEP-41; see "Did we do a good job?". |

### Repudiation

| Treatment | Status | Evidence / reason |
| - | - | - |
| **Repudiate.1.R.1** - Attribution comes from ledger history, not from a policy event. The SAC emits `transfer(from, to, amount)`. The transaction envelope holds the auth entry with `AuthPayload` (agent signer key, `context_rule_ids`) and the agent's signature over the digest. The agent cannot deny a payment it signed. | MITIGATED | Testnet tx `2caf612b…`: only the SAC `transfer` event and `simple_enforced`, no recipient-guard event (NOTES §12.11). `sa.mjs` builds the `AuthPayload` (`scripts/testnet/README.md`, "How `sa.mjs` signs"). |
| **Repudiate.1.R.2** - Keep `enforce` event-free. | ACCEPTED RISK | Needed for x402 `exact`: the facilitator rejects every contract event that is not the token's `transfer` (NOTES §12.11). Guarded by `t36_enforce_emits_no_event`. SPEC §7.3 keeps "event per payment" as an open question. |
| **Repudiate.2.R.1** - Failed attempts are not recorded on-chain. | ACCEPTED RISK | A simulation is off-chain by design, and a failed transaction rolls back. Monitoring is outside the contract (SPEC §2, last bullet). `t36_failed_call_emits_no_event` documents the behavior. |
| **Repudiate.3.R.1** - Every management call emits an event with `smart_account` and `context_rule_id` as topics. `RecipientRemoved` carries `previous_status`. The owner's signature is in the transaction envelope. | MITIGATED | `src/events.rs`. Tests `t36_install_event`, `t36_uninstall_event`, `t36_add_event`, `t36_remove_event`. SPEC §5. |
| **Repudiate.3.R.2** - An orphaned entry can be detected: `PolicyRemoved` without `RecipientGuardUninstalled` in the same transaction. | MITIGATED | SPEC §5 "Monitoring" (N-16). Layer I: `t43_uninstall_is_recoverable` asserts exactly this pattern. |
| **Repudiate.3.R.3** - An event monitor for `RecipientAdded` during the delay and for orphaned entries. | OPEN | guard-check cannot do this without events or an indexer (`tools/guard-check/README.md` "Limits"). Tooling change, no contract test. |

### Information disclosure

| Treatment | Status | Evidence / reason |
| - | - | - |
| **Info.1.R.1** - The allowlist, delay and `active_from` are public. | ACCEPTED RISK | Public ledger by design. SPEC §2 "Rollen": anyone may read list, status and delay. The owner needs `RecipientAdded` to be public to monitor the delay window (SPEC §2). |
| **Info.2.R.1** - Distinct error codes stay. | ACCEPTED RISK | They reveal nothing beyond Info.1: `get_recipients` already returns the list. Distinct codes make monitoring and testing exact (SPEC §5). |
| **Info.3.R.1** - guard-check needs no keys (simulation from the null account). `sa.mjs` reads secrets from the Stellar CLI keystore into memory and never prints them. Secrets are gitignored. | MITIGATED | `tools/guard-check/README.md`; `scripts/testnet/README.md` "Keys"; `.gitignore` (`.env*`, `*.key`, `scripts/testnet/deployment.json`). |
| **Info.3.R.2** - Custody of the agent key in the agent runtime. | ACCEPTED RISK | Out of scope; the core assumption already treats the agent key as compromised. |
| **Info.4.R.1** - The facilitator sees payment data before settlement. | ACCEPTED RISK | The same data is public on-chain right after settlement. The repo runs its own facilitator (NOTES §12.11). |

### Denial of service

| Treatment | Status | Evidence / reason |
| - | - | - |
| **DoS.1.R.1** - The TTL is extended on every successful read and write. An archived entry can only be restored with its old content, never come back empty or "not installed". | MITIGATED | `src/contract.rs` `extend_ttl`, `save`, `read`, `enforce` check 14. Tests `t37_ttl_extended_by_enforce_and_management`, `t37_ttl_extended_by_getters`, `t37_expired_entry_keeps_list`. SPEC §4, NOTES §11 "T37". |
| **DoS.1.R.2** - Testnet test on an archived recipient-guard entry. (a) A transaction without a restore list fails with `ENTRY_ARCHIVED` and moves no funds. (b) A simulated transaction restores the old list: a listed recipient passes, an unlisted one still gets 3906. | OPEN | SPEC §6.5 note on T37: not coverable as a unit test. |
| **DoS.1.R.3** - Every successful call that extends the entry (enforce, install, add_recipient, remove_recipient, getters) also extends recipient-guard's contract instance and WASM code with the same constants. No event; `uninstall` does not extend. | MITIGATED | `src/contract.rs` `extend_ttl`; SPEC §4 ("TTL van het contract zelf"), §3.4 row 14. Tests `t47_install_extends_instance_and_code_ttl`, `t47_enforce_extends_instance_and_code_ttl`, `t47_management_extends_instance_and_code_ttl`, `t47_getters_extend_instance_and_code_ttl`, `t47_no_extension_above_threshold`, `t47_extends_at_exact_threshold`, `t47_uninstall_does_not_extend_instance_and_code`, `t47_enforce_counts_rent_bumps`, `t47_extending_enforce_emits_no_event`. |
| **DoS.1.R.4** - Testnet check of the fix and of instance/code archival. | OPEN | Open item 12. (b) passed on testnet on 2026-12-08 (NOTES §12.14); (a) is still open. Not coverable as a unit test (the test host does not archive). |
| **DoS.1.R.5** - guard-check warns about a low instance or code TTL of recipient-guard. | OPEN | Open item 13. |
| **DoS.2.R.1** - Integrators extend the TTL of a new rule's `ContextRuleData(id)` and `SignerData(id)` right after `add_context_rule`. | MITIGATED | NOTES §12.11 (tip, measured 444000 → 16970 stroops). `scripts/testnet/README.md`, "x402". |
| **DoS.2.R.2** - guard-check warns when fewer than 501 120 ledgers are left on rule entries and on recipient-guard's `AccountContext` entry. | MITIGATED | `tools/guard-check/check.mjs` `LOW_TTL`. Test "INFO: low TTL on the account's rule entries and on the recipient-guard entry". |
| **DoS.2.R.3** - Measure the fee of a payment in which recipient-guard's own entry is extended (entry below `TTL_THRESHOLD`), and compare it with the facilitator's ceiling. | OPEN | NOTES §12.13 measured 93073 stroops paid, of which 82383 rent for three entries together, below the 300 000 ceiling; recipient-guard's own share is not measured separately. |
| **DoS.3.R.1** - `MAX_RECIPIENTS = 20` is enforced at install (length before the duplicate loop) and in `add_recipient`. One bounded entry per `(account, rule)`. | MITIGATED | `src/contract.rs` `install`, `add_recipient`. Tests `t15_add_beyond_max_rejected`, `t15_start_list_beyond_max_rejected`, `t25_length_checked_before_duplicates`, `t30_add_when_full_rejected`. SPEC §3.2, §4. |
| **DoS.3.R.2** - `uninstall` is bounded: one `has`, one `remove`, no loop, no external call. So `try_uninstall` can never block `remove_policy` or `remove_context_rule`. | MITIGATED | `src/contract.rs` `uninstall`. Layer I: `t43_uninstall_is_recoverable`, `t43_remove_context_rule_after_direct_uninstall`. N-03. |
| **DoS.3.R.3** - A full list blocks new additions (3911) until the owner removes an entry. | ACCEPTED RISK | Design choice for bounded storage (SPEC §3.2). `t30_add_after_remove_when_full_allowed` shows the recovery. |
| **DoS.4.R.1** - `install` refuses non-`CallContract` rules (3902) and `CallContract(account \| recipient-guard)` (3914). `enforce` check 4 does not rely on `install`. | MITIGATED | `src/contract.rs` `install`. Tests `t22_install_on_default_rule_rejected`, `t22_install_on_create_contract_rule_rejected`, `t22_install_on_rule_targeting_account_rejected`, `t22_install_on_rule_targeting_policy_rejected`, `t19_enforce_on_default_rule_rejected`. N-15. |
| **DoS.4.R.2** - guard-check reports `GUARD_ON_ADMIN_RULE`, `NO_ADMIN_RULE` and `ADMIN_RULE_EXPIRES_SOON`. | MITIGATED | `tools/guard-check/check.mjs`, with tests. |
| **DoS.5.R.1** - Fail-closed: without an entry, `enforce` gives 3900 and no payment passes. | MITIGATED | Tests `t17_enforce_without_install_rejected`, `t12_calls_after_uninstall_rejected`. guard-check `GUARD_NOT_INSTALLED`, with a test. |
| **DoS.6.R.1** - recipient-guard emits no event in `enforce`. A rule with only recipient-guard passes x402 `exact` verify and settle. | MITIGATED | `t36_enforce_emits_no_event`. Testnet: rule 2 settle `ae547a3e…`, rule 1 `event_not_transfer` (NOTES §12.11). |
| **DoS.6.R.2** - guard-check reports `NOT_X402_COMPATIBLE`. | MITIGATED | `tools/guard-check/check.mjs`, with a test. |
| **DoS.6.R.3** - With several required signers there is currently no x402-compatible setup, because `simple_threshold` and `weighted_threshold` both emit events. | ACCEPTED RISK | NOTES §12.11 "Gevolgen". Depends on x402 or OZ changing. |
| **DoS.7.R.1** - The race is accepted. The failed transaction moves no funds; resubmitting with a fresh simulation succeeds. | ACCEPTED RISK | Same mechanism as for the data entry, which could already happen per account. Inherent to fees fixed at simulation time; the per-transaction rent stays small because of the daily top-ups (SPEC §4, "TTL van het contract zelf"). Not coverable as a unit test. |

### Elevation of privilege

| Treatment | Status | Evidence / reason |
| - | - | - |
| **Elevation.1.R.1** - The agent key is in no `Default`, `CallContract(recipient-guard)` or `CallContract(account)` rule. | ACCEPTED RISK | Hard integrator requirements, SPEC §2 req. 1-2 (N-01). recipient-guard cannot see the account's rules. |
| **Elevation.1.R.2** - Characterization tests prove the bypass and the safe case. | MITIGATED | Layer I: `t42_agent_key_in_rule_on_recipient_guard_bypasses_delay`, `t42_without_misconfigured_rule_rejected`. |
| **Elevation.1.R.3** - guard-check reports CRITICAL for each of the three cases. | MITIGATED | `tools/guard-check/check.mjs` `AGENT_IN_DEFAULT_RULE`, `AGENT_IN_GUARD_RULE`, `AGENT_IN_ACCOUNT_RULE`, with tests. On testnet a deliberately bad rule gave CRITICAL and exit 1 (txs `22e69756…`, `9d262a6a…`, NOTES §12.12). |
| **Elevation.1.R.4** - Layer-I characterization: with the agent key in a `CallContract(account)` rule, the agent can call `remove_policy(recipient-guard)` and then pay an unlisted address. | OPEN | No test covers this case. T07 only shows the agent fails **without** such a rule (`t07_agent_cannot_remove_policy_on_account`). |
| **Elevation.2.R.1** - `enforce` allows only `Context::Contract` on the rule's token, `fn_name == transfer`, three args and `from == smart_account`. | MITIGATED | `src/contract.rs` checks 4-8. Layer U: `t04_approve_rejected`, `t04_transfer_from_rejected`, `t04_burn_rejected`, `t05_other_token_rejected`, `t16_other_from_rejected`, `t19_create_contract_context_rejected`, `t19_create_contract_with_ctor_context_rejected`. Layer I: `t04_other_token_functions_rejected`. |
| **Elevation.2.R.2** - The account matches contexts on the contract address. Management calls on recipient-guard or on the account do not match `CallContract(token)` (3002), and a signer outside the selected rule is rejected (3016). | MITIGATED | Layer I: `t07_agent_cannot_manage_recipient_guard`, `t07_agent_cannot_remove_policy_on_account`, `t05_other_token_rejected_by_account`. SPEC §2 "Waarom de agent de beheerfuncties niet kan aanroepen" (N-02). |
| **Elevation.2.R.3** - An auth entry with one bad context is rejected as a whole. | MITIGATED | Layer I: `t39_multiple_contexts_in_one_auth_entry` (3906 for `[X, Y]`, 3002 for a context on another token). |
| **Elevation.2.R.4** - Property test against a reference model: `enforce` succeeds **iff** signers are non-empty, the entry exists, the call is `transfer` on the token with three args, `from == account`, `amount > 0`, `(to.address, to.id)` is listed and `ledger >= active_from`. Otherwise it fails with the code of the first failing check. | OPEN | Today covered by example tests (T01-T21) and cargo-mutants. |
| **Elevation.3.R.1** - The owner removes the agent rule or the agent key in the same transaction as `remove_policy`. | ACCEPTED RISK | SPEC §2 req. 6 (N-04). Layer I `t44_after_remove_policy_agent_is_unrestricted` characterizes the risk. guard-check `AGENT_RULE_WITHOUT_GUARD`, with a test. |
| **Elevation.4.R.1** - Every signer in the agent rule may pay. | ACCEPTED RISK | SPEC §2 req. 4 (N-05). Tests `t08_other_rule_signer_allowed`, `t08_two_signers_allowed`, layer I `t08_other_rule_signer_may_pay`. guard-check `MULTIPLE_SIGNERS`. |
| **Elevation.5.R.1** - Wallets show install/uninstall (with the full start list and delay), `remove_policy`, rule changes, and every address plus sub-ID, separately and readably. | ACCEPTED RISK | SPEC §2 "Waar de wachttijd tegen beschermt, en waar niet". `t13_reinstall_start_list_active` shows the start list is active at once. Owner keys must be protected more strongly than the agent key. |
| **Elevation.5.R.2** - The delay protects the `add_recipient` path, and removal works in both states in one call. guard-check flags a short delay. | MITIGATED | Tests `t28_add_with_auth_is_pending`, `t14_remove_pending_recipient_allowed`, `t14_removed_pending_recipient_rejected_after_delay`, `t31_remove_active_and_pending_allowed`. SPEC §3.5 decision on a single `remove_recipient`. guard-check `SHORT_DELAY`. |
| **Elevation.6.R.1** - No ceiling in v0.1. Combine with OZ `spending_limit` on the same rule; amount ≤ 0 is rejected. | ACCEPTED RISK | SPEC §1, §2, §7.5. Layer I `t41_together_with_spending_limit` (3221 above the limit, 3906 to an unlisted address). Tests `t06_amount_zero_rejected`, `t06_amount_negative_rejected`, `t06_amount_min_rejected`. |
| **Elevation.7.R.1** - Check 13: `sequence < active_from` → `RecipientPending` (3907). Removal deletes the entry, so a removed recipient gets 3906 even after its original delay. | MITIGATED | `src/contract.rs`. Tests `t02_recipient_pending_before_active_from`, `t02_recipient_active_at_active_from`, `t32_remove_one_ledger_before_active_from_is_pending`, `t32_remove_on_active_from_is_active`, `t14_removed_pending_recipient_rejected_after_delay`, `t29_readd_transfer_before_new_active_from_rejected`. Layer I: `t02_added_recipient_active_after_delay`. |
| **Elevation.7.R.2** - Property test on management sequences. After any sequence of add, remove and ledger advances: the list holds at most 20; every added recipient has `active_from = add_ledger + delay`; `remove_recipient` of a listed recipient always succeeds; a recipient is payable only from its latest `active_from`. | OPEN | Example tests only. |
| **Elevation.8.R.1** - Temporary agent access uses `valid_until` on the agent rule, which the account enforces. | MITIGATED | Layer I: `t40_expired_rule_rejected`. SPEC §1. guard-check `AGENT_RULE_EXPIRED`. |

---

## Did we do a good job?

**Has the data-flow diagram been referenced since it was created?**

It was made in this pass and used directly: every issue lists the flows it comes from, and the trust boundaries split the issues into contract issues (E2), account and host issues (E1 and E), and integrator or tooling issues (A-D). Nobody else has used it yet. Its first real reuse should be the design of v0.2 (pause) and v0.3 (ceiling).

**Did the STRIDE model uncover new design issues or concerns?**

Yes, a few that are not, or not explicitly, in SPEC:

- **Tamper.2 (pre-seeding).** Because `install` trusts `context_rule.id`, an entry can be created for a rule ID that does not exist yet. That should make a later `add_policy` fail with 3901. The impact is low (it needs the access of SPEC §2 req. 1 and can be recovered), but it is untested.
- **Tamper.6 (SEP-41 assumption).** SPEC says "the rule's token" but never states that the token must have SEP-41 `transfer(from, to, amount)` semantics.
- **Spoof.5 (guard-check spoofing).** Classifying policies by function name can hide an `UNCHECKED_SIGNERS` finding.
- **Repudiate.2.** Probing by a compromised agent through simulation is invisible to the owner. That was implicit in "monitoring is out of scope", but never written down.
- **N-01 for `CallContract(account)`.** The task text said this case allows a reinstall on recipient-guard. Directly it does not: the rule does not match contexts on recipient-guard. The agent gets there indirectly through the account's own management functions. SPEC §2 req. 1 and 2 already say this correctly.

Documentation that did not match the repo when this model was written (all four have since been updated):

- README.md "Status" says the layer-I integration tests do not exist yet. They do (`src/test/integration/`, SPEC §6, §7.2).
- SPEC §1 still lists the control tool as an out-of-scope idea for v0.4. It now exists in `tools/guard-check/`.
- NOTES §12.4 (Audit Readiness table) still says the integration tests and the data-flow diagram are missing.
- NOTES §7 still shows the workspace on `soroban-sdk` 29. It is superseded by "Beslissingen" (`=28.0.0`).

**Did the treatments adequately address the issues?**

- **Contract issues (E2):** every one has code plus a test, or is fail-closed. cargo-mutants found no surviving mutants.
- **Residual risk:** sits almost entirely in the account configuration (Elevation.1, 3, 4, Spoof.2, Tamper.2), which recipient-guard cannot see. Those are accepted as SPEC §2 hard requirements. guard-check now checks them from outside, but it is advisory and does not watch events.
- **Network-level behavior:** archival without a restore list is verified for the instance and code (12(b), 2026-12-08, NOTES §12.14) and OPEN for the `AccountContext` data entry (DoS.1.R.2). Rent of recipient-guard's own TTL extension and muxed G on testnet are OPEN. NOTES §12.13 measured that rent only together with the OZ entries.
- **Property and fuzz testing** is missing; the tests are all example-based.

**Have additional issues been found after the threat model?**

Yes, one. AUDIT-FINDINGS-MAP.md (rows 15 and 51) showed that recipient-guard never extended its own contract instance and WASM code. It was added to DoS.1 and fixed by DoS.1.R.3; the testnet and tooling parts remain open (items 12 and 13).

Open questions I could not settle from the repo:

- What exactly `enforce` receives for a `Delegated` signer in the CAP-71 delegate-back case. Taken from the OZ v0.8.0 audit text (N-08), not reproduced here.
- Whether OZ fee abstraction can work with the guarded token. SPEC §7.8 is our own deduction, with no source.
- Who pays restore rent in practice, and how a relayer or x402 facilitator handles an archived entry. Taken from CAP-66 and the docs (NOTES §11), not tested.
- Whether a future x402 version still rejects every non-`transfer` contract event. This decides whether Repudiate.1.R.2 can ever be revisited.
- Whether Scout reports anything beyond the expected `dynamic-storage` and `soroban-version`. Scout could not run (NOTES §12.9).
- Whether the OZ example contracts for `weighted_threshold` and `spending_limit` export the function names guard-check looks for (`tools/guard-check/README.md`).
- Behavior with tokens other than the SAC: only the SAC was tested, in the test host and on testnet.
- Whether OZ#998 has been merged since NOTES §6 was written. Not re-checked.

**Thoughts for next time**

- STRIDE per flow separated "what the contract enforces" from "what the integrator must guarantee" better than SPEC §2 does on its own. Keep the flow IDs stable, so future issues can point to them.
- Redo this model:
  - for v0.2 (pause);
  - for v0.3 (ceiling). Note OZ#908: amounts would be booked at authorization, not at execution. Also note that a ceiling must not emit an `enforce` event, or x402 breaks (NOTES §12.11);
  - on the upgrade to stellar-accounts 0.9 (new `EnforcedContext` events, SPEC §7.6).
- The OPEN items below should become tests before any external audit (SPEC §8).

---

## Open items for next sessions

Every OPEN treatment that needs a new test, property test or fuzz target. These tests are not written yet.

1. **Spoof.2.R.3** (layer I): a `Delegated` agent signer is rejected in the cases stellar-accounts 0.8.0 covers (`DelegatedSignerIsContextContract`). The test documents what `authenticated_signers` contains otherwise.
2. **Spoof.4.R.2** (testnet): a payment to a muxed G address `M…(X, n)` passes only when exactly `(X, Some(n))` is listed. `(X, None)` and `(X, Some(m≠n))` give 3906.
3. **Spoof.5.R.2** (guard-check unit test): a policy with an unknown WASM hash that exports `get_threshold` must not count as signer-checking, so `UNCHECKED_SIGNERS` is still reported.
4. **Tamper.2.R.2** (layer I): a direct `install` for a future rule ID makes the later `add_policy` for that ID fail with 3901. A direct `uninstall` restores normal installation.
5. **Tamper.4.R.3** (property test): random sequences of install, add, remove and uninstall on `(A, R)` never change the entry or the getter results of any other `(A', R')`.
6. **Tamper.5.R.2** (fuzz target): `enforce` with an arbitrary `Context` and `args`, and `install` with an arbitrary `Vec<Val>` start list, always end in success or a `RecipientGuardError` (3900-3914), never in a host trap.
7. **DoS.1.R.2** (testnet): with an archived recipient-guard entry, a transaction without a restore list fails with `ENTRY_ARCHIVED` and moves no funds. A simulated transaction restores the old list (listed passes, unlisted gives 3906).
8. **DoS.2.R.3** (testnet measurement): a payment whose recipient-guard entry is below `TTL_THRESHOLD` extends it to `TTL_EXTEND_TO`. The resulting fee is recorded and compared with the facilitator ceiling (300 000 stroops in `sa.mjs`). Measured on 2026-12-02 together with the OZ entries: 93073 stroops paid, 82383 of it rent (NOTES §12.13); recipient-guard's own share is not measured separately.
9. **Elevation.1.R.4** (layer I): with the agent key in a `CallContract(account)` rule, the agent can `remove_policy(recipient-guard)` and then pay an unlisted address. Without that rule, both fail (3002/3016).
10. **Elevation.2.R.4** (property test): `enforce` agrees with a reference model of SPEC §3.4. It succeeds iff all 13 conditions hold, and otherwise returns the code of the first failing check in SPEC order.
11. **Elevation.7.R.2** (property test): after any sequence of add, remove and ledger advances:
    - the list holds at most 20 entries;
    - each added recipient has `active_from = add_ledger + delay`;
    - removing a listed recipient always succeeds;
    - a recipient is payable only from its latest `active_from`.
12. **DoS.1.R.4** (testnet): recipient-guard's own instance and WASM code.
    - (a) Fresh deployment of the fixed contract: after the first `install` the instance and code TTL are ≥ `TTL_THRESHOLD`. A payment that crosses the threshold extends both, and its fee stays below the facilitator ceiling (300 000 stroops in `sa.mjs`).
    - (b) Archival: after the instance and code have archived, a simulated payment to a listed recipient still succeeds (auto-restore) and an unlisted one still gets 3906. A transaction without a restore list fails with `ENTRY_ARCHIVED` and moves no funds. Done on 2026-12-08 (testnet, rule 2, 0.1 XLM): the simulation to X succeeds with `archivedSorobanEntries` = guard instance and code, Y gets 3906, and tx `9801661f…` without a restore list failed with `entry_archived`, moving only the fee (NOTES §12.14).
    - For (b), use the **old** testnet guard `CCBI…UHP7`. It was deployed before this fix, so it never extends its own instance; it is expected to archive in early December 2026. Do not extend it and do not deploy over it before that test.
13. **DoS.1.R.5** (guard-check unit test): guard-check reports `LOW_TTL` when recipient-guard's contract instance or WASM code has fewer than `TTL_THRESHOLD` ledgers left. A healthy snapshot does not. This matters even with the fix, because an idle contract still archives. The same check could cover the smart account's own instance.
