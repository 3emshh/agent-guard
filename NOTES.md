# NOTES: OpenZeppelin smart accounts op Stellar

Onderzoek van 2026-11-29, gedaan voordat we aan `recipient-guard` bouwen. Hier staat geen ontwerp in, alleen wat de broncode en documentatie zeggen.

## Bronnen en notatie

- Referentie-clone: een lokale clone van OpenZeppelin/stellar-contracts (buiten deze repo).
- **`@v0.8.0:pad:regel`** betekent: bestand in de clone op tag `v0.8.0`, commit `ddc327eb92d63709436da3a8455f641c2d5476c5` (2026-10-20, "Release prep v0.8.0 (#950)"). De clone staat op deze tag uitgecheckt.
- **`@main:pad`** betekent: `origin/main` op commit `555ecf2dcc498985301dee0a0c7cb03e0a5b8a6e` (2026-11-27, "Smart Accounts: add social recovery policy (#993)").
- **`sdk29:pad:regel`** betekent: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/soroban-sdk-29.0.1/src/`, de SDK-broncode die onze build op 2026-11-29 gebruikte. Bijgewerkt: de build gebruikt nu 28.0.0; `muxed_address.rs` is daarin identiek (zie "Beslissingen").
- GitHub-items staan als `OZ#nnn` = `https://github.com/OpenZeppelin/stellar-contracts/issues/nnn` (of `/pull/nnn`).

---

## 1. Release en stand van main

