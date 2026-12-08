# Audit findings map: recipient-guard

Internal review, not an external audit.

**Purpose.** This document checks findings from published Soroban audits against recipient-guard v0.1 (commit `73a4527`, updated for the TTL fix in `d169063`, `stellar-accounts = "=0.8.0"`, `soroban-sdk = "=28.0.0"`, testnet only). For every finding class it asks:

- does this kind of bug exist in our contract, or in the setup around it?
- if so, where is the evidence that we handle it?

It builds on [THREAT-MODEL.md](THREAT-MODEL.md) (IDs such as `Spoof.1`, open items 1-13) and on SPEC §2.

**How to read it:**

- `src/` = `contracts/recipient-guard/src/`.
- Test names are Rust test functions in `src/test/` and `src/test/integration/`.
- Source codes such as `[OZ-0.5]` are explained in "Sources".
- Findings are paraphrased in my own words. IDs and titles are as printed in the reports.

---

## Sources

### a. OpenZeppelin stellar-contracts audits

All eight are read in full. They are the PDFs in the `audits/` folder of the stellar-contracts repository at tag `v0.8.0`, converted with `pdftotext -layout`. The same PDFs are linked from https://github.com/OpenZeppelin/stellar-contracts/tree/v0.8.0/audits.

| Code | Title (as on the report) | Auditor | Date shown | Findings | Status |
|---|---|---|---|---|---|
| OZ-0.1 | Stellar Contracts Library 0.1.0-RC Audit | OpenZeppelin | 2025-02 | 15 | read |
| OZ-0.2 | Stellar Contracts Library v0.2.0 Audit | OpenZeppelin | – | 21 | read |
| OZ-0.3 | Stellar Contracts Library v0.3.0-rc.2 Audit | OpenZeppelin | 2025-06-04 to 06-18 | 37 | read |
| OZ-0.5 | Stellar Contracts Library v0.5.0 Audit | OpenZeppelin | 2025-10-28 | 30 | read |
| OZ-0.5R | Stellar Contracts Library v0.5.0 Re-Audit | OpenZeppelin | 2025-10-23 | 12 | read |
| OZ-0.6 | Stellar Contracts Library v0.6.0 Audit | OpenZeppelin | 2026-01-07 | 10 | read |
| OZ-0.7 | Stellar Contracts Library RC v0.7.0 Audit | OpenZeppelin | 2026-03-02 to 04-06 | 21 | read |
| OZ-0.8 | Stellar Contracts RC v0.8.0 Audit | OpenZeppelin | 2026-09-14 to 09-29 | 12 | read |

### b. SDF Audit Bank (https://stellar.org/audit-bank/projects)

- The catalogue has 77 entries over 7 pages, read through the site's own JSON endpoint.
- I picked the reports to open by topic: wallets, smart accounts, access control, delay or timelock, storage and TTL.
- Groups A to C were opened by helper agents working from my instructions. Each one downloaded and read the report itself and returned IDs, titles and severities. I spot-checked three titles against the downloaded text. The Crossmint report I read myself.

| Code | Project / report | Auditor | Date shown | URL actually read | Status |
|---|---|---|---|---|---|
| AB-VoltaZ | Volta Circuit, "Wallet – Smart Contract Security Assessment" | Zellic | 2026-01-30 | https://raw.githubusercontent.com/Zellic/publications/master/Volta%20Wallet%20-%20Zellic%20Audit%20Report.pdf | read (1 finding) |
| AB-VoltaO | Volta Circuit, "Security Audit Report – Volta Soroban Smart Contract v1.0" | Oak Security | 2025-11-19 | https://raw.githubusercontent.com/oak-security/audit-reports/main/Volta/2025-11-19%20Audit%20Report%20-%20Volta%20Soroban.pdf | read (10) |
| AB-Timelock | "Auditing Report – Stellar Timelock Contract" (57Blocks) | Veridise | 2024-08-06 | https://veridise.com/wp-content/uploads/2024/10/VAR_57_blocks_240709_timelock_contract.pdf | read (4) |
| AB-Registry | "Auditing Report – Scaffold Registry" (AhaLabs) | Veridise | 2025-09-26 (V3 2025-11-17) | https://veridise.com/wp-content/uploads/2025/12/VAR-AhaLabs-20250903-scaffold-stellar-v3.pdf | read (6) |
| AB-Trustless | Trustless Work Smart Escrow | Runtime Verification | 2025-11-07 | https://raw.githubusercontent.com/runtimeverification/publications/main/reports/smart-contracts/TrustLess_Work_audit_report.pdf (the listed amp. host does not resolve) | read (54) |
| AB-Spiko | Spiko, Stellar contracts | Halborn | 2025-09-16 to 09-18 | https://www.halborn.com/audits/spiko/stellar-contracts-879885 | read (5) |
| AB-TokenOps | TokenOps vesting | Runtime Verification | 2025-03-31 | https://raw.githubusercontent.com/runtimeverification/publications/main/reports/smart-contracts/TokenOps.pdf (amp. host does not resolve) | read (10) |
| AB-Alula | Alula lending | Halborn | 2025-12-30 to 2026-02-05 | https://www.halborn.com/audits/alula-finance/smart-contracts-cd8f6d | read (32) |
| AB-HOT | HOT Bridge (NEAR bridge, MPC SDK, Stellar Locker) | Veridise | 2025-09-01 | https://veridise.com/wp-content/uploads/2025/10/VAR_Stellar_250715_HOT_DAO-V2.pdf | read (21) |
| AB-Peridot | Peridot Protocol, Smart Contract Assessment | Halborn | 2026-03-09 to 04-09 | https://www.halborn.com/audits/peridot-protocol/smart-contract-assessment-e9c4bc | read (67) |
| AB-Reflector | Reflector V3 | Code4rena | 2026-02-02 | https://code4rena.com/reports/2025-10-reflector-v3 | read (6 + 5 QA) |
| AB-Untangled | Untangled vaults | Veridise | 2025-05-22 | https://veridise.com/wp-content/uploads/2025/07/VAR-Untangled-250508-vaults-V2.pdf | read (9) |
| AB-Broker | StellarBroker router | Runtime Verification | 2025-04-28 | https://raw.githubusercontent.com/runtimeverification/publications/main/reports/smart-contracts/StellarBroker_report.pdf (amp. host does not resolve) | read (5) |
| AB-OctoLend | OctoLend (Untangled) | Runtime Verification | 2026-03-20 | https://raw.githubusercontent.com/runtimeverification/publications/main/reports/smart-contracts/OctoLend.pdf | read (17) |
| AB-Crossmint | Crossmint, Non-Custodial Signer Solution | Halborn | 2025-08 | https://www.halborn.com/audits/crossmint/non-custodial-signer-solution-d1f847 | read (26, all off-chain web/SDK) |
| – | Soroban Governor | OtterSec | 2024-06-18 | https://ottersec.notion.site/Soroban-Governor-8ee2b53c779446af861bb78e075a43e6 | **not read**: Notion page needs JavaScript |
| – | Rivool Finance | Halborn | 2026-02-12 | https://www.halborn.com/portal/reports/smart-contract-assessment-dd05dc | **not read**: login wall |
| – | ROZO – One Tap to Pay | Hacken | 2026-03-30 | https://hacken.io/audits/rozo/sca-rozo-sdf-audit-mar2026/ | **not read** directly: Cloudflare challenge / HTTP 403. Two of its findings were read through the Security Portal (below). |
| – | SocketFi: Smart Wallet Infra on Stellar | Veridise | – | no report link in the Audit Bank catalogue | **not read** |

The other 58 catalogue entries were **not opened**. They are DeFi, AMM, lending, oracle, bridge or RWA projects, and nothing in their titles points at smart accounts or authorization policies. They are listed here so that "not read" is explicit:

- Matrixdock XAUm, Reyts, Spectra, Team Finance, Rubic, EquitX, Verseprop;
- DeFa, Arculus x Stellar, zkCrossDEX, Normal, Aquarius (four entries), GrantPicks, Axelar;
- Blend (three Certora entries), DeFindex, Estrela (two), OrbitCDP, ClickPesa, Wombat, Reflector (Certora v1, OtterSec), Balanced;
- BondHive, Pelago, Soroswap (RV, OtterSec), Soroban Examples, Phoenix (two), Huma, Slender, HiYield;
- FxDAO, Tricorn, Excellar, LINK IO, Cables, an unnamed OtterSec record, Chainlink Oracles Relayer, Band Protocol, Allbridge Core;
- XycLoans, Comet, State Street (two), VIA Labs, Wirex Pay, Stellar Attestation Service, Centiiv, Merkl, Templar.

Some of their findings did reach this map through the Security Portal.

### c. Stellar Security Portal

| Code | Source | Status |
|---|---|---|
| SSP | https://stellarsecurityportal.com. Public API `api/v1/vulnerabilities`, as documented in the source repo https://github.com/inferara/soroban-security-portal (`VulnerabilitiesController`). The database holds 954 findings. | **read**: all 222 findings tagged "Access Control" and all 94 tagged "Storage", titles and descriptions. Each row cites the portal entry as `SSP#id` with its original report. |
| – | https://github.com/inferara/soroban-security-portal | read: this is the portal application (C# API, UI). It contains no separate knowledge-base text beyond the database behind the API. |

---

## Map

**Class** is one of: auth, storage/TTL, arithmetic, input validation, DoS, upgrade/admin, events, other.

**Applies to recipient-guard?**

- **Yes**: the class of bug is relevant to recipient-guard or to its required setup.
- **No**: the same kind of code exists but is built differently.
- **N/A**: the mechanism does not exist in recipient-guard.

### OpenZeppelin (smart account and policy code)