- Laatste release: **v0.8.0**, gepubliceerd 2026-10-20 (`gh release list`). Op dezelfde dag kwam ook v0.7.3 uit, als patch op de 0.7-lijn.
- Prereleases: v0.8.0-rc.1, rc.2, rc.3 (juni 2026).
- Op crates.io is `stellar-accounts` 0.8.0 de nieuwste versie (2026-10-20). Daarvoor: 0.7.3, 0.7.2, 0.7.1, 0.7.0, 0.6.0 en 0.5.0 (crates.io API).
- `main` loopt 18 commits voor op v0.8.0. Commits die `packages/accounts` raken (`git log v0.8.0..origin/main -- packages/accounts`):
  - `edb3a79` 2026-11-20: limit policy enforcement event size (OZ#896)
  - `e34f1d8` 2026-11-26: Vesting wallets (OZ#990), alleen een README-regel in accounts
  - `555ecf2` 2026-11-27: social recovery policy (OZ#993)
- Op main staat al een migratiegids "from v0.8.x to 0.9.0" (`@main:packages/accounts/README.md`, sectie "Migration Guide: from v0.8.x to 0.9.0"). Er bestaat nog geen tag v0.9.0.

### Status van de gevraagde PR's

| Nummer | Soort | Status | In v0.8.0? | Op main? |
|---|---|---|---|---|
| OZ#957 | PR, docs (spending_limit telt geautoriseerde bedragen) | **Gesloten zonder merge** (2026-10-29) | Nee | Nee |
| OZ#975 | **Issue**, geen PR (`gh pr view 975` geeft "Could not resolve to a PullRequest") | Open | n.v.t. | n.v.t. |
| OZ#998 | PR, docs + test harness (lost OZ#975 op) | **Open**, review vereist | Nee | Nee |

---

## 2. De Policy-trait (v0.8.0)

Bron: `@v0.8.0:packages/accounts/src/policies/mod.rs`

```rust
pub trait Policy {
    type AccountParams: FromVal<Env, Val>;                         // r.48

    fn enforce(e: &Env, context: Context,                          // r.79-85
               authenticated_signers: Vec<Signer>,
               context_rule: ContextRule, smart_account: Address);

    fn install(e: &Env, install_params: Self::AccountParams,       // r.118-123
               context_rule: ContextRule, smart_account: Address);

    fn uninstall(e: &Env, context_rule: ContextRule,               // r.162
                 smart_account: Address);
}
```

- `enforce` valideert en wijzigt state in één stap. Het moet panicken als de voorwaarden niet kloppen, en de smart account moet het autoriseren (r.44-45, r.50-70).
- Geen van de drie methodes heeft een default-implementatie (r.72-78, r.113-117, r.157-161).
- `uninstall` moet panicken als de policy niet geïnstalleerd is (r.128-130). De account roept `uninstall` aan via `try_uninstall`. Panickt `uninstall`, dan wordt het event van de policy teruggedraaid, maar `PolicyRemoved` van de account gaat wel uit (r.151-155).
- Policies kunnen door meerdere accounts gedeeld worden. Dan hoort de storage multi-tenant te zijn (r.36-40).
- De `#[contractclient]`-macro werkt niet met associated types. Daarom bestaat er een interne kopie `PolicyClientInterface`, waarin `install_params` een `Val` is (r.165-185).
- **`can_enforce` bestaat niet meer.** Het is in 0.7.0 verwijderd: `@v0.8.0:packages/accounts/README.md:579-600` ("The `can_enforce()` method has been removed"). In `src/` komt het nergens meer voor (grep).

### Op main (nog niet gereleased)

- De signaturen van de trait zijn gelijk gebleven. Nieuw zijn `EnforcedContext` en `EnforcedExecutable` (contracttypes), plus een helper `authenticated_signer_ids` (`git diff v0.8.0 origin/main -- packages/accounts/src/policies/mod.rs`, OZ#896).
- Breaking change voor events: de `*_enforced`-events bevatten niet langer de volledige `Context`. Ze bevatten nu `EnforcedContext`, en `context_rule_id` is verhuisd naar de topics (`@main:packages/accounts/README.md`, "Migration Guide: from v0.8.x to 0.9.0").

### Voorbeeld van een policy als contract

`@v0.8.0:examples/multisig-smart-account/spending-limit-policy/src/contract.rs:24-65`: `#[contract]` plus `#[contractimpl] impl Policy for ...`. De drie methodes delegeren naar de functies in `stellar_accounts::policies::spending_limit`. Extra publieke functies (`get_spending_limit_data`, `set_spending_limit`) staan in een tweede `#[contractimpl]`-blok (r.67 e.v.). Het crate-type is `cdylib` (Cargo.toml van het voorbeeld).

---

## 3. spending_limit als voorbeeld van een stateful policy (v0.8.0)

Bron: `@v0.8.0:packages/accounts/src/policies/spending_limit.rs`

**Opslag**
- Key: `SpendingLimitStorageKey::AccountContext(Address, u32)`, dus per (smart_account, context_rule.id) (r.143-148, gebruikt op r.191, 247, 353, 409 en 456).
- Data: `SpendingLimitData { spending_limit, period_ledgers, spending_history: Vec<SpendingEntry>, cached_total_spent }` (r.97-108).
- Persistent storage. TTL wordt verlengd bij lezen: extend 30 dagen, drempel 29 dagen (r.152-154, r.192-201).
- `MAX_HISTORY_ENTRIES = 815`, omdat de data in één ledger-entry van maximaal 65.536 bytes moet passen (r.156-169).

**require_auth**
- `smart_account.require_auth()` staat als eerste regel in `enforce` (r.241), `set_spending_limit` (r.347), `install` (r.400) en `uninstall` (r.454).

**enforce, stap voor stap** (r.233-319)
1. Is `authenticated_signers` leeg, dan `NotAllowed` (r.243-245).
2. Alleen `Context::Contract` met `fn_name == symbol_short!("transfer")` wordt geaccepteerd (r.251-253).
3. Bedrag = `args.get(2)` via `i128::try_from_val` (r.254-255). Dat is het derde argument van `transfer(from, to, amount)`. **Het `to`-argument (`args.get(1)`) wordt niet gelezen.**
4. Bedrag < 0 geeft `LessThanZero` (r.256-258). Bedrag == 0 wordt altijd toegestaan, zonder dat er iets wordt opgeslagen (r.269-271).
5. Oude entries worden opgeruimd en er volgt een limietcheck (r.275-287). Daarna een capaciteitscheck, `push`, `set` en het event (r.289-307).
6. Elke andere context, elke andere functie of een niet-decodeerbaar bedrag valt door naar `NotAllowed` (r.314-318).

**install** (r.393-431)
- Alleen `ContextRuleType::CallContract(_)` is toegestaan, anders `OnlyCallContractAllowed`. Zo zit de policy vast aan één tokencontract (r.367-369, r.402-404).
- Valideert de parameters (r.406-408). Een tweede install op dezelfde key geeft `AlreadyInstalled` (r.411-413).

**Events** (`#[contractevent]`, r.43-83)
- `SpendingLimitEnforced { #[topic] smart_account, context, context_rule_id, amount, total_spent_in_period }`
- `SpendingLimitInstalled`, `SpendingLimitChanged`, `SpendingLimitUninstalled`: elk met `#[topic] smart_account` en `context_rule_id` in de data.
- Op main heeft `SpendingLimitEnforced` ook `context_rule_id` als topic, en `context: EnforcedContext` (OZ#896).

**Foutcodes** `SpendingLimitError` (r.121-141): 3220 SmartAccountNotInstalled, 3221 SpendingLimitExceeded, 3222 InvalidLimitOrPeriod, 3223 NotAllowed, 3224 HistoryCapacityExceeded, 3225 AlreadyInstalled, 3226 LessThanZero, 3227 OnlyCallContractAllowed.

**Foutcode-ranges**
- `@v0.8.0:Architecture.md:261`: "3900–3999 | Third-party smart-account policies".
- `@v0.8.0:Architecture.md:266`: "The library never allocates codes in 3900–3999; that block is reserved for smart-account policies built outside this repository."
- Ingevoerd via OZ#928, op verzoek uit OZ#850.
- Codes die OZ zelf gebruikt: 3200 (simple_threshold), 3210 (weighted), 3220 (spending_limit) en op main 3230 (social_recovery).

---

## 4. Context rules (v0.8.0)

Bron: `@v0.8.0:packages/accounts/src/smart_account/storage.rs` (st) en `.../smart_account/mod.rs` (mod)

**Types**
- `ContextRuleType` (st:180-191): `Default`, `CallContract(Address)`, `CreateContract(BytesN<32>)` en `CreateContractExternalRef(Address, String)`.
- `ContextRule` (st:195-214): `id: u32`, `context_type`, `name: String`, `signers: Vec<Signer>`, `signer_ids: Vec<u32>`, `policies: Vec<Address>`, `policy_ids: Vec<u32>` en `valid_until: Option<u32>`.
- `Signer` (st:96-113): `Delegated(Address)` of `External(Address /*verifier*/, Bytes /*key*/)`.
- `AuthPayload` (st:143-148): `signers: Map<Signer, Bytes>` en `context_rule_ids: Vec<u32>`, één ID per auth-context, uitgelijnd op index.
- `AuthDigestPreimage` (st:157-175): `{ account, signature_payload, context_rule_ids }`. De digest is `sha256(to_xdr)`.

**valid_until**
- Dit is een ledger-sequence, geen timestamp (mod:26, st:213).
- Bij auth: is `valid_until < ledger().sequence()`, dan `UnvalidatedContext` (st:321-325). Op de ledger `valid_until` zelf is de rule dus nog geldig.
- Bij aanmaken of wijzigen: een waarde in het verleden geeft `PastValidUntil` (3005) (st:823-828, st:958-963).

**Limieten** (mod:573-580)
- `MAX_POLICIES = 5` en `MAX_SIGNERS = 15` per rule. `MAX_NAME_SIZE = 20` bytes. `MAX_EXTERNAL_KEY_SIZE = 256` bytes.
- Een rule zonder signers én zonder policies geeft `NoSignersAndPolicies` (st:491-505).
- Er is geen maximum meer op het aantal rules. `TooManyContextRules` is vervangen door `MathOverflow` (`@v0.8.0:packages/accounts/README.md:610`).

**Hoe signers bij `enforce` komen** (`do_check_auth`, st:629-689)
1. Het aantal `context_rule_ids` moet gelijk zijn aan het aantal `auth_contexts`, anders `ContextRuleIdsLengthMismatch` (st:635-637).
2. Elke context wordt gevalideerd tegen de rule die de caller heeft gekozen, via `get_validated_context_by_id` (st:312-367):
   - is de rule verlopen, dan reject
   - het type moet matchen; `Default` matcht alles (st:327-352)
   - `matched_signers` = de signers van de rule die ook in `AuthPayload.signers` zitten (st:353-356)
   - **heeft de rule geen policies, dan moeten álle rule-signers gematcht zijn; heeft hij wel policies, dan "defer full validation to enforce()"** (st:358-364)
3. Elke signer in `AuthPayload` moet bij minstens één gekozen rule horen, anders `UnauthorizedSigner` (3016). Daarna volgt authenticatie (st:665-674).
4. Per (rule, context) roept de account `PolicyClient::new(e, &policy).enforce(&context, &matched_signers, &rule, &e.current_contract_address())` aan voor elke policy (st:676-686).
- `enforce` krijgt dus alleen de **geauthenticeerde signers die bij die rule horen**, niet alle signers van de rule.
- Er wordt niet over rules geïtereerd: "The caller explicitly selects which rule to validate against" (mod:27-28, mod:54-57). Alle policies van een rule moeten slagen (mod:62).

**Installatie van een policy**
- `add_policy(e, context_rule_id, policy: &Address, install_param: Val)` (st:1291). Ook bij `add_context_rule` worden policies meegegeven (mod:277-282).
- Lifecycle-beschrijving: `@v0.8.0:packages/accounts/README.md:152-160`.

**Relevante caveats uit de README** (`@v0.8.0:packages/accounts/README.md`)
- r.170-190: policies krijgen geen melding als signers van hun rule veranderen.
- r.170-190: wie de laatste admin-rule verliest, zit permanent op slot.
- r.464-471: meerdere rules voor dezelfde context kunnen naast elkaar bestaan. "Remove outdated permissive rules".
- r.309-322: het voorbeeld voor AI-agents noemt een `whitelist_policy` en een `balance_policy`. **Die bestaan niet als code in de repo.** Het is alleen een illustratie (zie §10).

---

## 5. OZ#957: spending_limit telt geautoriseerde bedragen

- PR #957 (auteur ninglinLiu) lost issue OZ#908 op (auteur brozorec, 2026-09-28, nog open). De PR is op 2026-10-29 **gesloten zonder merge**. In de PR-thread staat geen reden; de enige comment is een CodeRabbit-melding over de rate limit.
- De inhoud van OZ#908, door een maintainer zelf gemeld:
  - `enforce` boekt het opgegeven `transfer`-bedrag tijdens `__check_auth`, dus vóórdat de root-invocation draait.
  - Als de root slaagt zonder de opgegeven `transfer` aan te roepen, blijft het bedrag toch geboekt.
  - Citaat: "This is inherent to Soroban custom accounts: `__check_auth` sees the full declared tree once, and nothing at the end of the transaction requires every declared sub-invocation to have run." Het model is "correct as designed". Alleen de docs moeten worden aangepast.
  - Integratie-advies: roots die een transfer laten afhangen van mutable state moeten falen in plaats van een no-op te doen. Relayed entries horen een korte `signature_expiration_ledger` te krijgen.
  - Herstel: `set_spending_limit` verhoogt de limiet maar laat de history staan. Uninstall en daarna opnieuw installeren reset de history.
- Op main is de docstring van spending_limit nog de oude ("intersects transfer operations", `@main:packages/accounts/src/policies/spending_limit.rs:3-5`).
- Gerelateerd, open: OZ#974 ("keep the window in a fixed-size entry instead of a per-payment history").

## 6. OZ#975 en OZ#998: policies die zonder signers autoriseren

- **OZ#975** (issue van brozorec, 2026-11-13, open). De kern:
  - Heeft een rule minstens één policy, dan slaat de account de controle "alle signers getekend" over (st:358-364). Elke policy krijgt alleen de signers die echt getekend hebben.
  - Citaat: "A policy that never looks at `authenticated_signers` therefore authorizes the context with an empty signer set, and attaching such a policy to an N-of-N rule removes the signature requirement entirely."
  - Ook: `spending_limit` eist maar ≥1 signer. Op een rule met 3 signers accepteert het dus elk van die drie.
  - De docs-site claimt dat een rule met alleen een policy "a spending limit without signature checks" mogelijk maakt. Dat klopt niet: spending_limit weigert een lege set met 3223.
  - Voorstellen: een Security Warning bij `Policy::enforce`, documentatie, een docs-pagina voor custom policies (keying op `(smart_account, context_rule_id)`, event-grootte OZ#852, foutcodes OZ#850), en een `testutils`-feature in `stellar-accounts`.
  - v0.8.0 heeft **geen** `testutils`-feature (`@v0.8.0:packages/accounts/Cargo.toml`).
- **OZ#998** (PR van dubzn, 2026-11-27, open, `REVIEW_REQUIRED`, branch `fix/policy-signer-docs-#975`):
  - Voegt een `# Security Warning` toe aan `Policy::enforce`. Daarin staat: "Once a rule has policies, those policies alone determine which signers are required ... If every policy accepts an empty signer set and its other conditions are met, the rule authorizes the call without signatures." (`gh pr diff 998`)
  - Documenteert dat `spending_limit` met `simple_threshold` gecombineerd moet worden als een rule meer dan één signer heeft.
  - Voegt `packages/accounts/src/testutils/` toe: smart account plus policy registreren en de echte `__check_auth` draaien met gekozen Ed25519-signers.
- **Bewust gebruik zonder signers, alleen op main**: de `social_recovery`-policy (OZ#993) draait op een rule **zonder signers**. `enforce` negeert `_authenticated_signers` en laat maar één exacte call toe (`add_context_rule(Default, "recovered", None, signers, {})`). Dat mag pas na een guardian-quorum plus `delay_ledgers` (`@main:packages/accounts/src/policies/social_recovery.rs:9-44`, `enforce` r.708-746).

---

## 7. Versies

| Component | Versie | Bron |
|---|---|---|
| Onze workspace | `soroban-sdk = "=28.0.0"`, lock: **28.0.0** (sinds 2026-11-29, zie "Beslissingen"; eerder `"29"`, lock 29.0.1) | `Cargo.toml:8`, `Cargo.lock:1688-1689` |
| stellar-accounts v0.8.0 | `soroban-sdk = "28.0.0"` (= `^28.0.0`) | `@v0.8.0:Cargo.toml:60`; crates.io deps van 0.8.0: `soroban-sdk ^28.0.0` |
| stellar-accounts main | nog steeds `soroban-sdk = "28.0.0"` | `git show origin/main:Cargo.toml` r.60 |
| stellar-accounts v0.7.3 | `soroban-sdk 26.1.0` | `git show v0.7.3:Cargo.toml` r.55 |
| Nieuwste soroban-sdk | 30.0.0 (2026-11-24) | crates.io API |
| Testnet | protocol **30** (RPC 30.0.1, core 30.0.0) | `getNetwork` / `getVersionInfo` op soroban-testnet.stellar.org, 2026-11-29 |

- **Paste 0.8.0 bij onze toenmalige 29.0.1? Nee, niet zonder iets aan te passen.** Daarom is de workspace naar `=28.0.0` gegaan ("Beslissingen").
  - `^28.0.0` sluit 29.x uit (semver).
  - OZ#972 (gesloten 2026-11-26) zegt: "SDK 29's env pins `soroban-wasmi =0.31.1-soroban.29.0.0`, so one lockfile cannot hold SDK 28 and 29, and resolution fails". Dat ging over hun eigen workspace. Dezelfde pin geldt als wij 29 en 28 combineren. Zelf niet getest.
- Upgradeplannen bij OZ:
  - OZ#972 (bump naar 29.0.1) is gesloten en vervangen door **OZ#995** "Update soroban-sdk to 30.0.0" (open, 2026-11-26).
  - Blokkades volgens #995: `soroban-poseidon` en `ultrahonk_soroban_verifier` eisen nog `^28`. Beide zijn alleen nodig voor `stellar-confidential`.
  - #995 noemt protocol 30 "now live on mainnet and testnet".
  - In #972 staat: "With both crates patched locally to SDK 29, no source changes are needed".
- Een SDK-29-versie van stellar-accounts is **niet gevonden**, als release noch als branch.

### smart-account-kit (`stellar/smart-account-kit`)

- Laatste release: **v0.11.0** (2026-11-27). npm-pakket `smart-account-kit` 0.11.0. Main: `d4bb7c6` (2026-11-27).
- **Ondersteunt de v0.8-digest: ja.**
  - CHANGELOG 0.9.0: "Support the stellar-accounts v0.8.0 `AuthDigestPreimage` digest (`preimage-v1`) next to the deployed `legacy-concat` digest. The SDK picks the scheme from the wallet's current WASM hash before every signature."
  - `src/kit/auth-digest-scheme.ts:42-52`: `KNOWN_AUTH_DIGEST_SCHEMES` kent `1b5f4534…` (stellar-contracts@1e513890, legacy-concat), `203e2970…` (v0.7.3, legacy-concat) en `c514d35e…` (**v0.8.0, preimage-v1**).
  - Een onbekende WASM-hash faalt gesloten met `AuthDigestSchemeError`, tenzij de hash via `authDigestSchemes` wordt toegevoegd (CHANGELOG 0.9.0).
- **Het verwacht niet alleen v0.7.x.** Het ondersteunt zowel v0.7.x als v0.8.0, en de README raadt `c514d35e…` (v0.8.0) aan voor nieuwe wallets (CHANGELOG 0.9.0, "Maintenance").
  - Bindings `smart-account-kit-bindings@0.5.0` en `0.6.0` zijn gegenereerd uit de v0.8.0-build (CHANGELOG 0.9.0 en 0.11.0).
- Volgens CHANGELOG 0.9.0 zijn de v0.8.0-policies voor threshold, weighted-threshold en spending-limit gedeployed op testnet en mainnet. Lijst: `docs/deployments-stellar-accounts-0.8-2026-10-25.md` in die repo (niet gelezen).
- Ondersteuning voor main/0.9-wijzigingen (`EnforcedContext`, `social_recovery`): **niet gevonden** (`gh search code` leverde niets op).
- 0.11.0 voegt toe: "CAP-84 muxed contract address (`W…`) support for transfer recipients in `kit.transfer()`".

---

## 8. Audits

Bron: map `@v0.8.0:audits/`
- 0.1.0-RC
- v0.2.0
- v0.3.0-rc.2
- v0.5.0 plus Re-Audit
- v0.6.0
- v0.7.0
- **v0.8.0**

Link: https://github.com/OpenZeppelin/stellar-contracts/tree/v0.8.0/audits

**v0.8.0-rapport** ("Stellar Contracts RC v0.8.0 Audit", gedateerd 2026-10-20, Zeppelin Group Ltd; tekst via `pdftotext`):
- Het is een **diff-audit** van `fbfde38` (2026-08-14) naar `a5bd8cb` (2026-09-18). Uitgevoerd van 2026-09-14 tot 2026-09-29.
- Accounts-bestanden in scope: `policies/spending_limit.rs`, `smart_account/mod.rs`, `smart_account/storage.rs` en `verifiers/webauthn.rs`. **`policies/mod.rs` (de trait) stond niet in de v0.8.0-scope.** De trait was in 0.7.0 al gewijzigd.
- Resultaat: 0 critical, 0 high, 2 medium (geen van beide in accounts), 6 low, 1 note en 3 client-reported. Een van die laatste is CR-01 "Delegated Signers Pass Without Keys When the Delegate Is the Direct Caller".
- Het rapport beschrijft de digest-wijziging: "Signers now commit to a digest binding the signature payload, the account address, and the rule selection".
  - Kanttekening: commit `4529d70` (OZ#868, de digest) is in git **geen voorouder** van `a5bd8cb`. Hij kwam via de release-branch binnen. Volgens de tekst van het rapport viel hij wel onder de review. Dit niet verder uitgezocht.
- Na `a5bd8cb` en vóór de tag kwamen in accounts nog binnen: OZ#868, de SDK-28-bump (OZ#866), [L-02]-docs (OZ#932) en een security-fix uit een fork (`8e25220`, delegated signer bypass).
- **Is de laatste release geaudit?** Er is een v0.8.0-auditrapport en de release kwam dezelfde dag uit. Dus ja, met de kanttekeningen hierboven.
- **Niet geaudit:** alles wat alleen op main staat, waaronder OZ#896 (EnforcedContext) en OZ#993 (social_recovery). Daar is geen rapport voor.

---

## 9. Het `to`-argument als MuxedAddress

- In SDK 29.0.1 is de signatuur `TokenInterface::transfer(env, from: Address, to: MuxedAddress, amount: i128)` (`sdk29:token.rs:154`), en `StellarAssetInterface` heeft dezelfde (`sdk29:token.rs:320`).
- In `__check_auth` komt `Context::Contract(ContractContext { contract, fn_name, args: Vec<Val> })` binnen (`sdk29:auth.rs:167-171`). `to` is dan `args.get(1)`, als ruwe `Val`.
- Zo kom je bij het onderliggende Address:
  - `MuxedAddress::try_from_val(e, &val)` accepteert **beide** tags. Bij een `AddressObject` wordt het een gewone MuxedAddress, anders wordt het via `MuxedAddressObject` geconverteerd (`sdk29:muxed_address.rs:138-152`).
  - Daarna geeft `.address()` het `Address`-deel terug (`sdk29:muxed_address.rs:246-266`). Doc: "The address part is necessary to perform most of the operations, such as authorization or storage."
  - `.id()` geeft `Option<u64>` (r.271) en is alleen bedoeld voor events.
- OZ gebruikt hetzelfde patroon in de token-allowlist: `AllowList::allowed(e, &to.address())` (`@v0.8.0:packages/tokens/src/fungible/extensions/allowlist/storage.rs:165-170`).
- Een MuxedAddress kan geen storage-key zijn ("multiplexed addresses can not be used directly as a storage key", `sdk29:muxed_address.rs:42-45`).
- **Bronnen spreken elkaar tegen over muxed contract-adressen:**
  - De SDK-29.0.1-doc zegt: "Currently only the regular Stellar accounts can be multiplexed, i.e. multiplexed contract addresses don't exist." (`sdk29:muxed_address.rs:39-40`).
  - De SDK-30.0.0-doc zegt: "Both Stellar accounts and contracts can be multiplexed." (`stellar/rs-soroban-sdk@v30.0.0:soroban-sdk/src/muxed_address.rs:39`).
  - CAP-84 "Muxed Contract Addresses" heeft status Implemented en hoort bij protocol 30 (`stellar/stellar-protocol:core/cap-0084.md`).
  - Testnet draait protocol 30, en smart-account-kit 0.11.0 stuurt al `W…`-ontvangers.
- Of `.address()` in SDK 29 werkt op een muxed **contract**-adres dat onder protocol 30 binnenkomt: **niet getest, niet gevonden**.
- spending_limit leest `to` niet, dus OZ heeft hier geen voorbeeld van in accounts (grep `MuxedAddress` in `packages/accounts`: geen treffers, ook niet op main).

---

## 10. Allowlist-, recipient- of delay-policy bij OZ?

Gezocht met `gh search issues` en `gh search prs` op allowlist, whitelist, recipient, destination, delay, timelock, "session policy" en "function whitelist", en met `git branch -r`. Resultaat:

- **Een allowlist- of recipient-policy voor smart accounts: niet gevonden.** Geen code, geen issue, geen PR en geen branch.
- Wat wel bestaat, maar iets anders is:
  - `packages/tokens/.../allowlist` is een allowlist **aan de tokenkant**. De token controleert dan zelf `from` en `to`.
  - OZ#929 / OZ#941 bevatten een "allowlist policy" voor de **confidential token** (compliance). Ook geen account-policy.
- `whitelist_policy` staat alleen in een README-voorbeeld (`@v0.8.0:packages/accounts/README.md:309-322`), zonder implementatie.
- **Delay**:
  - Geen losse delay-policy gevonden.
  - Wel `social_recovery` met `delay_ledgers` (op main, OZ#993, niet gereleased, niet geaudit). Die delay geldt alleen voor recovery.
  - `timelock-controller` in governance is geen account-policy.
- Wel gerelateerd en open:
  - **OZ#858**: voorstel voor een `frequency_limit`-policy, methode-agnostisch.
  - **OZ#850**: een externe policy-generator (gateway-fm/oz-policy-builder) "for the function and argument scoping your primitives don't cover".
  - **OZ#514**: verzamelissue "Smart Accounts enhancements". Daarin: "Policies are the most opinionated piece of the framework so some guidelines ... might be useful", plus de wens om policy-parameters te kunnen updaten.
- Branches op origin: geen enkele naam met policy, allow, recip, delay, white of session. `rwa-muxed-address-event` gaat over RWA-tokens.

---

## 11. Vergelijking Crossmint

Extra controle van 2026-11-29: SPEC.md naast de Token Transfer Policy van Crossmint gelegd, om randgevallen te vinden die wij gemist hebben. We kopiëren geen code (Apache 2.0); we leren alleen van de aanpak. De voorstellen S1-S4 en E1-E5 zijn op 2026-11-29 doorgevoerd in SPEC.md (zie "Status van de voorstellen").

### Bron en notatie

- Referentie-clone: een lokale clone van Crossmint/stellar-smart-account (buiten deze repo), gecloned op 2026-11-29.
- Commit `de19a4543b3fe58952f634217a226ffd590709dd` (2026-11-17, "ci(release): limit GITHUB_TOKEN to contents: write (#140)"), branch `main`.
- **`cm:pad:regel`** = `contracts/smart-account/src/pad` in die clone. **`cmi:pad:regel`** = `contracts/smart-account-interfaces/src/pad`.
- **`cmt:regel`** = `cm:tests/token_transfer_policy_test.rs:regel`.
- **Halborn §x** = het auditrapport `security/reviews/Stellar_Smart_Account_Nov_2026.pdf`. Ondanks de bestandsnaam is het een Halborn-audit van 2026-03-25 tot 2026-04-01, laatst bijgewerkt 2026-04-24. Uitkomst: 0 critical, 0 high, 1 medium, 2 low, 6 informational. Alles is opgelost.
- Crossmint gebruikt `soroban-sdk = "27.0.0"` (workspace-`Cargo.toml`). Wij gebruiken 28.0.0.
- **`sdk28:pad:regel`** = `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/soroban-sdk-28.0.0/src/pad`.

### Hoe hun policy aan het account hangt

Het model verschilt fundamenteel van OZ. Dat bepaalt welke vergelijkingen zinvol zijn.

- De policy is **geen apart contract**. Het is een struct die in de account-code zelf zit: `SignerPolicy::TokenTransferPolicy(TokenTransferPolicy)` (`cmi:auth/types.rs:60-63`).
- De policy hangt aan een **signer**, niet aan een rule: `SignerRole::Standard(Option<Vec<SignerPolicy>>, u64 /*expiry*/)` (`cmi:auth/types.rs:49-54`).
- Velden (`cmi:auth/types.rs:11-27`): `policy_id`, `token`, `limit: Option<i128>`, `reset_window_secs: u64`, `allowed_recipients: Option<Vec<Address>>`, `expiration: u64` (Unix-tijd, 0 = nooit).
- `Authorizer::check` verifieert eerst alle handtekeningen. Daarna is het genoeg dat **één** signer alle contexts autoriseert (`cm:auth/core/authorizer.rs:17-80`).
- Een Standard-signer mag nooit een context op het account zelf autoriseren (`needs_admin_approval`, `cm:auth/permissions.rs:76-93`). Dat is hun tegenhanger van onze §2 ("Waarom de agent de beheerfuncties niet kan aanroepen").
- Heeft een signer meerdere policies, dan is het **OF**: de eerste policy die ja zegt, beslist (`cm:auth/permissions.rs:99-106`). Bij OZ is het **EN**: alle policies van de rule moeten slagen (NOTES §4, mod:62).
- De policy krijgt **alle** contexts van de auth-entry tegelijk, en moet ze allemaal goedkeuren (`cm:auth/policy/token_transfer.rs:28-82`). Bij OZ krijgt `enforce` één context per keer.
- De allowlist wordt gewijzigd via `update_signer` door een admin. Dat gaat **meteen** in (`cm:account.rs:182-212`).

### Wat hun `TokenTransferPolicy` controleert

Bron: `cm:auth/policy/token_transfer.rs`.

| Controle | Crossmint | recipient-guard (SPEC §3.4) |
|---|---|---|
| Contexttype | Alleen `Context::Contract`, anders weigeren (r.75-77) | Zelfde (controle 5) |
| Contract | `contract == policy.token` (r.44-46) | Zelfde (controle 5) |
| Functie | `fn_name == "transfer"` (r.47-49) | Zelfde (controle 6) |
| Aantal args | `args.len() == 3` (r.50-52) | Zelfde (controle 7) |
| `from` (`args[0]`) | **Niet gelezen** | Moet `smart_account` zijn (controle 8) |
| Ontvanger (`args[1]`) | `Address::try_from_val`, daarna lineair zoeken in `Vec<Address>` (r.55-63) | `MuxedAddress::try_from_val`, exacte match op `(address, id)` (§3.3) |
| Geen allowlist | `None` = **elke ontvanger toegestaan** (`cmi:auth/types.rs:23`) | Er is altijd een lijst; leeg = alles geweigerd |
| Bedrag | `< 0` geweigerd, `0` toegestaan (r.66-69) | `<= 0` geweigerd (controle 10) |
| Plafond | `limit` per venster, `reset_window_secs` op timestamp (r.86-127) | Geen; combineren met OZ `spending_limit` |
| Vervaldatum | `expiration` op timestamp, `>` dus op de grens nog geldig (r.149) | Geen eigen vervaldatum |
| Wachttijd nieuwe ontvanger | Geen | `delay_ledgers` |
| Lengte allowlist | Geen maximum, geen controle op dubbele adressen | Max 20, `Map` (geen dubbelen) |

### Bevindingen

Per bevinding: bron, en wat het voor ons betekent. **S** = voorstel voor SPEC.md, **T** = voorstel voor extra of aangepaste test, **P** = punt waarin recipient-guard anders werkt, **–** = geen actie.

#### B1. Muxed ontvanger: zij weigeren elke muxed betaling [P]

- Crossmint leest `to` met `Address::try_from_val` (`cm:auth/policy/token_transfer.rs:56`).
- Die conversie accepteert alleen een `AddressObject` (`sdk28:address.rs:110-118`). Een muxed adres komt binnen als `MuxedAddressObject` en faalt dus. De policy weigert dan (r.60-62).
- `MuxedAddress::try_from_val` accepteert beide tags (`sdk28:muxed_address.rs:138-152`). Dat gebruiken wij (SPEC §3.3).
- Gevolg bij Crossmint: veilig (fail-closed), maar een agent kan nooit naar een beursadres met een sub-nummer betalen. Ze maken ook geen onderscheid per sub-nummer.
- Hun tests gebruiken nooit een muxed adres (grep `muxed` in de clone: alleen een script dat een classic transactie bouwt, `scripts/upgrade-wallet/src/main.rs:43`).
- Voor ons: bevestigt §3.3. Geen SPEC-wijziging.
- Kanttekening: hoe een muxed `to` in `__check_auth` aankomt, was hier nog niet geverifieerd (NOTES open vraag 4). Inmiddels op testnet getest, zie §12.10 punt 4.

#### B2. `from` wordt bij hen niet gecontroleerd [P, klein]

- `args[0]` wordt nergens gelezen (`cm:auth/policy/token_transfer.rs:35-79`). Hun testhelper zet `from` op een willekeurig adres en de tests slagen (`cmt:30-36`).
- Het praktische risico is klein. Een SAC vraagt alleen `from.require_auth()`. Een transfer met een andere `from` komt dus normaal niet in de auth-boom van het account. De policy hangt ook vast aan één token.
- Wij hebben controle 8 als extra laag (SPEC §3.4).

#### B3. Geen allowlist betekent bij hen "alles mag" [P]

- `allowed_recipients: None` = elke ontvanger (`cmi:auth/types.rs:23`, `cmt:390`). `Some([])` = niemand (`cmt:405`).
- Een vergeten veld geeft dus een open signer. Bij recipient-guard bestaat die toestand niet: zonder installatie `NotInstalled`, met een lege lijst altijd 3906.
- Voor ons: een expliciete test dat een lege lijst alles weigert ontbreekt nog. Zie T-voorstel E1.

#### B4. Nieuwe ontvanger is bij hen meteen actief [P]

- `update_signer` schrijft de nieuwe policy direct weg (`cm:account.rs:182-212`). Er is geen wachttijd en geen annuleervenster.
- Een admin die via phishing een toevoeging tekent, geeft de aanvaller dus meteen een actieve ontvanger. Dat is precies het geval dat onze `delay_ledgers` afdekt (SPEC §2, "Waar de wachttijd tegen beschermt").
- Eerlijk blijven: onze wachttijd beschermt ook alleen het `add_recipient`-pad, niet uninstall plus install (SPEC §2).

#### B5. Allowlist en plafond zitten bij hen in één struct [P]

- Halborn §7.2 (Low): een wijziging van `allowed_recipients` zette de uitgaventeller terug op 0, omdat de hele policy werd vervangen.
- Opgelost door policies te vergelijken op `policy_id` in plaats van op de volledige struct (`cm:account.rs:451-519`). Getest in `cmt:871`.
- Bij ons zijn allowlist en plafond **aparte policies** op dezelfde rule (recipient-guard + OZ `spending_limit`). `add_recipient` raakt de opslag van `spending_limit` niet. Die koppeling kan dus niet ontstaan.
- Getest als integratietest T41 (voorstel E4).

#### B6. OF- tegenover EN-semantiek bij meerdere policies [P]

- Bij Crossmint autoriseert de eerste policy die ja zegt (`cm:auth/permissions.rs:99-106`). Een extra externe allowlist naast de ingebouwde `TokenTransferPolicy` zou het dus **ruimer** maken, niet strenger.
- Bij OZ moeten alle policies van een rule slagen (NOTES §4). recipient-guard + `spending_limit` + `simple_threshold` stapelen dus als EN.
- Voor ons: geen wijziging. E4 bewijst de EN-combinatie.

#### B7. Vervaldatum [S]

- Crossmint heeft `expiration` op de policy (`cm:auth/policy/token_transfer.rs:149`) en een vervaldatum op de signer (`cm:auth/permissions.rs:88-90`). Getest in `cmt:260` en `cmt:283`.
- Wij hebben geen eigen vervaldatum. OZ heeft `valid_until` op de context rule, in ledgers (NOTES §4, st:321-325). Dat dekt hetzelfde af voor de hele agent-rule.
- Voorstel S3: in SPEC §1 expliciet maken dat een vervaldatum via `valid_until` van de rule loopt. Optioneel een integratietest (E3).

#### B8. Meerdere contexts in één auth-entry [T]

- Crossmint telt alle transfers in één entry op (`cmt:179`) en weigert een entry waarin één context niet past (`cmt:335`).
- Bij OZ wordt elke context apart gevalideerd, met een eigen gekozen rule (NOTES §4, st:629-689). Toch is het een randgeval dat wij nergens testen: een agent stopt een goede en een foute transfer in één transactie.
- Voorstel E2 (laag I).

#### B9. Bedrag 0 [–]

- Crossmint staat 0 toe (`cm:auth/policy/token_transfer.rs:67`, `cmt:119`). OZ `spending_limit` ook (NOTES §3).
- Wij weigeren 0 met 3905 (T06). Strenger en goedkoop. Geen wijziging.

#### B10. TTL bij een geweigerde controle [T, verduidelijking]

- `cmt:937` test dat een **geweigerde** controle toch de TTL van de teller verlengt. Die test roept `is_authorized` direct aan. Op het netwerk wordt een mislukte `__check_auth` volledig teruggedraaid, inclusief `extend_ttl`. De test zegt dus alleen iets als een andere policy de auth daarna toch goedkeurt (OF-semantiek, B6).
- Bij ons panickt `enforce` bij weigering. Alles wordt dan teruggedraaid.
- Voorstel E5: in T37 vastleggen dat we de TTL alleen op het succespad controleren.

#### B11. Gearchiveerde entry leest nooit als "leeg" [S + T]

- `cmt:1055` laat de TTL van de teller verlopen en eist dat de volgende uitgave faalt. Het commentaar zegt: op het netwerk herstelt protocol 23 de entry automatisch met de oude waarde; de SDK-testhost breekt de toegang af.
- Hun doc-comment zegt hetzelfde (`cmi:auth/types.rs:20-21`). Halborn §7.5 ook ("do not constitute a security vulnerability on networks running Protocol 23 (CAP-0066)").
- **Correctie (2026-11-29): de testhost breekt de toegang níet af, in elk geval niet in SDK 28.**
  - Eigen probe (tijdelijke test, daarna verwijderd): een contract schrijft een persistent entry met TTL 100. Daarna gaat de ledger 10.000 verder en leest een nieuwe aanroep de entry. Resultaat: `Ok(Ok(Some(7)))`, de oude waarde, zonder panic.
  - Dat klopt met de TODO in onze eerste versie van T37 (stap 4a).
  - Hun test slaagt om een andere reden: de teller staat al op de limiet. De oude waarde (1000) plus 1000 is meer dan 1000, dus ook een gelezen entry geeft een weigering. De test bewijst dus niet dat de host afbreekt. Crossmint draait op SDK 27; dat hebben we niet nagekeken.
- Voor ons: de SDK-28-testhost gedraagt zich als het netwerk na automatisch herstel. T37 test daarom dat de lijst met de oude inhoud terugkomt, niet dat `enforce` faalt. Zie de volgende sectie en S1/S2.

#### B12. Plugins bij een technische fout overgeslagen [–]

- Panickt een plugin in `on_auth` door een technische fout, dan logt Crossmint dat en gaat door (`cm:auth/core/authorizer.rs:112-120`). Dat was hun oplossing voor Halborn §7.1 (Medium, een kapotte plugin blokkeerde het hele account).
- Hun `ExternalPolicy` faalt wel dicht (`cm:auth/policy/external.rs:22-38`).
- Niet relevant voor recipient-guard: OZ roept `enforce` aan zonder `try_` (NOTES §4, st:676-686), dus een panic weigert altijd. Geen actie.

### T37: gearchiveerde persistent entries sinds protocol 23

Bronnen:
- Stellar-docs, "State Archival": https://developers.stellar.org/docs/learn/fundamentals/contract-development/storage/state-archival
- CAP-0066 (status Final, protocol 23): https://github.com/stellar/stellar-protocol/blob/master/core/cap-0066.md

Wat er gebeurt:
1. Archived persistent en instance entries "can be automatically restored before a host function runs". Voorwaarde: ze staan in de restore-lijst van de transactie. Die lijst wordt "usually populated during transaction simulation" (docs).
2. In CAP-0066: "any archived state is automatically restored prior to host function invocation". De keys staan in `archivedSorobanEntries` (indexen in de readWrite-footprint). Een archived key mag niet in de readOnly-footprint staan.
3. Zonder die vermelding faalt de transactie met `INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED` (CAP-0066). De docs: zonder simulatie "automatic restoration will not occur and the transaction will fail".
4. Een archived entry "can never be re-created. They must instead be restored" (docs). Hij komt dus terug met de oude inhoud. CAP-0066 noemt in de restore-meta "the complete LedgerEntry of the restored entry". Geen van beide zegt letterlijk "prior value", maar het volgt hieruit. Na herstel krijgt de entry een minimale TTL ("minimum required ttl following restore", CAP-0066).
5. Fees: "normal rent and fees still apply" (docs). Rent wordt berekend op de eindtoestand na de aanroep (CAP-0066). De docs noemen geen betaler. Wel: met `RestoreFootprintOp` kan een ontwikkelaar zelf betalen "as opposed to their users". Standaard betaalt dus de indiener van de transactie: bij ons de agent of de relayer.
6. Temporary entries worden bij TTL 0 wel definitief verwijderd (docs). Wij gebruiken persistent, dus dat geldt niet.

Gevolg voor recipient-guard:
- SPEC §4 zegt nu: "`enforce` faalt dan dicht tot de entry hersteld is." Op testnet (protocol 30) klopt dat alleen voor een transactie zonder restore-lijst. Een gesimuleerde transactie herstelt de entry automatisch in dezelfde transactie. Daarna draait `enforce` op de **oude, complete lijst** en gaat de betaling gewoon door.
- Dat is veilig. De lijst komt nooit leeg of "niet geïnstalleerd" terug. Een tweede `install` op dezelfde key kan niet, want de entry kan niet opnieuw worden aangemaakt.
- Een wachtende ontvanger blijft goed werken. `active_from` is een ledger-nummer en loopt door tijdens archivering.
- Kosten: de eerste betaling na archivering betaalt extra restore-rent.
- De SDK-28-testhost archiveert niet. Na de TTL leest een contract gewoon de oude waarde (B11). "Faalt dicht" is dus alleen op het netwerk te zien, bij een transactie zonder restore-lijst. Dat hoort bij een testnet-test, niet bij een unittest.

### Verschillen

Drie verschillen met Crossmint:

1. **Wachttijd voor nieuwe ontvangers.** Bij Crossmint is een toegevoegde ontvanger meteen actief (`cm:account.rs:182-212`). Bij recipient-guard pas na `delay_ledgers`, met een `RecipientAdded`-event en een annuleervenster (SPEC §2, T02, T14). Let op: de wachttijd geldt alleen voor `add_recipient`, niet voor uninstall plus install (SPEC §2).
2. **Geen "alles mag"-toestand.** Bij Crossmint betekent `allowed_recipients: None` dat elke ontvanger mag (`cmi:auth/types.rs:23`). Bij recipient-guard is er altijd een lijst; een lege lijst weigert alles (SPEC §3.4 `install` stap 8, T25).
3. **Allowlist en plafond zijn aparte policies.** Bij Crossmint zitten ze in één struct; een lijstwijziging zette de uitgaventeller terug op 0 (Halborn §7.2, opgelost). Bij ons staan recipient-guard en `spending_limit` als aparte policies op één rule, en OZ eist dat ze allebei slagen (T41).

**Muxed adressen:** op papier weigert Crossmint elke muxed ontvanger (B1). Bij recipient-guard op testnet getest, zie §12.10 punt 4.

### Status van de voorstellen

Doorgevoerd op 2026-11-29: S1 (§4), S2 (T37), S3 (§1), S4 (§3.4). E1 in T01 en T25, E2-E4 als T39-T41 (nieuwe §6.6, laag I), E5 in T37. S2 wijkt af van het oorspronkelijke voorstel hieronder, door de correctie in B11.

### Voorstellen voor SPEC.md (oorspronkelijk)

| # | Plek | Voorstel | Bron |
|---|---|---|---|
| S1 | §4, "Gearchiveerde entry" | Herschrijven: op protocol ≥ 23 herstelt een gesimuleerde transactie de entry automatisch met de oude inhoud, waarna `enforce` normaal draait. Zonder restore-lijst faalt de transactie met `INVOKE_HOST_FUNCTION_ENTRY_ARCHIVED`. De indiener betaalt de restore-rent. De lijst kan nooit als leeg of niet-geïnstalleerd terugkomen. | B11, sectie T37 |
| S2 | §6.5, T37 | Falende kant herformuleren: "In de testhost breekt toegang tot een verlopen entry af; `enforce` geeft nooit `NotInstalled` en nooit een lege lijst." Plus een regel dat het netwerkgedrag (automatisch herstel) niet in een unit-test te dekken is. **Doorgevoerd in aangepaste vorm:** de testhost breekt niet af (B11). T37 test nu dat de lijst met de oude inhoud terugkomt. Alleen het geval zonder restore-lijst is niet als unittest te dekken. | B11 |
| S3 | §1 "Buiten scope" of §2 | Vermelden: geen eigen vervaldatum; gebruik `valid_until` van de context rule (ledger-sequence) om de agent-rule te laten verlopen. | B7 |
| S4 | §3.4, `install` stap 7 | Toevoegen: "Met een lege startlijst wordt elke transfer geweigerd (3906)." Zo is expliciet dat er geen "geen lijst = alles mag" bestaat, anders dan bij Crossmint. | B3 |

### Voorstellen voor tests (oorspronkelijk)

| # | Test | Moet slagen | Moet falen | Laag | Bron |
|---|---|---|---|---|---|
| E1 | T25 en T01 uitbreiden | Lijst `[X, Y]`: transfer naar `X` én naar `Y` slaagt | Lege startlijst: transfer naar willekeurig adres → 3906 | U | B3, `cmt:405`, `cmt:422` |
| E2 | Nieuw: meerdere contexts in één auth-entry | Twee transfers naar actieve `X` in één entry | `[transfer X, transfer Y]` met `Y` niet op de lijst → hele auth geweigerd; `[transfer X, call op ander contract]` → geweigerd | I | B8, `cmt:179`, `cmt:335` |
| E3 | Nieuw (optioneel): rule verlopen | Transfer op ledger `valid_until` | Transfer op `valid_until + 1` → `UnvalidatedContext` van de account | I | B7, `cmt:260` |
| E4 | Nieuw: samen met `spending_limit` | `add_recipient` en `remove_recipient` laten de history van `spending_limit` ongemoeid; transfer onder de limiet naar actieve ontvanger slaagt | Transfer boven de limiet naar actieve ontvanger → fout van `spending_limit` (3221) | I | B5, B6, Halborn §7.2 |
| E5 | T37 verduidelijken | TTL-controle alleen na een geslaagde `enforce` of beheercall | Zie S2 | U | B10, `cmt:937` |

Geen test van Crossmint toont een controle die recipient-guard in `enforce` mist. Hun extra functies (plafond, reset-venster, vervaldatum) staan bij ons bewust buiten v0.1 of lopen via OZ (`spending_limit`, `valid_until`).

---

## 12. Kennisronde

Kennisronde van 2026-11-29, vóór de logica. Doel: leren van bevindingen bij anderen en die vastleggen in een reviewer-agent ([.claude/agents/soroban-reviewer.md](.claude/agents/soroban-reviewer.md)). De voorstellen onderaan (N-01 t/m N-16) zijn op 2026-11-29 doorgevoerd in SPEC.md en de unittests; zie "Status" onder 12.7.

### Bronnen en notatie

- **OZ-audits:** `audits/*.pdf` in de stellar-contracts-clone (tag v0.8.0), omgezet met `pdftotext -layout`. Verwijzing als "OZ v0.7.0 H-01, p.11" (ID uit het rapport, PDF-pagina).
- **Halborn:** `security/reviews/` in de stellar-smart-account-clone (NOTES §11): "Halborn-2026 §7.x" (engagement maart-april 2026) en "Halborn-2025 §8.x" (augustus 2025).
- `st:` en `mod:` zoals in §4, maar nu ook voor regels buiten §4. `sa-test:` = `packages/accounts/src/smart_account/test/` in de OZ-clone.
- v0.5.0, de v0.5.0-re-audit en v0.6.0 zijn door een subagent volledig gelezen; de titels zijn daarna nagekeken in de tekst. v0.7.0 en v0.8.0 zijn zelf gelezen.
- Op de OZ-site is gezocht naar rapporten die niet in de clone staan: **niet gevonden**. Het nieuwste rapport is v0.8.0.

### 12.1 OZ-audits van stellar-contracts

**Overzicht**

| Rapport | Datum | Diff | Accounts in scope | C/H/M/L/N |
|---|---|---|---|---|
| 0.1.0-RC, v0.2.0, v0.3.0-rc.2 | – | – | Geen (grep: 0-1 treffer, niet over accounts) | – |
| v0.5.0 | 2025-10-28 | `857bd36`→`028c429` | `policies/{mod,simple_threshold,spending_limit,weighted_threshold}.rs`, `smart_account/{mod,storage}.rs`, `verifiers/*` | 3/5/15/7/0 |
| v0.5.0 Re-Audit | 2025-10-23 | `028c429`→`7b14668` | idem zonder `policies/mod.rs` | 0/2/2/6/2 |
| v0.6.0 | 2026-01-07 | `a5fada3`→`0a89f54` | `policies/*` (zonder mod.rs), `smart_account/*`, `verifiers/webauthn.rs` | 0/1/3/3/3 |
| RC v0.7.0 | 2026-04-06 | `82f9711`→`239a2a7`, fixes in `d55dd37` | `policies/{mod,simple_threshold,spending_limit,weighted_threshold}.rs`, `smart_account/*`, `verifiers/*` (p.5) | 0/1/6/9/5 |
| RC v0.8.0 | 2026-09-14 t/m 09-29 | twee ranges: 0.8.1-lijn en v0.9.0-branch (p.8) | `policies/spending_limit.rs`, `smart_account/*`, `verifiers/webauthn.rs` | 0/0/2/6/1 + 3 client-reported |

- **De `Policy`-trait (`policies/mod.rs`) zat in v0.5.0 en v0.7.0 in scope**, niet in v0.8.0 (al in §8 genoteerd).
- Het v0.6.0-rapport noemt "Solidity" als taal. Dat is een sjabloonfout.

**Bevindingen die smart accounts, policies, rules of signers raken**

| Rapport, ID | Titel (letterlijk) | Ernst | Raakt recipient-guard? | Dekking |
|---|---|---|---|---|
| v0.5.0 C-03, p.15 | "Signer Aliasing via Non-Canonical Key Bytes" | Critical | Indirect: wij eisen één signer, maar het telt mee als de integrator `simple_threshold` toevoegt | SPEC §2 (meer signers via `simple_threshold`); opgelost bij OZ |
| v0.5.0 H-02, p.17 | "Bypassing Signature Check in Spending Limit Policy" | High | **Ja.** Precies het OZ#975-gat: policy negeert `authenticated_signers` | Controle 2 (3903), T08, T21 |
| v0.5.0 H-03, p.18 | "Silent Allow-All Rule After Removing the Last Signer or Policy" | High | Indirect: na `remove_policy(recipient-guard)` valt de agent-rule terug op gewone signer-controle; de agent mag dan alles op het token | SPEC §2 ("Niet: … `remove_policy`"); **N-04** |
| v0.5.0 M-05, p.23 | "Divergence Between Policy and Smart Account State" | Medium | Indirect: een signer die de eigenaar later aan de agent-rule toevoegt, mag ook betalen | **N-05** |
| v0.5.0 M-08, p.25 | "Unlimited and Duplicate Rules in Smart Accounts" | Medium | Indirect. Fix (max 15 rules) is in 0.8.0 alweer vervangen: geen maximum meer (§4). Dedup houdt de agentsleutel niet uit andere rules | SPEC §2 "Voorwaarde" |
| v0.5.0 M-09, p.26 | "Unbounded Spending History Iteration" | Medium | Indirect: zelfde les voor onze lijst | `MAX_RECIPIENTS`, T15, T30 |
| v0.5.0 L-06, p.33 | "Deviation from Native Stellar Signature Validation" | Low | Indirect: `authenticated_signers` kan meer dan één signer bevatten | **N-06** |
| Re-Audit H-01, p.9 | "ID Counter Exhaustion Leads to Permanent Denial of Service" | High | Indirect: de auditor raadde aan rule-ID's te hergebruiken; OZ deed dat niet. SPEC §4 rekent erop dat ID's nooit terugkomen | SPEC §4; **N-07** |
| v0.6.0 M-01, p.8 | "Fee Collection Can Be Decoupled From Authorization" | Medium | Nee voor de policy zelf. Wel: fee-abstractie vraagt `approve`, en dat weigeren wij | T04; **N-12** |
| v0.6.0 L-03, p.11 | "Unchecked Current Contract Address In collect_fee" | Low | Nee; zelfde idee als onze `from`-controle | Controle 8, T16 |
| v0.6.0 N-02, p.12 | "Fingerprint Excludes Expiration Despite Documentation" | Note | Nee meer: fingerprints zijn in 0.7.0 verwijderd (antwoord bij OZ v0.7.0 M-05, p.15-16) | – |
| v0.7.0 trust assumptions, p.9-10 | "every rule targeting a policy contract will have stricter execution requirements than the ones defined by that policy" | (aanname) | **Ja**, zie 12.2 punt 1 | **N-01** |
| v0.7.0 trust assumptions, p.10 | "`ContextRuleType::CallContract` scopes rules to a contract address only … authorizes all `require_auth`-gated entrypoints" | (aanname) | **Ja.** Op de token-rule is recipient-guard het enige dat `approve`/`burn` tegenhoudt; op een rule voor recipient-guard krijg je alle beheerfuncties | Controle 5-6, T04; **N-01** |
| v0.7.0 H-01, p.11 | "Unbound context_rule_ids Allow Rule Selection Downgrade After Signature Collection" | High | Indirect: een sponsor kon na het tekenen een zwakkere rule kiezen. Opgelost met de digest (`AuthDigestPreimage`, §4) | I-harness moet over de digest tekenen (12.4) |
| v0.7.0 M-05, p.15 | "Raw Signers' Keys Stored in Memory" | Medium | Nee (WebAuthn-sleutelvormen); acknowledged | – |
| v0.7.0 M-06, p.16 | "Arbitrary External Calls Possible in do_check_auth" | Medium | Nee; opgelost: signers buiten de gekozen rules geven nu 3016 vóór de verifier-call (`st:666-671`) | T07 (zie N-02) |
| v0.7.0 L-04, p.18 | "Spending-Limit Policy Allows Default Rule" | Low | Al afgedekt: wij weigeren alles behalve `CallContract` | Install stap 1 (3902), T22 |
| v0.7.0 L-05, p.19 | "No On-Chain Mapping Between Signers and Policies and Their IDs" | Low | Nee; opgelost | – |
| v0.7.0 L-06, p.19 | "Spending Limit Policy Bypass By Specifying Negative Amount" | Low | Al afgedekt: bedrag ≤ 0 → 3905 | Controle 10, T06 |
| v0.7.0 L-09, p.22 | "Potential Optimization in Signer Duplication Detection" | Low | Nee | – |
| v0.7.0 N-01, p.23 | "Documentation Improvement Suggestions": `install`/`uninstall` missen auth-richtlijnen | Note | **Ja**: `require_auth` ook in install/uninstall | SPEC §3.4 (staat er), T27 |
| v0.7.0 N-02, p.25 | "Misleading Documentation": `try_uninstall` is "best-effort" | Note | **Ja**, zie 12.2 punt 2 | **N-03** |
| v0.7.0 N-04/N-05, p.26 | canonicalize_key | Note | Nee | – |
| v0.8.0 trust assumptions, p.10 | "Shared storage keyspace": `#[contracttype]`-keys bevatten de variantnaam, niet de enum-naam | (aanname) | Laag: ons policy-contract heeft eigen opslag; alleen botsing met eigen keys | Checklist reviewer C.22 |
| v0.8.0 trust assumptions, p.10-11 | "Smart account rule set": een account zonder geldige rule zit voorgoed op slot | (aanname) | Indirect: zie N-15 (install op een rule die het account zelf target) | **N-15** |
| v0.8.0 L-02, p.14-16 | "Misleading Documentation" (o.a. laatste rule verwijderen sluit het account af; `valid_until` ontbreekt in event-data als het `None` is) | Low | Nee voor de policy | – |
| v0.8.0 CR-01, p.21 | "Delegated Signers Pass Without Keys When the Delegate Is the Direct Caller" | Client-reported | Indirect: dan krijgt `enforce` een niet-lege signerset zonder echte handtekening. In 0.8.0 grotendeels opgelost (`8e25220`, `DelegatedSignerIsContextContract`); het CAP-71-geval blijft | **N-08** |

Niet relevant (token, NFT, RWA, vault, governance, math), alleen ID's: v0.5.0 C-01, C-02, H-01, H-04, H-05, M-01-M-04, M-06, M-07, M-10-M-15, L-01-L-05, L-07; Re-Audit H-02, M-01, M-02, L-01-L-06, N-01, N-02; v0.6.0 H-01, M-02, M-03, L-01, L-02, N-01, N-03; v0.7.0 M-01-M-04, L-01-L-03, L-07, L-08, N-03; v0.8.0 M-01, M-02, L-01, L-03-L-06, N-01, CR-02, CR-03.

### 12.2 De vier punten uit de eigen lezing

**1. Rule strictness (OZ v0.7.0, trust assumptions, p.9-10).** Bevestigd. Citaat: "every rule targeting a policy contract will have stricter execution requirements than the ones defined by that policy. Otherwise, it would enable privilege escalation attacks".
- Voor ons: een rule `CallContract(<recipient-guard>)` of een `Default`-rule met de agentsleutel erin laat de agent elke `require_auth`-functie van recipient-guard aanroepen. De account matcht alleen het contractadres, niet de functie (p.10; `st:328-350`).
- Erger dan "ontvangers toevoegen": `install` en `uninstall` zijn ook publieke functies met alleen `smart_account.require_auth()`, en ze vertrouwen het meegegeven `ContextRule`. De agent kan dus `uninstall(R)` en daarna `install(R, [eigen adres])` direct op recipient-guard aanroepen. De nieuwe startlijst is meteen actief. **De wachttijd valt dan helemaal weg.**
- Niet bereikbaar via zo'n rule: `remove_policy` en andere beheerfuncties van de account. Die contexts staan op het account-adres.
- SPEC §2 dekt dit nu alleen impliciet ("agentsleutel in geen enkele andere rule"). Voorstel N-01.
- **Laag-I-test kan het aantonen** (12.4, T42): rule M = `CallContract(recipient-guard)` met de agentsleutel; agent tekent `add_recipient` met `context_rule_ids = [M]` → slaagt; ook `uninstall` + `install` → nieuwe lijst meteen actief. Controle zonder M → 3002.

**2. Uninstall is best-effort (OZ v0.7.0 N-02, p.25).** Bevestigd in de code: `remove_context_rule` en `remove_policy` roepen `try_uninstall` aan en negeren het resultaat (`st:1039-1046`, `st:1376`). Het commentaar zegt zelf: "a malicious policy can still cause non-recoverable failures (e.g., resource exhaustion)".
- **Kan onze `uninstall` onherstelbaar falen?** Volgens de SPEC niet:
  - `NotInstalled` is een gewone contractfout. `try_uninstall` vangt die op; de rule of policy wordt toch verwijderd (`PolicyRemoved` gaat uit, ons event wordt teruggedraaid, NOTES §2).
  - `smart_account.require_auth()` slaagt, want de account is zelf de directe aanroeper.
  - De entry is begrensd (max 20 ontvangers, één `remove`). Geen lus, geen externe call, dus geen resource-uitputting.
  - Gearchiveerde entry: de account-call moet hem in de restore-lijst hebben, net als elke andere access. Gesimuleerde transacties doen dat automatisch (SPEC §4). Zonder restore-lijst faalt de hele transactie met `ENTRY_ARCHIVED`; opnieuw indienen met simulatie lost dat op.
  - Voorwaarde: de implementatie blijft zo. Checklistpunt B.18 bewaakt dat.
- **Idempotent of een fout bij "niet geïnstalleerd"?**

  | | Fout `NotInstalled` (huidige SPEC, T12) | Idempotent (stil slagen) |
  |---|---|---|
  | Voor | Volgt de trait-eis ("must panic if not installed", `@v0.8.0:policies/mod.rs:128-130`). Een directe aanroep met een verkeerde account of rule valt meteen op. Gelijk aan `spending_limit`. Voor de account maakt het niets uit, want die gebruikt `try_uninstall` | Een script of directe aanroep faalt nooit. Iets eenvoudiger te testen |
  | Tegen | Een directe aanroep op een niet-geïnstalleerde rule geeft een fout (geen schade) | Wijkt af van de trait. Verbergt fouten (verkeerde rule-ID). Er gaat een `RecipientGuardUninstalled`-event uit voor iets dat nooit geïnstalleerd was, wat monitoring misleidt |

  **Advies: fout houden.** Geen risico voor de account (try_), wel trait-conform en beter te monitoren. Wel een laag-I-test toevoegen die laat zien dat `remove_policy` en `remove_context_rule` slagen als onze entry er al niet meer is (N-03).

**3. Scout `overflow-check`.** Staat goed: `overflow-checks = true` in `[profile.release]` ([Cargo.toml:10-12](Cargo.toml#L10-L12)). `[profile.release-with-logs]` erft het. De detector leest alleen de workspace-root en alleen `profile.release` (https://raw.githubusercontent.com/CoinFabrik/scout-soroban/main/detectors/overflow-check/src/lib.rs). Geen actie.

**4. Audit Bank: alleen voor SCF-projecten.** Bevestigd in de officiële regels (https://stellar.gitbook.io/scf-handbook/supporting-programs/audit-bank/official-rules):
- "Projects must have been funded by SCF." en "Companies with other commercial grants from the SDF are not eligible for participation in the audit bank."
- "a project is required to provide a co-payment of 5% of Initial Audit costs to SDF"
- Terugbetaling "if a project successfully addresses all identified critical, high, and medium vulnerabilities within 20 business days".
- Zelfde voorwaarden op https://stellar.org/grants-and-funding/soroban-audit-bank ("Projects funded through the Stellar Community Fund involving financial protocols").

### 12.3 Halborn (Crossmint): alleen policies en allowlists

| Bevinding | Ernst | Les voor recipient-guard | Dekking |
|---|---|---|---|
| Halborn-2026 §7.1 "Failing plugin on_auth callback blocks all authorization and creates irrecoverable account deadlock" | Medium | Een policy die altijd panickt, blokkeert elke context onder haar rule. OZ roept `enforce` zonder `try_` aan (`st:676-686`), dus dat is fail-closed. Zolang recipient-guard alleen op de agent-rule staat, kan hij de admin-rule niet blokkeren | **N-15** |
| Halborn-2026 §7.2 "Tokentransferpolicy recipient allowlist cannot be updated without resetting the spending tracker" | Low | Allowlist en plafond apart houden | Al in §11 B5; T41 |
| Halborn-2026 §7.5 "Persistent storage entries written without ttl extension" | Info | `extend_ttl` na elke write | SPEC §4, T37 |
| Halborn-2026 §7.9 "`tokentransferpolicy::is_authorized` violates command-query separation" | Info | Niet van toepassing: de OZ-trait kent één `enforce` die mag schrijven. Wij schrijven alleen de TTL | – |
| Halborn-2025 §8.5 "Missing policy on_revoke on signer revocation" | Low | Achtergebleven policy-state. Bij OZ: wees-entry als `uninstall` faalt (SPEC §4) | SPEC §4; **N-16** |
| Halborn-2025 §8.6 "Policy callbacks not invoked on signer update" | Low | Policy hoort niet van signer-wijzigingen; zelfde punt als OZ v0.5.0 M-05 | **N-05** |
| Halborn-2025 §8.7 "Silent swallowing of external policy callback failures" | Low | OZ doet hetzelfde met `try_uninstall`. Detectie: `PolicyRemoved` zonder ons `RecipientGuardUninstalled` | **N-16** |

### 12.4 Fouttypes Soroban

**CoinFabrik Scout.** Bronnen: https://github.com/CoinFabrik/scout-soroban (README: 21 detectors), https://coinfabrik.github.io/scout-soroban/docs/detectors (23), map `detectors/` (29). Scout is niet gedraaid; dit is gelezen, niet gescand.

| Detector | Relevant | Afgedekt |
|---|---|---|
| `overflow-check` | Ja | Ja, zie 12.2 punt 3 |
| `integer-overflow-or-underflow` | Ja: `sequence + delay_ledgers` | Ja: `checked_add` → 3913 (T34) |
| `unsafe-unwrap`, `unsafe-expect`, `assert-violation`, `avoid-panic-error` | Ja: args decoderen | Deels: §3.4 zet decodeerfouten om in 3904 (T20). Een expliciete regel "geen `unwrap`/`expect`/`panic!`" staat er niet → **N-11** |
| `set-contract-storage`, `unprotected-mapping-operation` | Ja | Ja: `require_auth` overal (T11, T18, T27, T28, T31) |
| `unprotected-update-current-contract-wasm` | Ja | Ja: geen upgrade-functie (SPEC §1) |
| `dos-unbounded-operation`, `dos-unexpected-revert-with-vector` | Ja | Ja: max 20, `Map` (T15). Kan toch melden, omdat de lus over een parameter loopt |
| `unsafe-map-get` | Ja | Deels: ontbrekende ontvanger → 3906; welke call staat niet vast |
| `storage-change-events` | Ja | Ja: events bij elke write (T36); `enforce` doet alleen `extend_ttl` |
| `dynamic-storage` | Ja: **zal melden** op de persistente `Map<Recipient,u32>` | Ontwerp is begrensd (§3.2, §4); schriftelijke verantwoording nodig → **N-09** |
| `soroban-version` | Ja: **zal melden** op de pin `=28.0.0` | Bewust (CLAUDE.md, OZ#995) → **N-09** |
| `avoid-unsafe-block`, `unused-return-enum`, `iterators-over-indexing` | Laag | Niet expliciet |
| Overige (`divide-before-multiply`, `insufficiently-random-values`, `unrestricted-transfer-from`, `incorrect-exponentiation`, `zero-or-test-address`, `token-interface-*`, `front-running`, `unnecessary-admin-parameter`, `vec-could-be-mapping`, `avoid-core-mem-forget`, `unnecessary-lint-allow`) | Nee | – |

**Audit Bank, Audit Readiness Checklist** (https://stellar.gitbook.io/scf-handbook/supporting-programs/audit-bank/audit-readiness-checklist):

| Item | Stand |
|---|---|
| Repo georganiseerd en begrijpelijk | Deels (AGENTS.md, SPEC.md) |
| Integratietests aanwezig en gedraaid | Ja (2026-11-30): 30 tests in laag I, `contracts/recipient-guard/src/test/integration/` (SPEC §6, §7.2) |
| Threat model, getoetst aan het dataflow-diagram | Ja (2026-11-30): [THREAT-MODEL.md](THREAT-MODEL.md), STRIDE per flow van het diagram (intern, geen audit) |
| Dataflow-diagram met trust boundaries | Ja (2026-11-30): Mermaid-diagram in [THREAT-MODEL.md](THREAT-MODEL.md) |
| Optioneel: rapport van een scantool + herstelplan | Nog niet |

→ **N-10**.

**Veridise**, "Building on Stellar Soroban? Grab this security checklist" (2025-04-09; https://veridise.com/blog/audit-insights/building-on-stellar-soroban-grab-this-security-checklist-to-avoid-vulnerabilities/, `?p=14390` verwijst hierheen). Zelf nagekeken via de pagina; zeven punten, waarvan punt 3 een verwijzing naar een ander artikel is.

| # | Punt | Afgedekt |
|---|---|---|
| 1 | "Define the expected trust assumptions clearly" | Ja: SPEC §2; aanvullen met N-01, N-05, N-08 |
| 2 | Tijd om auditbevindingen op te lossen | Proces, niet in SPEC |
| 3 | Eenvoudige bugs zelf oplossen vóór de audit | Proces: reviewer-agent en Scout (N-09) |
| 4 | "Be careful of accepting Vec<T> and Map<K, V> data types as functions' inputs!" | Ja: `install` valideert lengte (3911) en dubbelen (3912) vóór opslag (T15, T25) |
| 5 | "Write fuzzable Soroban contracts" (`panic_with_error!` i.p.v. `panic!`) | Deels: §5 gebruikt `#[contracterror]`; expliciete regel → N-11 |
| 6 | "Be mindful of contract dependencies" (`contractimport!`) | Laag: geen `contractimport!` gepland |
| 7 | "Managing Unbounded Data in Soroban Storage" | Ja: persistent, één entry per `(account, rule)`, max 20 |

### 12.5 Voorbeelden voor laag I

Bronnen (alleen gelezen):
- `sa-test:auth_entries.rs` is het enige OZ-testbestand dat een echte `__check_auth` draait. `context_rules.rs`, `signers_and_policies.rs` en `policies/test/*` werken met `as_contract` en mocks.
  - Testaccount: `#[contract]` met `CustomAccountInterface` (`type Signature = AuthPayload`, `__check_auth` → `do_check_auth`) plus `impl SmartAccount` (`sa-test:auth_entries.rs:35-54`).
  - Ed25519-verifier als testcontract via `verifiers::ed25519::{verify, canonicalize_key, batch_canonicalize_key}` (`:84-103`).
  - Signer: `ed25519_dalek::SigningKey`, `Signer::External(verifier, pubkey)` (`:214-219`). Getekend wordt de digest `AuthDigestPreimage{account, signature_payload, context_rule_ids}` (`st:162-174`), niet de ruwe payload; dat laatste faalt (`:359-372`).
  - Echte auth-entry met `SorobanAuthorizationEntry` + `e.set_auths` en een gewone client-call (`:124-150`, `:344-357`).
- `examples/multisig-smart-account/*`: alle crates zijn `cdylib`-only en `publish = false` (`account/Cargo.toml:13-14`). Niet bruikbaar als dependency. De example-tests gebruiken alleen mocks (`account/src/test.rs:9-78`).
- stellar-accounts 0.8.0 (crates.io) heeft geen `[features]`, geen `testutils` en geen kant-en-klare contracten; de bron is gelijk aan de clone op v0.8.0.
- stellar/soroban-examples `account/`: eigen multisig (geen OZ), SDK 30. De test tekent de ruwe payload en roept `env.try_invoke_contract_check_auth::<AccError>(…)` aan met exacte foutcodes (`src/test.rs:34-43`, `:77-86`, `:119-133`).
- **Licenties:** stellar-contracts MIT ("Copyright (c) 2024 OpenZeppelin", `LICENSE`); soroban-examples Apache-2.0 (`gh api repos/stellar/soroban-examples/license`).

**Belangrijk voor de asserties:**
- Faalt `__check_auth` via `set_auths`, dan zet de host de fout om in `Error(Auth, InvalidAction)`; de echte code staat alleen in de diagnostische log (`soroban-env-host-28.0.2/src/auth.rs:2494-2510`, volgens de subagent; niet zelf nagekeken). OZ test daarom met `#[should_panic(expected = "Error(Contract, #3017)")]` (`sa-test:auth_entries.rs:276-277`).
- `env.try_invoke_contract_check_auth::<Error>(…)` geeft de contractfout direct terug. Daarmee kunnen we exacte codes asserten (3906, 3221, 3002, 3016, 3903).
- **T07 klopt niet helemaal** (zelf nagekeken): de account valideert elke context tegen de gekozen rule **vóór** de signer-controle. Een admin-rule **zonder** policies waarin de eigenaar ontbreekt, geeft dus `UnvalidatedContext` (3002, `st:356-362`), niet 3016. 3016 (`st:666-671`) komt alleen als de context-validatie slaagt, bijvoorbeeld bij een admin-rule mét policy. De token-rule voor `add_recipient` geeft ook 3002 (type klopt niet, `st:349`). → **N-02**.

**Aanpak I-harness (T07, T08-I, T39-T42):**
1. Nieuwe testmodule `src/test/integration.rs` met eigen testcontracten: een testaccount (~15 regels, patroon van `sa-test:auth_entries.rs:35-54`), een ed25519-verifier en een wrapper voor `spending_limit` (patroon `examples/multisig-smart-account/spending-limit-policy/src/contract.rs:24-87`). Zelf schrijven op basis van de patronen. Nemen we toch code letterlijk over, dan de MIT-melding van OpenZeppelin erbij. Niets uit soroban-examples nodig.
2. Dev-dependency `ed25519-dalek = "2"` (staat al in Cargo.lock via soroban-sdk testutils). Vaste sleutels voor eigenaar en agent.
3. SAC via `env.register_stellar_asset_contract_v2(admin)`, minten naar de account.
4. Rules via `env.as_contract(&account, || add_context_rule(...))`: admin-rule (eigenaar), agent-rule `CallContract(sac)` met recipient-guard en voor T41 ook `spending_limit`. Of `install` daar zijn `require_auth` haalt (account als directe aanroeper), is nog niet getest; anders `mock_all_auths` alleen tijdens de setup.
5. Twee manieren van aanroepen: (a) `try_invoke_contract_check_auth` met getekende digest voor exacte foutcodes; (b) een echte `sac.transfer` met `set_auths` voor saldo-controle end-to-end.

### 12.6 Niet gevonden

- OZ-auditrapporten na v0.8.0 (op de OZ-site en in de clone).
- Een auditrapport waarin `policies/mod.rs` in v0.8.0 is herzien.
- Scout-uitvoer op onze code: Scout kon niet draaien (§12.9).
- Of de fixes uit v0.5.0/v0.6.0 (#384, #408, #409, #452, #540) allemaal in 0.8.0 zitten: niet per PR nagekeken. De code van 0.8.0 is wel de basis van alle bovenstaande verwijzingen.
- Een bron die N-12 (fee-abstractie met `approve`) bevestigt: eigen afleiding.

### 12.7 Voorgestelde SPEC- en testwijzigingen

**Status (2026-11-29):** doorgevoerd.
- SPEC §2 nieuwe subsectie "Harde eisen aan de integrator" (N-01, N-05, N-08, N-15, N-04) en de foutcodes in "Waarom de agent de beheerfuncties niet kan aanroepen" (N-02).
- SPEC §3.4 `install` stap 2 (N-15, 3914) en `uninstall` "begrensd en herstelbaar" plus de beslissing dat `NotInstalled` blijft (N-03).
- SPEC §5: regel over `panic_with_error!` (N-11) en monitoring (N-16).
- SPEC §6: inleiding laag I (N-13), T07 (N-02), T08 (N-05, N-06), T22 (N-15), nieuwe T42-T45 (N-01, N-03, N-04, N-07).
- SPEC §7: punt 2 harness-aanpak (N-14), punt 7 Scout (N-09), punt 8 fee-abstractie als eigen afleiding zonder bron (N-12). Nieuwe §8 Auditgereedheid (N-10).
- Unittests: `t08_two_signers_allowed`, `t08_other_rule_signer_allowed`, `t22_install_on_rule_targeting_account_rejected`, `t22_install_on_rule_targeting_policy_rejected`. De overige nieuwe tests zijn laag I en wachten op de harness.
- N-15 kreeg een eigen foutcode: 3914 `InvalidRuleTarget` (`errors.rs`). 3902 houdt zijn oorspronkelijke betekenis.
- De README-teksten uit N-01 en N-16 volgen als de README geschreven wordt; SPEC §2 zegt dat de README de eisen letterlijk overneemt.

**Oorspronkelijke voorstellen:**

| # | Plek | Voorstel | Bron |
|---|---|---|---|
| N-01 | SPEC §2 + README | Harde integrator-eis: elke rule waarvan het type recipient-guard bereikt (`CallContract(<recipient-guard>)` of `Default`) bevat alleen eigenaar-signers en is minstens zo streng als de admin-rule. De agentsleutel zit er nooit in. Uitleggen dat zo'n rule ook `uninstall` + `install` direct toelaat en dus de wachttijd omzeilt. Nieuwe **T42 (I)**: met zo'n misconfiguratie slaagt de agent met `add_recipient` én met `uninstall` + `install` (lijst meteen actief); zonder die rule → 3002 | OZ v0.7.0 p.9-10 |
| N-02 | SPEC §2 punt 2 en T07 | Verwachte code aanpassen: agent kiest een admin-rule zonder policies → 3002 `UnvalidatedContext`; met een policy op de admin-rule → 3016. Token-rule voor `add_recipient` → 3002. Beide varianten testen | `st:349`, `st:356-362`, `st:666-671` |
| N-03 | SPEC §3.4 `uninstall` + §6 | Fout `NotInstalled` houden (zie tabel 12.2 punt 2). Toevoegen: "`uninstall` blijft begrensd: geen lus, geen externe call". Nieuwe **I-test**: `remove_policy` en `remove_context_rule` slagen ook als onze entry al weg is (na een directe `uninstall`) | OZ v0.7.0 N-02; `st:1039-1046`, `st:1376` |
| N-04 | SPEC §6 | Nieuwe **I-test (karakterisering)**: na `remove_policy(recipient-guard)` op de agent-rule kan de agent naar een niet-goedgekeurde `Y` betalen en `approve` doen. Onderbouwt de waarschuwing in §2 | OZ v0.5.0 H-03 |
| N-05 | SPEC §2 + §6 | Regel: "recipient-guard pint geen signer; elke signer in de agent-rule, ook een later toegevoegde, mag betalen." **U-test**: `enforce` met een andere signer dan de agent slaagt | OZ v0.5.0 M-05; Halborn-2025 §8.6 |
| N-06 | T08 | Succeskant uitbreiden: `enforce` met twee signers slaagt | OZ v0.5.0 L-06 |
| N-07 | SPEC §6 | **I-test**: na `remove_context_rule(R1)` krijgt een nieuwe rule een ander ID; `enforce` daarop vóór install → 3900 | Re-Audit H-01; SPEC §4 |
| N-08 | SPEC §2 | Integrator-eis: de agent-signer is een `External` ed25519-sleutel, geen `Delegated`-adres. 0.8.0 weigert de directe-aanroeper-gevallen (`DelegatedSignerIsContextContract`), maar niet de CAP-71-variant | OZ v0.8.0 CR-01; `8e25220` |
| N-09 | SPEC §7 | Scout draaien vóór v0.1 af is. Verwachte meldingen `dynamic-storage` (begrensde `Map`) en `soroban-version` (bewuste pin) vooraf verantwoorden | Scout-detectors |
| N-10 | Nieuw document of SPEC-bijlage | Als er ooit een audit komt: dataflow-diagram met trust boundaries, threat model in STRIDE-vorm, I-tests en een scanrapport. Audit Bank alleen bij SCF-financiering | Audit Readiness Checklist; officiële regels |
| N-11 | SPEC §5 | Regel: "Elke fout via `panic_with_error!` met een `RecipientGuardError`. Geen `panic!`, `unwrap()`, `expect()` of `assert!` op invoer." | Veridise #5; Scout `unsafe-unwrap`/`unsafe-expect`/`avoid-panic-error` |
| N-12 | SPEC §1 | Opmerking: OZ fee-abstractie (`approve` + `transfer_from`) werkt niet met het bewaakte token onder de agent-rule, want `approve` → 3904. Ander fee-token of andere rule gebruiken (eigen afleiding) | OZ v0.6.0 M-01 |
| N-13 | SPEC §6, inleiding laag I | Vastleggen: exacte foutcodes in laag I via `try_invoke_contract_check_auth`; via `set_auths` alleen `Error(Auth, InvalidAction)` | 12.5 |
| N-14 | SPEC §7.2 | Harness-aanpak uit 12.5 overnemen; `ed25519-dalek` als dev-dependency; MIT-melding bij letterlijk overgenomen OZ-code | 12.5 |
| N-15 | SPEC §3.4 `install` | Overwegen: `install` weigert `CallContract(smart_account)` en `CallContract(<recipient-guard>)`. Op zo'n rule weigert `enforce` elke context, want geen enkele functie van de account of van recipient-guard heet `transfer` (controle 6 → 3904). Staat recipient-guard per ongeluk op de enige admin-rule, dan zit het account op slot. Nieuwe foutcode of hergebruik 3902. Test in T22 | OZ v0.8.0 trust assumptions p.10-11; Halborn-2026 §7.1 |
| N-16 | README / monitoring | Een `PolicyRemoved` zonder `RecipientGuardUninstalled` in dezelfde transactie betekent een wees-entry. Monitoring hierop wijzen | Halborn-2025 §8.7; NOTES §2 |

### 12.8 Beperkingen van de SDK-28-testhost (stap 5, 2026-11-29)

Gevonden bij het groen krijgen van laag U. Geen van beide raakt de contractlogica; het gaat om wat een unittest kan zien.

**1. Een authfout via `try_` wordt `Error(Context, InvalidAction)`.**
- Een `client.try_*`-aanroep loopt via `Host::try_call`. Die geeft contractfouten door, maar maakt van elke andere herstelbare fout één generieke fout: "Narrow all the remaining host errors down to a single error type" (`soroban-env-host-28.0.2/src/host.rs:2553-2575`).
- Een ontbrekende `require_auth` (`Error(Auth, InvalidAction)`) komt in een `try_`-resultaat dus binnen als `Error(Context, InvalidAction)`. Dat is dezelfde fout als bij elke andere host-trap, ook `unimplemented!()`. Een assertie daarop zegt niet dat de oorzaak auth was.
- Een aanroep zonder `try_` panickt wel met de echte fout (`HostError: Error(Auth, InvalidAction)`). Nagekeken met probe-tests in een kopie buiten de repo. Die kopie deelde `target/` met de repo, waardoor één `cargo test` in de repo de verouderde testbinary met de probes draaide en vijf `probe_*.json`-snapshots in `test_snapshots/` achterliet (gitignored, inmiddels verwijderd). Les: een wegwerpkopie krijgt een eigen `CARGO_TARGET_DIR`.
- Gevolg: de auth-tests (T11, T12, T18, T21, T27, T28, T31, T33) gebruiken `#[should_panic(expected = "Error(Auth, InvalidAction)")]`. `t12_uninstall_without_auth_keeps_storage` gebruikt nog wel `try_`, en controleert alleen dat de call faalt en dat de lijst daarna volledig bestaat. De helper `assert_auth_err` is verwijderd.
- Niet te verwarren met 12.5: daar gaat het om `__check_auth` via `set_auths` in laag I.

**2. Ledgers vlak onder `u32::MAX` lopen in de testhost zelf over.**
- Standaardwaarden: `min_persistent_entry_ttl = 4096`, `max_entry_ttl = 6_312_000` (`soroban-sdk-28.0.0/src/testutils.rs:303-305`).
- Een verlopen persistent entry (ook de contract-instance) wordt automatisch hersteld tot `sequence + min_persistent_entry_ttl - 1`. Loopt dat over, dan faalt de call met "persistent entry TTL overflow, ledger is mis-configured" (`soroban-env-host-28.0.2/src/storage.rs:835-842`).
- `require_auth` onder `mock_all_auths` faalt met `Error(Context, InternalError)` zodra `sequence + max_entry_ttl` overloopt. Vastgesteld door het contract stap voor stap eerder te laten stoppen: vóór `require_auth` kwam 3913, erna de host-fout. De precieze regel in de host is niet opgezocht.
- Gevolg voor T34: `sequence + delay` moet overlopen terwijl `sequence + max_entry_ttl` en `sequence + 4095` dat niet doen. De test installeert met `delay = MAX_DELAY_LEDGERS`, zet `max_entry_ttl` op 5000 en roept `add_recipient` aan op `u32::MAX - 10_000`. Zonder `checked_add` faalt de test met een panic in plaats van 3913, dus hij blijft streng.
- Op het netwerk speelt dit niet: `max_entry_ttl` is daar veel kleiner dan de afstand tot `u32::MAX`.

**3. Volgorde van policies: per adres bij `add_context_rule`, in toevoegvolgorde bij `add_policy` (stap 6, 2026-11-30).**
- De OZ-docs zeggen: "policies are executed in the order they were added" (https://docs.openzeppelin.com/stellar-contracts/accounts/policies, opgehaald 2026-11-30). Dat klopt maar half.
- `add_context_rule` krijgt de policies als `Map<Address, Val>`. Een Soroban-`Map` is gesorteerd op sleutel. De rule bewaart ze in die volgorde: `let policies_vec = Vec::from_iter(e, policies.keys());` (`@v0.8.0:packages/accounts/src/smart_account/storage.rs:830`), de policy-ID's in dezelfde volgorde (`:836-837`), en ook `install` loopt in die volgorde (`:865`). Wie bij het aanmaken meerdere policies meegeeft, krijgt dus de adresvolgorde, niet de volgorde waarin hij ze opschreef.
- `add_policy` voegt achteraan toe: `entry.policy_ids.push_back(policy_id)` (`:1304`).
- `do_check_auth` roept `enforce` aan in de opgeslagen volgorde (`:676-686`; `get_policies` houdt de volgorde van `policy_ids` aan, `:1588-1596`). De eerste policy die faalt, bepaalt de foutcode.
- De bron in de crate (`~/.cargo/registry/.../stellar-accounts-0.8.0/src`) is gelijk aan de clone op v0.8.0, op regeleindes na (`diff -r --strip-trailing-cr`).
- Vastgelegd in de test `policy_order_add_context_rule_sorts_by_address_add_policy_appends`.
- Gevolg voor de I-tests: de harness maakt de agent-rule met alleen `simple_threshold` en voegt recipient-guard daarna toe met `add_policy`. De volgorde is dan vast: eerst simple_threshold, dan recipient-guard. T08-I test beide volgordes: zonder handtekening geeft de standaard-rule 3202 (simple_threshold faalt eerst), de omgekeerde volgorde 3903.
- Gevolg voor integrators: wie op volgorde rekent (bijv. "goedkope controle eerst", zoals de docs aanraden), moet de policies één voor één met `add_policy` toevoegen.

**4. Een verkeerde ed25519-handtekening geeft een host-fout, geen 3003.**
- `verifiers::ed25519::verify` roept `e.crypto().ed25519_verify(...)` aan en geeft daarna altijd `true` terug (`@v0.8.0:packages/accounts/src/verifiers/ed25519.rs:31-39`). Een ongeldige handtekening laat de host trappen met `Error(Crypto, InvalidInput)`. `ExternalVerificationFailed` (3003) komt alleen van een verifier die `false` teruggeeft.
- De rooktests asserten daarom `Error(Crypto, InvalidInput)` voor een handtekening van een andere sleutel en voor een handtekening over de ruwe payload.

**5. Open punt uit SPEC §7.2 beantwoord: `install` binnen `as_contract(&account, …)` haalt zijn `require_auth`.**
- De account is dan de directe aanroeper van de policy. De harness zet rules en policies dus op zonder `mock_all_auths`; alleen het minten van de SAC gebruikt `mock_all_auths`, daarna `set_auths(&[])`.
- T46 laat de echte route zien: de eigenaar tekent `add_policy` op de account met een echte handtekening.

**6. Een geslaagde `check()` laat state staan.**
- `try_invoke_contract_check_auth` draait `__check_auth` als gewone call; bij succes wordt niets teruggedraaid (`soroban-sdk-28.0.0/src/env.rs:1793-1795`, gezien door de soroban-reviewer).
- Voor recipient-guard is dat alleen de TTL. Met `spending_limit` op de rule telt elke geslaagde `check` mee in de history, net als een echte betaling (OZ#957). Tests die een limiet asserten, moeten daar rekening mee houden. Dit speelt ook bij het plafond in v0.3 (OZ#908).

**7. End-to-end naar een muxed G-adres vraagt een trustline.**
- De SAC weigert een betaling naar een G-adres zonder account en trustline met `Error(Contract, #13)` (`TrustlineMissingError`, `soroban-env-host-28.0.2/src/builtin_contracts/contract_error.rs:27`). Auth en `enforce` zijn dan al geslaagd.
- De harness maakt die entries aan zoals de eigen test van soroban-sdk (`testutils/arbitrary.rs:1811`), via de `#[doc(hidden)]`-API's `Env::host()` en `StellarAssetContract::asset()` (`World::holder`). Daarmee test `t03_muxed_end_to_end` dat de host bij een echte SAC-`transfer` naar muxed `(X, 5)` dezelfde `to` doorgeeft als de zelfgebouwde contexts.
- Muxed contract-adressen (CAP-84) blijven een testnet-vraag (SPEC §7.1).
- Een via `set_auths` geweigerde `try_`-call geeft `Error(Context, InvalidAction)` (helper `auth_failed()`), zoals punt 1 voorspelt.

### 12.9 Scout en cargo-mutants (2026-11-30)

**Scout: kon niet draaien.**
- Scout 0.3.17, geprobeerd in WSL Ubuntu 24.04 (door de eigenaar, niet in deze sessie).
- Het bouwen van `dylint_driver 4.1.2` faalt: "Error: `revparse_ext` failed for `master`" / "revspec 'master' not found" / "failed to run custom build command for `dylint_driver v4.1.2`".
- Oorzaak: `dylint_driver 4.1.2` zoekt de branch `master` van rust-clippy, die hernoemd is naar `main`. Staat niet in het issue. Bron: https://github.com/upshift-protocol/stellar-upshift-vault-contracts/pull/16 ("CI hardening, mainnet WASM monitor, and code-owners team", gemerged 2026-11-06), commit `8dbb19b`: "Scout's dylint (4.1.2) clones rust-lang/rust-clippy and checks out 'master', which clippy renamed to 'main'" en "(fixed upstream in dylint 6.3.0, not yet picked up by Scout)". Die PR omzeilt het met een git-hook die in verse clones `master` naar `main` laat wijzen, en haalt de hook weg "once Scout ships dylint >= 6.3.0".
- Upstream: https://github.com/CoinFabrik/scout-audit/issues/350 ("coinfabrik/scout:0.3.17 fails to build dylint_driver 4.1.2"), geopend 2026-11-18, open, geen reacties, geen fix of workaround (gezien 2026-11-30).
- Wel gedaan: de Scout-fouttypes zijn handmatig nagelopen in §12.4.
- Opnieuw proberen zodra Scout een versie uitbrengt met dylint >= 6.3.0. Daarna de verwachte meldingen uit SPEC §7.7 (`dynamic-storage`, `soroban-version`, mogelijk `dos-unbounded-operation`) verantwoorden.

**cargo-mutants: geen overlevende mutanten.**
- cargo-mutants 27.1.0 werkt op Windows met deze workspace en de `testutils`-feature van soroban-sdk. `cargo mutants` draait in een kopie van de tree; de uitvoer staat in `mutants.out/` (gitignored).
- Run 1, alleen `contract.rs` (`-p recipient-guard -f contracts/recipient-guard/src/contract.rs`): 42 mutanten, 35 caught, 0 missed, 0 timeout, 7 unviable. Duur 5 min.
- Run 2, het hele pakket (`-p recipient-guard`): 46 mutanten (de 42 van run 1 plus 4 in `types.rs`), 39 caught, 0 missed, 0 timeout, 7 unviable.
  - In de run zelf stond één mutant extra als unviable: `contract.rs:106:25` (`!=` → `==` op `fn_name`). Oorzaak: `LNK1104`, de Windows-linker kon het testbestand niet openen (bestandslock). Geen compileerfout van de mutatie. Opnieuw gedraaid met `-F 'replace != with == in <impl Policy for RecipientGuard>::enforce'`: 4 van 4 caught. In run 1 was hij ook caught.
- De 4 mutanten in `types.rs` (`*` → `+` en `*` → `/`): bij `TTL_EXTEND_TO` (regel 8) falen veel tests, waarschijnlijk omdat `extend_ttl` dan een drempel boven de doelwaarde krijgt (niet nagekeken); bij `TTL_THRESHOLD` (regel 9) falen precies de twee T37-tests `t37_ttl_extended_by_enforce_and_management` en `t37_ttl_extended_by_getters`.
- Niet gemuteerd: `errors.rs` en `events.rs` (alleen types en derives, geen code die cargo-mutants muteert) en de testmodules.
- De 7 unviable: `key`, `load`, `read`, `arg`, `status`, `get_recipients` en `get_recipient_status` met hun body vervangen door `Default::default()`. Dat compileert niet: de Soroban-types die ze teruggeven, hebben geen `Default`. Geen gat. Wel zijn deze functies daardoor niet als geheel weggemuteerd; de mutanten binnen `status` zijn wel gevangen.
- Valkuil op Windows: een linkerfout of bestandslock geeft `unviable`, niet `missed`. Bij een onverwachte unviable de log in `mutants.out/log/` lezen en die mutant opnieuw draaien.

### 12.10 Testnet met een echte OZ smart account (stap 7, 2026-11-30)

Alleen testnet (protocol 30). Herhalen: [scripts/testnet/README.md](scripts/testnet/README.md). Explorer: `https://stellar.expert/explorer/testnet/tx/<hash>` en `/contract/<id>`.

**Opzet**
- Zelf gedeployd uit de OZ-clone op `v0.8.0` (MIT, ongewijzigd): `multisig-account-example`, `multisig-ed25519-verifier-example`, `multisig-threshold-policy-example`. Plus recipient-guard uit deze repo.
- Rule 0 `Default`: alleen de eigenaarsleutel, geen policies (admin). Rule 1 `CallContract(XLM-SAC)`: alleen de agentsleutel, `simple_threshold(1)`, daarna recipient-guard via `add_policy` (volgorde `[threshold, guard]`, `policy_ids [0, 1]`). Wachttijd 30 ledgers, startlijst `[X, (verifier-C, Some(7))]`.
- Sleutels in de CLI-keystore (`~/.config/stellar`), niet in de repo. Fees betaald door `deployer`.
- Client: `scripts/testnet/sa.mjs` met `@stellar/stellar-sdk` 17.4.0, geen smart-account-kit. `authorizeEntry` levert de `signature_payload` (v1 of v2/CAP-71). Het script tekent `sha256(AuthDigestPreimage.to_xdr())` en zet een `AuthPayload` als signature. Daarna een enforce-simulatie, die de echte `__check_auth` draait.

**WASM-hashes (sha256, gelijk aan de upload-hash)**

| Contract | Hash |
|---|---|
| account | `223a4d56afb6c75f251e559d973e6f0b7893b300d3a67337714c4ee06cf71c2c` |
| ed25519-verifier | `e52f9ec4ab5ba4960a6a22f9e3506e1f0e08dc8e289fba54ce43c5812e1b5d29` |
| threshold-policy | `f0273a4592b59517e35c38c0af4b66033e8e92c8dcc09026d1d87addb4f09771` |
| recipient-guard | `2cb4407516d983ae45911dcf11111397674a47a35979aa68ffabf843e47b7906` |

- Het account-WASM is **niet** `c514d35e…`, de v0.8.0-hash die smart-account-kit kent (§7). Zelfde bron, andere build (toolchain `stable` uit `rust-toolchain.toml`, niet gepind). smart-account-kit zou dit account dicht laten falen (`AuthDigestSchemeError`), tenzij de hash via `authDigestSchemes` wordt toegevoegd. Ons script kijkt niet naar de WASM-hash.

**Contracten**

| Rol | ID |
|---|---|
| smart account | [`CAOZXXNT7PXIN53GVG5Y74GEIJFYQ47CUSOA42KKOT3A4P7U7YZZXFD4`](https://stellar.expert/explorer/testnet/contract/CAOZXXNT7PXIN53GVG5Y74GEIJFYQ47CUSOA42KKOT3A4P7U7YZZXFD4) |
| ed25519-verifier | [`CDRXRSR5GP2CH44ZV5YN4QYNXGSV6EVYZ2OPP3EYD6MDVA4IS5RN2TLR`](https://stellar.expert/explorer/testnet/contract/CDRXRSR5GP2CH44ZV5YN4QYNXGSV6EVYZ2OPP3EYD6MDVA4IS5RN2TLR) |
| simple_threshold | [`CBB4AFINYDKR2PJPFRBYMDVB4BRJIUOYXROP7S5IOBSJ4WAGHLM4S2R4`](https://stellar.expert/explorer/testnet/contract/CBB4AFINYDKR2PJPFRBYMDVB4BRJIUOYXROP7S5IOBSJ4WAGHLM4S2R4) |
| recipient-guard | [`CCBIQ42GNBVCKFGXXYYMJ74LQNYOCQ7N55Z6GTZ6AOBBFRYGVDI7UHP7`](https://stellar.expert/explorer/testnet/contract/CCBIQ42GNBVCKFGXXYYMJ74LQNYOCQ7N55Z6GTZ6AOBBFRYGVDI7UHP7) |
| XLM-SAC | `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC` |

Adressen: X `GC44VHM3ARONNNUAY2AFRMY3EYZVZAD7POFPXTPDVCLXPHIQ7GHOO7JR`, Y `GCXNNOS5VK7XHE32AHBZ2PE45TFFGXLAQ5XU4JEKP45SPGGOBSGPTICM`, Z `GCW5QQC2FTZACF4TT4ZYXQ5DWWLTQ5MQ4FRT2JZVPILC2YWUYND4XDMO`. Eigenaar-pubkey `5d44ef50…8543`, agent-pubkey `91a7617b…2854`.

**Transacties**

| Stap | Hash |
|---|---|
| upload account | [`8e00c3d0…`](https://stellar.expert/explorer/testnet/tx/8e00c3d046d5712853cf6dd958ece2674de15b10dd1aab3566cd5488f68ca77e) |
| upload verifier | [`aa62792d…`](https://stellar.expert/explorer/testnet/tx/aa62792d700d4b4d1d337f86fe43ef48fde170e8beee3d17ba2d9af1f997bdfa) |
| upload threshold | [`f5a8a3ad…`](https://stellar.expert/explorer/testnet/tx/f5a8a3ada39fead9595261b97efad4f0f90aa8cf272e6d8223a3381fd8ec73a1) |
| upload recipient-guard | [`f3d12406…`](https://stellar.expert/explorer/testnet/tx/f3d12406f4f3b1f67f8995d6c688354979a603680d433ecd816c8c635d15639e) |
| deploy verifier | [`d2454f57…`](https://stellar.expert/explorer/testnet/tx/d2454f57277f0cfa1a9aa63a2fd384b012b5cc8647062d60bf66d7f756dde25e) |
| deploy threshold | [`4a6f6f81…`](https://stellar.expert/explorer/testnet/tx/4a6f6f81d6d3a74a1a06e41b8c49fc11cc704c394d345733b1c8a2614a767e8e) |
| deploy recipient-guard | [`9a6a381a…`](https://stellar.expert/explorer/testnet/tx/9a6a381a1164d750aabae76b0d6238783e8a48722f41d7521d23cdb5c6624a46) |
| deploy account | [`1b22b725…`](https://stellar.expert/explorer/testnet/tx/1b22b725f4b8253f76aa8d10c334deffa6803af467a8ce3a8e5ab24d939e0c04) |
| 100 XLM naar account | [`ad75a0b8…`](https://stellar.expert/explorer/testnet/tx/ad75a0b80d483d0cc9a7b6b27b74c3ded6c9fec7487ce25e6c25f204e68365e5) |
| `add_context_rule` (rule 1) | [`0b2ccac9…`](https://stellar.expert/explorer/testnet/tx/0b2ccac9348075976c26e55383ff4e70d9c6e73e44dfb2103d16ecad8439f0f6) |
| `add_policy` recipient-guard | [`077399bd…`](https://stellar.expert/explorer/testnet/tx/077399bd5ee8a997c5fb35cdf96f4260ae962e9d74a51b821d5bcf6b88a40b3c) |
| agent → X, 1 XLM | [`2caf612b…`](https://stellar.expert/explorer/testnet/tx/2caf612b4003a58aba929505470c2bcf8201603fee45d0726ef6eb564654659e) |
| `add_recipient` Z | [`5783b604…`](https://stellar.expert/explorer/testnet/tx/5783b6049b457e2b4514682a449dbae6bb9da8adf06fdfe87d038446920ab4eb) |
| agent → `W…`(verifier, 7), 1 XLM | [`4dd9eae2…`](https://stellar.expert/explorer/testnet/tx/4dd9eae204bf696154d5f7f03b9436618a313c32558db24b491a466c3c4d3275) |
| agent → Z na de wachttijd, 1 XLM | [`f7994c7f…`](https://stellar.expert/explorer/testnet/tx/f7994c7f845d3456eb9ed471bb5e78263eb06f03714a97b4305093aa326c4ddb) |

**Bewijs**
1. **Naar X geslaagd.** Saldo account 1000000000 → 990000000 stroops, X 100000000000 → 100010000000. De fee betaalde `deployer`.
2. **Naar Y geweigerd met 3906.** Alleen een enforce-simulatie, niet verstuurd (afspraak). De host geeft `Error(Auth, InvalidAction)`. De diagnostische events tonen: verifier `verify` → `true`, `simple_threshold.enforce` slaagt, recipient-guard faalt met `Error(Contract, #3906)`, en de account geeft die door uit `__check_auth`. Saldo Y blijft 100000000000.
3. **Wachttijd.** `add_recipient(account, 1, Z)` op ledger ~5995646 geeft `Pending(5995676)`. Een betaling naar Z in die periode: simulatie `Error(Contract, #3907)`. Na ledger 5995676 is de status `Active` en slaagt de betaling: account 980000000 → 970000000, Z 100000000000 → 100010000000.
4. **Muxed contract-adressen (CAP-84, SPEC §7.1): werkt met SDK 28.** Lijstregel `(verifier-C, Some(7))`.
   - Naar `WDRXRSR5…A5YSK` = (verifier-C, 7): verstuurd, geslaagd. Saldo verifier-C 0 → 10000000.
   - Naar `WDRXRSR5…BCPNI` = (verifier-C, 8): simulatie `#3906`.
   - Naar `CDRXRSR5…TLR` zonder id: simulatie `#3906`.
   - In de diagnostische events komt `to` in de `enforce`-context binnen als `ScAddress` type 5 (`muxedContract`, `id 8`, contract-ID van de verifier). Dat beantwoordt open vragen 2, 3 en 4: `MuxedAddress::try_from_val` + `.address()` / `.id()` uit een met SDK 28 gebouwd contract werkt op een `W…`-ontvanger, en de SAC accepteert een muxed contract-adres als `to`.
5. **SPEC §2-opzet bevestigd** met `get_context_rule`: de agentsleutel zit alleen in rule 1, de eigenaar alleen in rule 0. `get_context_rules_count` = 2.

**Ook gezien**
- RPC-simulatie zonder auth-entries geeft v2-credentials (`sorobanCredentialsAddressV2`, CAP-71). De `signature_payload` hangt dan ook aan het account-adres. `authorizeEntry` regelt dat; de OZ-account accepteert het.
- `cargo test` na deze stap: 157 passed.

**Open**
- Niet op testnet getest: de agent die zelf `add_recipient` probeert (verwacht 3002/3016, SPEC §2). Kan als losse simulatie.
- Een mislukte transactie met 3906 on-chain (met hash) is niet gemaakt; het bewijs is de enforce-simulatie.
- Het transfer-event van de W-betaling (bevat het `to_muxed_id` 7?) niet nagekeken.

### 12.11 x402 (exact scheme) met recipient-guard op testnet (2026-11-30)

Alleen testnet. Facilitator: de echte code van `@x402/stellar` 2.31.0, in hetzelfde proces (`node sa.mjs x402 …`). Geen HTTP-laag, geen facilitator van derden. Herhalen: [scripts/testnet/README.md](scripts/testnet/README.md).

**Resultaat**
- **recipient-guard is x402-compatibel.** Via een rule met alleen recipient-guard slaagt verify en settle naar X. Naar Y faalt verify met 3906 in de simulatie.
- **`simple_threshold` is dat niet.** Elke rule met `simple_threshold` faalt de event-check, net als `spending_limit` in x402#3764.

**Wat de facilitator controleert (2.31.0, bron nagelezen in `node_modules`)**
- `verify`: precies één op `transfer` op `asset` → `payTo` en bedrag → `simulateTransaction(tx)` → `minResourceFee + inclusionFee ≤ maxTransactionFeeStroops` → `validateSimulationEvents` → auth-entries.
- `validateSimulationEvents`: elk event van het type `contract` moet `transfer` zijn, van het asset-contract, en het moet er precies één zijn. Anders `invalid_exact_stellar_payload_event_not_transfer`.
- Auth-entries: adres-credentials v1 of v2 (CAP-71), expiration ≤ maxLedger + 2, geen sub-invocations, de payer heeft getekend.
- `settle` bouwt de tx opnieuw op met de facilitator als source en de sorobanData uit de eigen simulatie.
- 2.31.0 hangt af van `@stellar/stellar-sdk ^16.4.1`. npm installeert die genest; onze scripts blijven op 17.4.0. Client en facilitator wisselen alleen base64-XDR uit.

**Events en fees van de bestaande betalingen (rule 1, `[simple_threshold, recipient-guard]`)**

| tx | contract-events | resource fee (opgegeven) | fee betaald | rent |
|---|---|---|---|---|
| 2caf612b (→ X) | `simple_enforced` (simple_threshold), `transfer` | 125974 | 106896 | 93933 |
| 4dd9eae2 (→ W…) | idem | 227873 | 195428 | 182903 |
| f7994c7f (→ Z) | idem | 19461 | 14276 | 1312 |

- De account, de verifier en recipient-guard sturen geen events. Alleen `simple_threshold` stuurt `simple_enforced`, met `{authenticated_signers, context, context_rule_id}`.
- Het niet-terugbetaalbare deel is steeds ~11k. Het verschil zit in rent. In 2caf612b was dat de TTL-verlenging van de `AccountContext`-entry van `simple_threshold` (key-hash `70a06fb6…`, ledger 6116559 → 6514043). De oorzaak van 4dd9eae2 is niet nagekeken (waarschijnlijk een nieuwe SAC-balance-entry voor de verifier).

**Bevinding: de standaard-x402-client kan niet tekenen voor een OZ smart account.**
- `ExactStellarScheme.createPaymentPayload` (client) roept `signAuthEntries({ address, signAuthEntry, expiration })` aan zonder eigen `authorizeEntry`. `signAuthEntry` geeft bytes terug. De SDK maakt daar een ed25519-accounthandtekening van en controleert die tegen het adres van de entry.
- Voor een C-adres faalt dat: in SDK 16.4.1 via `Keypair.fromPublicKey(C…)`, in 17.4.0 met een expliciete fout ("sign for a contract address with a callback returning { signatureScVal }"). Een eigen `signAuthEntry` is dus niet genoeg.
- Onze client volgt de stappen van 2.31.0 één voor één (`AssembledTransaction.build` → maxLedger zoals de client → `signAuthEntries`). Het enige verschil: een eigen `authorizeEntry` die een OZ v0.8 `AuthPayload` als `signatureScVal` teruggeeft (dezelfde ondertekening als `sa.mjs`, §12.10). SDK 17.4 ondersteunt die parameter (`contract/assembled_transaction.js:648-727`).

**Opzet**
- Nieuwe rule 2 `agent-x402`: `CallContract(XLM-SAC)`, signer `External(verifier, agent2)` (pubkey `5da00dc1…bc24`), alleen recipient-guard (`delay 30`, lijst `[X]`), geïnstalleerd via `add_context_rule`. Klopt met SPEC §2: met één signer is `simple_threshold` niet nodig, en `agent2` zit alleen in deze rule. Rule 1 bleef ongewijzigd, voor de vergelijking.
- Facilitator: sleutel `facilitator` (`GBUCEJJT…SL7A`, friendbot) in de CLI-keystore, `createEd25519Signer(secret, "stellar:testnet")`.
- `maxTransactionFeeStroops = 300000`: boven de opgegeven resource fee van de duurste gemeten agentbetaling (227873) en boven de ~290k uit #3764, zodat een rent-piek verify niet vals laat falen. De facilitator kan zo hooguit 0,03 XLM per tx kwijtraken. De standaard is 50000.
- `maxTimeoutSeconds 60`, bedrag 10000000 (1 XLM), asset XLM-SAC.

**Transacties**

| Stap | Hash |
|---|---|
| `add_context_rule` rule 2 | [`a88d96d8…`](https://stellar.expert/explorer/testnet/tx/a88d96d8f1a765c40d22ef83c788f55b0f554dceb6814aa0c3ed215b45808812) |
| TTL `ContextRuleData(2)` | [`85af40dd…`](https://stellar.expert/explorer/testnet/tx/85af40dd79c01cd32b8bdbed02daa8ae1d78f4dfb0049ef6c3539091fe45ff63) |
| TTL `SignerData(2)` | [`e90e0a77…`](https://stellar.expert/explorer/testnet/tx/e90e0a77cefaf6449e23be496b571c97ea26cbe5a987c32f5fcec6f9b76d3bc8) |
| x402 settle, rule 2 → X, 1 XLM | [`ae547a3e…`](https://stellar.expert/explorer/testnet/tx/ae547a3e3be4908f60e27915184157c250f3f5a46ad01c8ca9da5ffd00ad7bb3) |

**Bewijs**
1. **(a) Rule 2 → X: verify en settle geslaagd.**
   - verify `{"isValid":true}`, `minResourceFee 16970`. Enig contract-event in de simulatie: de `transfer` van de SAC.
   - settle `success: true`, tx `ae547a3e…` op ledger 5996271. Source is de facilitator. Resource fee 16970, betaald 11999, waarvan rent 1312. On-chain ook alleen het `transfer`-event.
   - Saldo account 970000000 → 960000000, X 100010000000 → 100020000000.
2. **(b) Rule 2 → Y: verify geweigerd.** verify `invalid_exact_stellar_payload_simulation_failed`. De facilitator logt alleen `HostError: Error(Auth, InvalidAction)`. De diagnostische events van dezelfde simulatie tonen recipient-guard `Error(Contract, #3906)`, en de account geeft die door. Er is niets verstuurd.
3. **(4) Rule 1 → X: #3764-mechanisme gereproduceerd.** De simulatie slaagt (`minResourceFee 19461`), met als contract-events `simple_enforced` (simple_threshold) en `transfer`. verify geeft `invalid_exact_stellar_payload_event_not_transfer`. Dit is dezelfde controle en dezelfde fout als in #3764, met `simple_threshold` in plaats van `spending_limit`. `spending_limit` is niet zelf gedeployd.

**Bevinding: `fee_exceeds_maximum` bij het eerste gebruik van een nieuwe rule.**
- Eerste x402-dry-run via de net gemaakte rule 2: `minResourceFee 444000`. verify gaf `invalid_exact_stellar_payload_fee_exceeds_maximum` ("simulation-derived fee 444100 stroops exceeds ceiling 300000 stroops"). De events waren in orde: alleen de `transfer`.
- Oorzaak: de OZ-account verlengt bij elke read de TTL van zijn persistent entries zodra er minder dan 29 dagen over zijn, tot 30 dagen (`get_persistent_entry`, `stellar-accounts-0.8.0/src/smart_account/storage.rs:1604-1614`; `SMART_ACCOUNT_EXTEND_AMOUNT = 30 * DAY_IN_LEDGERS`, `SMART_ACCOUNT_TTL_THRESHOLD = EXTEND_AMOUNT - DAY_IN_LEDGERS`, `mod.rs:570-571`). `add_context_rule` maakt `ContextRuleData(id)` en `SignerData(id)` aan met de minimale TTL (hier 120944 ledgers over). De eerste betaling via die rule betaalt dus de rent om beide naar 30 dagen te brengen.
- Niet recipient-guard: zijn entry voor rule 2 had na `install` al 518385 ledgers over.
- Na het verlengen van beide entries (`stellar contract extend`, 518400 ledgers, betaald door `deployer`: [`85af40dd…`](https://stellar.expert/explorer/testnet/tx/85af40dd79c01cd32b8bdbed02daa8ae1d78f4dfb0049ef6c3539091fe45ff63) fee 213086, [`e90e0a77…`](https://stellar.expert/explorer/testnet/tx/e90e0a77cefaf6449e23be496b571c97ea26cbe5a987c32f5fcec6f9b76d3bc8) fee 161069) zakte `minResourceFee` naar 16970 en gaf verify `isValid: true`.
- Hetzelfde patroon komt terug zodra een entry weer onder de 29 dagen zakt. Elke policy met eigen TTL-logica doet mee: in tx 2caf612b kwam 93933 van de 106896 stroops uit de verlenging van de `AccountContext`-entry van `simple_threshold`. Het ~290k-bedrag uit x402#3764 heeft waarschijnlijk dezelfde oorzaak (niet nagekeken).
- **Tip voor integrators:** verleng de TTL van een nieuwe agent-rule (`ContextRuleData(id)`, `SignerData(id)`, en de entries van de policies) meteen na `add_context_rule`, bijvoorbeeld met `stellar contract extend --key-xdr …`. Anders faalt de eerste x402-betaling in verify op het fee-plafond van de facilitator (standaard 50000), of betaalt de facilitator de rent. Een monitor die deze TTL's ruim boven de drempel houdt, voorkomt de latere pieken.

**Gevolgen**
- Wie recipient-guard met x402 wil gebruiken, zet de agent-rule op met één signer en zonder `simple_threshold`. Met meerdere verplichte signers (SPEC §2, lege signerset) is er nu geen x402-compatibele opzet met de OZ-policies: `simple_threshold` en `weighted_threshold` sturen allebei een event in `enforce` (`simple_enforced`, `weighted_enforced`; `stellar-accounts-0.8.0/src/policies/simple_threshold.rs:181-204`, `weighted_threshold.rs:312-341`, alleen in de bron nagelezen). Dat blijft zo zolang x402 alleen `transfer`-events toelaat.
- recipient-guard moet ook in v0.3 (plafond) geen event sturen in `enforce`. Anders verliest hij deze compatibiliteit.

**Open**
- De HTTP-laag (x402 resource server, paywall, `x402Facilitator`-registratie) is niet getest. Alleen `ExactStellarScheme.verify` en `settle` direct.
- `@x402/stellar` 2.32.0 (20-11-2026, gebouwd op SDK 17.4) is niet getest. Bijgewerkt: getest als build van x402 PR #3860, zie §12.13.
- `spending_limit` zelf is niet gedeployd; #3764 is alleen via hetzelfde mechanisme gereproduceerd.
- De rent-piek die recipient-guard zelf veroorzaakt als zijn entry onder `TTL_THRESHOLD` zakt, is niet gemeten. Bijgewerkt: samen met de OZ-entries gemeten in §12.13.

### 12.12 guard-check op testnet (2026-11-30)

Controle-tool uit "Ideeën" (v0.4), gebouwd in [tools/guard-check/](tools/guard-check/README.md). Alleen lezen: simulatie vanaf de null-account en `getContractData`, geen sleutels. 20 unittests op vaste voorbeeld-rules.

**Hoe de rules te lezen zijn (stellar-accounts 0.8.0)**
- `get_context_rules_count` telt de bestaande rules, verlopen rules inbegrepen (`Count`: +1 bij `add_context_rule`, −1 bij `remove_context_rule`, `storage.rs:878, 1059-1061`).
- `NextId` stijgt alleen (`storage.rs:813, 874`). Er is geen view-functie voor; de tool leest het uit de instance storage. Daarna `get_context_rule` voor elke ID onder `NextId`, met 3000 `ContextRuleNotFound` overgeslagen, en een controle dat het aantal gelijk is aan `get_context_rules_count`.
- Dat beantwoordt de open vraag uit "Ideeën": de 0.8.0-view-functies zijn genoeg, zonder indexer.

**Run tegen de account uit §12.10** (`--agent agent --agent agent2 --owner owner`):
- Gezonde stand: 0 CRITICAL, 0 HIGH, 2 MEDIUM (`SHORT_DELAY` op rule 1 en 2, delay 30 < 17280), en INFO `NOT_X402_COMPATIBLE` op rule 1 (simple_threshold) plus de ontvangerslijsten. Exitcode 0.
- Bewust foute rule 3 `CallContract(recipient-guard)` met de agentsleutel ([`22e69756…`](https://stellar.expert/explorer/testnet/tx/22e69756b5faaaccf38025d457945b6220be929bd29d0e77a67af66fec955735)): CRITICAL `AGENT_IN_GUARD_RULE` en HIGH `OWNER_RULE_HAS_FOREIGN_SIGNER` op rule 3, INFO `LOW_TTL` (`ContextRuleData(3)` 120959 ledgers over). Exitcode 1.
- Na `remove_context_rule(3)` ([`9d262a6a…`](https://stellar.expert/explorer/testnet/tx/9d262a6a5c22cedcd16845ce76f2f4f3d664a6a3949a646fc1a29f555025cab4)): `rules: 3 (NextId 4)`, weer de gezonde stand en exitcode 0. Het gat in de ID's wordt goed afgehandeld.

**Open**
- Policy-herkenning gaat op functienaam. `get_threshold` is gezien in de gedeployde simple_threshold. Voor weighted_threshold en spending_limit zijn alleen de bibliotheekfuncties nagekeken, niet de OZ-voorbeeldcontracten.
- Niet te controleren zonder events of indexer: een wees-entry (`PolicyRemoved` zonder `RecipientGuardUninstalled`, N-16).

### 12.13 x402 PR #3860 op testnet, fee-meting en TTL-verlenging (2026-12-02)

Alleen testnet. Doel: x402-foundation/x402#3860 ("let a contract account sign its own auth entries") testen met de account uit §12.10, via rule 2 uit §12.11.

**Resultaat**
- **De PR werkt voor een OZ v0.8.0 smart account.** De standaard-client `ExactStellarScheme` (client) tekent via de nieuwe `ClientStellarSigner.authorizeEntry` met ons `AuthPayload`. verify en settle slagen. Dit lost de bevinding uit §12.11 op ("de standaard-x402-client kan niet tekenen voor een OZ smart account"), en ook x402#4453.
- **Fee bij TTL-verlenging (open punt 8, DoS.2.R.3):** 93073 stroops betaald, waarvan 82383 rent. Plafond 300000. Geen `fee_exceeds_maximum`.

**Opzet**
- Build: GitHub-merge-ref `refs/pull/3860/merge` = `fe63ef4` (PR-head `30c91d1` op main `a7ed5d4`). PR-head zelf staat op 2.28.0 en SDK 16, 341 commits achter main; daarom de merge-ref.
- Gebouwd in `C:\Users\beldi\Desktop\Belvi\APPS\_contrib\x402` met pnpm 11.1.1: `pnpm install --frozen-lockfile --filter "@x402/stellar..."`, `pnpm --filter "@x402/stellar..." build`, `pnpm pack`. Tarball `x402-stellar-2.32.0.tgz`, sha256 `a290d1ccaae8292b15bca1e6c5697312a56fd760e81c110df9b0bdfdb85fbd36`, afhankelijk van `@stellar/stellar-sdk ^17.4.0` en `@x402/core ~2.32.0`.
- In `scripts/testnet` met `npm install --no-save <tarball>`. `npm ls`: één `@stellar/stellar-sdk@17.4.0` (deduped). Met 2.31.0 zijn het er twee (genest 16.4.1). Na de test `npm ci`: terug naar 2.31.0, `package.json` en lockfile ongewijzigd.
- `sa.mjs` (branch `x402-pr-3860`, commit `c38d36b`, niet op master): `payX402` gebruikt de client van `@x402/stellar/exact/client` met signer `{ address: account, signAuthEntry: stub die gooit, authorizeEntry: authorizeEntry(entry, authPayloadSigner(kp, ruleId), exp, pp, account) }`. De eigen kopie van `createPaymentPayload` (`AssembledTransaction.build`, maxLedger, `signAuthEntries`) is weg. Werkt pas met een release die #3860 bevat.
- Unittests van de build: `pnpm --filter @x402/stellar test` 10 bestanden, 189 tests geslaagd, waaronder de twee nieuwe ("forwards a signer's authorizeEntry", "omits authorizeEntry entirely").

**Runs** (`node sa.mjs x402 2 <to> 10000000`, X = `GC44…O7JR`, Y = `deployer` `GAIM…FO22`, niet op de lijst)

| Run | Code | Pakket | Naar | Resultaat |
|---|---|---|---|---|
| R0 | master | 2.31.0 | X | verify `isValid: true`, `minResourceFee 110023`, alleen SAC-`transfer` |
| R1 | branch | 2.31.0 | X | `Error: signAuthEntry called: authorizeEntry override was not forwarded` (SDK-standaardpad `base/auth.js`) |
| R2 | branch | PR-build | X | verify `isValid: true`, `minResourceFee 110088`, alleen SAC-`transfer` |
| R3 | branch | PR-build | Y | client gooit `SimulationFailedError: … HostError: Error(Auth, InvalidAction)` in de simulatie na het tekenen; geen verify |
| R3-controle | master | 2.31.0 | Y | diagnostic recipient-guard en account `Error(Contract, #3906)`, verify `invalid_exact_stellar_payload_simulation_failed` |
| R4 | branch | PR-build | X, `--send` | settle `success: true`, zie hieronder |

- R1 laat zien dat 2.31.0 de override negeert: de bug die de PR oplost.
- R3: met de PR-client faalt een niet-toegestane ontvanger al in de client, vóór de facilitator. De contractcode (3906) is in dat pad niet te zien; de controle met master toont hem.

**R4**
- tx [`92448ed4…`](https://stellar.expert/explorer/testnet/tx/92448ed49b80c56d5fee67261f404b34ac36668f0fc7d7de42d04cc4cf40ff31), ledger 6029319. Source en fee-betaler: facilitator `GBUC…SL7A`, geen fee bump. Auth: `context_rule_ids: [2]`.
- Simulatie vóór verzenden: `minResourceFee 110203`, alleen SAC-`transfer`.
- Fee: opgegeven 110303 (resource fee 110203), betaald 93073 = niet-terugbetaalbaar 10121 + terugbetaalbaar 82852, waarvan rent 82383. On-chain alleen het `transfer`-event.
- Saldo account 960000000 → 950000000, X 100020000000 → 100030000000.

**Fee-meting (open punt 8, DoS.2.R.3)**
- Vóór R4 hadden `AccountContext(account, 2)` (recipient-guard), `ContextRuleData(2)` en `SignerData(2)` (OZ-account) ~485400 ledgers over, onder de drempel van 29 dagen (501120). R4 verlengde alle drie tot ledger 6547719 (= 6029319 + 518400).
- recipient-guard verlengt zijn entry dus zoals bedoeld (`TTL_THRESHOLD` → `TTL_EXTEND_TO`).
- De rent (82383) is voor de drie entries samen. Het deel van recipient-guard is niet apart te zien. Bij een grotere achterstand (entry dichter bij de minimale TTL) is de rent hoger; zie de 444000 in §12.11.
- Instance en code van recipient-guard, account, verifier en threshold bleven ongewijzigd: geen van de contracten verlengt zijn eigen instance (de oude guard-build van vóór de fix, en OZ v0.8.0 ook niet).

**TTL-verlenging account, verifier en threshold (optie A)**
- Reden: alle contracten van 2026-11-30 archiveren binnen 15 ledgers (6116501-6116514, ~2026-12-07 01:16 UTC). Open punt 12(b) moet alleen recipient-guard testen. Daarom zijn account, verifier en threshold (instance en code) verlengd. recipient-guard bewust niet.
- `stellar contract extend --ledgers-to-extend 241920` (14 dagen), betaald door `deployer`:

| Entry | tx | ledger | fee betaald | nieuwe liveUntil |
|---|---|---|---|---|
| account instance | [`4d47f1be…`](https://stellar.expert/explorer/testnet/tx/4d47f1be482d91ddbb0616b9a1b5e656d4fce25992db7bbd337c4cec4b09b92f) | 6029444 | 71028 | 6271364 |
| account code `223a4d56…` | [`4485f467…`](https://stellar.expert/explorer/testnet/tx/4485f467ea90a867acb948c62e8845db917b00ae06c6f1133deb87882e4a327e) | 6029446 | 66477931 | 6271366 |
| verifier instance | [`2298f036…`](https://stellar.expert/explorer/testnet/tx/2298f0368abd5048183288fddd4525743150912de123960991f1b5e54820ddf3) | 6029447 | 29906 | 6271367 |
| verifier code `e52f9ec4…` | [`57e27c64…`](https://stellar.expert/explorer/testnet/tx/57e27c640a78d1b3ec4bd04fd4c252a473075e6dc9162a778a08d3ae34f65b38) | 6029448 | 4147773 | 6271368 |
| threshold instance | [`8848fb9e…`](https://stellar.expert/explorer/testnet/tx/8848fb9ee2e95708e811653c203bce4ac4721374f089b7aa36624226a52ce17d) | 6029449 | 29906 | 6271369 |
| threshold code `f0273a45…` | [`fa1a6e70…`](https://stellar.expert/explorer/testnet/tx/fa1a6e70a406414ffe4a055e7c7041bf5eef3700a91ea4e7a8e36221f46e6deb) | 6029450 | 17702564 | 6271370 |

- Totaal 88459108 stroops (8,85 XLM). De simulatie schatte ~10,16 XLM.
- Controle na verzenden (ledger 6029453): de zes entries staan op 6271364-6271370 (~2026-12-16), boven 6116512. recipient-guard ongewijzigd: instance 6116512, code 6116506.
- De code-entries kunnen gedeeld zijn met andere contracten op testnet met dezelfde WASM.

**Open**
- Open punt 12(b): na ledger 6116512 archiveren alleen instance en code van recipient-guard. Dan de archiveringstest doen vóór ~2026-12-16 (6271364). Bijgewerkt: gedaan op 2026-12-08, zie §12.14.
- Werkt `AssembledTransaction` (SDK 17.4) met een simulatie die automatisch herstelt? Alleen relevant voor 12(b) via x402. Bijgewerkt: het `AssembledTransaction`-deel is gedaan op 2026-12-08, zie §12.15. Het x402-deel blijft open.
- De HTTP-laag van x402 is nog steeds niet getest.

### 12.14 Archiveringstest 12(b) op testnet (2026-12-08)

Alleen testnet. Doel: open punt 12(b) (THREAT-MODEL.md, open item 12) met het oude recipient-guard `CCBI…UHP7`, waarvan instance en code gearchiveerd zijn (§12.13).

**Resultaat**
- **12(b) geslaagd.** Een gesimuleerde betaling naar een ontvanger op de lijst slaagt met auto-restore. Een ontvanger buiten de lijst krijgt 3906. Een transactie zonder restore-lijst faalt met `entry_archived` en er beweegt geen geld behalve de fee.

**Opzet**
- Rule 2 (`agent2`, alleen recipient-guard, §12.11), 0,1 XLM (1000000 stroops) vanaf de account uit §12.10. Fee betaald door `deployer`.
- Vooraf (ledger 6145139): guard-instance en code `2cb44075…` met `liveUntilLedgerSeq` 0, `lastModifiedLedgerSeq` 5995553 en 5995547.
- Script buiten de repo, met de ondertekening uit `sa.mjs` (record → `authorizeEntry` → enforce). Niets hersteld of verlengd; alleen stap 3 is verstuurd.

**Stappen**
1. **Simulatie naar X slaagt.** Geen `restorePreamble`. `transactionData.ext` = `{"v1":{"archived_soroban_entries":[2,4]}}`: readWrite[2] is de guard-instance, readWrite[4] de guard-code, verder niets. `minResourceFee` 23917474.
2. **Simulatie naar Y geeft #3906.** Diagnostic events: verifier `verify` → `true`, recipient-guard `Error(Contract, #3906)` in `enforce`, de account geeft die door uit `__check_auth`, en de SAC meldt `Error(Auth, InvalidAction)` ("failed account authentication with error").
3. **Tx zonder restore-lijst faalt.** Dezelfde geldige betaling naar X, met de footprint uit de simulatie maar `sorobanData.ext` = `v0`.
   - tx [`9801661f…`](https://stellar.expert/explorer/testnet/tx/9801661fb8c08e3115a91138dc6d5ba0c7dc8c696293adcf3e8eaab20b1b3b64), ledger 6145147, `FAILED` met `invoke_host_function: entry_archived` (SDK `invokeHostFunctionEntryArchived`, -4). Diagnostic: "trying to access an archived contract data entry" voor de guard-instance.
   - Opgegeven fee 23917595, `fee_charged` 23831.
   - Saldo account 950000000 en X 100030000000 ongewijzigd. `deployer` 98827677642 → 98827653811 (−23831).
4. **Na de tx (ledger 6145148):** instance en code nog steeds `liveUntilLedgerSeq` 0, `lastModifiedLedgerSeq` ongewijzigd. De test is te herhalen tot account, verifier en threshold archiveren (~6271364). Bijgewerkt: de guard is in §12.15 hersteld, zie daar.

**Open**
- Het x402-pad met `archivedSorobanEntries` (§12.13, open).
- Niet getest: een echte tx mét restore-lijst. Bewust niet, want daarna is de guard weer actief en is de test niet te herhalen. Bijgewerkt: gedaan via `AssembledTransaction`, zie §12.15.
- 12(a) (verse deployment van het gefixte contract) blijft open.

### 12.15 AssembledTransaction met gearchiveerde guard (2026-12-08)

Alleen testnet. Doel: het `AssembledTransaction`-deel van de open vraag in §12.13: werkt de JS-SDK met een simulatie die automatisch herstelt? Zelfde guard en opzet als §12.14.

**Resultaat**
- **Het werkt zonder `restore: true`.** `AssembledTransaction` neemt de restore-lijst uit de simulatie mee, en de verstuurde betaling slaagt en herstelt de guard-instance en -code.

**Opzet**
- Rule 2 (`agent2`), 0,1 XLM (1000000 stroops) naar X vanaf de account uit §12.10. Fee betaald door `deployer`.
- `@stellar/stellar-sdk` 17.4.0 uit `scripts/testnet`. De SDK-regels hieronder komen uit de TS-bron in de source maps (`lib/cjs/**/*.js.map`).
- Script buiten de repo: `contract.Client.from` voor de XLM-SAC, `client.transfer`, `signAuthEntries` met een eigen `authorizeEntry` (zoals `sa.mjs`), dan `simulate()`. Zonder authMode simuleert de RPC in enforce zodra er auth-entries zijn (RPC-docs, simulateTransaction).

**Deel A (alleen simulatie)**
- `Client.from` laadt een SAC met de ingebouwde `SAC_SPEC` (`src/contract/client.ts:301-306`).
- `restorePreamble` ontbrak, dus `restore: true` doet niets (`src/contract/assembled_transaction.ts:717` vereist `isSimulationRestore`).
- Toch bevatten `tx.built` en `tx.simulationData.transactionData` `archived_soroban_entries: [2,4]` = guard-instance en guard-code, verder niets. Dat komt via `assembleTransaction` (`assembled_transaction.ts:747`), dat de volledige `transactionData` overneemt (`src/rpc/transaction.ts:105`).
- Na deel A nog steeds `liveUntilLedgerSeq` 0 (ledger 6145415).

**Deel B (één keer verstuurd)**
- Vooraf: TTL 0/0 (ledger 6145472), en `[2,4]` ook in de getekende envelope (`tx.sign()`, daarna `tx.send()`).
- tx [`440815cd…`](https://stellar.expert/explorer/testnet/tx/440815cd6cfafb8fd62d68c17a8e4aa4fa3126101e4e6fda097778afa60d3fc3), ledger 6145474, `SUCCESS`.
- Opgegeven resource fee 24063682. `fee_charged` 20924175 = niet-terugbetaalbaar 25318 + terugbetaalbaar 20898757 + inclusion fee 100, waarvan rent 20898288.
- Saldo account 950000000 → 949000000, X 100030000000 → 100031000000 (+0,1 XLM), `deployer` −20924175.
- Daarna guard-instance en -code live tot 6266433 (120959 ledgers na 6145474), `lastModifiedLedgerSeq` 6145474.

**Gevolg**
- 12(b) is opnieuw te doen na ledger 6266433, zolang account, verifier en threshold nog live zijn (tot ~6271364). Afgeleid, niet getest.

**Open**
- Het x402-pad met `archivedSorobanEntries` (§12.13).

---

## Ideeën

### Reviewfase: cargo-mutants

`cargo-mutants` draaien op `contract.rs` om te controleren of de tests echt falen als een controle wegvalt, omgedraaid wordt of van plaats wisselt. Aanleiding: de volgordetests van 2026-11-30 (T21, T22, T24, T25, T30, T33) zijn alleen geslaagd tegen correcte code; dat ze een omgedraaide volgorde vangen, volgt uit de verwachte foutcodes maar is niet gedraaid. Elke overlevende mutant wijst op een ontbrekende of te zwakke test. **Gedaan 2026-11-30:** geen overlevende mutanten, zie §12.9.

### v0.4: controle-tool voor de rules van een account

Gevolg van N-01 (§12.2, punt 1; SPEC §2 "Harde eisen aan de integrator"). recipient-guard kan zelf niet zien hoe de account is ingericht. Een tool kan dat wel, vóór en na het installeren.

- **Vorm:** een CLI en/of een MCP-server. Invoer: account-adres, netwerk (alleen testnet), agentsleutel en het adres van recipient-guard.
- **Werking:** de context rules van de account lezen (`get_context_rule` per ID; tellen via `get_context_rules_count`) en per rule type, signers, policies en `valid_until` controleren.
- **Waarschuwen als de agentsleutel zit in:**
  1. een `Default`-rule;
  2. een rule `CallContract(<recipient-guard>)`;
  3. een rule `CallContract(<account zelf>)`.
- **Ook nuttig om te melden:**
  - de agent-rule heeft geen recipient-guard (meer), bijvoorbeeld na `remove_policy` (SPEC §2, eis 6);
  - de agent-signer is `Delegated` in plaats van `External` (eis 3);
  - recipient-guard staat op een rule die de account of recipient-guard zelf target (eis 5);
  - de agent-rule heeft meer signers dan verwacht (eis 4);
  - een `PolicyRemoved` zonder `RecipientGuardUninstalled` (wees-entry, SPEC §5 "Monitoring").
- **Open:** of de view-functies uit OZ v0.7.0 L-05 (ID's van signers en policies per rule) in 0.8.0 genoeg zijn om dit zonder indexer te doen. Niet uitgezocht.
- Valt buiten v0.1 (SPEC §1).
- **Gedaan 2026-11-30** als CLI: [tools/guard-check/](tools/guard-check/README.md), zie §12.12. De view-functies zijn genoeg. De MCP-server is nog niet gebouwd (de tool heeft `--json`).

---

## Beslissingen

### 2026-11-29: soroban-sdk 28 en stellar-accounts 0.8.0

- **Keuze:** de workspace gebruikt `soroban-sdk = "=28.0.0"` ([Cargo.toml](Cargo.toml)). `contracts/recipient-guard` krijgt `stellar-accounts = "=0.8.0"`. Allebei zijn exact gepind.
- **Waarom 28.0.0:**
  - stellar-accounts 0.8.0 declareert `soroban-sdk = "28.0.0"` (`@v0.8.0:Cargo.toml:60`).
  - De lockfile van OZ op die tag resolvet naar 28.0.0 (`@v0.8.0:Cargo.lock:2461-2462`).
  - Op crates.io bestaat geen andere 28.x-release.
- **Waarom stellar-accounts 0.8.0:**
  - Het is de laatste release en geaudit (§8).
  - smart-account-kit raadt deze build aan voor nieuwe wallets en kan ervoor tekenen (preimage-v1, §7).
  - SDK 29 kan niet samen met stellar-accounts in één lockfile (OZ#972).
- **Verworpen alternatieven:**
  - SDK 29 houden en de interface zelf nabouwen. Dan gebruiken we geen geaudite code, en moeten we de types handmatig gelijk houden.
  - Wachten op SDK 30 (OZ#995). Daarvoor is nog geen release of datum bekend.
- **Upgraden** pas als OZ een stellar-accounts-versie voor SDK 30 uitbrengt.
- **Status:**
  - `stellar contract build` en `cargo test` slagen op deze versies.
  - De crate wordt nog niet gebruikt. Daarom geeft de build de waarschuwing ``unused dependency `stellar-accounts` ``. Bijgewerkt: `contract.rs` gebruikt de crate nu (`impl Policy for RecipientGuard`).
  - `MuxedAddress` is in SDK 28.0.0 identiek aan 29.0.1 (`diff` van `muxed_address.rs`: geen verschil). De `sdk29:`-verwijzingen in §9 gelden dus ook voor 28.0.0.

## Gevolgen voor recipient-guard

1. **Dependency.** Opgelost, zie "Beslissingen": SDK `=28.0.0` en stellar-accounts `=0.8.0`. We gebruiken de `Policy`-trait en de types (`ContextRule`, `Signer`) uit de crate zelf, en bouwen niets na.
2. **Signaturen** volgen §2: `enforce(e, Context, Vec<Signer>, ContextRule, Address)`, `install(e, AccountParams, ContextRule, Address)`, `uninstall(e, ContextRule, Address)`. Geen `can_enforce`.
3. **Storage** per `(smart_account, context_rule.id)`, net als spending_limit. Persistent, met TTL-verlenging. `install` geeft een fout bij dubbele installatie, `uninstall` geeft een fout als de policy niet geïnstalleerd is.
4. **`smart_account.require_auth()`** in `enforce`, `install`, `uninstall` en in elke functie die de allowlist beheert.
5. **HARDE EIS: de policy controleert zelf dat `authenticated_signers` niet leeg is.**
   - Is de set leeg, dan panic met een eigen foutcode, net als spending_limit (`@v0.8.0:packages/accounts/src/policies/spending_limit.rs:243-245`).
   - Waarom: krijgt een rule een policy, dan doet de account géén "alle signers"-check meer (st:358-364). Zonder deze check kan een rule met alleen recipient-guard een betaling naar een goedgekeurde ontvanger autoriseren **zonder handtekening** (OZ#975).
   - De waarschuwing hierover (OZ#998) is niet gemerged en staat niet in 0.8.0. We mogen er dus niet op vertrouwen dat integrators dit weten.
   - Combineren met `simple_threshold` blijft nodig als een rule meer dan één signer moet eisen. Dat vervangt deze check niet.
   - Er komt een test voor met een lege signer-set. Bijgewerkt: `t08_empty_signers_rejected` (3903).
6. **Ontvanger uitpakken.** Accepteer alleen `Context::Contract` met `fn_name == "transfer"`. Lees `args.get(1)` met `MuxedAddress::try_from_val` en daarna `.address()`, en vergelijk het `Address` met de allowlist (bijgewerkt: de code zoekt `(address, id)` exact op, SPEC §3.3). Faal gesloten bij elke andere vorm. Let op: in spending_limit wordt een andere functie op dezelfde token ook geweigerd (`NotAllowed`), dus `approve` en `transfer_from` zijn dan niet mogelijk.
7. **Vastzetten op token.** spending_limit eist een `CallContract`-rule zodat de policy aan één token hangt. Voor recipient-guard ligt hetzelfde voor de hand. Een `Default`-rule zou ook andere contracten bereiken, en die "transfer"-functies kunnen een andere betekenis hebben.
8. **Rule-keuze ligt bij de caller.** De caller (de agent) kiest zelf welke rule geldt. recipient-guard beschermt alleen als de agent-signer **uitsluitend** in rules met recipient-guard zit. Een signer in `AuthPayload` die niet bij de gekozen rule hoort, geeft `UnauthorizedSigner`. Andere permissieve rules (zoals `Default` zonder policies) moeten de agent-key dus niet bevatten.
9. **Autorisatie, geen uitvoering.** `enforce` ziet de opgegeven call tijdens `__check_auth`, niet de uitvoering (OZ#908). Voor een stateless allowlist is dat geen probleem. Voor een toekomstige teller of delay wel.
10. **Foutcodes** in 3900–3999 (gereserveerd voor externe policies, `@v0.8.0:Architecture.md:261-266`).
11. **Events** klein houden. Niet de volledige `Context` meesturen, want OZ#852 laat zien dat je dan de event-limiet kunt overschrijden. Main gebruikt `EnforcedContext`. Een eigen variant is aan ons.
12. **Combineren met spending_limit.** Max 5 policies per rule, dus recipient-guard + spending_limit + simple_threshold op één rule past.
13. **Testen.** v0.8.0 heeft geen `testutils`. De harness uit OZ#998 is nog niet gemerged, dus tests met de echte `__check_auth` moeten we voorlopig zelf opzetten (zie `@v0.8.0:packages/accounts/src/smart_account/test/auth_entries.rs`). Bijgewerkt: gebouwd in `src/test/integration/` (§12.5, §12.8).
14. **Client.** smart-account-kit 0.11.0 ondersteunt v0.8.0-wallets (preimage-v1) en custom policy-`installParams` als `xdr.ScVal` (CHANGELOG 0.10.0). Muxed `W…`-ontvangers kunnen al binnenkomen.

## Open vragen

1. ~~Welke SDK-route?~~ Beslist: SDK 28 met stellar-accounts 0.8.0 (zie "Beslissingen").
2. **Muxed contract-adressen op protocol 30 testen op testnet.** Beantwoord: werkt, zie §12.10 punt 4.
   - Werkt `MuxedAddress::try_from_val` met `.address()` uit een contract dat met SDK 28 is gebouwd, op een `W…`-adres (CAP-84)? De SDK-28-doc zegt nog dat muxed contract-adressen niet bestaan.
   - Testnet draait protocol 30.
   - Testplan: een SAC-`transfer` naar een muxed contract-adres via een smart account met recipient-guard. Verwacht: het onderliggende `C…`-adres wordt tegen de allowlist gecontroleerd.
2b. **Gedrag van OZ#957/#908 voor een later plafond per ontvanger.**
   - Bedragen worden geboekt tijdens `__check_auth`, dus bij autorisatie, niet bij uitvoering.
   - Komt er later een plafond per ontvanger (een teller per `(smart_account, rule, ontvanger)`), dan telt een geautoriseerde transfer die nooit wordt uitgevoerd tóch mee.
   - Te beslissen: accepteren en documenteren zoals OZ, of het plafond anders opzetten.
   - Ook te bepalen: hoe herstel werkt (reset via uninstall/install, of een eigen functie).
3. Accepteert de SAC op protocol 30 een muxed contract-adres als `to`? Ja, zie §12.10 punt 4.
4. Hoe zijn de `args` in een `Context` precies gecodeerd als de caller een muxed `to` meegeeft: komt die als `MuxedAddressObject` in `__check_auth`? Voor een muxed contract-adres: ja, als `ScAddress` type 5 (§12.10 punt 4). Een muxed G-adres (`M…`) is op testnet niet apart getest; in de testhost wel (§12.8 punt 7).
5. Waarom is OZ#957 gesloten zonder merge? Geen reden te vinden. OZ#908 staat nog open.
6. Wordt OZ#998 (Security Warning + testutils) gemerged vóór een v0.9.0, en zit het dan in een audit?
7. Moet recipient-guard ook `transfer_from` en `approve` afvangen of juist toestaan? Bij spending_limit worden die geweigerd. Beantwoord: geweigerd met 3904 (T04).
8. Moet de allowlist te beheren zijn via een eigen functie (met `smart_account.require_auth()`) of alleen via uninstall/install? OZ heeft geen officieel update-mechanisme voor policy-parameters (wens in OZ#514). spending_limit heeft zijn eigen `set_spending_limit`. Beantwoord: eigen functies `add_recipient` en `remove_recipient`, met `smart_account.require_auth()`.
9. Valt een delay voor nieuwe ontvangers binnen scope? OZ heeft alleen `delay_ledgers` in `social_recovery` (main, niet geaudit) als voorbeeld van dat patroon. Beantwoord: ja, `delay_ledgers` (3907 `RecipientPending`).
10. Wordt de kanttekening bij de audit (OZ#868 niet in git-snapshot `a5bd8cb`, wel genoemd in het rapport) nog relevant? Alleen als we op de digest-code willen leunen.