| # | Source | Finding | Class | Applies? | Evidence |
|---|---|---|---|---|---|
| 1 | OZ-0.5 H-02 | The spending-limit policy ignored `authenticated_signers`, so a rule with signers plus that policy authorized calls with no valid signature. | auth | Yes: same trap for every policy (OZ#975). | `Policy::enforce` check 2 (`NoSigners` 3903); `t08_empty_signers_rejected`, `t08_no_signature_rejected_by_recipient_guard_alone`; THREAT-MODEL Spoof.1 |
| 2 | OZ-0.5 H-03 | A rule could end up with no signers and no policies after removals, and then matched everything. | auth | Yes, indirectly: after `remove_policy(recipient-guard)` the agent rule falls back to the plain signer check. | `t44_after_remove_policy_agent_is_unrestricted`; SPEC §2 req. 6 (N-04); guard-check `AGENT_RULE_WITHOUT_GUARD`; Elevation.3 |
| 3 | OZ-0.5 C-03 | Verifiers accepted non-canonical key bytes, so one key could count as several signers. | auth | N/A: verifier code; recipient-guard never parses keys and needs only one signer. | SPEC §2 req. 3 (External ed25519); OZ fix in `canonicalize_key` |
| 4 | OZ-0.5 M-05 | A policy is not told when the rule's signer set changes. | auth | Yes: a signer added later can pay. | SPEC §2 req. 4 (N-05); `t08_other_rule_signer_allowed`, `t08_other_rule_signer_may_pay`; Elevation.4 |
| 5 | OZ-0.5 M-08 | No limit and no dedup on rules, so one signer can sit in many rules and many rules can be iterated. | DoS | Yes (configuration): the agent key may only be in the agent rule. | SPEC §2 req. 2; guard-check `AGENT_IN_*`, `AGENT_RULE_WITHOUT_GUARD` |
| 6 | OZ-0.5 M-09 | The spending history list was unbounded and iterated on every enforce. | DoS | Yes (same pattern) | `MAX_RECIPIENTS = 20` at install and add; `t15_add_beyond_max_rejected`, `t15_start_list_beyond_max_rejected`, `t25_length_checked_before_duplicates`; DoS.3 |
| 7 | OZ-0.5 H-01 | Two entries that together meant "module registered" had different TTL refresh paths. One archived, which allowed duplicates and blocked removal. | storage/TTL | Yes (pattern): avoided by design. | One entry per `(account, rule)`, one TTL (SPEC §4; `src/contract.rs` `key`, `save`); `t37_ttl_extended_by_enforce_and_management` |
| 8 | OZ-0.5 L-02 | Events named what changed but not who did it. | events | Yes, partly: our events carry `smart_account` and `context_rule_id`, not the signer. | `src/events.rs`; the signer is in the transaction envelope (Repudiate.3.R.1); accepted |
| 9 | OZ-0.5 L-06 | The account accepts more signatures than the threshold needs. | auth | Yes: recipient-guard needs at least one and has no upper bound. | `t08_two_signers_allowed`; SPEC §2 "Lege signerset" (N-06) |
| 10 | OZ-0.5 M-11 | An Ed25519 claim verifier pre-hashed with keccak, which is non-standard. | auth | N/A: no signature verification in recipient-guard. The OZ account signs a sha256 digest. | `smoke_signing_raw_payload_rejected` |
| 11 | OZ-0.5 L-05 | A slice-length check allowed short input, which then panicked. | input validation | Yes (pattern): decoding must never trap. | `src/contract.rs` `arg()`, `try_iter` in `install`; `t20_*`, `t25_malformed_start_list_element_rejected`; fuzz = THREAT-MODEL open item 6 |
| 12 | OZ-0.5R H-01 | A finite rule-ID counter could run out and lock the account. | DoS | Yes, indirectly: we rely on IDs never being reused (0.8.0 has no cap). | SPEC §4; `t45_rule_ids_not_reused`; N-07 |
| 13 | OZ-0.5R H-02 | Removing a key from one registry left a dangling topic link behind. | storage/TTL | Yes (pattern): an orphan entry after a swallowed `uninstall`. | `t43_uninstall_is_recoverable` (detects `PolicyRemoved` without `RecipientGuardUninstalled`); SPEC §5 "Monitoring" (N-16) |
| 14 | OZ-0.5R L-01 | Signature verifiers always returned `true` and relied on a host trap. | auth | N/A: verifier code. | NOTES §12.8 point 4; `smoke_wrong_key_rejected` |
| 15 | OZ-0.1 L-04 | Instance TTL was only extended on some operations, so a contract in use could still archive. | storage/TTL | **Yes**: recipient-guard extended its data entry on every use, but never its own contract instance or WASM code. Fixed: it now extends both. | data entry: `t37_ttl_extended_by_*`; contract: `src/contract.rs` `extend_ttl` + T47 (`t47_*`); remaining: new items 12, 13 |
| 16 | OZ-0.1 L-03 | Zero-amount transfers were impossible. | input validation | Yes (deliberate): we reject 0. | Check 10 → 3905; `t06_amount_zero_rejected` |
| 17 | OZ-0.1 L-05 | A helper missed the negative-amount check. | arithmetic | Yes | `t06_amount_negative_rejected`, `t06_amount_min_rejected` |
| 18 | OZ-0.2 H-01 | A TTL value computed as `live_until - sequence` underflowed. | arithmetic | Yes (pattern) | `checked_add` in `add_recipient` → 3913, `t34_add_overflow_rejected`; TTL values are constants (`src/types.rs`); `overflow-checks = true` |
| 19 | OZ-0.2 L-01, L-02 | Upgrade and migration access control was implicit. | upgrade/admin | N/A: no upgrade or admin function. | SPEC §1 |
| 20 | OZ-0.3 H-01 | A role macro checked a role without `require_auth`, separating authentication from authorization. | auth | Yes (pattern) | `smart_account.require_auth()` first in every state-changing function; `t11_*`, `t18_*`, `t27_*`, `t28_add_without_auth_rejected`, `t31_remove_without_auth_rejected`; Spoof.3 |
| 21 | OZ-0.3 N-04 | Admin role transfer had no enforced delay. | upgrade/admin | Yes (analogue): only `add_recipient` is delayed; install and uninstall take effect at once. | SPEC §2 "Waar de wachttijd tegen beschermt"; Elevation.5 (accepted risk) |
| 22 | OZ-0.3 M-04, L-12, N-12 | Inconsistent TTL handling: extending on a failed path, extending missing values, or extending right before a revert. | storage/TTL | Yes (pattern) | `load()` does not extend; extension happens only after all checks pass (`src/contract.rs` comment); T37 checks the success path only |
| 23 | OZ-0.3 L-05 | A TTL above the network maximum made the call panic (temporary entries). | storage/TTL | Yes (low): fixed `TTL_EXTEND_TO = 518 400` on a persistent entry. | `src/types.rs`; NOTES §12.10 (testnet entry extended to about 518 400) |
| 24 | OZ-0.3 M-01 | The blocklist checked `transfer` but not the `transfer_from` spender path. | auth | Yes (analogue: an alternative path around the list). | Only `transfer` passes; `t04_transfer_from_rejected`, `t04_approve_rejected`, `t04_burn_rejected`, `t04_other_token_functions_rejected`; Elevation.2 |
| 25 | OZ-0.3 N-08 | One error code covered several unrelated causes. | other | Yes: `NotAllowed` (3904) covers eight causes. | SPEC §5 table. Accepted: security outcomes have their own codes (3903, 3905-3907) |
| 26 | OZ-0.6 M-01 | Fee collection could be split from the authorization that should cover it. | auth | Yes, indirectly: fee abstraction needs `approve`, which we reject. | `t04_approve_rejected`; SPEC §7.8 (N-12) |
| 27 | OZ-0.6 L-03 | `collect_fee` did not exclude the contract itself as `user`. | input validation | Yes (analogue) | Check 8 `from == smart_account`; `t16_other_from_rejected`, `t16_muxed_from_rejected` |
| 28 | OZ-0.7 H-01 | `context_rule_ids` were not signed, so a weaker rule could be picked after signing. | auth | Yes (account level) | OZ `AuthDigestPreimage`; `smoke_signing_raw_payload_rejected`; Tamper.1 |
| 29 | OZ-0.7 M-06 | Verifier calls ran before checking that signers belong to the selected rules. | auth | N/A: account code, fixed in 0.8.0 (3016 before verify). | `t07_agent_cannot_manage_recipient_guard` (3016 path) |
| 30 | OZ-0.7 L-04 | The spending-limit policy could be installed on a Default rule. | auth | Yes | `install` → 3902; `t22_install_on_default_rule_rejected`, `t19_enforce_on_default_rule_rejected` |
| 31 | OZ-0.7 L-06 | A negative amount bypassed the spending limit. | arithmetic | Yes | Check 10; `t06_amount_negative_rejected` |
| 32 | OZ-0.7 N-01 | The trait docs gave no auth guidance for `install` and `uninstall`. | auth | Yes | `require_auth` in both; `t27_install_without_account_auth_rejected`, `t12_uninstall_without_account_auth_rejected` |
| 33 | OZ-0.7 N-02, OZ-0.8 L-02 | Misleading docs, among them that `try_uninstall` is best-effort. | other | Yes | Bounded `uninstall`; `t43_uninstall_is_recoverable`, `t43_remove_context_rule_after_direct_uninstall`; N-03 |
| 34 | OZ-0.7 trust assumptions | `CallContract` matches on address only, so rules that target a policy must be stricter than the policy. | auth | Yes | SPEC §2 req. 1 (N-01); `t42_agent_key_in_rule_on_recipient_guard_bypasses_delay`; guard-check CRITICAL; Elevation.1 |
| 35 | OZ-0.7 L-03 | The `transfer_from` event payload did not match SEP-41 (`to_muxed_id`). | events | N/A: recipient-guard reads no events. | – |
| 36 | OZ-0.8 CR-01 | A Delegated signer passes without keys when the delegate is the direct caller. | auth | Yes | SPEC §2 req. 3 (N-08); guard-check `DELEGATED_SIGNER`; Spoof.2; test = THREAT-MODEL open item 1 |
| 37 | OZ-0.8 trust "shared storage keyspace" | `#[contracttype]` keys carry no enum name, so modules in one contract can collide. | storage/TTL | Yes (low): our own contract, but the key name matches the OZ policies. | SPEC §4 (`AccountContext` note) |
| 38 | OZ-0.8 trust "smart account rule set" | An account can be left with no valid rule and is then locked forever. | DoS | Yes | `install` refuses admin targets (3914); `t22_install_on_rule_targeting_account_rejected`; guard-check `NO_ADMIN_RULE`; DoS.4 |
| 39 | OZ-0.8 N-01 | Swap-and-pop removal split the lifetimes of two related entries. | storage/TTL | Yes (pattern, as row 7) | Single entry, no paired keys (SPEC §4) |
| 40 | OZ-0.8 L-01 | Dependencies were not pinned or gated. | other | Yes | `Cargo.toml` `soroban-sdk = "=28.0.0"`, `stellar-accounts = "=0.8.0"`; exact npm pins in `scripts/testnet` and `tools/guard-check` |

### SDF Audit Bank reports

| # | Source | Finding | Class | Applies? | Evidence |
|---|---|---|---|---|---|
| 41 | AB-VoltaZ 3.1 | Proposal validation checked that a target exists, not that it can be called. | input validation | N/A: no external calls. | – |
| 42 | AB-VoltaO 3 | Proposals in temporary storage silently vanished after a week without votes. | storage/TTL | Yes (pattern): persistent storage only; an archived entry comes back with its old content. | SPEC §4; `t37_expired_entry_keeps_list` |
| 43 | AB-VoltaO 4 | The TTL threshold was computed by subtracting a year from `max_ttl`. It underflowed, so TTLs were never extended. | storage/TTL | Yes (pattern) | Constants `TTL_THRESHOLD < TTL_EXTEND_TO` (`src/types.rs`); cargo-mutants on these constants is caught by T37 (NOTES §12.9) |
| 44 | AB-VoltaO 2 | Some proposal kinds could be empty or have no effect, because they were not pre-validated. | input validation | Yes (analogue) | `install` validates delay, length and duplicates (`t23_*`, `t24_*`, `t25_*`); `add_recipient` rejects duplicates (`t28_add_pending_recipient_rejected`) |
| 45 | AB-VoltaO 9 | A config change silently invalidated pending proposals, with no event. | events | Yes (analogue): a reinstall drops pending recipients. | One `RecipientGuardUninstalled` event (`t36_uninstall_event`); `t13_old_recipients_gone_after_reinstall` |
| 46 | AB-VoltaO 10 | An unauthorized caller got an unrelated error variant. | auth | Yes (pattern) | Exact codes and order tested (`t21_*`, `t33_add_auth_checked_before_not_installed`) |
| 47 | AB-Timelock 002 | Delay bounds were checked at init but not in the update path. | input validation | Yes | Delay 1..=518 400 at install (`t24_*`); there is no update path (SPEC §1) |
| 48 | AB-Timelock 003 | The account cap was enforced only at init, not when granting later. | input validation | Yes | `MAX_RECIPIENTS` in both `install` and `add_recipient` (`t15_start_list_beyond_max_rejected`, `t15_add_beyond_max_rejected`) |
| 49 | AB-Timelock 004 | The function name of a self-targeting operation was not validated. | input validation | Yes (analogue) | Check 6 `fn_name == transfer`; `t04_*` |
| 50 | AB-Timelock 001 | The owner role could not be given up without losing admin functions. | upgrade/admin | N/A: no admin. | SPEC §1 |
| 51 | AB-Registry 003 | Storage TTLs were never extended. | storage/TTL | **Yes**: the data entry was extended, the contract instance and code were not. Fixed. | data: `t37_*`; contract: `src/contract.rs` `extend_ttl` + T47 (`t47_*`); remaining: new items 12, 13 |
| 52 | AB-Registry 005 | Records were keyed by name and version without the publisher, so a slot could be taken first. | auth | Yes (analogue) | Key includes `smart_account` and needs its auth (`t11_manage_other_account_list_rejected`). Pre-seeding by an account-authorized party = Tamper.2, THREAT-MODEL open item 4 |
| 53 | AB-Registry 001, 002 | "Latest version" relied on `Map` key order (string sort, not semver). | other | No: recipient-guard only does exact key lookups and never relies on order. | `src/contract.rs` `enforce` check 12 |
| 54 | AB-Trustless A04 | The update path wrote state without the checks done at init. | input validation | Yes (analogue) | No update path; `add_recipient` repeats the cap and duplicate checks (row 48) |
| 55 | AB-Trustless A05 | The platform could change escrow terms just before the user's funding landed; the funder had not signed over the state. | auth | Yes, partly: the owner can change the list between the agent's simulation and its submission. That only turns the payment into a failure (fail-closed). | `enforce` reads current state; `t14_removed_pending_recipient_rejected_after_delay` |
| 56 | AB-Trustless A06; AB-TokenOps A5; AB-OctoLend A1, A6; AB-Alula 20 | Signed `i128` amounts were not checked for sign, so negative amounts caused theft, lock-ups or unauthorized balance changes. | arithmetic | Yes | Check 10 `amount > 0` → 3905; `t06_amount_zero_rejected`, `t06_amount_negative_rejected`, `t06_amount_min_rejected` |
| 57 | AB-Trustless B09; AB-TokenOps B2 | Ledger entries were never TTL-extended. | storage/TTL | **Yes**, for the instance and code (see row 51). Fixed. | contract: `src/contract.rs` `extend_ttl` + T47 (`t47_*`); remaining: new items 12, 13 |
| 58 | AB-Spiko 3; AB-Alula 28 | Zero-amount or empty operations still changed state and emitted events. | input validation | Yes | Amount 0 → 3905 before any write (`t21_amount_checked_before_recipient`); `enforce` writes only the TTL |
| 59 | AB-Spiko 2, 4 | The admin could renounce and leave no admin; init lived outside the constructor. | upgrade/admin | N/A: no admin and no initializer. | SPEC §1 |
| 60 | AB-TokenOps A3 | The admin check tested presence in a map, not its value, so revoked admins kept access. | auth | Yes (analogue: listed means present) | `remove_recipient` deletes the map entry instead of setting a flag; `t31_remove_active_and_pending_allowed` (3906 afterwards), `t14_removed_pending_recipient_rejected_after_delay` |
| 61 | AB-TokenOps B5; AB-Alula 22 | A batch or config loop had no bound and could exceed the budget. | DoS | Yes (pattern) | The only loop (`install`) is bounded by the length check before it (`t25_length_checked_before_duplicates`) |
| 62 | AB-Alula 4; AB-Reflector H-01 | A state-changing setter had no authorization check. | auth | Yes (pattern) | `require_auth` on every state-changing function (row 20); Spoof.3 |
| 63 | AB-Alula 7 | A flash loan could be started against any receiver without its consent. | auth | N/A: no callbacks or external calls. | – |
| 64 | AB-Alula 31 | State-changing operations emitted no events. | events | Yes | Every management call emits an event (`t36_install_event`, `t36_add_event`, `t36_remove_event`, `t36_uninstall_event`). `enforce` deliberately emits none (Repudiate.1.R.2) |
| 65 | AB-HOT Locker 004 | `extend_ttl` threshold and extend-to arguments were swapped. | storage/TTL | Yes (pattern) | `extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO)` in `src/contract.rs`; `t37_ttl_extended_by_enforce_and_management`, `t37_ttl_extended_by_getters` |
| 66 | AB-HOT Locker 001; Bridge 003 | Signed messages had no domain separation, and nonces had no freshness check. | auth | N/A: recipient-guard verifies no signatures; replay protection is the host's nonce. | – |
| 67 | AB-HOT Locker 002; AB-Peridot 48 | Owner or admin change was single-step. | upgrade/admin | N/A: no owner role in the contract. | SPEC §1 |
| 68 | AB-Peridot 1, 35, 50 | Configuration keys were never TTL-bumped, and TTL constants were low (about 11.6 days). | storage/TTL | **Yes**, for the instance and code. Fixed; both use the 29/30-day constants of the data entry. | data: `src/types.rs`, `t37_*`; contract: `src/contract.rs` `extend_ttl` + T47 (`t47_*`); remaining: new items 12, 13 |
| 69 | AB-Peridot 54 | After the init-flag entries archived, the contract could be initialized again. | storage/TTL | Yes (analogue: an archived entry for `(A, R)` must never be recreated empty or reinstalled). | SPEC §4 (CAP-66: archived entries are restored, not recreated); test host only (`t37_expired_entry_keeps_list`); network: **OPEN** (new item 14) |
| 70 | AB-Peridot 28; AB-OctoLend A10 | Unbounded data in instance storage could exceed entry limits and brick the account. | DoS | Yes (pattern) | Persistent storage per `(account, rule)`, at most 20 recipients (SPEC §4); `t15_*` |
| 71 | AB-Peridot 34 | A smart-account auth policy applied only when the function name was exactly `borrow`, so other functions bypassed it (deny-list thinking). | auth | **Yes**, the closest match to our design. | recipient-guard is an allow-list: only `transfer` on the rule's token passes, everything else gives 3904 (checks 4-7); `t04_approve_rejected`, `t04_transfer_from_rejected`, `t04_burn_rejected`, `t19_*`. Any-function property test = THREAT-MODEL open item 10 |
| 72 | AB-Peridot 43 | A nested `require_auth` was not covered by the signed outer call, so account creation always failed. | auth | Yes (verified): the account is the direct caller of `install`. | NOTES §12.8 point 5; `t46_real_install_via_admin_rule` |
| 73 | AB-Peridot 57 | Duplicate signature entries were each counted toward the threshold. | auth | No: recipient-guard counts no signers beyond "at least one", and OZ `AuthPayload.signers` is a `Map`. | SPEC §2 "Lege signerset" |
| 74 | AB-Peridot 16 | Amounts computed from live state no longer matched auth entries signed in advance. | auth | Yes (low): the agent signs exact args; recipient-guard state only changes through owner actions. | NOTES §12.11 (x402 expiry window) |
| 75 | AB-Peridot 66 | `require_auth` came after input validation; a test-mode admin bypass existed. | auth | Yes (pattern) | Auth first: `t21_auth_checked_before_empty_signers`, `t33_add_auth_checked_before_not_installed`; no test-only code paths in `src/contract.rs` |
| 76 | AB-Peridot 49, 52; AB-Reflector QA04 | Upgrades and WASM hash changes took effect immediately, with no timelock. | upgrade/admin | N/A: immutable contract. | SPEC §1 |
| 77 | AB-Reflector M-02 | Two parallel vectors drifted apart, so `extend_ttl` panicked on an index. | storage/TTL | No: one key, constant TTL values. | `src/contract.rs` `extend_ttl` |
| 78 | AB-Reflector QA02 | Off-by-one in a TTL threshold comparison. | storage/TTL | Yes (pattern): delegated to the host's `extend_ttl`. | `t37_ttl_extended_by_*` (TTL ≥ `TTL_THRESHOLD` after use) |
| 79 | AB-Untangled 007 | A too-small integer type capped a value, so updates stalled. | arithmetic | Yes (pattern): `active_from` is a `u32` ledger. | `checked_add` → 3913; `t34_add_overflow_rejected` |
| 80 | AB-Broker A1 | Caller-supplied pool addresses were trusted, so a fake pool drained fees. | input validation | Yes (analogue) | The token comes from the rule, and the context must target it (check 5); `t05_other_token_rejected`, `t05_other_token_rejected_by_account` |
| 81 | AB-Crossmint (26 findings) | Off-chain web and SDK issues: postMessage origin, secrets, CSP, key storage in the browser. | other | N/A: off-chain signer infrastructure, no Soroban contract. | – |

### Stellar Security Portal (reports not opened directly)

| # | Source | Finding | Class | Applies? | Evidence |
|---|---|---|---|---|---|
| 82 | SSP#1095 (Moonlight core, Runtime Verification) | A custom `__check_auth` skips contexts without arguments. An early return there would have skipped later contexts too. | auth | Yes (analogue) | `enforce` runs once per context; a bad context rejects the whole entry (`t39_multiple_contexts_in_one_auth_entry`); wrong arg count → 3904 (`t20_two_args_rejected`) |
| 83 | SSP#1096 (Moonlight core, RV) | P256 signatures checked in `__check_auth` had no replay protection. | auth | N/A: no signature checks in recipient-guard; host nonces protect auth entries. | – |
| 84 | SSP#1099 (Moonlight core, RV) | Enable and disable functions emitted events but wrote no state. | events | No: every event in recipient-guard follows a state write. | `t36_*` |
| 85 | SSP#458 (Axelar, OtterSec) | An event carrying a large payload could exceed the event size limit and block the call. | events | Yes, low: `RecipientGuardInstalled` carries the start list, at most 20 fixed-size entries; no `Context` in events (OZ#852). | `t25_max_unique_recipients_allowed` (install with 20 publishes the event); SPEC §5 |
| 86 | SSP#14 (Aquarius AMM, Certora) | An admin fee-change delay was meaningless because the admin could upgrade the contract instantly. | upgrade/admin | Yes (analogue): our delay is bypassed by `uninstall` + `install`, or by `remove_policy`. | SPEC §2 "Waar de wachttijd tegen beschermt"; Elevation.5 (accepted risk, wallet must display); no upgrade function (SPEC §1) |
| 87 | SSP#563 (GrantPicks, Veridise) | A batch function skipped the allow/block list checks that the single function did. | auth | Yes (analogue) | Every payment context reaches `enforce` (the account calls it per context); batching within one entry is covered by `t39_multiple_contexts_in_one_auth_entry` |
| 88 | SSP#621 (EquitX, RV) | Delegated spending required signatures from both owner and spender. | auth | N/A: `transfer_from` is rejected. | `t04_transfer_from_rejected` |
| 89 | SSP#292 (Tricorn Bridge, Coinspect) | A nonce map in instance storage grew without bound. | DoS | Yes (pattern) | Bounded persistent `Map` (row 70) |
| 90 | SSP#44 (Band Protocol, RV) | Calls always failed when the TTL setting equalled the network's `max_entry_ttl`. | storage/TTL | Yes (low) | Constant 518 400; extension worked on testnet (NOTES §12.10) |
| 91 | SSP#729, #728 (ROZO, Hacken) | No instance TTL extension, and no persistent TTL extension on memo mappings. | storage/TTL | **Yes** (same as row 51). Fixed. | contract: `src/contract.rs` `extend_ttl` + T47 (`t47_*`); remaining: new items 12, 13 |

### Skipped findings per source

These findings are not mapped: DeFi math, token, NFT, RWA, vault, governance, oracle or off-chain topics with no possible link to a recipient allowlist policy.

| Source | Total | Mapped | Skipped |
|---|---|---|---|
| OZ-0.1 | 15 | 3 | 12 |
| OZ-0.2 | 21 | 3 | 18 |
| OZ-0.3 | 37 | 8 | 29 |
| OZ-0.5 | 30 | 11 | 19 |
| OZ-0.5R | 12 | 3 | 9 |
| OZ-0.6 | 10 | 2 | 8 |
| OZ-0.7 | 21 | 7 (+ trust assumptions) | 14 |
| OZ-0.8 | 12 | 4 (+ 2 trust assumptions) | 8 |
| AB-VoltaZ | 1 | 1 | 0 |
| AB-VoltaO | 10 | 5 | 5 |
| AB-Timelock | 4 | 4 | 0 |
| AB-Registry | 6 | 4 | 2 |
| AB-Trustless | 54 | 4 | 50 (33 of them off-chain backend) |
| AB-Spiko | 5 | 3 | 2 |
| AB-TokenOps | 10 | 4 | 6 |
| AB-Alula | 32 | 6 | 26 (mostly DeFi math) |
| AB-HOT | 21 | 4 | 17 |
| AB-Peridot | 67 | 13 | 54 (30 DeFi math) |
| AB-Reflector | 11 | 4 | 7 |
| AB-Untangled | 9 | 1 | 8 |
| AB-Broker | 5 | 1 | 4 |
| AB-OctoLend | 17 | 3 | 14 |
| AB-Crossmint | 26 | 0 (one N/A row) | 26 (off-chain) |
| SSP | 316 scanned (222 access control, 94 storage) | 11 entries from reports not opened directly | the rest duplicate reports above or have no link |

---

## New open items

These are OPEN rows that were not in THREAT-MODEL.md's list (items 1-11) when this map was written. Numbering continues from 12. Items 12 and 13 have since been added to THREAT-MODEL.md; item 14 is only here. Not written yet.

12. **Instance and code TTL on testnet (rows 15, 51, 57, 68, 91).** The contract side is fixed: every successful call now extends the instance and WASM code (`src/contract.rs` `extend_ttl`, SPEC §4, T47). What remains needs the network. Before the fix the guard instance on testnet had about 120 000 ledgers left; I saw this in a read-only footprint dump on 2026-11-30 during the x402 work, and it is not recorded in NOTES.
    - (a) Fresh deployment of the fixed contract. Invariant to test: after the first `install` the instance and code TTL are ≥ `TTL_THRESHOLD`; a payment that crosses the threshold extends both, and its fee stays below the facilitator ceiling.
    - (b) Archival. Invariant to test: after the instance and code have archived, a simulated payment to a listed recipient still succeeds (auto-restore) and an unlisted one still gets 3906. A transaction without a restore list fails with `ENTRY_ARCHIVED` and moves no funds. Done on 2026-12-08 (testnet, rule 2, 0.1 XLM): the simulation to X succeeds with `archivedSorobanEntries` = guard instance and code, Y gets 3906, and tx `9801661f…` without a restore list failed with `entry_archived`, moving only the fee (NOTES §12.14).
    - For (b), use the **old** testnet guard `CCBI…UHP7`. It was deployed before the fix and is immutable, so it never extends its own instance; it is expected to archive in early December 2026. Do not extend it and do not deploy over it before that test.
13. **guard-check: instance and code TTL of recipient-guard (same rows, unit test).** guard-check should report `LOW_TTL` when recipient-guard's contract instance or WASM code has fewer than `TTL_THRESHOLD` ledgers left.
    - Invariant to test: a snapshot with a low instance or code TTL produces that finding; a healthy one does not.
    - Still needed after the fix: an idle contract archives anyway.
    - The same check could cover the smart account's own instance (it also had about 120 000 ledgers left on testnet).
14. **No re-creation of an archived entry (row 69; testnet).** With the `AccountContext(A, R)` entry archived, a direct `install` for `(A, R)` must never produce a fresh entry or a new start list.
    - Invariant to test: it either fails with `ENTRY_ARCHIVED` (no restore list) or, after restore, with `AlreadyInstalled` (3901), and the old list is unchanged.

Other rows back items that THREAT-MODEL.md already lists, so they are not repeated here: row 36 → item 1, row 52 → item 4, row 11 → item 6, rows 42 and 69 → item 7, row 71 → item 10.
